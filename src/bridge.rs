//! Shared PSX/SimLink worker and configuration model.
use super::{sdk, State, Rates, tcp, payload, norm, LinkStatus};
use std::{sync::{Arc, Mutex}, collections::VecDeque, io::{Read, Write, ErrorKind}, time::{Duration, Instant}, thread};
#[derive(Clone,PartialEq)]
pub(super) struct Config {pub host:String,pub port:u16,pub offset:f64,pub minimized:bool,pub updates:bool,pub skipped:String,pub x:Option<i32>,pub y:Option<i32>}
impl Default for Config {fn default()->Self{Self{host:"127.0.0.1".into(),port:10747,offset:-17.0,minimized:false,updates:true,skipped:String::new(),x:None,y:None}}}
pub(super) type Shared=Arc<Mutex<Model>>;
pub(super) struct Model {
    pub config:Config, pub psx:bool, pub psx_status:String, pub rx:f64, pub tx:f64,
    pub flight:[String;10], pub logs:VecDeque<String>, pub debug:bool
}
impl Model {
    pub(super) fn new(config:Config,debug:bool)->Self{Self{config,psx:false,psx_status:"Connecting".into(),rx:0.,tx:0.,flight:std::array::from_fn(|_|"—".into()),logs:VecDeque::new(),debug}}
}
pub(super) fn log(shared:&Shared,msg:String){
    let mut m=shared.lock().unwrap();
    if m.logs.len()>=400 {m.logs.pop_front();}
    m.logs.push_back(msg);
}
pub(super) struct Logger(pub Shared);
impl sdk::LogListener for Logger{
    fn log(&self,level:sdk::LogLevel,message:String){
        // Keep significant events for troubleshooting, but omit verbose logs unless requested.
        if matches!(level,sdk::LogLevel::Debug|sdk::LogLevel::Trace) && !self.0.lock().unwrap().debug{return}
        log(&self.0,format!("[SDK {level:?}] {message}"));
    }
}
fn flight(s:&State)->[String;10]{
    if !s.ready(){return std::array::from_fn(|_|"—".into())}
    [format!("{:.6}°",s.lat.unwrap()),format!("{:.6}°",s.lon.unwrap()),s.indicated.map(|v|format!("{v:.0} ft")).unwrap_or_else(||"—".into()),format!("{:.0}°",s.thdg.unwrap()),format!("{:.0}°",norm(s.thdg.unwrap()-s.mag_var)),format!("{:.0}°",s.bank.unwrap()),format!("{:.0} kt",s.ias.unwrap()),format!("{:.0} kt",s.tas.unwrap()),format!("{:.0} kt",s.gs),format!("{:04}",s.squawk)]
}
// One successful initial submission per PSX session and SimLink connection epoch.
// Failed initialization retries are throttled, while fresh Qs121 remains event-driven.
#[derive(Default)]
struct InitialSend {
    sent_epoch:Option<u64>,
    last_attempt:Option<(u64,Instant)>,
}
impl InitialSend {
    fn needed(&self,epoch:u64)->bool {self.sent_epoch!=Some(epoch)}
    fn due(&self,epoch:u64,now:Instant)->bool {
        self.needed(epoch) && self.last_attempt.map_or(true,|(e,t)|e!=epoch||now.duration_since(t)>=Duration::from_secs(1))
    }
}
fn session(c:&Config,shared:&Shared,source:&sdk::Source,link:&LinkStatus)->Result<(),Box<dyn std::error::Error>>{
    let mut psx=tcp(&c.host,c.port)?;
    psx.write_all(b"clientName=PSX Simlink Bridge\ndemand=Qs483\ndemand=Qi271\ndemand=Qi219\ndemand=Qs562\ndemand=Qs118\n")?;
    {let mut m=shared.lock().unwrap();m.psx=true;m.psx_status="Connected".into();}
    log(shared,format!("[PSX] Connected to {}:{}",c.host,c.port));
    let mut state=State::fresh();let mut buffer=Vec::new();let mut temp=[0u8;8192];let mut rates=Rates::new();
    let mut last_psx=Instant::now();let mut last_ui=Instant::now();let mut last_log=Instant::now();
    let mut initial=InitialSend::default();
    loop {
        let mut fresh=false;
        if connection_changed(&shared.lock().unwrap().config,c){return Ok(())}
        match psx.read(&mut temp){
            Ok(0)=>return Err("PSX disconnected".into()),
            Ok(n)=>{
                last_psx=Instant::now();buffer.extend_from_slice(&temp[..n]);
                while let Some(i)=buffer.iter().position(|b|*b==b'\n'){
                    let line=String::from_utf8_lossy(&buffer[..i]);
                    if state.parse(line.trim_end_matches('\r')){fresh=true;rates.rx.push_back(Instant::now());}
                    buffer.drain(..=i);
                }
                if buffer.len()>1024*1024{return Err("PSX line too long".into())}

            },
            Err(e) if matches!(e.kind(),ErrorKind::WouldBlock|ErrorKind::TimedOut)=>{},
            Err(e)=>return Err(e.into())
        }
        if last_psx.elapsed()>Duration::from_secs(30){return Err("No PSX data for 30 seconds".into())}
        // Evaluate readiness after all message types, and also on an idle read timeout.
        // Never send cached data from a previous PSX TCP session.
        if state.ready() {
            if let Some(epoch)=link.connected_epoch() {
                let now=Instant::now();
                let initializing=initial.needed(epoch);
                if fresh || initial.due(epoch,now) {
                    if initializing {initial.last_attempt=Some((epoch,now));}
                    let data=payload(&state,c.offset);
                    let detail=if shared.lock().unwrap().debug && last_log.elapsed()>=Duration::from_secs(1){last_log=Instant::now();Some(format!("[TX] {data:?}"))}else{None};
                    match source.emit_telemetry_ownship(data){
                        Ok(())=>{
                            rates.tx.push_back(Instant::now());
                            if initializing {
                                initial.sent_epoch=Some(epoch);
                                log(shared,"[TX] Initial telemetry submitted".into());
                            }
                            if let Some(d)=detail{log(shared,d)}
                        },
                        Err(e)=>log(shared,format!("[TX] {e}")),
                    }
                }
            }
        }
        if last_ui.elapsed()>=Duration::from_millis(500){
            let (rx,tx)=rates.sample(Instant::now());let mut m=shared.lock().unwrap();
            m.rx=rx;m.tx=tx;m.flight=flight(&state);last_ui=Instant::now();
        }
    }
}
fn connection_changed(a:&Config,b:&Config)->bool{a.host!=b.host||a.port!=b.port||a.offset!=b.offset}
pub(super) fn worker(shared:Shared,link:Arc<LinkStatus>){
    let source=sdk::Source::new(sdk::SourceOptions{id:"aerowinx-psx".into(),display_name:"Aerowinx PSX".into()},vec![sdk::Event::TelemetryOwnship]);
    let result=source.on_state(link.clone()).and_then(|_|source.on_rejected(link.clone())).and_then(|_|source.start());
    if let Err(e)=result {log(&shared,format!("[SDK] {e}"));shared.lock().unwrap().psx_status="SDK startup failed".into();return}
    loop {
        let c=shared.lock().unwrap().config.clone();
        if let Err(e)=session(&c,&shared,&source,&link){log(&shared,format!("[PSX] {e}"));}
        {let mut m=shared.lock().unwrap();m.psx=false;m.psx_status="Reconnecting".into();m.rx=0.;m.tx=0.;m.flight=std::array::from_fn(|_|"—".into());}
        for _ in 0..20 {if connection_changed(&shared.lock().unwrap().config,&c){break}thread::sleep(Duration::from_millis(100));}
    }
}

#[cfg(test)]
mod initial_tests {
    use super::*;
    #[test]
    fn initial_send_once_per_epoch_and_psx_session() {
        let now=Instant::now();
        let mut i=InitialSend::default();
        assert!(i.due(1,now));
        i.last_attempt=Some((1,now));
        assert!(!i.due(1,now));
        assert!(i.due(1,now+Duration::from_secs(1)));
        i.sent_epoch=Some(1);
        assert!(!i.due(1,now+Duration::from_secs(10)));
        assert!(i.due(2,now));
        assert!(InitialSend::default().due(1,now));
    }
}
