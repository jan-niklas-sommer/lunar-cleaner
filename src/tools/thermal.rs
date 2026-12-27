//! Wärmeangebote für fiktive Eisplanet-Spielwerkzeuge. Diese reinen Helfer
//! entscheiden weder Treffer noch Abtrag oder Auszahlung. Alle Spielwerte
//! kommen aus dem eingefrorenen E93-Weltprofil und dem vorhandenen Balancing.
use crate::balancing::{
    Balancing,
    strata::{MaterialId, ToolFamily, WorldProfile},
};
use serde::{Deserialize, Serialize};
use std::{error::Error, fmt};

/// Mikroskopische ganzzahlige Spielwärmeeinheit (SWE). Kein physikalischer Joule.
/// Derselbe Maßstab wie E94 `residual_heat_uj`; grundsätzlich vor Anwendung
/// der materialspezifischen Effizienz. Gespeicherte Schichtreste sind effektiv.
pub use crate::balancing::strata::MICRO_HEAT_PER_UNIT;

/// Das einzige Wärmeangebot eines bestätigten SurfaceHit. Die Familie wird
/// beim Erzeugen des Treffers bestimmt und nicht aus späterem Spielerzustand
/// abgeleitet. Insbesondere Geschosse behalten ihr eigenes Profil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThermalHit {
    pub family: ToolFamily,
    pub energy_uj: u64,
}

impl ThermalHit {
    /// Teilangebot für mehrere Düsen/Teilformen. Summe aller Teile ist
    /// exakt das ursprüngliche Angebot; der Divisionsrest geht in die ersten
    /// Formen. `count` muss für alle Teilangebote derselbe sein.
    pub fn split(self, index: usize, count: usize) -> Option<Self> {
        if count == 0 || index >= count {
            return None;
        }
        let count = u64::try_from(count).ok()?;
        let index = u64::try_from(index).ok()?;
        Some(Self {
            family: self.family,
            energy_uj: self.energy_uj / count + u64::from(index < self.energy_uj % count),
        })
    }
}

/// A campaign bonus to an already accepted fictional game melt offer. This
/// is not another hit, no physical aiming/trajectory or weapon mechanism;
/// terrain shape, owner and existing resource use are unchanged. Apply only
/// at the authoritative end of the Tools phase, never on a guest or Dev hit.
fn researched_melt(hit: ThermalHit, factor: f64) -> Result<ThermalHit, ThermalError> {
    if factor == 1. || hit.energy_uj == 0 {
        return Ok(hit);
    }
    positive(factor, "Kampagnenwirkung")?;
    let energy = (hit.energy_uj as f64 * factor).round();
    if !energy.is_finite() || energy >= u64::MAX as f64 {
        return Err(invalid("Kampagnenwirkung", "Spielwaermeangebot zu gross"));
    }
    Ok(ThermalHit {
        energy_uj: energy as u64,
        ..hit
    })
}
pub(crate) fn campaign_melt_bonus(
    role: bevy::prelude::Res<crate::session::Role>,
    ice: Option<bevy::prelude::Res<crate::planet::ice::IceWorld>>,
    profile: Option<bevy::prelude::Res<crate::session::FrozenCampaignProfile>>,
    research: Option<bevy::prelude::Res<crate::economy::research::ResearchState>>,
    mut hits: bevy::prelude::ResMut<crate::session::TickHits>,
) {
    use crate::{
        economy::research::ResearchEffects,
        session::{Role, types::Cause},
    };
    if *role == Role::Guest
        || profile.is_none()
        || !ice.as_deref().is_some_and(|ice| ice.volume().is_some())
    {
        return;
    }
    let effects = ResearchEffects::from_state(research.as_deref());
    if effects.normal_heat == 1. && effects.plasma_process == 1. {
        return;
    }
    // Existing accepted offers only. No added hits or changed contacts, and
    // developer probes remain reproducible across specialization.
    for offer in &mut hits.0 {
        if matches!(offer.cause, Cause::Dev | Cause::Natural(_)) {
            continue;
        }
        if let Some(hit) = offer.thermal {
            match researched_melt(hit, effects.melt_factor(hit.family)) {
                Ok(adjusted) => offer.thermal = Some(adjusted),
                Err(reason) => bevy::log::error!("Kampagnenwirkung verworfen: {reason}"),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThermalError(String);

impl fmt::Display for ThermalError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}
impl Error for ThermalError {}

fn invalid(key: &str, reason: &str) -> ThermalError {
    ThermalError(format!("Wärmeprofil {key}: {reason}"))
}
fn positive(value: f64, key: &str) -> Result<f64, ThermalError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(invalid(key, "muss endlich und positiv sein"))
    }
}

fn quantize(units: f64, source: &str) -> Result<u64, ThermalError> {
    let scaled = (units * MICRO_HEAT_PER_UNIT as f64).round();
    // u64::MAX als f64 rundet zu 2^64. Gleichheit ist bereits außerhalb
    // des Wertebereichs. Kein saturierender Floatcast für kaputte Spielwerte.
    if !units.is_finite() || units < 0.0 || !scaled.is_finite() || scaled >= u64::MAX as f64 {
        return Err(invalid(source, "ungültige oder zu große Energiemenge"));
    }
    Ok(scaled as u64)
}

/// Materialunabhängiges Angebot je geometrisch nominalem Quadratmeter.
/// Fläche × Referenztiefe × Wärmebedarf des gewählten Referenzmaterials.
/// Breite/Reichweite/Einsatzdauer bleiben in den vorhandenen Werkzeugdaten;
/// E97 verteilt dieses Angebot auf die tatsächlichen getroffenen Zellen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThermalProfile {
    pub family: ToolFamily,
    /// SWE / nominal m², vor Effizienz.
    pub heat_per_nominal_m2: f64,
}

