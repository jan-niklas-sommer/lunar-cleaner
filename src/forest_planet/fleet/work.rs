//! Host-side fleet work. One frost ledger, no particle or input rewards.
use super::*;
use serde::{Deserialize, Serialize};
pub const PLANE: usize = 1;
pub const HOVER: usize = 3;
pub const UFO: usize = 4;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    Auto,
    Manual,
}
impl Mode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Auto,
            Self::Auto => Self::Manual,
            Self::Manual => Self::Off,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Aus",
            Self::Auto => "Auto",
            Self::Manual => "Manuell",
        }
    }
}

/// Only the host translates a selected, owned id to a profile. No remote
/// speed, width, budget, price or earned area is accepted by the work step.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Controls {
    pub drive: f64,
    pub steer: f64,
    pub climb: f64,
    pub manual: bool,
    pub lateral: f64,
    pub reach: f64,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Contact {
    pub dir: DVec3,
    pub area: f64,
    pub front: bool,
    pub radius: f64,
}
#[derive(Debug, Default)]
pub struct Work {
    pub carry: f64,
    pub lateral: f64,
    pub reach: f64,
    pub mode: Mode,
    pub contacts: Vec<Contact>,
    pub last_m2: f64,
    pub active: bool,
}
impl Work {
    pub fn stop(&mut self) {
        self.contacts.clear();
        self.carry = 0.;
        self.active = false;
        self.last_m2 = 0.;
    }
    pub fn switch(&mut self, mode: Mode) {
        self.stop();
        self.mode = mode;
        self.lateral = 0.;
        self.reach = 0.;
    }
    pub fn target(&self, p: &VehicleProfile, dir: DVec3, heading: DVec3) -> DVec3 {
        if p.aim_m == 0. {
            return dir;
        }
        let (s, c) = self.lateral.sin_cos();
        let ray = heading * c + heading.cross(dir) * s;
        let range = p.aim_m + self.reach * (p.aim_m + p.aux_z_m);
        step_dir(dir, ray, range.max(-p.aux_z_m))
    }
    pub fn aim(&mut self, profile: &FleetProfiles, controls: Controls, dt: f64) {
        if self.mode == Mode::Manual {
            self.lateral = (self.lateral
                + controls.lateral.clamp(-1., 1.) * profile.manual_slew_rad_s * dt)
                .clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
            self.reach = (self.reach
                + controls.reach.clamp(-1., 1.) * profile.manual_slew_rad_s * dt)
                .clamp(-1., 0.);
        }
    }
    pub fn heating(&self, controls: Controls, altitude: f64, p: &VehicleProfile) -> bool {
        altitude <= p.work_altitude_m
            && (self.mode == Mode::Auto || self.mode == Mode::Manual && controls.manual)
    }
    pub fn pulse(
        &mut self,
        p: &VehicleProfile,
        dir: DVec3,
        heading: DVec3,
        seconds: f64,
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        mut on_receipt: impl FnMut(&FrostSurface, &ThawDelta, &thaw::BeforeTiles),
        mut dry_ground: impl FnMut(DVec3) -> bool,
    ) -> Result<(), String> {
        if !seconds.is_finite() || seconds <= 0. || !dir.is_normalized() || !heading.is_normalized()
        {
            return Err("Ungültiger Fahrzeugimpuls".into());
        }
        let target = self.target(p, dir, heading);
        self.contacts.clear();
        self.last_m2 = 0.;
        let budget = seconds * p.area_m2_s();
        for front in [true, false] {
            if front && p.front_share == 0. {
                continue;
            }
            let (at, radius, limit) = if front {
                (
                    step_dir(dir, heading, -p.front_z_m),
                    p.front_width_m / 2.,
                    budget * p.front_share,
                )
            } else {
                (target, p.width_m / 2., (budget - self.last_m2).max(0.))
            };
            // A lake floor is not a snow target. Never mutate earth/water.
            if !dry_ground(at) || limit <= 0. {
                continue;
            }
            let (delta, before) = frost.apply_budgeted_disc_with_before(at, radius, limit)?;
            if delta.changed_cells == 0 {
                continue;
            }
            on_receipt(frost, &delta, &before);
            let area = delta.newly_thawed_m2;
            economy.record_area(area);
            self.last_m2 += area;
            self.contacts.push(Contact {
                dir: at,
                area,
                front,
                radius,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Garage {
    pub owned: [bool; 5],
    pub battery: [f64; 5],
    pub paid: f64,
    pub charge_cost: f64,
}
impl Garage {
    pub fn new(profiles: &FleetProfiles, sandbox: bool) -> Self {
        Self {
            owned: [sandbox; 5],
            battery: std::array::from_fn(|i| {
                if sandbox {
                    profiles.tiers[i].capacity_kwh
                } else {
                    0.
                }
            }),
            paid: 0.,
            charge_cost: 0.,
        }
    }
    pub fn available(&self, e: &ForestEconomy) -> f64 {
        (e.balance() - self.paid - self.charge_cost).max(0.)
    }
    pub fn buy(
        &mut self,
        profiles: &FleetProfiles,
        e: &ForestEconomy,
        i: usize,
    ) -> Result<(), String> {
        let p = profiles.tiers.get(i).ok_or("Fahrzeug unbekannt")?;
        if self.owned[i] {
            return Ok(());
        }
        if i > 0 && !self.owned[i - 1] {
            return Err(format!(
                "Zuerst {} freischalten",
                profiles.tiers[i - 1].name
            ));
        }
        if !e.sandbox() {
            if self.available(e) < p.price {
                return Err(format!("Es fehlen {:.2} €", p.price - self.available(e)));
            }
            self.paid += p.price;
        }
        self.owned[i] = true;
        self.battery[i] = p.capacity_kwh;
        Ok(())
    }
    pub fn charge(
        &mut self,
        profiles: &FleetProfiles,
        e: &ForestEconomy,
        i: usize,
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt < 0. || !self.owned.get(i).copied().unwrap_or(false) {
            return Err("Ungültiger Ladevorgang".into());
        }
        let p = &profiles.tiers[i];
        let need = (p.capacity_kwh - self.battery[i]).max(0.);
        if need <= f64::EPSILON {
            return Ok(());
        }
        let mut amount = (p.charge_kw * dt / 3600.).min(need);
        if !e.sandbox() {
            amount = amount.min(self.available(e) / p.price_per_kwh);
            if amount <= 0. {
                return Err("Zum Laden erst zu Fuß Schnee räumen".into());
            }
            self.charge_cost += amount * p.price_per_kwh;
        }
        self.battery[i] = (self.battery[i] + amount).min(p.capacity_kwh);
        Ok(())
    }
}
