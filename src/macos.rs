//! Native macOS controller. The shared worker owns all telemetry.
use super::{bridge::{self, Config, Logger, Model, Shared}, sdk, LinkStatus, VERSION};
use serde_json::{json, Value};
use std::{error::Error, ffi::{CStr,CString,c_char,c_int}, sync::{Arc,Mutex,OnceLock}, thread};

unsafe extern "C" {
    fn psx_defaults_json()->*mut c_char;
    fn psx_store_defaults_json(value:*const c_char);
    fn psx_free_c_string(value:*mut c_char);
    fn psx_lock_instance()->c_int;
    fn psx_notify_existing();
    fn psx_run_app(minimized:c_int,debug:c_int,headless:c_int,initial_update:*const c_char);
}
struct Context {shared:Shared,link:Arc<LinkStatus>,updater:psx_updater::Checker}
static CTX:OnceLock<Mutex<Context>>=OnceLock::new();
fn ctx()->&'static Mutex<Context>{CTX.get().expect("macOS context")}
fn update_config()->psx_updater::Config{psx_updater::Config{
    repository:"JamieJanssen/PSX-Simlink-Bridge-v2",version:VERSION,asset:"PSX-Simlink-Bridge-macOS-arm64.zip"
}}
fn valid_host(s:&str)->bool{!s.trim().is_empty()&&!s.contains(['\r','\n','\0'])}
fn read_defaults()->Config{
    let mut c=Config::default();
    let v=unsafe{
        let p=psx_defaults_json();if p.is_null(){return c}
        let v=serde_json::from_slice::<Value>(CStr::from_ptr(p).to_bytes()).unwrap_or(Value::Null);
        psx_free_c_string(p);v
    };
    if let Some(x)=v["host"].as_str().filter(|x|valid_host(x)){c.host=x.into()}
    if let Some(x)=v["port"].as_u64().and_then(|x|u16::try_from(x).ok()).filter(|x|*x!=0){c.port=x}
    if let Some(x)=v["offset"].as_f64().filter(|x|x.is_finite()){c.offset=x}
    if let Some(x)=v["minimized"].as_bool(){c.minimized=x}
    if let Some(x)=v["updates"].as_bool(){c.updates=x}
    if let Some(x)=v["skipped"].as_str(){c.skipped=x.into()}
    c
}
fn config_json(c:&Config)->Value{json!({"host":c.host,"port":c.port,"offset":c.offset,"minimized":c.minimized,"updates":c.updates,"skipped":c.skipped})}
fn store(c:&Config){
    let s=CString::new(config_json(c).to_string()).unwrap();
    unsafe{psx_store_defaults_json(s.as_ptr())}
}
fn text(s:String)->*mut c_char{CString::new(s.replace('\0',"")).unwrap().into_raw()}
fn out(v:Value)->*mut c_char{text(v.to_string())}
#[no_mangle]
pub extern "C" fn psx_string_free(p:*mut c_char){if !p.is_null(){unsafe{drop(CString::from_raw(p))}}}
#[no_mangle]
pub extern "C" fn psx_version()->*mut c_char{text(VERSION.into())}
#[no_mangle]
pub extern "C" fn psx_settings_json()->*mut c_char{
    let c=ctx().lock().unwrap();let m=c.shared.lock().unwrap();out(config_json(&m.config))
}
#[no_mangle]
pub extern "C" fn psx_factory_settings_json()->*mut c_char{out(config_json(&Config::default()))}
#[no_mangle]
pub extern "C" fn psx_snapshot_json()->*mut c_char{
    let c=ctx().lock().unwrap();
    let (psx,status,rx,tx,flight,logs)={
        let m=c.shared.lock().unwrap();
        (m.psx,m.psx_status.clone(),m.rx,m.tx,m.flight.clone(),
        if m.debug{m.logs.iter().cloned().collect::<Vec<_>>().join("\n")}else{String::new()})
    };
    out(json!({"psx":psx,"psx_status":status,"simlink":c.link.connected(),"simlink_status":c.link.label(),"rx":rx,"tx":tx,"flight":flight,"logs":logs}))
}
#[no_mangle]
pub extern "C" fn psx_set_debug(enabled:c_int){ctx().lock().unwrap().shared.lock().unwrap().debug=enabled!=0;}
#[no_mangle]
pub extern "C" fn psx_apply_settings(value:*const c_char)->*mut c_char{
    if value.is_null(){return text("Invalid settings".into())}
    let Ok(v)=serde_json::from_slice::<Value>(unsafe{CStr::from_ptr(value).to_bytes()})else{return text("Invalid settings".into())};
    let host=v["host"].as_str().unwrap_or("").trim();
    let port=v["port"].as_str().and_then(|v|v.trim().parse::<u16>().ok()).filter(|v|*v!=0);
    let offset=v["offset"].as_str().and_then(|v|v.trim().parse::<f64>().ok()).filter(|v|v.is_finite());
    let (Some(port),Some(offset),Some(minimized),Some(updates))=(port,offset,v["minimized"].as_bool(),v["updates"].as_bool())else{return text("Enter a valid host, port and offset.".into())};
    if !valid_host(host){return text("Enter a valid PSX host.".into())}
    let mut x=ctx().lock().unwrap();let mut c=x.shared.lock().unwrap().config.clone();
    c.host=host.into();c.port=port;c.offset=offset;c.minimized=minimized;c.updates=updates;
    store(&c);x.shared.lock().unwrap().config=c;
    x.updater.set_enabled(updates,update_config());text(String::new())
}
#[no_mangle]
pub extern "C" fn psx_poll_update()->*mut c_char{
    let mut x=ctx().lock().unwrap();
    if let Some(result)=x.updater.poll(update_config()){
        match result{
            Ok(Some(u))=>{
                let m=x.shared.lock().unwrap();
                if m.config.updates&&m.config.skipped!=u.version.to_string(){return out(json!({"version":u.version.to_string(),"url":u.url}))}
            },
            Err(e)=>{let debug=x.shared.lock().unwrap().debug;if debug{bridge::log(&x.shared,format!("[Updater] {e}"))}},
            _=>{}
        }
    }
    std::ptr::null_mut()
}
#[no_mangle]
pub extern "C" fn psx_skip_update(version:*const c_char){
    if version.is_null(){return}
    let v=unsafe{CStr::from_ptr(version)}.to_string_lossy().into_owned();
    let x=ctx().lock().unwrap();let mut disk=read_defaults();disk.skipped=v.clone();store(&disk);
    x.shared.lock().unwrap().config.skipped=v;
}
pub(super) fn main()->Result<(),Box<dyn Error>>{
    let mut c=read_defaults();let mut headless=false;let mut debug=false;let mut args=std::env::args().skip(1);
    while let Some(arg)=args.next(){match arg.as_str(){
        "--headless"=>headless=true,"--debug"=>debug=true,
        "--help"|"-h"=>{println!("PSX Simlink Bridge {VERSION}\n--headless --debug -ip HOST -port PORT --offset METERS");return Ok(())},
        "-ip"|"--ip"=>c.host=args.next().ok_or("Missing host")?,
        "-port"|"--port"=>c.port=args.next().ok_or("Missing port")?.parse()?,
        "--offset"=>c.offset=args.next().ok_or("Missing offset")?.parse()?,
        _ if arg.starts_with("-psn_")=>{},
        _=>return Err(format!("Unknown argument: {arg}").into())
    }}
    if !valid_host(&c.host)||c.port==0||!c.offset.is_finite(){return Err("Invalid configuration".into())}
    match unsafe{psx_lock_instance()}{1=>{},0=>{if !headless{unsafe{psx_notify_existing()}}return Ok(())},_=>return Err("Could not acquire macOS instance lock".into())}
    let shared=Arc::new(Mutex::new(Model::new(c.clone(),debug&&!headless)));
    let link=Arc::new(LinkStatus{state:Mutex::new(sdk::ConnectionState::Searching),connection_epoch:Default::default(),rejection:Mutex::new(None),debug:false,shared:Some(shared.clone())});
    sdk::set_logger(Arc::new(Logger(shared.clone())),sdk::LogLevel::Debug);
    // With updates disabled, headless needs only the shared worker.
    if headless&&!c.updates{bridge::worker(shared,link);return Ok(())}
    let mut updater=psx_updater::Checker::default();updater.set_enabled(c.updates,update_config());
    CTX.set(Mutex::new(Context{shared:shared.clone(),link:link.clone(),updater})).map_err(|_|"Context already initialized")?;
    thread::spawn(move||bridge::worker(shared,link));
    if headless {
        // Poll the nonblocking checker on the main thread while telemetry runs independently.
        // Only initialize AppKit if a compatible, non-skipped update actually exists.
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
        let pending = loop {
            let result = psx_poll_update();
            if !result.is_null() || std::time::Instant::now() >= deadline {
                break result;
            }
            thread::sleep(std::time::Duration::from_millis(100));
        };
        if !pending.is_null(){
            unsafe{psx_run_app(1,0,1,pending);psx_string_free(pending);}
        }
        // Keep the worker alive without opening any other UI. Launcher may terminate us.
        loop {thread::park();}
    }
    unsafe{psx_run_app(c.minimized as c_int,debug as c_int,0,std::ptr::null())}
    Ok(())
}