impl ThermalProfile {
    /// Für einen Impuls, ein Projektil oder den **tatsächlich gearbeiteten**
    /// Längenschritt einer Maschine. Kein zusätzlicher Zuschlag für
    /// überlappende Kurvenmasken, Leerlauf, Flug oder reine Bewegung.
    pub fn for_area(self, nominal_m2: f64) -> Result<ThermalHit, ThermalError> {
        if !nominal_m2.is_finite() || nominal_m2 < 0.0 {
            return Err(invalid(
                "Trefferfläche",
                "muss endlich und nichtnegativ sein",
            ));
        }
        positive(self.heat_per_nominal_m2, "Wärme je nominaler Fläche")?;
        Ok(ThermalHit {
            family: self.family,
            energy_uj: quantize(nominal_m2 * self.heat_per_nominal_m2, "Treffer")?,
        })
    }

    /// Dauerleistung in quantisierten SWE/s, einmal vor dem Takt berechnen.
    pub fn rate(self, nominal_m2_per_s: f64) -> Result<HeatRate, ThermalError> {
        positive(nominal_m2_per_s, "nominale Fläche je Sekunde")?;
        let hit = self.for_area(nominal_m2_per_s)?;
        if hit.energy_uj == 0 {
            return Err(invalid("Dauerleistung", "unterhalb der Energieauflösung"));
        }
        Ok(HeatRate {
            family: hit.family,
            energy_uj_per_s: hit.energy_uj,
        })
    }
}

/// Eine feste quantisierte Dauerleistung, nicht die Renderzeit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeatRate {
    pub family: ToolFamily,
    pub energy_uj_per_s: u64,
}

impl HeatRate {
    /// `tick` ist der nullbasierte, durchlaufende Host-Simulationstick.
    /// Verteilt den Rest der Division, sodass exakt eine Sekunde auch bei
    /// ungeraden Mikromengen exakt der ganzzahligen Dauerleistung entspricht.
    pub fn at_tick(self, tick: u64) -> ThermalHit {
        // Ein Einzeltick passt immer in u64, unabhängig vom Phasenindex.
        self.over_ticks(tick, 1).expect("ein Tick passt in u64")
    }

    /// Für Vergleichsproben und zusammenhängende Intervalle derselben Phase.
    /// Nicht nachholen, wenn das Werkzeug in einem Tick ausgeschaltet war.
    pub fn over_ticks(self, first: u64, count: u64) -> Result<ThermalHit, ThermalError> {
        const HZ: u64 = crate::session::TICK_HZ as u64;
        // Auch bei u64::MAX als Tick ist die Phase definiert. Das vorherige
        // Divisionsresiduum beträgt < HZ, keine wachsende absolute Tickmultiplikation.
        let phase = (first % HZ) * (self.energy_uj_per_s % HZ) % HZ;
        let energy = (u128::from(self.energy_uj_per_s) * u128::from(count) + u128::from(phase))
            / u128::from(HZ);
        Ok(ThermalHit {
            family: self.family,
            energy_uj: u64::try_from(energy)
                .map_err(|_| invalid("Dauerleistung", "Intervallenergie zu groß"))?,
        })
    }
}

fn profile_at_depth(
    profile: &WorldProfile,
    family: ToolFamily,
    depth_m: f64,
    source: &str,
) -> Result<ThermalProfile, ThermalError> {
    let depth = positive(depth_m, source)?;
    let reference = profile.material(profile.strata.thermal.referenzmaterial);
    let heat = positive(reference.waerme_pro_m3, "Referenzmaterial")?;
    Ok(ThermalProfile {
        family,
        heat_per_nominal_m2: positive(depth * heat, source)?,
    })
}

/// 10 nichtgeschossbasierte Handwerkzeuge aus dem eingefrorenen Profil.
pub fn hand_profile(profile: &WorldProfile, key: &str) -> Result<ThermalProfile, ThermalError> {
    let family =
        ToolFamily::for_tool_key(key).ok_or_else(|| invalid(key, "Werkzeugfamilie fehlt"))?;
    let depth = profile
        .strata
        .thermal
        .handwerkzeug_tiefe_m
        .get(key)
        .copied()
        .ok_or_else(|| invalid(key, "Handwerkzeugtiefe fehlt"))?;
    profile_at_depth(profile, family, depth, key)
}

