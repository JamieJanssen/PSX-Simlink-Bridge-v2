#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod gui;
#[cfg(any(windows, target_os = "macos"))]
mod bridge;
#[cfg(target_os = "macos")]
mod macos;
use simlink_source_sdk as sdk;
use std::sync::Mutex;
#[cfg(not(any(windows, target_os = "macos")))]
use std::{sync::Arc, thread, io::{Read, Write, ErrorKind}};
use std::{error::Error, f64::consts::PI, net::{TcpStream, ToSocketAddrs}, time::{Duration, Instant}};
const RATE_WINDOW: Duration = Duration::from_secs(5);

struct Rates {
    started: Instant,
    rx: std::collections::VecDeque<Instant>,
    tx: std::collections::VecDeque<Instant>,
}
impl Rates {
    fn new() -> Self {
        Self { started: Instant::now(), rx: Default::default(), tx: Default::default() }
    }
    fn sample(&mut self, now: Instant) -> (f64, f64) {
        for queue in [&mut self.rx, &mut self.tx] {
            while queue.front().map_or(false, |t| now.duration_since(*t) >= RATE_WINDOW) {
                queue.pop_front();
            }
        }
        let seconds = now.duration_since(self.started).min(RATE_WINDOW).as_secs_f64().max(0.001);
        (self.rx.len() as f64 / seconds, self.tx.len() as f64 / seconds)
    }
}
fn norm(a: f64) -> f64 { a.rem_euclid(360.0) }
fn rad_deg(a: f64) -> f64 { a * (180.0 / PI) }
fn parse_values(s: &str) -> Vec<Option<f64>> {
    s.split(';').map(|p| { let p=p.trim(); if p.contains('#') { None } else { p.parse::<f64>().ok().filter(|v| v.is_finite()) } }).collect()
}
fn distance_nm(la1:f64,lo1:f64,la2:f64,lo2:f64) -> f64 {
    let p1=la1.to_radians(); let p2=la2.to_radians();
    let dp=(la2-la1).to_radians();let dl=(lo2-lo1).to_radians();
    let a=(dp/2.0).sin().powi(2)+p1.cos()*p2.cos()*(dl/2.0).sin().powi(2);
    3440.065*2.0*a.clamp(0.0,1.0).sqrt().atan2((1.0-a.clamp(0.0,1.0)).sqrt())
}
fn bearing(la1:f64,lo1:f64,la2:f64,lo2:f64) -> f64 {
    let a=la1.to_radians();let b=la2.to_radians();let d=(lo2-lo1).to_radians();
    norm(rad_deg((d.sin()*b.cos()).atan2(a.cos()*b.sin()-a.sin()*b.cos()*d.cos())))
}
fn offset_position(lat:f64,lon:f64,hdg:f64,distance:f64)->(f64,f64){
    if distance==0.0 {return(lat,lon)}
    let d=distance/6371000.0;let lat1=lat.to_radians();let lon1=lon.to_radians();let h=norm(hdg).to_radians();
    let lat2=(lat1.sin()*d.cos()+lat1.cos()*d.sin()*h.cos()).clamp(-1.0,1.0).asin();
    let lon2=lon1+(h.sin()*d.sin()*lat1.cos()).atan2(d.cos()-lat1.sin()*lat2.sin());
    (rad_deg(lat2),(rad_deg(lon2)+540.0).rem_euclid(360.0)-180.0)
}

