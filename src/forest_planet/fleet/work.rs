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
    /// Ground area for a paid receipt, visual spread only for object hits.
    pub area: f64,
    pub front: bool,
    pub radius: f64,
    /// Only confirmed object marks have an elevated absolute contact.
    pub body: Option<DVec3>,
    pub normal: Option<DVec3>,
}

/// Pose of one earned pulse. A frame can cross several cooldown boundaries.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shot {
    pub dir: DVec3,
    pub heading: DVec3,
    pub yaw: f64,
    pub pitch: f64,
}

#[derive(Debug, Default)]
pub struct Work {
    pub altitude_m: f64,
    pub carry: f64,
    pub lateral: f64,
    pub pitch: f64,
    pub mode: Mode,
    pub contacts: Vec<Contact>,
    pub last_m2: f64,
    pub active: bool,
    pub aim_body: Option<DVec3>,
    pub aim_normal: Option<DVec3>,
    pub front_body: Option<DVec3>,
    pub(super) pending: Vec<Shot>,
    pub(super) tracker: target::Tracker,
}

pub(super) fn wrap_yaw(x: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    if x.abs() <= PI {
        x
    } else {
        (x + PI).rem_euclid(TAU) - PI
    }
}

impl Work {
    pub fn stop(&mut self) {
        self.contacts.clear();
        self.pending.clear();
        self.carry = 0.;
        self.active = false;
        self.last_m2 = 0.;
    }
    pub fn switch(&mut self, mode: Mode) {
        self.stop();
        self.mode = mode;
        self.tracker = default();
        self.tracker.yaw = self.lateral;
        self.tracker.pitch = self.pitch;
        self.aim_body = None;
        self.aim_normal = None;
        self.front_body = None;
    }
    pub fn front_target(&self, p: &VehicleProfile, dir: DVec3, heading: DVec3) -> DVec3 {
        step_dir(dir, heading, p.front_lead_m - p.front_z_m)
    }

    /// The UFO stays vertical. With no picked point the parked roof head
    /// rests above the lane ahead, and never inherits an old seat's target.
    pub fn target(&self, p: &VehicleProfile, dir: DVec3, heading: DVec3) -> DVec3 {
        if !p.can_heat() || p.aim_m == 0. {
            return dir;
        }
        if let Some(target) = self.aim_body {
            return target.normalize();
        }
        let pivot = step_dir(dir, heading, -p.aux_z_m);
        let forward = tangent(heading, pivot);
        let (s, c) = self.lateral.sin_cos();
        let ray = forward * c + forward.cross(pivot) * s;
        let height = p.aux_y_m
            + if p.id == "hovercraft" {
                art::SKIRT_DEPTH
            } else {
                0.
            };
        let reach = if self.pitch < 0. {
            (height / (-self.pitch).tan()).min(p.aim_m)
        } else {
            p.aim_m
        };
        step_dir(pivot, ray, reach)
    }

    pub fn aim(
        &mut self,
        profile: &FleetProfiles,
        p: &VehicleProfile,
        controls: Controls,
        dt: f64,
    ) {
        if !p.can_heat() || p.aim_m == 0. {
            return;
        }
        let slew = profile.manual_slew_rad_s * dt;
        match self.mode {
            Mode::Manual => {
                // Raw mouse displacement is already integrated over the input
                // frame. Do not lose fast turns to a stick-rate clamp.
                self.lateral = wrap_yaw(self.lateral + controls.lateral * slew);
                self.pitch = (self.pitch + controls.reach * slew).clamp(
                    -p.aux_pitch_limit_deg.to_radians(),
                    p.aux_rise_limit_deg.to_radians(),
                );
            }
            Mode::Auto => {
                self.tracker
                    .advance(&mut self.lateral, &mut self.pitch, profile, dt);
            }
            Mode::Off => {
                self.lateral -= self.lateral.clamp(-slew, slew);
                self.pitch -= self.pitch.clamp(-slew, slew);
            }
        }
    }

    pub fn heating(&self, controls: Controls, altitude: f64, p: &VehicleProfile) -> bool {
        p.can_heat()
            && altitude <= p.work_altitude_m
            && (self.mode == Mode::Auto || self.mode == Mode::Manual && controls.manual)
    }

    pub(super) fn shot(&self, dir: DVec3, heading: DVec3) -> Shot {
        Shot {
            dir,
            heading,
            yaw: self.lateral,
            pitch: self.pitch,
        }
    }

