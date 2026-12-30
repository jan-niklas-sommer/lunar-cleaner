//! Native garage and vehicle input only. These window-scoped Bevy messages
//! are consumed on the next PreUpdate, before NativeFleetFrame::reserve_input.
mod tour;
use super::*;
use bevy::input::{ButtonState, keyboard::{Key, KeyboardInput}};

#[derive(Default)]
pub(super) struct Drive {
    tour: tour::Tour,
    release: Option<(Entity,KeyCode,f64)>,
    pending: Option<(usize,f64,f64,f64,bool)>,
    ready_at: f64,
    show: Option<f64>,
    activated: bool,
    driven: bool,
    notice: f64,
}

fn key(world:&mut World, window:Entity, code:KeyCode, state:ButtonState) {
    let logical_key = match code {
        KeyCode::Digit1 => Key::Character("1".into()),
        KeyCode::Digit2 => Key::Character("2".into()),
        KeyCode::Digit3 => Key::Character("3".into()),
        KeyCode::Digit4 => Key::Character("4".into()),
        KeyCode::Digit5 => Key::Character("5".into()),
        KeyCode::Enter => Key::Enter,
        KeyCode::KeyM => Key::Character("m".into()),
        KeyCode::KeyW => Key::Character("w".into()),
        KeyCode::KeyA => Key::Character("a".into()),
        KeyCode::KeyS => Key::Character("s".into()),
        KeyCode::KeyD => Key::Character("d".into()),
        KeyCode::KeyV => Key::Character("v".into()),
        KeyCode::KeyC => Key::Character("c".into()),
        KeyCode::Space => Key::Space,
        KeyCode::ControlLeft => Key::Control,
        _ => return,
    };
    world.write_message(KeyboardInput { key_code:code, logical_key, state, window, text:None, repeat:false });
}

impl Drive {
    fn send(&mut self, world:&mut World, window:Entity, code:KeyCode, duration:f64) {
        key(world,window,code,ButtonState::Pressed);
        self.release = Some((window,code,duration));
    }

    pub(super) fn release(&mut self, world:&mut World, dt:f64) {
        self.tour.guard(world);
        if let Some((window,code,mut delay)) = self.release.take() {
            delay -= dt;
            if delay <= 0. || !world.get::<Window>(window).is_some_and(|w| w.focused) {
                key(world,window,code,ButtonState::Released);
            } else { self.release = Some((window,code,delay)); }
        }
    }

    fn reason(&mut self, r:Read, reason:impl std::fmt::Debug) {
        if r.seconds >= self.notice {
            println!("EARN GARAGE_WAIT sim={:.3} reason={reason:?}",r.seconds);
            self.notice = r.seconds + 3.;
        }
    }

    pub(super) fn tick(&mut self, world:&mut World, clock:u64, r:Read, dt:f64, walk:&mut walk::Walk, limit:usize) {
        if self.release.is_some() || !world.resource::<FieldState>().is_hidden() { return; }
        let Some(window) = world.query_filtered::<(Entity,&Window), With<PrimaryWindow>>()
            .iter(world).find_map(|(id,w)| w.focused.then_some(id)) else {
            self.reason(r,"primary window must have focus");
            return;
        };
        let Some(f) = world.get_resource::<fleet::Fleet>() else { return };
        let Ok(ledger) = f.garage_ledger() else { self.reason(r,"missing paid garage ledger"); return };
        if let Some((i,old,spent,at,buying)) = self.pending {
            let item = &f.profiles().tiers[i];
            if f.seated() && ledger.owned()[i] && f.selected_profile().is_some_and(|p| p.id == item.id) {
                let debit = ledger.purchase_spent()-old;
                let wanted = if buying { item.price } else { 0. };
                if (debit-wanted).abs() > 1e-6 || (r.spent-spent-debit).abs() > 1e-6 {
                    self.reason(r,"unexpected vehicle ledger delta");
                    return;
                }
                println!("EARN VEHICLE clock={clock} sim={:.6} frame={} source={} tier={} id={} paid={debit:.8} garage_spent={:.8} balance={:.8} selected=true owned=true",
                    r.seconds,r.frame,r.source,i+1,item.id,ledger.purchase_spent(),r.balance);
                self.pending = None;
                self.ready_at = r.seconds+3.4;
            } else if r.seconds-at > 3. {
                self.reason(r,("unconfirmed vehicle request",i+1));
            }
            return;
        }
        if r.seconds < self.ready_at { return; }
        let missing = (0..limit).find(|&i| !ledger.owned()[i]);
        let target = missing.unwrap_or(limit-1);
        let item = &f.profiles().tiers[target];
        if missing.is_none() && f.seated() && f.selected_profile().is_some_and(|p| p.id == item.id) {
            if self.tour.enabled() {
                self.tour.tick(world,window,clock,r,target);
                return;
            }
            let started = *self.show.get_or_insert(r.seconds);
            if !self.activated && item.can_heat() {
                self.activated = true;
                self.send(world,window,KeyCode::KeyM,0.);
                return;
            }
            if !self.driven && r.seconds-started > 1.6 && matches!(target,0|2) {
                self.driven = true;
                println!("EARN DRIVE clock={clock} sim={:.6} tier={} m2={:.8}",r.seconds,target+1,r.area);
                self.send(world,window,KeyCode::KeyW,2.6);
                return;
            }
            if r.seconds-started > 5. && self.notice <= r.seconds {
                let pose = f.wood_pose_key().map(|(_,d,_,a)|(d.to_array(),a));
                println!("EARN VEHICLE_HOLD clock={clock} sim={:.6} id={} m2={:.8} seat={pose:?}",r.seconds,item.id,r.area);
                self.notice = r.seconds + 5.;
            }
            return;
        }
        if !f.seated() && !f.garage_open() && arc(f.home_pose().0,r.at) > 7. {
            let goal = f.home_pose().0;
            walk.approach(world,r,goal,6.8,dt);
            return;
        }
        if missing.is_some() && item.price > r.balance { self.reason(r,"insufficient balance"); return; }
        let Some(offer) = native_fleet::availability(world) else { self.reason(r,"waiting for current original fleet");return };
        if !f.garage_open() || offer.selected != target {
            let digit = [KeyCode::Digit1,KeyCode::Digit2,KeyCode::Digit3,KeyCode::Digit4,KeyCode::Digit5][target];
            self.ready_at = r.seconds+0.9;
            self.send(world,window,digit,0.);
            return;
        }
        if offer.selected_pad != fleet::FieldService::Ready ||
            !matches!(offer.tiers[target].ownership,fleet::TierAvailability::Owned|fleet::TierAvailability::Buy) {
            self.reason(r,(offer.field,offer.selected_pad,offer.tiers[target].ownership));
            return;
        }
        self.pending = Some((target,ledger.purchase_spent(),r.spent,r.seconds,missing.is_some()));
        println!("EARN VEHICLE_ORDER clock={clock} id={} tier={} price={:.8} owned={} balance={:.8}",
            item.id,target+1,item.price,ledger.owned()[target],r.balance);
        self.send(world,window,KeyCode::Enter,0.);
    }
}