pub fn projectile_profile(
    profile: &WorldProfile,
    key: &str,
) -> Result<ThermalProfile, ThermalError> {
    let family = ToolFamily::for_projectile_key(key)
        .ok_or_else(|| invalid(key, "Projektilfamilie fehlt"))?;
    let depth = profile
        .strata
        .thermal
        .projektil_tiefe_m
        .get(key)
        .copied()
        .ok_or_else(|| invalid(key, "Projektiltiefe fehlt"))?;
    profile_at_depth(profile, family, depth, key)
}

/// Nur arbeitsfähige Maschinen/Fahrzeugfamilien. G-Klasse/Cessna haben kein
/// Wärmeprofil. Helfer benutzen das Profil ihres zugewiesenen Fahrzeugs.
pub fn machine_profile(
    profile: &WorldProfile,
    family: ToolFamily,
) -> Result<ThermalProfile, ThermalError> {
    let depth = profile
        .strata
        .thermal
        .maschinen_tiefe_m
        .get(&family)
        .copied()
        .ok_or_else(|| invalid("Maschine", "keine Arbeitswärme konfiguriert"))?;
    profile_at_depth(profile, family, depth, "Maschine")
}

/// Maschinenangebote aus stabilen E93-Katalogschlüsseln. Transport und
/// Helfer ohne zugewiesenes Arbeitsfahrzeug bleiben ausdrücklich ohne Wärme.
pub fn vehicle_profile(
    profile: &WorldProfile,
    key: &str,
) -> Result<Option<ThermalProfile>, ThermalError> {
    ToolFamily::for_vehicle_key(key)
        .map(|family| machine_profile(profile, family))
        .transpose()
}

pub fn robot_profile(
    profile: &WorldProfile,
    key: &str,
) -> Result<Option<ThermalProfile>, ThermalError> {
    ToolFamily::for_robot_key(key)
        .map(|family| machine_profile(profile, family))
        .transpose()
}
/// Am echten bestätigten Einschlag verwendbar, ohne eine Waffe im Spieler-
/// Inventar nachzusehen. Keine zusätzliche Energie aus der Flugzeit.
pub fn projectile_hit(
    values: &Balancing,
    profile: &WorldProfile,
    key: &str,
) -> Result<ThermalHit, ThermalError> {
    let settings = values
        .projektile
        .get(key)
        .ok_or_else(|| invalid(key, "Projektilwerte fehlen"))?;
    positive(settings.flaeche_m2, key)?;
    let hit = projectile_profile(profile, key)?.for_area(settings.flaeche_m2)?;
    if hit.energy_uj == 0 {
        return Err(invalid(key, "Projektil unterhalb der Energieauflösung"));
    }
    Ok(hit)
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolEmission {
    Continuous(HeatRate),
    Pulse {
        hit: ThermalHit,
        interval_s: f64,
    },
    Projectile {
        key: String,
        hit: ThermalHit,
        interval_s: f64,
    },
}

/// Das Profil des tatsächlichen gewählten Werkzeugs. Von E100 bzw. den
/// bestehenden Emittern aufzurufen, ohne alte m²-Daten zu verändern.
/// Falsche Schlüssel/Profilkombinationen werden benannt, nicht still ersetzt.
pub fn tool_emission(
    values: &Balancing,
    profile: &WorldProfile,
    key: &str,
) -> Result<ToolEmission, ThermalError> {
    let tool = values
        .werkzeuge
        .get(key)
        .ok_or_else(|| invalid(key, "Werkzeug fehlt"))?;
    if let Some(projectile) = &tool.projektil {
        let interval_s = positive(
            tool.intervall_s
                .ok_or_else(|| invalid(key, "Schussintervall fehlt"))?,
            key,
        )?;
        let hit = projectile_hit(values, profile, projectile)?;
        if ToolFamily::for_tool_key(key) != Some(hit.family) {
            return Err(invalid(
                key,
                "Werkzeug- und Projektilfamilie stimmen nicht überein",
            ));
        }
        return Ok(ToolEmission::Projectile {
            key: projectile.clone(),
            hit,
            interval_s,
        });
    }
    let area_rate = positive(
        tool.m2_pro_s
            .ok_or_else(|| invalid(key, "Flächenleistung fehlt"))?,
        key,
    )?;
    let thermal = hand_profile(profile, key)?;
    if let Some(interval_s) = tool.intervall_s {
        let interval_s = positive(interval_s, key)?;
        let hit = thermal.for_area(area_rate * interval_s)?;
        if hit.energy_uj == 0 {
            return Err(invalid(key, "Impuls unterhalb der Energieauflösung"));
        }
        Ok(ToolEmission::Pulse { hit, interval_s })
    } else {
        Ok(ToolEmission::Continuous(thermal.rate(area_rate)?))
    }
}

/// Wärme eines bestätigten Atem- oder Feuersteinimpulses.
pub fn pulse_hit(
    values: &Balancing,
    profile: &WorldProfile,
    key: &str,
) -> Result<ThermalHit, ThermalError> {
    match tool_emission(values, profile, key)? {
        ToolEmission::Pulse { hit, .. } => Ok(hit),
        _ => Err(invalid(key, "kein Impulswerkzeug")),
    }
}

/// Wärme eines festen, tatsächlich aktiven Dauerwerkzeugticks. Der Aufrufer
/// teilt die Rückgabe auf seine Teilformen; er darf sie nicht je Düse neu erzeugen.
pub fn continuous_hit(
    values: &Balancing,
    profile: &WorldProfile,
    key: &str,
    tick: u64,
) -> Result<ThermalHit, ThermalError> {
    match tool_emission(values, profile, key)? {
        ToolEmission::Continuous(rate) => Ok(rate.at_tick(tick)),
        _ => Err(invalid(key, "kein Dauerwerkzeug")),
    }
}

pub fn vehicle_hit(
    profile: &WorldProfile,
    key: &str,
    worked_m2: f64,
) -> Result<ThermalHit, ThermalError> {
    vehicle_profile(profile, key)?
        .ok_or_else(|| invalid(key, "kein Arbeitsfahrzeug"))?
        .for_area(worked_m2)
}

pub fn robot_hit(
    profile: &WorldProfile,
    key: &str,
    worked_m2: f64,
) -> Result<ThermalHit, ThermalError> {
    robot_profile(profile, key)?
        .ok_or_else(|| invalid(key, "kein Arbeitsroboter"))?
        .for_area(worked_m2)
}

/// Reiner Vergleich/Hinweis für ein hypothetisch homogenes Material.
/// KEIN tatsächlicher Abtrag: E97 berücksichtigt Raster, reale Resttiefe,
/// Schichtwechsel und Restwärme. Ausschließlich dieser Abtragsweg zahlt aus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialEstimate {
    pub efficiency: f64,
    pub ideal_volume_m3: f64,
    pub ideal_depth_m: f64,
}