    /// Consume one budget. Both outlets report their actual usage to the
    /// same caller. Only a ground receipt enters the area / wallet ledger.
    pub(super) fn pulse(
        &mut self,
        p: &VehicleProfile,
        dir: DVec3,
        heading: DVec3,
        seconds: f64,
        mut emit: impl FnMut(bool, DVec3, f64, f64) -> Result<Option<Contact>, String>,
    ) -> Result<(), String> {
        if !p.can_heat() {
            self.switch(Mode::Off);
            return Ok(());
        }
        if !seconds.is_finite() || seconds <= 0. || !dir.is_normalized() || !heading.is_normalized()
        {
            return Err("Ungültiger Fahrzeugimpuls".into());
        }
        self.contacts.clear();
        self.last_m2 = 0.;
        let budget = seconds * p.area_m2_s();
        let mut left = budget;
        for front in [true, false] {
            let (at, radius, limit) = if front {
                (
                    self.front_target(p, dir, heading),
                    p.front_fan_m / 2.,
                    budget * p.front_share,
                )
            } else {
                (self.target(p, dir, heading), p.width_m / 2., left)
            };
            if limit <= 0. {
                continue;
            }
            if let Some(hit) = emit(front, at, radius, limit)? {
                left = (left - hit.area).max(0.);
                if hit.body.is_none() {
                    self.last_m2 += hit.area;
                }
                self.contacts.push(hit);
            }
        }
        Ok(())
    }
}

/// One accepted disc with its pre-image, before the next disc can touch
/// an overlapping tile. Both the story hook and render history see that order.
pub(super) fn ground_disc(
    frost: &mut FrostSurface,
    economy: &mut ForestEconomy,
    front: bool,
    at: DVec3,
    radius: f64,
    limit: f64,
) -> Result<Option<(Contact, ThawDelta, thaw::BeforeTiles)>, String> {
    let (delta, before) = frost.apply_budgeted_disc_with_before(at, radius, limit)?;
    if delta.changed_cells == 0 {
        return Ok(None);
    }
    let area = delta.newly_thawed_m2;
    economy.record_area(area);
    Ok(Some((
        Contact {
            dir: at,
            area,
            front,
            radius,
            ..default()
        },
        delta,
        before,
    )))
}