#[derive(Default)]
struct State {
    lat:Option<f64>,lon:Option<f64>,alt:Option<f64>,tas:Option<f64>,thdg:Option<f64>,pitch:Option<f64>,bank:Option<f64>,ias:Option<f64>,
    indicated:Option<f64>,pressure:Option<f64>,agl:Option<f64>,wind_dir:Option<f64>,wind_speed:Option<f64>,mag_var:f64,squawk:u32,
    direct_gs:Option<f64>,gs:f64,track:f64,vs:f64,turn:f64,
    prev_motion:Option<(Instant,f64,f64,f64,f64)>,
}
impl State {
    fn fresh()->Self { Self{squawk:1200,..Self::default()} }
    fn ready(&self)->bool {self.lat.is_some()&&self.lon.is_some()&&self.alt.is_some()&&self.tas.is_some()&&self.thdg.is_some()&&self.pitch.is_some()&&self.bank.is_some()&&self.ias.is_some()}
    fn parse(&mut self,line:&str)->bool{
        if let Some(raw)=line.strip_prefix("Qs121="){
            let v=parse_values(raw);
            if v.len()<7 || v[..7].iter().any(|x| x.is_none()){return false}
            let (lat,lon,alt,head)=(rad_deg(v[5].unwrap()),rad_deg(v[6].unwrap()),v[3].unwrap()/1000.0,norm(rad_deg(v[2].unwrap())));
            self.pitch=Some(rad_deg(v[0].unwrap()/100000.0)); self.bank=Some(rad_deg(v[1].unwrap()/100000.0));
            self.thdg=Some(head);self.alt=Some(alt);self.tas=Some(v[4].unwrap()/1000.0);self.lat=Some(lat);self.lon=Some(lon);
            let now=Instant::now();
            if let Some((previous,la,lo,a,h))=self.prev_motion {
                let dt=now.duration_since(previous).as_secs_f64();
                if dt>0.05 {
                    let moved=distance_nm(la,lo,lat,lon);
                    if self.direct_gs.is_none(){self.gs=moved/dt*3600.0;}
                    if moved>0.00001 {self.track=bearing(la,lo,lat,lon)}
                    self.vs=(alt-a)/dt*60.0;
                    if self.vs.abs()<20.0 {self.vs=0.0;}
                    self.turn=((head-h+180.0).rem_euclid(360.0)-180.0)/dt;
                }
            }
            if self.prev_motion.is_none() { self.track=head; }
            self.prev_motion=Some((now,lat,lon,alt,head));
            return true;
        } else if let Some(raw)=line.strip_prefix("Qs483="){
            let v=parse_values(raw);let get=|n:usize|v.get(n).copied().flatten();
            if let Some(a)=get(0){self.ias=Some(a/10.0)}
            if let Some(a)=get(3){self.wind_dir=Some(a)}
            if let Some(a)=get(4){self.wind_speed=Some(a)}
            if let Some(a)=get(5){self.mag_var=a/10.0}
        } else if let Some(raw)=line.strip_prefix("Qi271="){
            if let Ok(a)=raw.trim().parse::<f64>(){if a.is_finite(){self.direct_gs=Some(a);self.gs=a;}}
        } else if let Some(raw)=line.strip_prefix("Qi219="){
            if let Ok(a)=raw.trim().parse::<f64>(){if a.is_finite(){self.agl=Some(a.max(0.0))}}
        } else if let Some(raw)=line.strip_prefix("Qs562="){
            if raw.starts_with('b')||raw.starts_with('s'){
                let v=parse_values(&raw[1..]);
                if v.len()>=2 {if let (Some(a),Some(b))=(v[0],v[1]){self.indicated=Some(a);self.pressure=Some(b);}}
            }
        } else if let Some(raw)=line.strip_prefix("Qs118="){
            let digits:String=raw.chars().filter(|c|c.is_ascii_digit()).take(4).collect();
            if digits.len()==4 { if let Ok(v)=digits.parse(){self.squawk=v;} }
        }
        false
    }
}