pub fn estimate_homogeneous(
    profile: &WorldProfile,
    material: MaterialId,
    hit: ThermalHit,
    area_m2: f64,
) -> Result<MaterialEstimate, ThermalError> {
    positive(area_m2, "Vergleichsfläche")?;
    let ice = profile.material(material);
    let efficiency = ice.efficiency(hit.family);
    if !(0.0..=1.0).contains(&efficiency) {
        return Err(invalid("Material", "ungültige Effizienz"));
    }
    let required = positive(ice.waerme_pro_m3, "Materialwärme")?;
    let volume = hit.energy_uj as f64 / MICRO_HEAT_PER_UNIT as f64 * efficiency / required;
    let depth = volume / area_m2;
    if !volume.is_finite() || !depth.is_finite() {
        return Err(invalid("Materialschätzung", "Ergebnis nicht endlich"));
    }
    Ok(MaterialEstimate {
        efficiency,
        ideal_volume_m3: volume,
        ideal_depth_m: depth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_tick_and_shape_split_conserve_every_micro_unit() {
        let rate = HeatRate {
            family: ToolFamily::Flame,
            energy_uj_per_s: 1001,
        };
        assert_eq!(crate::session::TICK_HZ, 30.0);
        for start in [0, 1, 11, 29, 3002] {
            let individual: u64 = (start..start + 90)
                .map(|tick| rate.at_tick(tick).energy_uj)
                .sum();
            assert_eq!(individual, 3003);
            assert_eq!(individual, rate.over_ticks(start, 90).unwrap().energy_uj);
            let split: u64 = (0..7)
                .map(|index| rate.at_tick(start).split(index, 7).unwrap().energy_uj)
                .sum();
            assert_eq!(split, rate.at_tick(start).energy_uj);
        }
        assert!(rate.at_tick(u64::MAX).energy_uj > 0);
        let hit = ThermalHit {
            family: ToolFamily::Lava,
            energy_uj: 37,
        };
        assert_eq!(
            (0..3)
                .map(|i| hit.split(i, 3).unwrap().energy_uj)
                .collect::<Vec<_>>(),
            vec![13, 12, 12]
        );
        assert_eq!(hit.split(0, 0), None);
        assert_eq!(hit.split(3, 3), None);
    }

    #[test]
    fn malformed_and_overflow_budgets_are_rejected_not_saturated() {
        let profile = ThermalProfile {
            family: ToolFamily::Breath,
            heat_per_nominal_m2: 2.0,
        };
        assert_eq!(profile.for_area(0.0).unwrap().energy_uj, 0);
        assert_eq!(profile.for_area(0.01).unwrap().energy_uj, 20_000);
        for invalid in [f64::NAN, f64::INFINITY, -1.0, f64::MAX] {
            assert!(profile.for_area(invalid).is_err());
            assert!(profile.rate(invalid).is_err());
        }
        assert!(profile.rate(0.0).is_err());
        assert!(profile.rate(1e-20).is_err());
        let huge = HeatRate {
            family: ToolFamily::Flame,
            energy_uj_per_s: u64::MAX,
        };
        assert!(huge.over_ticks(0, u64::MAX).is_err());
    }
    fn settings() -> (Balancing, WorldProfile) {
        use crate::balancing::strata::WorldSeed;
        let (values, Some(strata)) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap()
        else {
            panic!("E93-Profil fehlt")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        (values, profile)
    }

    #[test]
    fn all_fourteen_tools_three_projectiles_and_work_machines_match_real_catalog() {
        let (values, profile) = settings();
        assert_eq!(values.werkzeuge.len(), 14);
        assert_eq!(values.projektile.len(), 3);
        let mut counts = [0; 3];
        for (key, tool) in &values.werkzeuge {
            let family = ToolFamily::for_tool_key(key).unwrap();
            match tool_emission(&values, &profile, key).unwrap() {
                ToolEmission::Continuous(rate) => {
                    counts[0] += 1;
                    assert_eq!(rate.family, family);
                    assert!(rate.energy_uj_per_s > 0);
                    assert!(tool.intervall_s.is_none());
                    assert!(tool.projektil.is_none());
                }
                ToolEmission::Pulse { hit, interval_s } => {
                    counts[1] += 1;
                    assert_eq!(hit.family, family);
                    assert!(hit.energy_uj > 0);
                    assert_eq!(Some(interval_s), tool.intervall_s);
                    assert!(tool.projektil.is_none());
                }
                ToolEmission::Projectile {
                    key: projectile,
                    hit,
                    interval_s,
                } => {
                    counts[2] += 1;
                    assert_eq!(hit.family, family);
                    assert_eq!(Some(interval_s), tool.intervall_s);
                    assert_eq!(Some(&projectile), tool.projektil.as_ref());
                    assert_eq!(hit, projectile_hit(&values, &profile, &projectile).unwrap());
                    assert!(hit.energy_uj > 0);
                }
            }
        }
        assert_eq!(counts, [8, 2, 4]);
        for key in values.projektile.keys() {
            assert!(projectile_hit(&values, &profile, key).unwrap().energy_uj > 0);
        }
        assert!(tool_emission(&values, &profile, "unknown").is_err());
        assert!(projectile_hit(&values, &profile, "unknown").is_err());
        assert!(hand_profile(&profile, "lavawerfer").is_err());
        for key in ["unimog", "hovercraft", "raumschiff"] {
            let machine = vehicle_profile(&profile, key).unwrap().unwrap();
            assert!(machine.for_area(5.0).unwrap().energy_uj > 0);
            assert_eq!(machine.family, ToolFamily::for_vehicle_key(key).unwrap());
            assert_eq!(machine.for_area(0.0).unwrap().energy_uj, 0);
        }
        for key in ["g_klasse", "cessna", "fahrzeughelfer"] {
            assert!(vehicle_profile(&profile, key).unwrap().is_none());
        }
        for key in ["kleiner_roboter", "grosser_roboter"] {
            let machine = robot_profile(&profile, key).unwrap().unwrap();
            assert_eq!(machine.family, ToolFamily::Robot);
            assert!(machine.for_area(1.0).unwrap().energy_uj > 0);
        }
    }

    #[test]
    fn shared_projectile_profile_and_toml_depth_are_independent_of_cadence() {
        let (values, mut profile) = settings();
        let ToolEmission::Projectile {
            key: p,
            hit: pistol,
            interval_s: p_s,
        } = tool_emission(&values, &profile, "plasmapistole").unwrap()
        else {
            panic!("Pistole")
        };
        let ToolEmission::Projectile {
            key: r,
            hit: rifle,
            interval_s: r_s,
        } = tool_emission(&values, &profile, "plasmagewehr").unwrap()
        else {
            panic!("Gewehr")
        };
        assert_eq!(p, r);
        assert_eq!(pistol, rifle);
        assert!(p_s > r_s);
        let ToolEmission::Pulse {
            hit: old,
            interval_s,
        } = tool_emission(&values, &profile, "atem").unwrap()
        else {
            panic!("Atem")
        };
        *profile
            .strata
            .thermal
            .handwerkzeug_tiefe_m
            .get_mut("atem")
            .unwrap() *= 2.0;
        let ToolEmission::Pulse {
            hit: new,
            interval_s: new_interval,
        } = tool_emission(&values, &profile, "atem").unwrap()
        else {
            panic!("Atem")
        };
        assert_eq!(interval_s, new_interval);
        assert_eq!(old.family, new.family);
        assert!(new.energy_uj.abs_diff(old.energy_uj * 2) <= 1);
        assert_eq!(projectile_hit(&values, &profile, "plasma").unwrap(), pistol);
    }

    /// Comparison of nominal budgets, deliberately not a gameplay test. Uses
    /// the actual 14 profiles, fixed times and same material over ideal new area.
    #[test]
    fn compare_thirty_seconds_and_find_nonzero_hand_path_for_each_material() {
        let (values, profile) = settings();
        let seconds = 30_u64;
        let mut coverage = [false; 8];
        let mut breath_snow_income = 0.0;
        println!("E100 ideal homogeneous comparison, not observed excavation; {seconds}s");
        for (key, tool) in &values.werkzeuge {
            let (total, nominal_area, width) = match tool_emission(&values, &profile, key).unwrap()
            {
                ToolEmission::Continuous(rate) => (
                    rate.over_ticks(0, seconds * crate::session::TICK_HZ as u64)
                        .unwrap(),
                    tool.m2_pro_s.unwrap() * seconds as f64,
                    tool.breite_m.unwrap(),
                ),
                ToolEmission::Pulse { hit, interval_s } => {
                    let n = (seconds as f64 / interval_s).floor();
                    let area = tool.m2_pro_s.unwrap() * interval_s;
                    let total = ThermalHit {
                        energy_uj: hit.energy_uj.checked_mul(n as u64).unwrap(),
                        ..hit
                    };
                    (
                        total,
                        n * area,
                        tool.breite_m
                            .unwrap_or(2.0 * (area / std::f64::consts::PI).sqrt()),
                    )
                }
                ToolEmission::Projectile {
                    key,
                    hit,
                    interval_s,
                } => {
                    let n = (seconds as f64 / interval_s).floor();
                    let area = values.projektile[&key].flaeche_m2;
                    let total = ThermalHit {
                        energy_uj: hit.energy_uj.checked_mul(n as u64).unwrap(),
                        ..hit
                    };
                    (total, n * area, 2.0 * (area / std::f64::consts::PI).sqrt())
                }
            };
            assert!(nominal_area > 0.0 && width > 0.0);
            let estimates: Vec<_> = MaterialId::ALL
                .into_iter()
                .map(|material| {
                    let estimate =
                        estimate_homogeneous(&profile, material, total, nominal_area).unwrap();
                    coverage[material.index()] |= estimate.ideal_volume_m3 > 0.0;
                    if key == "atem" && material == MaterialId::Snow {
                        breath_snow_income =
                            estimate.ideal_volume_m3 * profile.material(material).erloes_pro_m3;
                    }
                    format!(
                        "{}={:.6}m³/{:.4}m",
                        material.key(),
                        estimate.ideal_volume_m3,
                        estimate.ideal_depth_m
                    )
                })
                .collect();
            println!(
                "{key:22} nominal_width={width:6.3}m area={nominal_area:9.3}m² energy_uj={} {}",
                total.energy_uj,
                estimates.join(" ")
            );
        }
        assert!(coverage.into_iter().all(|supported| supported));
        assert!(breath_snow_income > 0.0, "Atem muss Schnee abbauen können");
        let ideal_unlock_s =
            seconds as f64 * values.werkzeuge["feuerstock"].preis / breath_snow_income;
        assert!(ideal_unlock_s.is_finite() && ideal_unlock_s > 0.0);
        println!("E100 modeled first unlock, ideal snow: {ideal_unlock_s:.2}s (not gameplay)");
    }
}

#[cfg(test)]
mod campaign_tests {
    use super::*;
    use crate::{
        balancing::{campaign::CampaignSettings, strata::WorldSeed},
        economy::{
            ledger::{Ledger, LedgerPlugin},
            research::*,
        },
        planet::{
            grid::PlanetGrid,
            ice::{IcePlugin, IceWorld},
        },
        session::{self, GameState, Role, SessionPlugin, SimSet, TickHits, TickVolume, types::*},
    };
    use bevy::{ecs::system::RunSystemOnce, math::DVec3, prelude::*, state::app::StatesPlugin};
    #[derive(Resource)]
    struct Offers(Vec<SurfaceHit>);
    fn supply(mut hits: ResMut<TickHits>, offers: Res<Offers>) {
        hits.0.extend_from_slice(&offers.0);
    }
    #[test]
    fn e128_campaign_melt_real_thaw_and_scanner_specializations_same_seed() {
        use ResearchTrack::*;
        let config = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let run = |nodes: &[ResearchNode], campaign: bool| {
            let (mut values, strata) =
                Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
            values.welt.radius_m = 100.;
            values.welt.hex_ziel_m2 = 25.;
            values.wirtschaft.startgeld = 10_000.;
            let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                StatesPlugin,
                SessionPlugin,
                LedgerPlugin,
                IcePlugin,
            ))
            .add_systems(FixedUpdate, supply.in_set(SimSet::Tools));
            if campaign {
                session::begin_campaign_volume_session(
                    app.world_mut(),
                    Role::Solo,
                    PlayerId::HOST,
                    values.clone(),
                    profile,
                    config.clone(),
                )
                .unwrap();
            } else {
                session::begin_volume_session(
                    app.world_mut(),
                    Role::Solo,
                    PlayerId::HOST,
                    values.clone(),
                    profile,
                )
                .unwrap();
            }
            app.world_mut().run_schedule(StateTransition);
            let spawn = crate::game::home_base::spawn_for(app.world(), PlayerId::HOST);
            app.world_mut()
                .resource_mut::<session::Players>()
                .join(PlayerId::HOST, spawn);
            for (i, &target) in nodes.iter().enumerate() {
                app.world_mut()
                    .resource_scope(|w, mut state: Mut<ResearchState>| {
                        w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                            assert_eq!(
                                state
                                    .purchase(
                                        &mut ledger,
                                        Role::Solo,
                                        w.resource::<session::Players>(),
                                        ResearchRequest {
                                            order: OrderId {
                                                player: PlayerId::HOST,
                                                seq: i as u32 + 1
                                            },
                                            target
                                        }
                                    )
                                    .status,
                                PurchaseStatus::Purchased
                            );
                        });
                    });
            }
            let w = app.world();
            let grid = w.resource::<PlanetGrid>();
            let ice = w.resource::<IceWorld>();
            let center = fixture_work_direction(ice, grid, 24.);
            let other = crate::tools::use_tool::travel(
                center,
                center.any_orthonormal_vector(),
                3.,
                grid.radius(),
            );
            let make = |center: DVec3, family, cause| SurfaceHit {
                cause,
                shape: HitShape::Disc {
                    center,
                    radius_m: 0.07,
                },
                max_area_m2: None,
                thermal: Some(ThermalHit {
                    family,
                    energy_uj: 317,
                }),
            };
            let offers = vec![
                make(center, ToolFamily::Breath, Cause::Player(PlayerId::HOST)),
                make(other, ToolFamily::Plasma, Cause::Player(PlayerId::HOST)),
                make(other, ToolFamily::Breath, Cause::Dev),
            ];
            let original = offers.clone();
            app.insert_resource(Offers(offers));
            // Actual authority FixedUpdate -> Tools -> campaign bonus ->
            // E97 volume Thaw -> E101 receipt, no fake amount bookkeeping.
            app.world_mut().run_schedule(FixedUpdate);
            let w = app.world();
            assert_eq!(*w.resource::<State<GameState>>().get(), GameState::Playing);
            let actual = &w.resource::<TickHits>().0;
            assert_eq!(actual.len(), original.len());
            for (a, o) in actual.iter().zip(&original) {
                assert_eq!(a.cause, o.cause);
                assert_eq!(a.shape, o.shape);
            }
            assert_eq!(actual[2], original[2]);
            let v = w.resource::<IceWorld>().volume().unwrap();
            let wallet = w.resource::<Ledger>();
            v.accounting
                .validate(wallet, w.resource::<PlanetGrid>().len())
                .unwrap();
            v.accounting.validate_wallet(wallet, &values).unwrap();
            // Exact E102/V4 body remains valid with the confirmed extra
            // fictional melt; a guest/disk restores its real paid masks.
            use crate::save::format_v4::{
                SaveSnapshot, SavedWorld, VolumeSave, decode_payload, encode_payload,
            };
            let saved = VolumeSave::from_excavation(
                &v.profile,
                &v.excavation,
                &v.accounting,
                v.simulation_tick,
            )
            .unwrap();
            let blob = encode_payload(&SaveSnapshot {
                balancing: values.clone(),
                states: session::Replication::encode_persistent(w),
                world: SavedWorld::Volume(saved.clone()),
            })
            .unwrap();
            let SavedWorld::Volume(decoded) = decode_payload(&blob).unwrap().world else {
                panic!("volume lost")
            };
            assert_eq!(decoded, saved);
            let grid = w.resource::<PlanetGrid>();
            let base = w.resource::<crate::game::home_base::HomeBase>();
            let mut restored =
                crate::planet::volume_round::VolumeRound::new(decoded.profile.clone(), grid, base)
                    .unwrap();
            restored.excavation = decoded.stage_generated_excavation(grid, &restored).unwrap();
            decoded
                .validate_accounting(wallet, &values, grid.len())
                .unwrap();
            assert_eq!(restored.removed_m3().to_bits(), v.removed_m3().to_bits());
            let receipt = w
                .resource::<TickVolume>()
                .receipt
                .clone()
                .expect("actual melt receipt");
            let factor=w.get_resource::<ResearchState>().map_or(1.,|r|r.factor(Geology));
            let confirmed=&w.resource::<TickVolume>().deltas;
            let eligible_base: f64=confirmed.iter().filter(|d|crate::economy::geology_income::eligible_cause(d.cause))
                .flat_map(|d|crate::balancing::strata::MaterialId::ALL.map(|m|d.direct_m3(m)*v.profile.material(m).erloes_pro_m3)).sum();
            let expected=eligible_base*(factor-1.);
            let actual_premium=v.geology_income.as_ref().and_then(|x|x.latest_for(receipt.seq)).map_or(0.,|r|r.premium_total());
            assert!((actual_premium-expected).abs()<=1e-12+1e-12*expected);
            // Every material keeps the old paid base for Dev, plus only the
            // eligible actual direct team share of the precise frozen factor.
            for m in crate::balancing::strata::MaterialId::ALL{
                let part=receipt.materials[m.index()];let base=part.direct_m3*v.profile.material(m).erloes_pro_m3;
                let eligible: f64=confirmed.iter().filter(|d|crate::economy::geology_income::eligible_cause(d.cause)).map(|d|d.direct_m3(m)*v.profile.material(m).erloes_pro_m3).sum();
                assert!((part.direct_money-(base+eligible*(factor-1.))).abs()<=1e-12+1e-12*part.direct_money);
            }
            (
                actual[0].thermal.unwrap().energy_uj,
                actual[1].thermal.unwrap().energy_uj,
                v.removed_m3(),
                wallet.earned,
                receipt,
                expected,
            )
        };
        let old = run(&[], false);
        let rank0 = run(&[], true);
        let thermo = run(
            &[
                ResearchNode::new(Thermodynamics, 1),
                ResearchNode::new(Thermodynamics, 2),
            ],
            true,
        );
        let geology = run(
            &[ResearchNode::new(Geology, 1), ResearchNode::new(Geology, 2)],
            true,
        );
        let plasma = run(
            &[
                ResearchNode::new(Thermodynamics, 1),
                ResearchNode::new(Geology, 1),
                ResearchNode::new(Plasma, 1),
            ],
            true,
        );
        assert_eq!(
            (old.0, old.1, old.2.to_bits(), old.3.to_bits()),
            (rank0.0, rank0.1, rank0.2.to_bits(), rank0.3.to_bits())
        );
        assert_eq!(old.4, rank0.4);
        assert_eq!(
            (
                geology.0,
                geology.1,
                geology.2.to_bits()
            ),
            (rank0.0, rank0.1, rank0.2.to_bits())
        );
        assert!(geology.5>0.);
        assert!((geology.3-rank0.3-geology.5).abs()<=1e-12+1e-12*geology.3);
        assert_eq!(geology.4.auto_money.to_bits(),rank0.4.auto_money.to_bits());
        assert_eq!(geology.4.bonus_money.to_bits(),rank0.4.bonus_money.to_bits());
        assert_eq!(thermo.0, (317. * 1.17_f64).round() as u64);
        assert_eq!(thermo.1, 317);
        assert_eq!(plasma.0, (317. * 1.08_f64).round() as u64);
        assert_eq!(plasma.1, (317. * 1.08_f64).round() as u64);
        println!(
            "E128 same seed E97/E101: ordinary offer {}, thermo {}; plasma {}; legacy/zero/geology volume {:.9}, thermo {:.9}, plasma {:.9}, receipt income {:.9}/{:.9}",
            old.0, thermo.0, plasma.1, old.2, thermo.2, plasma.2, old.3, thermo.3
        );
        assert!(thermo.2 > old.2 && thermo.3 > old.3);
    }
    #[test]
    fn e128_melt_guest_and_developer_never_apply_research_again() {
        let b = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(f64::from(b.welt.radius_m), b.welt.hex_ziel_m2);
        let ice = fixture_volume_ice(&b, &grid);
        let profile = CampaignSettings::parse_fragment(include_str!(
            "../../assets/campaign-profiles/playtest_kompakt.toml"
        ))
        .unwrap();
        let mut w = World::new();
        w.insert_resource(ice);
        w.insert_resource(Role::Guest);
        w.insert_resource(session::FrozenCampaignProfile::freeze(profile).unwrap());
        w.insert_resource(fixture_research(&[ResearchNode::new(
            ResearchTrack::Thermodynamics,
            1,
        )]));
        let original = SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center: DVec3::Y,
                radius_m: 0.1,
            },
            max_area_m2: None,
            thermal: Some(ThermalHit {
                family: ToolFamily::Breath,
                energy_uj: 317,
            }),
        };
        w.insert_resource(TickHits(vec![original]));
        w.run_system_once(campaign_melt_bonus).unwrap();
        assert_eq!(w.resource::<TickHits>().0, [original]);
        w.insert_resource(Role::Solo);
        w.remove_resource::<session::FrozenCampaignProfile>();
        w.run_system_once(campaign_melt_bonus).unwrap();
        assert_eq!(w.resource::<TickHits>().0, [original]);
        assert_eq!(
            researched_melt(
                ThermalHit {
                    family: ToolFamily::Breath,
                    energy_uj: u64::MAX
                },
                1.
            )
            .unwrap()
            .energy_uj,
            u64::MAX
        );
    }
}