impl Fleet{
    /// Consume actual source-backed storage grant against the exact
    /// prechecked parked vehicle. No wallet mutation or free arbitrary credit.
    pub(crate) fn install_storage_power(&mut self,demand:FleetStorageDemand,grant:crate::global_supply::ConsumedServiceGrant)
        ->Result<crate::global_supply::InstalledServiceGrant,String>{
        use crate::global_supply::{ConsumerId,ServiceNeed};
        if self.profiles.energy_free_players(){return Err("Spielerfahrzeuge benoetigen keine Speicherenergie".into());}
        let i=demand.tier;
        let p=self.profiles.tiers.get(i).ok_or("actual storage target tier missing")?;
        let ServiceNeed::PowerKwh(wanted)=demand.request().need else{return Err("not an actual kWh demand".into());};
        let amount=grant.delivered_kwh();
        if self.index!=Some(i)||!self.unified||!self.garage.owned[i]||self.driven||self.menu||self.charging
            ||!self.speed.is_finite()||!self.altitude.is_finite()||!self.recall.is_finite()
            ||self.speed.abs()>0.01||self.altitude>0.01||self.recall>0.
            ||self.dir.distance_squared(demand.ground.normalize())>1e-20||self.heading!=demand.heading
            ||self.garage.battery[i].to_bits()!=demand.before.to_bits()
            ||self.research_machine.capacity_kwh(p).to_bits()!=demand.capacity.to_bits()
            ||grant.tick()!=demand.frame.frame||grant.consumer()!=ConsumerId::Vehicle(i as u32)
            ||!amount.is_finite()||amount<=0.||amount>wanted{
            return Err("stale or foreign actual parked storage grant".into());
        }
        let mut next=(demand.before+amount).min(demand.capacity);
        // F64 rounding may otherwise create one ULP beyond the actual
        // source withdrawal. Round downward to the next representable
        // value if needed; the tiny undistributed loss is explicitly tracked.
        if next-demand.before>amount{
            next=f64::from_bits(next.to_bits()-1).max(demand.before);
        }
        let added=next-demand.before;
        let installed=grant.confirm_installed(added)?;
        self.garage.battery[i]=next;self.dirty|=added>0.;
        Ok(installed)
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
    /// Already-paid legacy garage data; validation has no economy side effect.
    pub(super) fn validated_normal_ledger(
        &self,
        profiles: &FleetProfiles,
        saved_profile_version: u32,
        saved_face_resolution: u32,
    ) -> Result<crate::fleet_profiles::ValidatedGarageLedger, String> {
        profiles.validate_normal_garage_ledger(
            saved_profile_version,
            saved_face_resolution,
            self.owned,
            self.battery,
            self.paid,
            self.charge_cost,
        )
    }

    pub(super) fn validated_researched_ledger(&self,profiles:&FleetProfiles,research:FleetResearchFactors)
        ->Result<crate::fleet_profiles::ValidatedGarageLedger,String>{
        profiles.validate_researched_garage_ledger(profiles.version,profiles.face_resolution,
            self.owned,self.battery,self.paid,self.charge_cost,research)
    }

    pub fn new(profiles: &FleetProfiles, sandbox: bool) -> Self {
        Self {
            owned: [sandbox; 5],
            battery: std::array::from_fn(|i| {
                if sandbox {
                    profiles.player_capacity_kwh(i,FleetResearchFactors::default())
                } else {
                    0.
                }
            }),
            paid: 0.,
            charge_cost: 0.,
        }
    }
    pub fn buy(
        &mut self,
        profiles: &FleetProfiles,
        e: &mut ForestEconomy,
        i: usize,
    ) -> Result<(), String> {
        self.buy_with(profiles, i, e.sandbox(), |_, spend| e.pay_vehicle(spend.cost()))
    }
    pub(super) fn buy_via(&mut self, profiles: &FleetProfiles, owner: &mut dyn FleetAuthority,
        i: usize) -> Result<(), String> {
        let sandbox = owner.economy().sandbox();
        self.buy_with(profiles, i, sandbox, |before, spend| owner.pay_vehicle(spend, before, profiles))
    }
    fn buy_with(&mut self, profiles: &FleetProfiles, i: usize, sandbox: bool,
        mut pay: impl FnMut(&Garage, GarageSpend) -> Result<(), String>) -> Result<(), String> {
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
        if !sandbox {
            pay(self, GarageSpend { tier: i, kind: GarageSpendKind::Purchase, cost: p.price })?;
            self.paid += p.price;
        }
        self.owned[i] = true;
        self.battery[i] = profiles.player_capacity_kwh(i,FleetResearchFactors::default());
        Ok(())
    }
    pub fn charge(
        &mut self,
        profiles: &FleetProfiles,
        e: &mut ForestEconomy,
        i: usize,
        dt: f64,
    ) -> Result<(), String> {
        self.charge_with(profiles,i,dt,e.sandbox(),e.balance(),FleetResearchFactors::default(),|_,spend|e.pay_vehicle(spend.cost()))
    }
    pub(super) fn charge_via(&mut self, profiles: &FleetProfiles, owner: &mut dyn FleetAuthority,
        i:usize,dt:f64,research:FleetResearchFactors)->Result<(),String>{
        let (sandbox,balance)=(owner.economy().sandbox(),owner.economy().balance());
        self.charge_with(profiles,i,dt,sandbox,balance,research,|before,spend|owner.pay_vehicle(spend,before,profiles))
    }
    fn charge_with(&mut self, profiles: &FleetProfiles, i: usize, dt: f64,
        sandbox:bool,balance:f64,research:FleetResearchFactors,mut pay:impl FnMut(&Garage,GarageSpend)->Result<(),String>,
    ) -> Result<(), String> {
        if profiles.energy_free_players(){return Err("Spielerfahrzeuge werden nicht geladen".into());}
        if !dt.is_finite() || dt < 0. || !self.owned.get(i).copied().unwrap_or(false) {
            return Err("Ungültiger Ladevorgang".into());
        }
        let p = &profiles.tiers[i];
        let capacity=research.capacity_kwh(p);
        let need = (capacity - self.battery[i]).max(0.);
        if need <= f64::EPSILON {
            return Ok(());
        }
        let mut amount = (p.charge_kw * dt / 3600.).min(need);
        if !sandbox {
            amount = amount.min(balance / p.price_per_kwh);
            if amount <= 0. {
                return Err("Zum Laden erst zu Fuß Schnee räumen".into());
            }
            pay(self, GarageSpend { tier: i, kind: GarageSpendKind::Charge { delivered_kwh: amount, elapsed_s: dt }, cost: amount * p.price_per_kwh })?;
            self.charge_cost += amount * p.price_per_kwh;
        }
        self.battery[i] = (self.battery[i] + amount).min(capacity);
        Ok(())
    }
}