#[cfg(not(target_os = "macos"))]
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(target_os = "macos")]
const VERSION: &str = env!("PSX_MACOS_VERSION");
#[cfg(not(any(windows, target_os = "macos")))]
const WIDTH: usize = 94;
#[cfg(not(any(windows, target_os = "macos")))]
fn enable_console_ansi() -> std::io::Result<()> { Ok(()) }
#[cfg(not(any(windows, target_os = "macos")))]
fn clear(){print!("\x1b[H\x1b[2J\x1b[H");}
#[cfg(not(any(windows, target_os = "macos")))]
fn top(title:&str, right:&str){
    let left=format!("─ {title} ");
    let end=if right.is_empty(){String::new()}else{format!(" {right} ─")};
    println!("┌{}{}{}┐",left,"─".repeat(WIDTH.saturating_sub(left.chars().count()+end.chars().count())),end);
}
#[cfg(not(any(windows, target_os = "macos")))]
fn row(value:&str){println!("│ {:width$} │",value,width=WIDTH-2);}
#[cfg(not(any(windows, target_os = "macos")))]
fn bottom(){println!("└{}┘","─".repeat(WIDTH));}
#[cfg(not(any(windows, target_os = "macos")))]
fn status_row(label:&str,status:&str,rate:&str){
    let color=if status=="Connected"{"\x1b[32m"}else{""};
    let reset=if color.is_empty(){""}else{"\x1b[0m"};
    let visible:String=status.chars().take((WIDTH-15).saturating_sub(rate.chars().count())).collect();
    let padding=(WIDTH-15).saturating_sub(visible.chars().count()+rate.chars().count());
    println!("│ {:<10} │ {}{}{}{}{} │",label,color,visible,reset," ".repeat(padding),rate);
}
#[cfg(not(any(windows, target_os = "macos")))]
fn header(psx:&str,simlink:&str,rates:Option<(f64,f64)>){
    clear();
    top(&format!("PSX Simlink Bridge {VERSION}"),"Jamie Janssen");
    let (rx,tx)=rates.map(|(rx,tx)|(format!("RX {rx:.1} Hz"),format!("TX {tx:.1} Hz"))).unwrap_or_default();
    status_row("PSX",psx,&rx);
    status_row("SimLink",simlink,&tx);
    bottom();
    println!();
    top("Live Flight Data","");
}
#[cfg(not(any(windows, target_os = "macos")))]
fn draw_wait(psx:&str,simlink:&str){
    header(psx,simlink,None);
    row("Waiting for flight data");
    bottom();
    let _=std::io::stdout().flush();
}
#[cfg(not(any(windows, target_os = "macos")))]
fn redraw(s:&State,rates:(f64,f64),simlink:&str){
    header("Connected",simlink,Some(rates));
    if !s.ready(){ row("Waiting for flight data"); bottom(); let _=std::io::stdout().flush(); return; }
    row(&format!("LAT {:.6}   LON {:.6}   ALT {}",s.lat.unwrap(),s.lon.unwrap(),s.indicated.map(|v|format!("{v:.0} ft")).unwrap_or_else(||"—".into())));
    row(&format!("TRUE {:.0}   MAG {:.0}   BNK {:.0}°   IAS {:.0}   TAS {:.0}   GS {:.0}   SQWK {:04}",s.thdg.unwrap(),norm(s.thdg.unwrap()-s.mag_var),s.bank.unwrap(),s.ias.unwrap(),s.tas.unwrap(),s.gs,s.squawk));
    bottom();
    let _=std::io::stdout().flush();
}

fn payload(s: &State, offset: f64) -> sdk::TelemetryOwnshipEvent {
    let h=s.thdg.unwrap(); let alt=s.alt.unwrap();
    let (latitude,longitude)=offset_position(s.lat.unwrap(),s.lon.unwrap(),h,-offset);
    sdk::TelemetryOwnshipEvent {
        aircraft: sdk::OwnshipAircraft {
            position: sdk::Coordinates { latitude, longitude },
            altitude: sdk::OwnshipAltitude { true_:alt, agl:s.agl.unwrap_or(0.0), indicated:s.indicated.unwrap_or(alt), pressure:None },
            speed: sdk::OwnshipSpeed { gs:s.gs.max(0.0), ias:s.ias.unwrap().max(0.0), tas:s.tas.unwrap().max(0.0) },
            heading: sdk::OwnshipHeading { true_:h, magnetic:norm(h-s.mag_var) },
            track: sdk::OwnshipTrack { true_:s.track },
            attitude: sdk::OwnshipAttitude { bank:s.bank.unwrap(), pitch:s.pitch.unwrap() },
            vertical_speed:s.vs, turn_rate:s.turn, gforce:1.0,
            transponder:Some(format!("{:04}",s.squawk)),
            category:Some(sdk::AircraftCategory { type_:sdk::AircraftCategoryType::Airliner, operator_type:Some(sdk::AircraftCategoryOperatorType::Civilian) }),
        },
        simulation: sdk::OwnshipSimulation { paused:false, slew:false, time:None },
    }
}

