//! Timed window key events after a normal, confirmed garage transaction.
//! Only enabled by FILM_DRIVE_KEYS=1. The native input, paid fleet,
//! collision, energy, flight and view systems own every game-state change.
//! A line in controls.tsv beginning with "# DRIVE" contains a millisecond
//! offset followed by the complete set of held keys. "-" releases all keys.
//! The existing on-foot rail parser ignores the comment lines.
use super::*;

struct Cue {
    ms: u64,
    keys: Vec<KeyCode>,
}

fn cues() -> Vec<Cue> {
    let path=std::path::PathBuf::from(std::env::var_os("FILM_RECIPE").expect("driving recipe"))
        .join("controls.tsv");
    let source=std::fs::read_to_string(path).expect("driving controls");
    let mut result:Vec<Cue>=Vec::new();
    for row in source.lines() {
        let mut parts=row.split_whitespace();
        if parts.next()!=Some("#") || parts.next()!=Some("DRIVE") { continue; }
        let ms=parts.next().and_then(|s|s.parse::<u64>().ok()).expect("drive time in ms");
        assert!(ms<=120_000 && result.last().map_or(ms==0,|p|p.ms<ms), "drive times must start at zero and increase");
        let labels:Vec<_>=parts.collect();
        assert!(!labels.is_empty(),"drive keys or explicit release required");
        let mut keys=Vec::new();
        for label in &labels {
            let code=match *label {
                "-" if labels.len()==1=>continue,
                "W"=>KeyCode::KeyW, "A"=>KeyCode::KeyA, "S"=>KeyCode::KeyS, "D"=>KeyCode::KeyD,
                "V"=>KeyCode::KeyV, "C"=>KeyCode::KeyC, "M"=>KeyCode::KeyM,
                "SPACE"=>KeyCode::Space, "CTRL"=>KeyCode::ControlLeft,
                _=>panic!("unknown drive key"),
            };
            assert!(!keys.contains(&code),"duplicate drive key");
            keys.push(code);
        }
        for (a,b) in [(KeyCode::KeyW,KeyCode::KeyS),(KeyCode::KeyA,KeyCode::KeyD),
                      (KeyCode::Space,KeyCode::ControlLeft)] {
            assert!(!keys.contains(&a) || !keys.contains(&b),"opposing drive keys");
        }
        result.push(Cue{ms,keys});
    }
    assert!(result.len()>=2 && result.last().is_some_and(|p|p.keys.is_empty()),"end with key release");
    result
}

#[derive(Default)]
pub(super) struct Tour {
    cues: Option<Vec<Cue>>,
    next: usize,
    held: Vec<KeyCode>,
    seat: Option<(Entity,usize)>,
    started: f64,
    last: Option<(f64,DVec3)>,
    report_at: f64,
    ended: bool,
}

impl Tour {
    pub(super) fn enabled(&mut self)->bool {
        if self.cues.is_none() {
            self.cues=Some(match std::env::var("FILM_DRIVE_KEYS").as_deref() {
                Ok("1")=>cues(),
                Ok("0")|Err(_)=>Vec::new(),
                _=>panic!("FILM_DRIVE_KEYS must be 0 or 1"),
            });
        }
        self.cues.as_ref().is_some_and(|rows|!rows.is_empty())
    }

    fn set_keys(&mut self,world:&mut World,window:Entity,want:Vec<KeyCode>) {
        for &code in &self.held {
            if !want.contains(&code) { key(world,window,code,ButtonState::Released); }
        }
        for &code in &want {
            if !self.held.contains(&code) { key(world,window,code,ButtonState::Pressed); }
        }
        self.held=want;
    }

    pub(super) fn guard(&mut self,world:&mut World) {
        let Some((window,index))=self.seat else{return};
        if self.ended { return; }
        let valid=world.get::<Window>(window).is_some_and(|w|w.focused)
            && world.get_resource::<FieldState>().is_some_and(|b|b.is_hidden())
            && world.get_resource::<fleet::Fleet>().is_some_and(|f| f.seated() && !f.garage_open()
                && f.wood_pose_key().is_some_and(|p|p.0==index))
            && read(world).is_some();
        if !valid {
            self.set_keys(world,window,Vec::new());
            self.ended=true;
            println!("EARN TOUR_STOP reason=focus_book_seat_or_simulation");
        }
    }

    pub(super) fn tick(&mut self,world:&mut World,window:Entity,clock:u64,r:Read,target:usize) {
        if self.ended { return; }
        let fleet=world.resource::<fleet::Fleet>();
        let Some((index,dir,heading,altitude))=fleet.wood_pose_key() else{return};
        let Ok(ledger)=fleet.garage_ledger() else{return};
        if index!=target || !ledger.owned()[index] || !fleet.seated() || fleet.garage_open(){return;}
        let kwh=ledger.battery_kwh()[index];
        if self.seat.is_none() {
            self.seat=Some((window,target));
            self.started=r.seconds;
            println!("EARN TOUR_START clock={clock} sim={:.6} tier={} id={} balance={:.8} area={:.8} kwh={kwh:.8}",
                r.seconds,target+1,fleet.profiles().tiers[target].id,r.balance,r.area);
        }
        if self.seat!=Some((window,target)) {return;}
        let elapsed=(r.seconds-self.started).max(0.);
        let rows=self.cues.as_ref().unwrap();
        let mut wanted=None;
        while let Some(row)=rows.get(self.next) {
            if row.ms as f64>elapsed*1000.+0.0001 {break;}
            wanted=Some((row.ms,row.keys.clone()));
            self.next+=1;
        }
        let done=self.next==rows.len();
        if wanted.is_some() || elapsed+1e-7>=self.report_at {
            let (dt,metres)=self.last.map_or((0.,0.),|(t,q)|(r.seconds-t,arc(q,dir)));
            let speed=if dt>0.{metres/dt}else{0.};
            // Speed is inferred from two actual seat directions on the reference sphere.
            // Heading, altitude and charge are independent native readings.
            println!("EARN TOUR_POSE clock={clock} frame={} sim={:.6} elapsed={elapsed:.6} tier={} dt={dt:.6} arc_m={metres:.6} arc_m_s={speed:.6} altitude={altitude:.6} kwh={kwh:.8} m2={:.8} dir={:?} heading={:?}",
                r.frame,r.seconds,index+1,r.area,dir.to_array(),heading.to_array());
            self.last=Some((r.seconds,dir));
            self.report_at=elapsed+0.1;
        }
        if let Some((ms,keys))=wanted {
            println!("EARN TOUR_KEYS clock={clock} sim={:.6} elapsed={elapsed:.6} requested_ms={ms} down={keys:?}",r.seconds);
            self.set_keys(world,window,keys);
        }
        if done {
            self.ended=true;
            println!("EARN TOUR_END clock={clock} sim={:.6} elapsed={elapsed:.6} kwh={kwh:.8} balance={:.8} area={:.8}",
                r.seconds,r.balance,r.area);
        }
    }
}