/// Real E93/95/96/97 state for headless producer regression fixtures. No
/// copy of the melting algorithm, no artificial low-resolution depth store.
#[cfg(test)]
pub(crate) fn fixture_volume_ice(
    values: &Balancing,
    grid: &crate::planet::grid::PlanetGrid,
) -> crate::planet::ice::IceWorld {
    use crate::{
        balancing::strata::WorldSeed,
        game::home_base::HomeBase,
        planet::{ice::IceWorld, volume_round::VolumeRound},
    };
    let (_, Some(strata)) =
        Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap()
    else {
        panic!("Volume profile missing")
    };
    let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
    let home = HomeBase::preview(grid, &values.homebase);
    let mut ice = IceWorld::new(grid, values.welt.abschluss_prozent);
    ice.install_volume(VolumeRound::new(profile, grid, &home).unwrap());
    ice
}

/// Start corridor outside station geometry; outer ice initially meets the
/// reference sphere, also valid after E98 replaces the old sphere ray.
#[cfg(test)]
pub(crate) fn fixture_work_direction(
    ice: &crate::planet::ice::IceWorld,
    grid: &crate::planet::grid::PlanetGrid,
    offset: f64,
) -> bevy::math::DVec3 {
    let anchor = ice.volume().unwrap().relief.start_direction();
    crate::tools::use_tool::travel(
        anchor,
        anchor.any_orthonormal_vector(),
        offset,
        grid.radius(),
    )
}
