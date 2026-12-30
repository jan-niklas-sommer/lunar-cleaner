//! ForestSurfaceV1. The host selects these profiles from the shared TOML.
//! This catalog is separate from the historical positional save format.
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const IDS: [&str; 5] = ["g_klasse", "cessna", "unimog", "hovercraft", "ufo"];

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetProfiles {
    pub version: u32,
    pub face_resolution: u32,
    pub pulse_s: f64,
    pub max_grade: f64,
    pub clearance_m: f64,
    pub entry_radius_m: f64,
    pub station_recall_s: f64,
    pub min_flight_speed_m_s: f64,
    pub manual_slew_rad_s: f64,
    pub auto_slew_rad_s: f64,
    pub auto_smooth_s: f64,
    pub auto_dwell_s: f64,
    pub auto_spray_deg: f64,
    pub auto_scan_s: f64,
    pub manual_mouse_rad_px: f64,
    pub service_radius_m: f64,
    #[serde(deserialize_with = "read_tiers")]
    pub tiers: [VehicleProfile; 5],
    /// Append-only frozen terms: absent historical profiles produce the exact
    /// prior identity bytes. Present terms are part of the new world identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub road_suspension_profiles: Option<RoadSuspensionProfiles>,
    /// Explicit new-world rule. Absent archived profiles retain their frozen
    /// purchase/charging semantics and encoded identity exactly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_free_players: Option<bool>,
    /// E291 explicit selected mechanics. Omitting these appended terms
    /// preserves historical frozen identity bytes and their legacy flight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cessna_flight_profile: Option<CessnaFlightProfile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadSuspensionProfiles {
    pub g_klasse: RoadSuspensionProfile,
    pub unimog: RoadSuspensionProfile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadPitchKey { ShiftLeft, ShiftRight, ControlLeft, ControlRight, Space, KeyQ, KeyE }
impl RoadPitchKey {
    pub fn key_code(self) -> bevy::prelude::KeyCode {
        use bevy::prelude::KeyCode;
        match self {
            Self::ShiftLeft => KeyCode::ShiftLeft, Self::ShiftRight => KeyCode::ShiftRight,
            Self::ControlLeft => KeyCode::ControlLeft, Self::ControlRight => KeyCode::ControlRight,
            Self::Space => KeyCode::Space, Self::KeyQ => KeyCode::KeyQ, Self::KeyE => KeyCode::KeyE,
        }
    }
}

/// Only the original transport Cessna; no heater, extra resource/ledger or
/// automatic altitude controller. The actual existing selected owner ticks
/// this immutable new motion profile over its canonical world surface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CessnaFlightProfile {
    pub stall_speed_m_s: f64,
    pub takeoff_speed_m_s: f64,
    pub throttle_rate_s: f64,
    pub pitch_limit_rad: f64,
    pub bank_limit_rad: f64,
    pub ground_tilt_limit_rad: f64,
    pub landing_tilt_limit_rad: f64,
    pub attitude_response_s: f64,
    pub vertical_response_s: f64,
    pub stall_sink_m_s: f64,
    pub turn_gravity_m_s2: f64,
    pub pitch_up: RoadPitchKey,
    pub pitch_down: RoadPitchKey,
}
impl CessnaFlightProfile {
    fn validate(&self,p:&VehicleProfile)->Result<(),String>{
        let path="waldflotte.cessna_flight_profile";
        for (k,v) in [("stall_speed_m_s",self.stall_speed_m_s),("takeoff_speed_m_s",self.takeoff_speed_m_s),
            ("throttle_rate_s",self.throttle_rate_s),("pitch_limit_rad",self.pitch_limit_rad),("bank_limit_rad",self.bank_limit_rad),
            ("ground_tilt_limit_rad",self.ground_tilt_limit_rad),("landing_tilt_limit_rad",self.landing_tilt_limit_rad),
            ("attitude_response_s",self.attitude_response_s),("vertical_response_s",self.vertical_response_s),
            ("stall_sink_m_s",self.stall_sink_m_s),("turn_gravity_m_s2",self.turn_gravity_m_s2)]{positive(path,k,v)?;}
        if p.id!="cessna"||p.can_heat()||self.stall_speed_m_s>=self.takeoff_speed_m_s||self.takeoff_speed_m_s>=p.travel_speed_m_s
            ||self.throttle_rate_s>4.||self.pitch_limit_rad>0.50||self.bank_limit_rad>0.80
            ||self.ground_tilt_limit_rad>self.pitch_limit_rad.min(self.bank_limit_rad)
            ||self.landing_tilt_limit_rad>self.pitch_limit_rad.min(self.bank_limit_rad)
            ||self.attitude_response_s<0.08||self.vertical_response_s<0.10||self.stall_sink_m_s>p.climb_m_s
            ||self.turn_gravity_m_s2>20.||self.pitch_up==self.pitch_down {
            return Err(format!("{path}: invalid selected transport flight limits/keys"));
        }
        Ok(())
    }
}

/// Four authored wheel contacts, SI units, bounded angular actuation. The
/// maximum hop is a validation bound, never a commanded flight altitude.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoadSuspensionProfile {
    pub travel_m: f64,
    pub mass_kg: f64,
    pub spring_n_m: f64,
    pub damper_ns_m: f64,
    pub gravity_m_s2: f64,
    pub pitch_limit_rad: f64,
    pub air_pitch_accel_rad_s2: f64,
    pub air_yaw_accel_rad_s2: f64,
    pub air_rate_limit_rad_s: f64,
    pub air_drag_s: f64,
    pub max_hop_m: f64,
    pub pitch_up: RoadPitchKey,
    pub pitch_down: RoadPitchKey,
}
impl RoadSuspensionProfile {
    fn validate(&self, id: &str, wheel_radius_m: f64) -> Result<(), String> {
        let path = format!("waldflotte.road_suspension_profiles.{id}");
        for (key, value) in [
            ("travel_m", self.travel_m), ("mass_kg", self.mass_kg),
            ("spring_n_m", self.spring_n_m), ("damper_ns_m", self.damper_ns_m),
            ("gravity_m_s2", self.gravity_m_s2), ("pitch_limit_rad", self.pitch_limit_rad),
            ("air_pitch_accel_rad_s2", self.air_pitch_accel_rad_s2),
            ("air_yaw_accel_rad_s2", self.air_yaw_accel_rad_s2),
            ("air_rate_limit_rad_s", self.air_rate_limit_rad_s),
            ("air_drag_s", self.air_drag_s), ("max_hop_m", self.max_hop_m),
        ] { positive(&path, key, value)?; }
        if self.travel_m > wheel_radius_m || self.pitch_limit_rad >= std::f64::consts::FRAC_PI_2
            || self.air_rate_limit_rad_s > std::f64::consts::TAU
            || self.max_hop_m < self.travel_m || self.max_hop_m > 30.0
            || self.pitch_up == self.pitch_down
            || self.mass_kg * self.gravity_m_s2 / (4.0 * self.spring_n_m) >= self.travel_m
        { return Err(format!("{path}: Federweg, statische Last, Luftgrenzen oder Tasten ungültig")); }
        Ok(())
    }
}