struct LinkStatus {
    state: Mutex<sdk::ConnectionState>,
    #[cfg(any(windows, target_os = "macos"))]
    connection_epoch: std::sync::atomic::AtomicU64,
    rejection: Mutex<Option<String>>,
    debug: bool,
    #[cfg(any(windows, target_os = "macos"))]
    shared: Option<bridge::Shared>,
}
impl LinkStatus {
    fn label(&self) -> String {
        match &*self.state.lock().expect("state lock") {
            sdk::ConnectionState::Searching => "Searching".into(),
            sdk::ConnectionState::Connected { .. } => {
                match &*self.rejection.lock().expect("rejection lock") {
                    Some(issue) => format!("Connected / rejected: {issue}"),
                    None => "Connected".into(),
                }
            },
            sdk::ConnectionState::Rejected { code, retrying, .. } =>
                format!("Refused: {code}{}", if *retrying {" (retrying)"} else {""}),
        }
    }
    #[cfg(any(windows, target_os = "macos"))]
    fn connected_epoch(&self) -> Option<u64> {
        let state=self.state.lock().expect("state lock");
        if matches!(&*state,sdk::ConnectionState::Connected { .. }) {
            Some(self.connection_epoch.load(std::sync::atomic::Ordering::Relaxed))
        } else { None }
    }
    fn connected(&self) -> bool {
        matches!(&*self.state.lock().expect("state lock"), sdk::ConnectionState::Connected { .. })
    }
}
impl sdk::StateListener for LinkStatus {
    fn changed(&self, state:sdk::ConnectionState) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(shared)=&self.shared { bridge::log(shared,format!("[SIMLINK] {state:?}")); }
        if self.debug { println!("[SIMLINK] {state:?}"); }
        {
            let mut previous=self.state.lock().expect("state lock");
            #[cfg(any(windows, target_os = "macos"))]
            if !matches!(&*previous,sdk::ConnectionState::Connected { .. }) &&
                matches!(&state,sdk::ConnectionState::Connected { .. }) {
                self.connection_epoch.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
            }
            *previous=state;
        }
        *self.rejection.lock().expect("rejection lock")=None;
    }
}
impl sdk::RejectionListener for LinkStatus {
    fn rejected(&self, rejection:sdk::Rejection) {
        let detail = rejection.issues.first().map(|i|format!("{}: {}",i.path,i.message))
            .or(rejection.message.clone()).unwrap_or_else(||rejection.code.clone());
        if self.debug { eprintln!("[SIMLINK] Rejected {}: {detail}",rejection.code);
            for issue in &rejection.issues { eprintln!("  {}: {}",issue.path,issue.message); } }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(shared)=&self.shared { bridge::log(shared,format!("[SIMLINK] Rejected {}: {detail}",rejection.code)); for issue in &rejection.issues {bridge::log(shared,format!("  {}: {}",issue.path,issue.message));} }
        *self.rejection.lock().expect("rejection lock")=Some(detail);
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
struct SdkLog;
#[cfg(not(any(windows, target_os = "macos")))]
impl sdk::LogListener for SdkLog {
    fn log(&self, level:sdk::LogLevel, message:String) { eprintln!("[SDK {level:?}] {message}"); }
}
fn tcp(host:&str,port:u16)->Result<TcpStream,Box<dyn Error>> {
    let addr=(host,port).to_socket_addrs()?.next().ok_or("No address")?;
    let s=TcpStream::connect_timeout(&addr,Duration::from_secs(3))?;
    s.set_read_timeout(Some(Duration::from_millis(if cfg!(any(windows, target_os = "macos")) {100} else {20})))?;
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    Ok(s)
}
#[cfg(not(any(windows, target_os = "macos")))]
fn run(host:&str,port:u16,source:&sdk::Source,link:&LinkStatus,offset:f64,debug:bool)->Result<(),Box<dyn Error>> {
    if debug { println!("[PSX] Connecting to {host}:{port}"); } else { draw_wait("Connecting",&link.label()); }
    let mut psx=tcp(host,port)?;
    psx.write_all(b"clientName=PSX Simlink Bridge\ndemand=Qs483\ndemand=Qi271\ndemand=Qi219\ndemand=Qs562\ndemand=Qs118\n")?;
    if debug { println!("[PSX] Connected"); } else { draw_wait("Connected",&link.label()); }
    let mut state=State::fresh();
    let mut buffer=Vec::new(); let mut temp=[0u8;8192];
    let mut rates=Rates::new();
    let mut last_debug=Instant::now(); let mut last_ui=Instant::now(); let mut count=0u64;
    let mut last_psx=Instant::now();
    loop {
        match psx.read(&mut temp) {
            Ok(0)=>return Err("PSX disconnected".into()),
            Ok(n)=>{
                last_psx=Instant::now(); buffer.extend_from_slice(&temp[..n]);
                let mut fresh=false;
                while let Some(i)=buffer.iter().position(|b|*b==b'\n'){
                    let line=String::from_utf8_lossy(&buffer[..i]);
                    if state.parse(line.trim_end_matches('\r')) { fresh=true; rates.rx.push_back(Instant::now()); }
                    buffer.drain(..=i);
                }
                if buffer.len()>1024*1024{return Err("PSX line too long".into())}
                if fresh && state.ready() && link.connected() {
                    let data=payload(&state,offset);
                    let debug_data=if debug && (count==0 || last_debug.elapsed()>=Duration::from_secs(1)) {
                        Some(format!("{data:?}"))
                    } else {None};
                    match source.emit_telemetry_ownship(data) {
                        Ok(())=>{
                            count+=1; rates.tx.push_back(Instant::now());
                            if let Some(detail)=debug_data { println!("[SDK EMIT #{count}] {detail}"); last_debug=Instant::now(); }
                        },
                        Err(e)=>{ if debug {eprintln!("[SDK EMIT] {e}");}
                            *link.rejection.lock().expect("rejection lock")=Some(e.to_string()); }
                    }
                }
            },
            Err(e) if matches!(e.kind(),ErrorKind::WouldBlock|ErrorKind::TimedOut)=>{},
            Err(e)=>return Err(e.into())
        }
        if last_psx.elapsed()>Duration::from_secs(30){return Err("No PSX data for 30 seconds".into())}
        let now=Instant::now();
        let measured=rates.sample(now);
        if now.duration_since(last_ui)>=if debug {Duration::from_secs(1)} else {Duration::from_millis(500)} {
            if debug { println!("[RATE] PSX RX {:.1} Hz | TX {:.1} Hz (SDK submissions)",measured.0,measured.1); }
            else { redraw(&state,measured,&link.label()); }
            last_ui=now;
        }
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
fn main()->Result<(),Box<dyn Error>>{
    let mut host="127.0.0.1".to_string();let mut port=10747u16;
    let mut offset=-17.0f64; let mut debug=false;
    let mut args=std::env::args().skip(1);
    while let Some(arg)=args.next(){
        if arg=="--debug" {debug=true;continue;}
        if arg=="--help" || arg=="-h"{println!("PSX Simlink Bridge\n-ip HOST -port PORT --offset METERS (positive aft, negative forward; default -17) --debug\nSimLink is discovered automatically.");return Ok(())}
        let value=args.next().ok_or("Missing argument value")?;
        match arg.as_str(){
            "-ip"|"--ip"=>host=value,"-port"|"--port"=>port=value.parse()?,
            "--simlink-host"|"--simlink-port"=>return Err("SimLink address options have been replaced by automatic SDK discovery".into()),
            "--offset"=>offset=value.parse::<f64>()?,_=>return Err(format!("Unknown argument {arg}").into())
        }
    }
    if !offset.is_finite() || port==0{return Err("Invalid offset or port".into())}
    if !debug {
        if let Err(e)=enable_console_ansi() {
            eprintln!("Could not enable console ANSI mode: {e}; using debug output.");
            debug=true;
        }
    }
    if debug { sdk::set_logger(Arc::new(SdkLog),sdk::LogLevel::Debug); }
    let link=Arc::new(LinkStatus {state:Mutex::new(sdk::ConnectionState::Searching),rejection:Mutex::new(None),debug});
    let source=sdk::Source::new(sdk::SourceOptions {id:"aerowinx-psx".into(),display_name:"Aerowinx PSX".into()},vec![sdk::Event::TelemetryOwnship]);
    source.on_state(link.clone())?;
    source.on_rejected(link.clone())?;
    source.start()?;
    println!("PSX Simlink Bridge — {VERSION} | Ctrl+C to stop | offset {offset} m");
    loop {
        if let Err(e)=run(&host,port,&source,&link,offset,debug){
            if debug { eprintln!("[PSX] {e}; reconnecting in 2 seconds"); }
            else { draw_wait("Reconnecting",&link.label()); }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(target_os = "macos")]
fn main()->Result<(),Box<dyn Error>> { macos::main() }

#[cfg(windows)]
fn main() {
    if let Err(e)=gui::main() { gui::fatal(&e.to_string()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_position_count_only() {
        let mut s=State::fresh();
        assert!(!s.parse("Qs121=0;0"));
        assert!(!s.parse("Qs483=1000;0;0;0;0;0"));
        assert!(s.parse("Qs121=0;0;0;1000000;300000;0;0"));
    }
    #[test]
    fn absolute_offset_sign() {
        let mut s=State::fresh();
        s.parse("Qs121=0;0;0;1000000;300000;0;0");
        s.parse("Qs483=1000;0;0;0;0;0");
        let lat=|offset|payload(&s,offset).aircraft.position.latitude;
        assert_eq!(lat(0.0),0.0);
        assert!(lat(10.0)<0.0);
        assert!(lat(-10.0)>0.0);
        assert!((lat(-10.0).to_radians()*6371000.0-10.0).abs()<0.001);
    }
}