// TOML's tuple visitor can stop after five entries and ignore a sixth.
// Check the full text sequence while retaining the fixed binary layout.
fn read_tiers<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[VehicleProfile; 5], D::Error> {
    if !d.is_human_readable() {
        return Deserialize::deserialize(d);
    }
    let rows = Vec::<VehicleProfile>::deserialize(d)?;
    let n = rows.len();
    rows.try_into().map_err(|_| {
        serde::de::Error::custom(format!(
            "waldflotte.tiers: genau fünf Fahrzeuge erwartet, erhalten {n}"
        ))
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleProfile {
    pub id: String,
    pub name: String,
    pub device: String,
    pub price: f64,
    pub work_speed_m_s: f64,
    pub travel_speed_m_s: f64,
    pub turn_rad_s: f64,
    pub acceleration_m_s2: f64,
    pub climb_m_s: f64,
    pub work_altitude_m: f64,
    pub max_altitude_m: f64,
    pub width_m: f64,
    pub aim_m: f64,
    pub front_share: f64,
    /// Ground spread of the fixed heater, separate from the body width.
    pub front_fan_m: f64,
    /// Ground lead ahead of the physical bumper, never collision geometry.
    pub front_lead_m: f64,
    pub capacity_kwh: f64,
    pub drive_kw: f64,
    pub heat_kw: f64,
    pub charge_kw: f64,
    pub price_per_kwh: f64,
    pub camera_m: f64,
    pub front_width_m: f64,
    pub front_y_m: f64,
    pub front_z_m: f64,
    pub aux_y_m: f64,
    pub aux_z_m: f64,
    pub aux_yaw_limit_deg: f64,
    pub aux_pitch_limit_deg: f64,
    pub aux_rise_limit_deg: f64,
    /// Authored radial clearance. Each knot gives |pan| and safe depression
    /// in degrees for the actual stream aperture over the tank / rotor.
    pub aux_clearance_deg: Vec<[f64; 2]>,
    pub wheel_base_m: f64,
    pub wheel_radius_m: f64,
}

impl VehicleProfile {
    /// Equipment is granted by the stable catalog identity, not by whatever
    /// numbers a saved setting, old client or developer hotkey supplied.
    pub fn can_heat(&self) -> bool {
        matches!(self.id.as_str(), "unimog" | "hovercraft" | "ufo")
    }
    pub fn depression_limit(&self, yaw: f64) -> f64 {
        let azimuth = yaw.to_degrees().abs().min(180.);
        let Some([a, b]) = self
            .aux_clearance_deg
            .windows(2)
            .find(|pair| azimuth <= pair[1][0])
        else {
            return 0.;
        };
        let t = (azimuth - a[0]) / (b[0] - a[0]);
        (a[1] + t * (b[1] - a[1]))
            .min(self.aux_pitch_limit_deg)
            .to_radians()
    }
    pub fn motion_reference_m_s(&self) -> f64 {
        if self.can_heat() {
            self.work_speed_m_s
        } else {
            self.travel_speed_m_s
        }
    }
    /// Combined heat budget before overlap or terrain limits. Only the
    /// authoritative frost surface can report newly cleared square metres.
    pub fn area_m2_s(&self) -> f64 {
        if self.can_heat() {
            self.width_m * self.work_speed_m_s
        } else {
            0.
        }
    }

    /// The full action costs energy even when it hits already clear ground.
    pub fn energy_kwh(&self, dt_s: f64, moving: bool, heating: bool) -> f64 {
        let drive = if moving { self.drive_kw } else { 0.0 };
        let heat = if self.can_heat() && heating {
            self.heat_kw
        } else {
            0.0
        };
        (drive + heat) * dt_s / 3600.0
    }

    fn validate(&self, id: &str, fleet: &FleetProfiles) -> Result<(), String> {
        let path = format!("waldflotte.tiers.{id}");
        if self.id != id {
            return Err(format!("{path}.id: erwartet {id}, erhalten {:?}", self.id));
        }
        for (key, value) in [("name", &self.name), ("device", &self.device)] {
            if value.trim().is_empty() || value.chars().any(char::is_control) {
                return Err(format!("{path}.{key}: lesbarer Text erforderlich"));
            }
        }
        let flying = matches!(id, "cessna" | "ufo");
        let ufo = id == "ufo";
        for (key, value) in [
            ("price", self.price),
            ("travel_speed_m_s", self.travel_speed_m_s),
            ("turn_rad_s", self.turn_rad_s),
            ("acceleration_m_s2", self.acceleration_m_s2),
            ("capacity_kwh", self.capacity_kwh),
            ("drive_kw", self.drive_kw),
            ("charge_kw", self.charge_kw),
            ("price_per_kwh", self.price_per_kwh),
            ("camera_m", self.camera_m),
        ] {
            positive(&path, key, value)?;
        }
        for (key, value) in [
            ("climb_m_s", self.climb_m_s),
            ("work_altitude_m", self.work_altitude_m),
            ("max_altitude_m", self.max_altitude_m),
        ] {
            required_if(&path, key, value, flying)?;
        }
        for (key, value) in [
            ("work_speed_m_s", self.work_speed_m_s),
            ("width_m", self.width_m),
            ("heat_kw", self.heat_kw),
        ] {
            required_if(&path, key, value, self.can_heat())?;
        }
        let fixed_bow = matches!(id, "unimog" | "hovercraft");
        for (key, value) in [
            ("aim_m", self.aim_m),
            ("front_share", self.front_share),
            ("front_fan_m", self.front_fan_m),
            ("front_lead_m", self.front_lead_m),
        ] {
            required_if(&path, key, value, fixed_bow)?;
        }
        if fixed_bow && self.front_lead_m - self.front_z_m >= self.aim_m {
            return Err(format!(
                "{path}.front_lead_m: feste Front muss vor dem Automatikziel auftreffen"
            ));
        }
        // Physical bumper dimensions remain useful for ground and collision
        // samples even on the transport-only G-Klasse and Cessna.
        required_if(&path, "front_width_m", self.front_width_m, !ufo)?;
        if fixed_bow && (self.front_fan_m <= self.front_width_m || self.front_fan_m > self.width_m)
        {
            return Err(format!(
                "{path}.front_fan_m: größer als front_width_m und höchstens width_m erwartet"
            ));
        }
        let movable = fixed_bow;
        required_if(&path, "aux_y_m", self.aux_y_m, movable)?;
        required_if(&path, "aux_z_m", -self.aux_z_m, movable)?;
        required_if(&path, "aux_yaw_limit_deg", self.aux_yaw_limit_deg, movable)?;
        if self.aux_yaw_limit_deg > 180. {
            return Err(format!(
                "{path}.aux_yaw_limit_deg: höchstens 180° je Seite zulässig"
            ));
        }
        for (key, value) in [
            ("aux_pitch_limit_deg", self.aux_pitch_limit_deg),
            ("aux_rise_limit_deg", self.aux_rise_limit_deg),
        ] {
            required_if(&path, key, value, movable)?;
            if value >= 90. {
                return Err(format!("{path}.{key}: Neigeweg muss unter 90° liegen"));
            }
        }
        let limits = &self.aux_clearance_deg;
        if movable
            && (limits.first().map(|a| a[0]) != Some(0.)
                || limits.last().map(|a| a[0]) != Some(180.)
                || limits.windows(2).any(|p| p[0][0] >= p[1][0])
                || limits
                    .iter()
                    .any(|[a, t]| !a.is_finite() || !(0. ..90.).contains(t)))
            || !movable && !limits.is_empty()
        {
            return Err(format!(
                "{path}.aux_clearance_deg: aufsteigende Winkel von 0 bis 180° und freie Neigungswinkel erwartet"
            ));
        }
        if movable && self.aim_m > 60. {
            return Err(format!(
                "{path}.aim_m: höchstens 60 m für die gemeinsame Kontaktabfrage"
            ));
        }
        if movable && self.aim_m + self.aux_z_m <= 0. {
            return Err(format!("{path}.aim_m: Ziel muss vor dem Drehpunkt liegen"));
        }
        if movable
            && (self.aim_m + self.aux_z_m) * self.aux_pitch_limit_deg.to_radians().tan()
                <= self.aux_y_m
        {
            return Err(format!(
                "{path}.aux_pitch_limit_deg: Dachgerät erreicht die Spur nicht"
            ));
        }
        for (key, value) in [
            ("front_y_m", self.front_y_m),
            ("front_z_m", self.front_z_m),
            ("aux_y_m", self.aux_y_m),
            ("aux_z_m", self.aux_z_m),
        ] {
            if !(value as f32).is_finite() || (ufo && value != 0.0) {
                return Err(format!("{path}.{key}: ungültiger Modellanker"));
            }
        }
        if !ufo && self.front_z_m >= 0.0 {
            return Err(format!(
                "{path}.front_z_m: muss vor dem Ursprung liegen (−Z)"
            ));
        }
        let wheels = matches!(id, "g_klasse" | "unimog")
            || (id == "cessna" && (self.wheel_base_m != 0.0 || self.wheel_radius_m != 0.0));
        required_if(&path, "wheel_base_m", self.wheel_base_m, wheels)?;
        required_if(&path, "wheel_radius_m", self.wheel_radius_m, wheels)?;
        if self.front_share >= 1.0 {
            return Err(format!(
                "{path}.front_share: Zusatzgerät braucht einen positiven Anteil"
            ));
        }
        if self.travel_speed_m_s < self.work_speed_m_s {
            return Err(format!(
                "{path}.travel_speed_m_s: kleiner als work_speed_m_s"
            ));
        }
        if self.max_altitude_m < self.work_altitude_m
            || (flying && self.work_altitude_m < fleet.clearance_m)
        {
            return Err(format!(
                "{path}.work_altitude_m: außerhalb von clearance_m bis max_altitude_m"
            ));
        }
        if id == "cessna" && fleet.min_flight_speed_m_s > self.travel_speed_m_s {
            return Err(format!(
                "waldflotte.min_flight_speed_m_s: größer als {path}.travel_speed_m_s"
            ));
        }
        if fleet.pulse_s * self.work_speed_m_s > self.width_m {
            return Err(format!(
                "waldflotte.pulse_s: Lücken bei {path}.work_speed_m_s"
            ));
        }
        if self.energy_kwh(fleet.pulse_s, true, true) > self.capacity_kwh {
            return Err(format!(
                "{path}.capacity_kwh: reicht nicht für einen Arbeitstakt"
            ));
        }
        Ok(())
    }
}

fn positive(path: &str, key: &str, value: f64) -> Result<(), String> {
    let v = value as f32;
    if v.is_finite() && v > 0.0 {
        Ok(())
    } else {
        Err(format!(
            "{path}.{key}: positiv und endlich erwartet, erhalten {value}"
        ))
    }
}

fn required_if(path: &str, key: &str, value: f64, enabled: bool) -> Result<(), String> {
    if enabled {
        positive(path, key, value)
    } else if value != 0.0 {
        Err(format!("{path}.{key}: muss bei diesem Modell 0 sein"))
    } else {
        Ok(())
    }
}

/// Runtime effective Engineering terms, minted from already validated paid
/// rank state. The immutable wire/catalogue profile and old saves stay exact.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct FleetResearchFactors {
    storage:f64, efficiency:f64,
}
impl Default for FleetResearchFactors {
    fn default()->Self {Self{storage:1.0,efficiency:1.0}}
}
impl FleetResearchFactors {
    pub fn new(storage:f64,efficiency:f64)->Result<Self,String>{
        if !storage.is_finite()||storage<1.0||!efficiency.is_finite()||efficiency<1.0 {
            return Err("invalid actual Engineering factors".into());
        }
        Ok(Self{storage,efficiency})
    }
    pub fn capacity_kwh(self,p:&VehicleProfile)->f64{
        if self.storage==1.0 {p.capacity_kwh}else{p.capacity_kwh*self.storage}
    }
    // Same E128 machine consumption multiplier, once at actual expenditure.
    // No energy mint, speed, work radius, pulse size or payout changes.
    pub fn energy_kwh(self,p:&VehicleProfile,dt:f64,moving:bool,heating:bool)->f64{
        let base=p.energy_kwh(dt,moving,heating);
        if self.efficiency==1.0{base}else{base/self.efficiency}
    }
    pub fn validate(self,profiles:&FleetProfiles)->Result<(),String>{
        profiles.validate()?;
        for p in &profiles.tiers {
            let capacity=self.capacity_kwh(p);
            if !capacity.is_finite()||capacity<p.capacity_kwh{
                return Err("Engineering capacity overflow".into());
            }
            for (moving,heating) in [(true,false),(false,true),(true,true)]{
                let base=p.energy_kwh(profiles.pulse_s,moving,heating);
                let actual=self.energy_kwh(p,profiles.pulse_s,moving,heating);
                if !actual.is_finite()||actual<0.0||actual>base||base>0.0&&actual==0.0{
                    return Err("Engineering consumption cannot be represented".into());
                }
            }
        }
        Ok(())
    }
}

/// Proof of an already-booked normal-mode garage ledger, bound to the exact
/// validated fleet catalog. No Deserialize or public fields: a checkpoint
/// must obtain this proof from the real fleet profile, never arbitrary cost.
/// The old binary saves store the purchase aggregate, not historical per-tier
/// prices; the proof binds that aggregate to the supplied frozen price terms.
#[derive(Clone, Debug)]
pub struct ValidatedGarageLedger {
    research:FleetResearchFactors,
    profile_version: u32,
    face_resolution: u32,
    vehicle_prices: [f64; 5],
    battery_capacities_kwh: [f64; 5],
    charge_prices_per_kwh: [f64; 5],
    owned: [bool; 5],
    battery_kwh: [f64; 5],
    purchase_spent: f64,
    charge_spent: f64,
}

/// Serializable *untrusted* combined-checkpoint payload. Decode and check
/// against the actual frozen effective catalog before accessing the ledger.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarageLedgerRecord {
    profile_version: u32,
    face_resolution: u32,
    vehicle_prices: [f64; 5],
    battery_capacities_kwh: [f64; 5],
    charge_prices_per_kwh: [f64; 5],
    owned: [bool; 5],
    battery_kwh: [f64; 5],
    purchase_spent: f64,
    charge_spent: f64,
}
impl GarageLedgerRecord {
    pub fn validate(self, profiles: &FleetProfiles) -> Result<ValidatedGarageLedger, String> {
        let ledger = profiles.validate_normal_garage_ledger(self.profile_version,
            self.face_resolution, self.owned, self.battery_kwh, self.purchase_spent,
            self.charge_spent)?;
        let same = (0..5).all(|i| self.vehicle_prices[i].to_bits() == ledger.vehicle_prices[i].to_bits()
            && self.battery_capacities_kwh[i].to_bits() == ledger.battery_capacities_kwh[i].to_bits()
            && self.charge_prices_per_kwh[i].to_bits() == ledger.charge_prices_per_kwh[i].to_bits());
        if !same { return Err("Fahrstand benötigt das gespeicherte Flottenprofil".into()); }
        Ok(ledger)
    }
}

impl ValidatedGarageLedger {
    pub fn checkpoint_record(&self) -> GarageLedgerRecord {
        GarageLedgerRecord { profile_version: self.profile_version,
            face_resolution: self.face_resolution, vehicle_prices: self.vehicle_prices,
            battery_capacities_kwh: self.battery_capacities_kwh,
            charge_prices_per_kwh: self.charge_prices_per_kwh,
            owned: self.owned, battery_kwh: self.battery_kwh,
            purchase_spent: self.purchase_spent, charge_spent: self.charge_spent }
    }
    pub fn purchase_spent(&self) -> f64 {
        self.purchase_spent
    }

    pub fn charge_spent(&self) -> f64 {
        self.charge_spent
    }

    pub fn total_spent(&self) -> f64 {
        self.purchase_spent + self.charge_spent
    }

    pub fn owned(&self) -> &[bool; 5] {
        &self.owned
    }

    pub fn battery_kwh(&self) -> &[f64; 5] {
        &self.battery_kwh
    }

    /// Reject reuse with even a same-version catalog whose economic terms
    /// changed, including offsetting price changes with the same aggregate.
    pub fn matches_profile(&self, profiles: &FleetProfiles) -> bool {
        self.matches_researched_profile(profiles,FleetResearchFactors::default())
    }
    pub fn matches_researched_profile(&self,profiles:&FleetProfiles,research:FleetResearchFactors)->bool{
        self.research==research&&research.validate(profiles).is_ok()
            && self.profile_version == profiles.version
            && self.face_resolution == profiles.face_resolution
            && profiles.tiers.iter().enumerate().all(|(i, tier)| {
                self.vehicle_prices[i].to_bits() == tier.price.to_bits()
                    && self.battery_capacities_kwh[i].to_bits() == profiles.player_capacity_kwh(i,FleetResearchFactors::default()).to_bits()
                    && self.charge_prices_per_kwh[i].to_bits() == profiles.player_charge_price(i).to_bits()
            })
    }
}

impl FleetProfiles {
    pub fn energy_free_players(&self) -> bool { self.energy_free_players == Some(true) }
    pub fn player_capacity_kwh(&self, i: usize, research: FleetResearchFactors) -> f64 {
        if self.energy_free_players() { 0. } else { research.capacity_kwh(&self.tiers[i]) }
    }
    pub fn player_energy_kwh(&self, i: usize, research: FleetResearchFactors, dt: f64, moving: bool, heating: bool) -> f64 {
        if self.energy_free_players() { 0. } else { research.energy_kwh(&self.tiers[i], dt, moving, heating) }
    }
    fn player_charge_price(&self, i: usize) -> f64 {
        if self.energy_free_players() { 0. } else { self.tiers[i].price_per_kwh }
    }
    /// In the active profile a zero field is reserved/unused, not a depleted
    /// or artificially full reserve. Legacy motor availability is unchanged.
    pub fn player_motor_available(&self, battery_kwh: f64) -> bool {
        if self.energy_free_players() { battery_kwh.to_bits() == 0.0_f64.to_bits() }
        else { battery_kwh.is_finite() && battery_kwh > 0. }
    }
    pub fn road_suspension(&self, i: usize) -> Option<&RoadSuspensionProfile> {
        let road = self.road_suspension_profiles.as_ref()?;
        match i { 0 => Some(&road.g_klasse), 2 => Some(&road.unimog), _ => None }
    }
    pub fn cessna_flight(&self)->Option<&CessnaFlightProfile>{self.cessna_flight_profile.as_ref()}
    /// Validate the complete normal-mode garage subtotal without mutating a
    /// wallet, replaying a purchase, or accepting a generic external debit.
    /// FleetProfiles::validate also fixes the five stable IDs and tier order.
    pub fn validate_normal_garage_ledger(
        &self,
        saved_profile_version: u32,
        saved_face_resolution: u32,
        owned: [bool; 5],
        battery_kwh: [f64; 5],
        purchase_spent: f64,
        charge_spent: f64,
    ) -> Result<ValidatedGarageLedger, String> {
        self.validate_researched_garage_ledger(saved_profile_version,saved_face_resolution,owned,battery_kwh,purchase_spent,charge_spent,FleetResearchFactors::default())
    }
    pub fn validate_researched_garage_ledger(
        &self,saved_profile_version:u32,saved_face_resolution:u32,
        owned:[bool;5],battery_kwh:[f64;5],purchase_spent:f64,charge_spent:f64,
        research:FleetResearchFactors,
    )->Result<ValidatedGarageLedger,String>{
        research.validate(self)?;
        if saved_profile_version != self.version || saved_face_resolution != self.face_resolution {
            return Err("Fahrstand hat ein unpassendes Flottenprofil".into());
        }
        let mut purchase_total = 0.0;
        for (i, tier) in self.tiers.iter().enumerate() {
            if owned[i] {
                if i > 0 && !owned[i - 1] {
                    return Err(format!("Fehlende Vorstufe für {}", tier.name));
                }
                purchase_total += tier.price;
            }
            if !(0.0..=self.player_capacity_kwh(i,research)).contains(&battery_kwh[i])
                || (self.energy_free_players() && battery_kwh[i].to_bits()!=0.0_f64.to_bits())
                || (!owned[i] && battery_kwh[i] != 0.0)
            {
                return Err(format!("Ungültiger Akkustand für {}", tier.name));
            }
        }
        if !purchase_total.is_finite()
            || !purchase_spent.is_finite()
            || purchase_spent < 0.0
            || purchase_total != purchase_spent
            || !charge_spent.is_finite()
            || charge_spent < 0.0
            || (!owned[0] && charge_spent != 0.0)
            || (self.energy_free_players() && charge_spent.to_bits()!=0.0_f64.to_bits())
            || !(purchase_spent + charge_spent).is_finite()
        {
            return Err("Fahrstand hat eine ungültige Kauf- oder Ladebilanz".into());
        }
        Ok(ValidatedGarageLedger {
            research,
            profile_version: self.version,
            face_resolution: self.face_resolution,
            vehicle_prices: std::array::from_fn(|i| self.tiers[i].price),
            battery_capacities_kwh: std::array::from_fn(|i| self.player_capacity_kwh(i,FleetResearchFactors::default())),
            charge_prices_per_kwh: std::array::from_fn(|i| self.player_charge_price(i)),
            owned,
            battery_kwh,
            purchase_spent,
            charge_spent,
        })
    }

    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let path = asset_root.join("balancing.toml");
        let source = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // Explicit archived standalone fleet loader. It never silently
        // rewrites the old charged Garage save format into a new-world rule.
        let mut profile=Self::from_toml(&source).map_err(|e| format!("{}: {e}", path.display()))?;
        profile.cessna_flight_profile=None;
        profile.energy_free_players=None;
        Ok(profile)
    }

    /// Associate the unchanged vehicle catalog with the *existing* unified
    /// fine world field rather than creating a separate old fleet raster.
    /// Legacy FleetProfiles::load and historical slot validation remain exact.
    pub fn load_for_global(asset_root: &Path, existing_face_resolution: u32) -> Result<Self, String> {
        let path=asset_root.join("balancing.toml");
        let source=fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_toml(&source)?.for_global_field(existing_face_resolution)
    }

    /// The exact selected compact frost resolution, not a second fleet
    /// raster. Archive/legacy profiles retain E249's sole fine association.
    /// The detached catalogue is also built in asset-only tools, so the
    /// actual frozen terrain/owner still verifies the radius/size recipe.
    pub fn is_unified_field(&self) -> bool {
        self.face_resolution == 262_144
            || self.energy_free_players() && matches!(self.face_resolution,131_072|1_048_576)
    }
    pub fn for_global_field(mut self, existing_face_resolution: u32) -> Result<Self, String> {
        self.validate()?;
        let original = self.face_resolution;
        self.face_resolution = existing_face_resolution;
        if !self.is_unified_field(){
            return Err(format!("Waldflotte benötigt das kanonische Weltraster (Quelle {original}, ausgewählt {existing_face_resolution})"));
        }
        self.validate()?;
        Ok(self)
    }

    pub fn from_toml(source: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Config {
            waldflotte: FleetProfiles,
        }
        let config: Config = toml::from_str(source).map_err(|e| format!("waldflotte: {e}"))?;
        config.waldflotte.validate()?;
        Ok(config.waldflotte)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err(format!(
                "waldflotte.version: unbekannte Version {}",
                self.version
            ));
        }
        if !self.face_resolution.is_power_of_two()
            || !(16_384..=262_144).contains(&self.face_resolution)
                && !(self.energy_free_players()&&self.face_resolution==1_048_576)
        {
            return Err(
                "waldflotte.face_resolution: historisches Raster oder ausgewähltes kompaktes Raster erwartet".into(),
            );
        }
        for (key, value) in [
            ("pulse_s", self.pulse_s),
            ("max_grade", self.max_grade),
            ("clearance_m", self.clearance_m),
            ("entry_radius_m", self.entry_radius_m),
            ("station_recall_s", self.station_recall_s),
            ("min_flight_speed_m_s", self.min_flight_speed_m_s),
            ("manual_slew_rad_s", self.manual_slew_rad_s),
            ("auto_slew_rad_s", self.auto_slew_rad_s),
            ("auto_scan_s", self.auto_scan_s),
            ("auto_smooth_s", self.auto_smooth_s),
            ("auto_dwell_s", self.auto_dwell_s),
            ("auto_spray_deg", self.auto_spray_deg),
            ("manual_mouse_rad_px", self.manual_mouse_rad_px),
            ("service_radius_m", self.service_radius_m),
        ] {
            positive("waldflotte", key, value)?;
        }
        if self.auto_spray_deg >= 90. {
            return Err("waldflotte.auto_spray_deg muss kleiner als 90° sein".into());
        }
        if let Some(flight)=self.cessna_flight(){
            if !self.energy_free_players()||self.road_suspension_profiles.is_none(){
                return Err("E291 flight requires explicit selected E287/E288 frozen profiles".into());
            }
            flight.validate(&self.tiers[1])?;
        }
        for (i, (tier, id)) in self.tiers.iter().zip(IDS).enumerate() {
            tier.validate(id, self)?;
            if let Some(road) = self.road_suspension(i) { road.validate(id, tier.wheel_radius_m)?; }
            if i > 0 {
                let previous = &self.tiers[i - 1];
                if tier.price <= previous.price {
                    return Err(format!(
                        "waldflotte.tiers.{id}.price: Kaufpreis muss steigen"
                    ));
                }
                if tier.can_heat() && tier.area_m2_s() <= previous.area_m2_s() {
                    return Err(format!(
                        "waldflotte.tiers.{id}.width_m × work_speed_m_s: Leistung muss steigen"
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("../../assets/balancing.toml");

    #[test]
    fn e291_flight_is_append_only_and_requires_the_selected_zero_energy_profile(){
        let p=FleetProfiles::from_toml(SOURCE).unwrap();
        let c=p.cessna_flight().unwrap();
        assert_eq!(c.pitch_up,RoadPitchKey::ShiftLeft);assert_eq!(c.pitch_down,RoadPitchKey::ControlLeft);
        assert!(!p.tiers[1].can_heat());assert!(p.energy_free_players());
        let mut old=p.clone();old.cessna_flight_profile=None;
        let before=postcard::to_stdvec(&old).unwrap();let after=postcard::to_stdvec(&p).unwrap();
        assert!(after.starts_with(&before)&&after.len()>before.len());
        old.energy_free_players=None;assert!(old.validate().is_ok());
        let mut bad=p.clone();bad.energy_free_players=None;assert!(bad.validate().is_err());
        bad=p;bad.cessna_flight_profile.as_mut().unwrap().takeoff_speed_m_s=90.;assert!(bad.validate().is_err());
    }
    #[test]
    fn road_suspension_only_applies_to_original_ground_vehicles() {
        let mut fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        fleet.cessna_flight_profile=None;fleet.energy_free_players=None;
        assert_eq!(fleet.road_suspension(0).unwrap().pitch_up, RoadPitchKey::ShiftLeft);
        assert_eq!(fleet.road_suspension(2).unwrap().pitch_down, RoadPitchKey::ControlLeft);
        for i in [1, 3, 4, 5] { assert!(fleet.road_suspension(i).is_none()); }
        let new_bytes = postcard::to_stdvec(&fleet).unwrap();
        fleet.road_suspension_profiles.as_mut().unwrap().g_klasse.travel_m = 0.001;
        assert!(fleet.validate().is_err());
        fleet.road_suspension_profiles = None;
        assert!(fleet.validate().is_ok());
        let old_bytes = postcard::to_stdvec(&fleet).unwrap();
        assert!(new_bytes.starts_with(&old_bytes) && new_bytes.len() > old_bytes.len());
    }

    #[test]
    fn energy_free_world_binds_zero_reserves_and_no_charge_ledger_without_price_changes() {
        let profile=FleetProfiles::from_toml(SOURCE).unwrap();
        assert!(profile.energy_free_players());
        let mut old=profile.clone();old.cessna_flight_profile=None;old.energy_free_players=None;
        let old_bits=postcard::to_stdvec(&old).unwrap();
        let new_bits=postcard::to_stdvec(&profile).unwrap();
        assert!(new_bits.starts_with(&old_bits)&&new_bits.len()>old_bits.len());
        let paid=profile.tiers.iter().map(|p|p.price).sum::<f64>();
        let research=FleetResearchFactors::new(1.3,1.2).unwrap();
        for i in 0..5 {
            assert_eq!(profile.player_capacity_kwh(i,research),0.);
            assert_eq!(profile.player_energy_kwh(i,research,3600.,true,true),0.);
            assert!(profile.player_motor_available(0.));
            assert!(!profile.player_motor_available(1.));
            assert_eq!(profile.tiers[i].area_m2_s(),old.tiers[i].area_m2_s());
        }
        let prove=|p:&FleetProfiles,battery,charge|p.validate_normal_garage_ledger(
            p.version,p.face_resolution,[true;5],battery,paid,charge);
        let proof=prove(&profile,[0.;5],0.).unwrap();
        assert!(!proof.matches_profile(&old));
        assert!(proof.checkpoint_record().validate(&old).is_err());
        let old_proof=prove(&old,[0.;5],0.).unwrap();
        assert!(old_proof.checkpoint_record().validate(&profile).is_err());
        assert!(prove(&profile,[1.;5],0.).is_err());
        assert!(prove(&profile,[0.;5],1.).is_err());
        assert!(prove(&profile,[-0.;5],0.).is_err());
        assert_eq!(proof.purchase_spent(),paid);
    }

    #[test]
    fn garage_ledger_binds_paid_amounts_to_exact_fleet_terms() {
        let mut fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        fleet.cessna_flight_profile=None;fleet.energy_free_players=None;
        let owned = [true, true, false, false, false];
        let battery = [
            fleet.tiers[0].capacity_kwh * 0.5,
            fleet.tiers[1].capacity_kwh,
            0.0,
            0.0,
            0.0,
        ];
        let paid = fleet.tiers[0].price + fleet.tiers[1].price;
        let charge = fleet.tiers[0].price_per_kwh * 0.25;
        let proof = fleet
            .validate_normal_garage_ledger(
                fleet.version, fleet.face_resolution, owned, battery, paid, charge,
            )
            .unwrap();
        assert_eq!(proof.purchase_spent(), paid);
        assert_eq!(proof.charge_spent(), charge);
        assert_eq!(proof.total_spent(), paid + charge);
        assert_eq!(proof.owned(), &owned);
        assert_eq!(proof.battery_kwh(), &battery);
        assert!(proof.matches_profile(&fleet));

        // Even offsetting price changes cannot reuse an old validated proof.
        let mut changed = fleet.clone();
        changed.tiers[0].price += 1.0;
        changed.tiers[1].price -= 1.0;
        assert!(changed.validate().is_ok());
        assert!(!proof.matches_profile(&changed));
        changed = fleet.clone();
        changed.tiers[0].price_per_kwh += 1.0;
        assert!(!proof.matches_profile(&changed));
    }

    #[test]
    fn selected_sizes_bind_garage_to_exact_shared_raster_and_preserve_catalog() {
        let p=FleetProfiles::from_toml(SOURCE).unwrap();
        assert!(p.energy_free_players());
        let mut proofs=Vec::new();
        for r in [131_072,262_144,1_048_576] {
            let selected=p.clone().for_global_field(r).unwrap();
            assert!(selected.is_unified_field());
            let mut original=p.clone();original.face_resolution=r;
            assert_eq!(postcard::to_stdvec(&selected).unwrap(),postcard::to_stdvec(&original).unwrap());
            assert_eq!(selected.face_resolution,r);
            let proof=selected.validate_normal_garage_ledger(selected.version,r,[false;5],[0.;5],0.,0.).unwrap();
            assert!(proof.matches_profile(&selected));
            proofs.push((selected,proof));
        }
        for (i,(a,p)) in proofs.iter().enumerate(){for (j,(b,_)) in proofs.iter().enumerate(){
            assert_eq!(p.matches_profile(b),i==j);
            assert_eq!(a.face_resolution==b.face_resolution,i==j);
        }}
        assert!(p.clone().for_global_field(524_288).is_err());
        assert!(p.clone().for_global_field(32_768).is_err());
        let mut archived=p;archived.cessna_flight_profile=None;archived.energy_free_players=None;
        assert!(archived.clone().for_global_field(131_072).is_err());
        assert!(archived.clone().for_global_field(1_048_576).is_err());
        assert!(archived.for_global_field(262_144).is_ok());
    }
    #[test]
    fn fine_fleet_association_keeps_catalog_terms_and_rejects_legacy_ledger() {
        let historical = FleetProfiles::from_toml(SOURCE).unwrap();
        let original = historical.validate_normal_garage_ledger(historical.version,
            historical.face_resolution, [false;5], [0.;5], 0., 0.).unwrap();
        let fine = historical.clone().for_global_field(262_144).unwrap();
        assert_eq!(fine.face_resolution, 262_144);
        assert_eq!(historical.face_resolution, 32_768);
        let mut old = historical.clone(); old.face_resolution = fine.face_resolution;
        assert_eq!(toml::to_string(&old).unwrap(), toml::to_string(&fine).unwrap());
        assert!(!original.matches_profile(&fine));
        assert!(original.checkpoint_record().validate(&fine).is_err());
        let typed = fine.validate_normal_garage_ledger(fine.version, fine.face_resolution,
            [false;5], [0.;5], 0., 0.).unwrap();
        assert!(typed.checkpoint_record().validate(&fine).is_ok());
        assert!(historical.for_global_field(32_768).is_err());
    }

    #[test]
    fn garage_ledger_rejects_invalid_tiers_battery_costs_and_profile() {
        let mut fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        fleet.cessna_flight_profile=None;fleet.energy_free_players=None;
        let empty = [false; 5];
        let first = [true, false, false, false, false];
        let no_charge = [0.0; 5];
        let price = fleet.tiers[0].price;
        let check = |owned, battery, paid, charge| {
            fleet.validate_normal_garage_ledger(
                fleet.version, fleet.face_resolution, owned, battery, paid, charge,
            )
        };
        assert!(check(empty, no_charge, 0.0, 0.0).is_ok());
        assert!(check(first, no_charge, price, 0.0).is_ok());
        assert!(check(empty, no_charge, 0.0, 1.0).is_err());
        assert!(check([false, true, false, false, false], no_charge, fleet.tiers[1].price, 0.0).is_err());
        for battery in [
            [fleet.tiers[0].capacity_kwh + 1.0, 0.0, 0.0, 0.0, 0.0],
            [f64::NAN, 0.0, 0.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0, 0.0],
        ] {
            assert!(check(first, battery, price, 0.0).is_err());
        }
        for paid in [f64::NAN, -1.0, price - 1.0, price + 1.0, f64::INFINITY] {
            assert!(check(first, no_charge, paid, 0.0).is_err());
        }
        for charge in [f64::NAN, -1.0, f64::INFINITY] {
            assert!(check(first, no_charge, price, charge).is_err());
        }
        assert!(fleet.validate_normal_garage_ledger(
            fleet.version + 1, fleet.face_resolution, empty, no_charge, 0.0, 0.0,
        ).is_err());
        assert!(fleet.validate_normal_garage_ledger(
            fleet.version, fleet.face_resolution / 2, empty, no_charge, 0.0, 0.0,
        ).is_err());
        let mut wrong_order = fleet.clone();
        wrong_order.tiers.swap(0, 1);
        assert!(wrong_order.validate_normal_garage_ledger(
            fleet.version, fleet.face_resolution, empty, no_charge, 0.0, 0.0,
        ).is_err());
    }

    #[test]
    fn one_budget_and_separate_energy_costs() {
        let fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        for p in &fleet.tiers {
            assert_eq!(p.energy_kwh(3600.0, true, false), p.drive_kw);
            assert_eq!(p.energy_kwh(3600.0, false, true), p.heat_kw);
            assert_eq!(p.energy_kwh(3600.0, true, true), p.drive_kw + p.heat_kw);
            assert_eq!(p.energy_kwh(3600.0, false, false), 0.0);
            let budget = p.area_m2_s() * fleet.pulse_s;
            assert_eq!(budget > 0., p.can_heat());
            assert!(budget <= p.width_m.powi(2));
        }
        assert_eq!(fleet.tiers.last().unwrap().front_share, 0.0);
    }

    #[test]
    fn both_transport_profiles_ignore_stale_equipment_and_use_travel_speed() {
        let fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        for mut p in fleet.tiers[..2].iter().cloned() {
            assert!(!p.can_heat());
            assert_eq!(p.motion_reference_m_s(), p.travel_speed_m_s);
            p.heat_kw = 1.;
            p.work_speed_m_s = 1.;
            p.width_m = 1.;
            assert_eq!(p.area_m2_s(), 0.);
            assert_eq!(p.energy_kwh(3600., true, true), p.drive_kw);
            assert_eq!(p.energy_kwh(3600., false, true), 0.);
        }
        let plane = &fleet.tiers[1];
        assert!(plane.work_altitude_m >= fleet.clearance_m);
        assert!(plane.travel_speed_m_s >= fleet.min_flight_speed_m_s);
        assert!(plane.climb_m_s > 0.);
    }

    #[test]
    fn wider_fan_and_full_swivel_share_one_heat_budget() {
        let fleet = FleetProfiles::from_toml(SOURCE).unwrap();
        for p in &fleet.tiers[2..4] {
            assert!(p.front_fan_m > p.front_width_m);
            assert!(p.front_fan_m <= p.width_m);
            assert_eq!(p.aux_yaw_limit_deg, 180.);
            assert!(p.aux_rise_limit_deg > 0.);
            let front = p.area_m2_s() * p.front_share;
            let head = p.area_m2_s() * (1. - p.front_share);
            assert!((front + head - p.width_m * p.work_speed_m_s).abs() < 1e-9);
        }
    }

    #[test]
    fn rejects_missing_extra_or_impossible_stages() {
        assert!(
            FleetProfiles::from_toml("")
                .unwrap_err()
                .contains("waldflotte")
        );
        let last_tier = SOURCE.rsplit_once("[[waldflotte.tiers]]").unwrap().1;
        let extra = format!("{SOURCE}\n[[waldflotte.tiers]]{last_tier}");
        assert!(FleetProfiles::from_toml(&extra).is_err());
        let bad = |key: &str, edit: fn(&mut FleetProfiles)| {
            let mut profiles = FleetProfiles::from_toml(SOURCE).unwrap();
            edit(&mut profiles);
            let message = profiles.validate().unwrap_err();
            assert!(message.contains(key), "{message}");
        };
        bad("version", |f| f.version += 1);
        bad("face_resolution", |f| f.face_resolution = 32_769);
        bad("pulse_s", |f| f.pulse_s = f64::NAN);
        bad("auto_scan_s", |f| f.auto_scan_s = 0.);
        bad("auto_smooth_s", |f| f.auto_smooth_s = f64::NAN);
        bad("auto_dwell_s", |f| f.auto_dwell_s = -1.);
        bad("auto_spray_deg", |f| f.auto_spray_deg = 90.);
        bad("auto_slew_rad_s", |f| f.auto_slew_rad_s = f64::INFINITY);
        bad("manual_mouse_rad_px", |f| f.manual_mouse_rad_px = -0.5);
        bad("id", |f| f.tiers.swap(0, 1));
        bad("price", |f| f.tiers[2].price = f.tiers[1].price);
        bad("aim_m", |f| f.tiers[4].aim_m = 1.0);
        bad("front_share", |f| f.tiers[2].front_share = 1.0);
        bad("heat_kw", |f| f.tiers[3].heat_kw = 0.0);
        bad("heat_kw", |f| f.tiers[0].heat_kw = 1.);
        bad("heat_kw", |f| f.tiers[1].heat_kw = 1.);
        bad("width_m", |f| f.tiers[1].width_m = 1.);
        bad("work_speed_m_s", |f| f.tiers[1].work_speed_m_s = 1.);
        bad("front_fan_m", |f| f.tiers[1].front_fan_m = 2.);
        bad("front_fan_m", |f| {
            f.tiers[2].front_fan_m = f.tiers[2].front_width_m
        });
        bad("front_fan_m", |f| {
            f.tiers[3].front_fan_m = f.tiers[3].width_m + 1.
        });
        bad("aux_yaw_limit_deg", |f| f.tiers[3].aux_yaw_limit_deg = 181.);
        bad("aux_rise_limit_deg", |f| {
            f.tiers[2].aux_rise_limit_deg = 90.
        });
        bad("aux_rise_limit_deg", |f| f.tiers[1].aux_rise_limit_deg = 5.);
        bad("width_m", |f| f.tiers[0].width_m = 1.);
        bad("work_speed_m_s", |f| f.tiers[0].work_speed_m_s = 1.);
        bad("aux_y_m", |f| f.tiers[0].aux_y_m = 1.);
        bad("front_lead_m", |f| f.tiers[0].front_lead_m = 2.);
        bad("front_lead_m", |f| f.tiers[1].front_lead_m = 2.);
        bad("front_lead_m", |f| f.tiers[2].front_lead_m = 0.);
        bad("front_lead_m", |f| {
            f.tiers[3].front_lead_m = f.tiers[3].aim_m
        });
        bad("aux_pitch_limit_deg", |f| {
            f.tiers[2].aux_pitch_limit_deg = 0.
        });
        bad("aux_yaw_limit_deg", |f| f.tiers[1].aux_yaw_limit_deg = 180.);
        bad("aux_yaw_limit_deg", |f| f.tiers[4].aux_yaw_limit_deg = 1.);
        bad("aux_z_m", |f| f.tiers[3].aux_z_m = 0.);
        bad("front_share", |f| f.tiers[0].front_share = 0.1);
        bad("front_z_m", |f| f.tiers[0].front_z_m = 1.0);
        bad("min_flight_speed_m_s", |f| {
            f.min_flight_speed_m_s = f.tiers[1].travel_speed_m_s + 1.0
        });
    }
}
