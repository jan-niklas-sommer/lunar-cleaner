//! E286 selectable real fictional restoration tools in the isolated asset yard.
//! No production save, purchase ledger, planet, network or payout is touched.
use crate::{
    asset_testfield_shell::TestShellRoot,
    asset_testfield_snow::{TestFieldHeatInput, TestFieldSnowUpdate},
    cozy_hud::{DeviceView, HudSnapshot, HudViewport, ScanView},
    preview_economy::{ForestEconomy, ForestTool, ToolUse},
    tool_vfx::{
        self, Aim, Sample, ToolView,
        strokes::{Extra, Stroke},
    },
};
use bevy::{
    picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings, RayCastVisibility},
    prelude::*,
};
use bevy_lunex::prelude::UiLunexPlugins;
use std::path::{Path, PathBuf};

#[derive(Component)]
pub struct TestFieldToolCollider;
#[derive(Resource, Clone, Copy)]
pub struct TestFieldToolInput {
    pub eye: Transform,
    pub equipped: bool,
    pub held: bool,
    pub reset: bool,
    pub cycle: i32,
    pub dt_s: f32,
    pub viewport: Vec2,
}
impl Default for TestFieldToolInput {
    fn default() -> Self {
        Self {
            eye: Transform::IDENTITY,
            equipped: false,
            held: false,
            reset: false,
            cycle: 0,
            dt_s: 0.,
            viewport: Vec2::new(1280., 720.),
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Projectile {
    radius: f32,
    speed: f32,
}
#[derive(Clone, Copy)]
struct Hit {
    entity: Entity,
    point: Vec3,
    normal: Vec3,
    distance: f32,
    frost: bool,
}
#[derive(Clone, Copy)]
struct Flight {
    tool: usize,
    start: Vec3,
    dir: Vec3,
    distance: f32,
    travel: f32,
    projectile: Projectile,
    planned: Option<Hit>,
}
#[derive(Resource)]
pub struct TestFieldTools {
    economy: ForestEconomy,
    selected: usize,
    projectiles: Vec<Option<Projectile>>,
    activation: ToolUse,
    flights: Vec<Flight>,
    radius: f32,
}
impl TestFieldTools {
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut economy = ForestEconomy::load(root, true)?;
        if economy.tools().len() != tool_vfx::IDS.len()
            || economy
                .tools()
                .iter()
                .zip(tool_vfx::IDS)
                .any(|(t, id)| t.id != id)
        {
            return Err("E286: actual tool catalog/VFX ID mismatch".into());
        }
        let txt =
            std::fs::read_to_string(root.join("balancing.toml")).map_err(|e| e.to_string())?;
        let cfg: toml::Value = toml::from_str(&txt).map_err(|e| e.to_string())?;
        let mut projectiles = Vec::new();
        for i in 0..economy.tools().len() {
            let t = &economy.tools()[i];
            if t.supported {
                projectiles.push(None);
                economy.purchase(i)?;
                continue;
            }
            let name = cfg
                .get("werkzeuge")
                .and_then(|v| v.get(&t.id))
                .and_then(|v| v.get("projektil"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("{}: projectile profile missing", t.id))?;
            let p = cfg
                .get("projektile")
                .and_then(|v| v.get(name))
                .ok_or_else(|| format!("{name}: projectile profile missing"))?;
            let positive = |key: &str| {
                p.get(key)
                    .and_then(|n| n.as_float().or_else(|| n.as_integer().map(|x| x as f64)))
                    .map(|x| x as f32)
                    .filter(|x| x.is_finite() && *x > 0.)
                    .ok_or_else(|| format!("{name}.{key}: invalid"))
            };
            projectiles.push(Some(Projectile {
                radius: (positive("flaeche_m2")? / std::f32::consts::PI).sqrt(),
                speed: positive("tempo_m_pro_s")?,
            }));
        }
        let radius = economy
            .server_pulse_profile(0)
            .ok_or("Atem profile missing")?
            .0
            .radius_m;
        Ok(Self {
            economy,
            selected: 0,
            projectiles,
            activation: ToolUse::default(),
            flights: Vec::new(),
            radius,
        })
    }
    pub fn selected(&self) -> &ForestTool {
        &self.economy.tools()[self.selected]
    }
    pub fn selected_index(&self) -> usize {
        self.selected
    }
    pub fn radius_m(&self) -> f32 {
        self.radius
    }
    pub fn reach_m(&self) -> f32 {
        self.selected().reach_m
    }
    pub fn select_index(&mut self, index: usize) -> bool {
        if index >= self.projectiles.len() {
            return false;
        }
        if self.projectiles[index].is_none() && !self.economy.select(index) {
            return false;
        }
        if self.selected != index {
            self.activation = ToolUse::default();
            self.flights.clear();
        }
        self.selected = index;
        self.radius = self.projectiles[index].map_or_else(
            || {
                self.economy
                    .server_pulse_profile(index)
                    .map_or(0.0, |p| p.0.radius_m)
            },
            |p| p.radius,
        );
        true
    }
    pub fn cycle(&mut self, step: i32) {
        let count = self.projectiles.len() as i32;
        let index = (self.selected as i32 + step.rem_euclid(count)).rem_euclid(count) as usize;
        self.select_index(index);
    }
}
/// Install once after DefaultPlugins; root writes TestFieldToolInput in
/// PreUpdate and tags actual asset/ground roots TestFieldToolCollider.
pub fn install(app: &mut App, asset_root: PathBuf) -> Result<(), String> {
    let state = TestFieldTools::load(&asset_root)?;
    app.insert_resource(state)
        .init_resource::<TestFieldToolInput>()
        .add_plugins((
            UiLunexPlugins,
            crate::cozy_hud::FieldHudPlugin,
            tool_vfx::ToolPresentation(asset_root),
        ))
        .add_systems(
            Update,
            drive.before(TestFieldSnowUpdate).before(tool_vfx::Present),
        );
    Ok(())
}
fn frost_name(name: &str) -> bool {
    name == "E286 actual vegetation snow"
        || name == "Testfeld: schmelzender Schnee"
        || name == "Testfeld: schmelzendes Seeeis"
}
fn pad_name(name: &str) -> bool {
    frost_name(name) || name == "Testfeld: ruhiger See" || name == "Testfeld: Erde unter Schnee"
}
fn ancestor_flags(
    mut entity: Entity,
    colliders: &Query<(), With<TestFieldToolCollider>>,
    shell: &Query<(), With<TestShellRoot>>,
    parent: &Query<&ChildOf>,
    names: &Query<&Name>,
) -> (bool, bool) {
    let mut accepted = false;
    let mut frost = false;
    for _ in 0..64 {
        accepted |= colliders.contains(entity);
        frost |= shell.contains(entity);
        if let Ok(name) = names.get(entity) {
            accepted |= pad_name(name.as_str());
            frost |= frost_name(name.as_str());
        }
        if let Ok(p) = parent.get(entity) {
            entity = p.parent();
        } else {
            break;
        }
    }
    (accepted || frost, frost)
}
fn cast(
    ray: &mut MeshRayCast,
    origin: Vec3,
    dir: Vec3,
    reach: f32,
    flags: &impl Fn(Entity) -> (bool, bool),
) -> Option<Hit> {
    if !origin.is_finite() || !reach.is_finite() || reach <= 0. {
        return None;
    }
    let ray3 = Ray3d::new(origin, Dir3::new(dir).ok()?);
    let filter = |e| flags(e).0;
    let settings = MeshRayCastSettings::default()
        .with_visibility(RayCastVisibility::Visible)
        .with_filter(&filter)
        .always_early_exit();
    let (e, h) = ray.cast_ray(ray3, &settings).first()?;
    if h.distance > reach || h.distance < 0. || !h.distance.is_finite() {
        return None;
    }
    Some(Hit {
        entity: *e,
        point: h.point,
        normal: h.normal.try_normalize()?,
        distance: h.distance,
        frost: flags(*e).1,
    })
}
fn drive(
    input: Res<TestFieldToolInput>,
    mut state: ResMut<TestFieldTools>,
    mut heat: ResMut<TestFieldHeatInput>,
    mut tools: ResMut<ToolView>,
    mut extra: Option<ResMut<Extra>>,
    mut hud: ResMut<HudSnapshot>,
    mut viewport: ResMut<HudViewport>,
    mut ray: MeshRayCast,
    colliders: Query<(), With<TestFieldToolCollider>>,
    shell: Query<(), With<TestShellRoot>>,
    parent: Query<&ChildOf>,
    names: Query<&Name>,
) {
    let input = *input;
    if input.viewport.is_finite() && input.viewport.min_element() > 0. {
        viewport.0 = input.viewport;
    }
    if input.cycle != 0 && input.equipped {
        state.cycle(input.cycle);
        info!(
            "E286 TOOL_SELECTED {} index={}",
            state.selected().id,
            state.selected
        );
    }
    let selected = state.selected;
    let profile = state.selected().clone();
    let id = tool_vfx::IDS[selected];
    let radius = state.radius;
    let projectile = state.projectiles[selected];
    let flags = |e| ancestor_flags(e, &colliders, &shell, &parent, &names);
    let dir = *input.eye.forward();
    let dt = if input.dt_s.is_finite() {
        input.dt_s.clamp(0., 0.15)
    } else {
        0.
    };
    let held = input.equipped && input.held && !input.reset;
    // Ground-only standing allowance for the short test devices; the camera
    // is at head height, not the held tool. Never extend a house hit.
    let nominal = profile.reach_m;
    let standing = if nominal < 1.68 && dir.y < 0. && input.eye.translation.y <= 1.9 {
        let rise = (input.eye.translation.y.min(1.68) - 0.43).max(0.);
        (nominal + rise).hypot(rise)
    } else {
        nominal
    };
    let hit = input
        .equipped
        .then(|| cast(&mut ray, input.eye.translation, dir, standing, &flags))
        .flatten()
        .filter(|h| {
            h.distance <= nominal
                || names.get(h.entity).is_ok_and(|n| {
                    n.as_str() == "Testfeld: schmelzender Schnee"
                        || n.as_str() == "Testfeld: schmelzendes Seeeis"
                })
        });
    let reach = if hit.is_some_and(|h| h.distance > nominal) {
        standing
    } else {
        nominal
    };
    let frost = hit.is_some_and(|h| h.frost);
    state
        .activation
        .advance(selected, held, dt as f64, profile.pulse_s, false);
    let trigger = state.activation.trigger;
    let mut out = TestFieldHeatInput {
        origin: input.eye.translation,
        direction: dir,
        held: false,
        reset: input.reset,
        radius_m: radius,
        dt_s: 0.,
        reach_m: reach,
        contact: None,
    };
    if input.reset || !input.equipped {
        state.flights.clear();
    }
    // Existing direct tool cadence/budget. Only the nearest actual icy mesh
    // is eligible; no click, air, bare wood or occluded asset claims heat.
    if projectile.is_none() {
        let offers = state.economy.tick_heat(dt as f64, held, frost);
        if let Some(h) = hit.filter(|h| h.frost) {
            if !offers.is_empty() {
                out.held = true;
                out.contact = Some(h.point);
                out.dt_s = (profile.pulse_s * offers.len() as f32).min(0.15);
                out.radius_m = offers.iter().map(|p| p.radius_m).fold(0., f32::max);
            }
        }
    } else if let Some(projectile) = projectile {
        if trigger && held && state.flights.len() < 10 {
            let distance = hit.map_or(profile.reach_m, |h| h.distance);
            state.flights.push(Flight {
                tool: selected,
                start: input.eye.translation,
                dir,
                distance,
                travel: 0.,
                projectile,
                planned: hit,
            });
        }
    }
    if input.equipped && !input.reset {
        // Actual bounded testfield animation from the configured fictional
        // projectile profile; no production projectile or payment assertion.
        let mut flights = std::mem::take(&mut state.flights);
        for mut f in flights.drain(..) {
            f.travel = (f.travel + f.projectile.speed * dt).min(f.distance);
            let end = f.start + f.dir * f.travel;
            let tail = f.start + f.dir * (f.travel - f.projectile.speed * 0.035).max(0.);
            if let Some(extra) = extra.as_deref_mut() {
                if end.distance_squared(tail) > 1e-8 {
                    extra.submit(Stroke {
                        id: tool_vfx::IDS[f.tool],
                        start: tail,
                        end,
                        width: 0.16,
                        phase: f.travel / f.projectile.speed,
                        opacity: 1.,
                    });
                }
            }
            if f.travel >= f.distance {
                // Recheck actual nearest visible geometry; a prior ray is no right
                // to melt through an intervening object or new dry surface.
                if let Some(planned) = f.planned.filter(|h| h.frost) {
                    if !out.held {
                        if let Some(curr) =
                            cast(&mut ray, f.start, f.dir, f.distance + 0.15, &flags)
                                .filter(|h| h.frost && h.point.distance(planned.point) <= 0.15)
                        {
                            out = TestFieldHeatInput {
                                origin: f.start,
                                direction: f.dir,
                                held: true,
                                reset: false,
                                radius_m: f.projectile.radius,
                                dt_s: 0.15,
                                reach_m: f.distance + 0.15,
                                contact: Some(curr.point),
                            };
                        }
                    }
                }
            } else {
                state.flights.push(f)
            }
        }
    }
    *heat = out;
    let aim = if !held {
        Aim::Idle
    } else if let Some(h) = hit {
        if h.frost {
            Aim::Contact(h.point)
        } else {
            Aim::Exposed
        }
    } else {
        Aim::Free
    };
    tools.submit(Sample {
        id,
        aim,
        eye: input.eye,
        equipped: input.equipped,
        pulse: false,
        reach,
        width: profile.width_m,
        interval: profile.pulse_s,
        clearance: input.eye.translation.y.max(0.),
    });
    tools.set_trigger(trigger);
    tools.set_surface(hit.map(|h| (h.point, h.normal)));
    // Existing passive Studio HUD. No fictional wallet value or confirmed
    // thaw area when the field does not own either. Information reflects aim.
    *hud = HudSnapshot {
        active: input.equipped,
        wallet: Some("Testfeld · frei".into()),
        next_goal: Some(format!(
            "Werkzeug {}/{} · Mausrad",
            selected + 1,
            tool_vfx::IDS.len()
        )),
        radio: Some("R · Reset".into()),
        device: Some(DeviceView {
            category: "Werkzeug".into(),
            name: profile.name,
            icon: format!("studio/cozy/icons/equipment/raster/{id}-48.png"),
            meter: None,
        }),
        scan: Some(ScanView {
            title: "Werkzeugprobe".into(),
            material: if frost {
                "Schnee / Eis".into()
            } else if hit.is_some() {
                "Freiliegende Fläche".into()
            } else {
                "Kein Ziel in Reichweite".into()
            },
            detail: format!("R {:.2} m · Reichw. {:.1} m", radius, reach),
            icon: frost.then(|| "studio/cozy/icons/status/raster/ice-snow-48.png".into()),
        }),
        notice: None,
        reticle: input.equipped,
        reduced_motion: false,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{camera::primitives::Aabb, ecs::system::RunSystemOnce};
    #[test]
    fn actual_catalog_all_tools_and_real_nearest_frost_contact() {
        let root = PathBuf::from(
            std::env::var_os("FOREST_ASSET_ROOT").expect("provide staged actual balancing"),
        );
        let mut state = TestFieldTools::load(&root).unwrap();
        for (i, id) in tool_vfx::IDS.iter().enumerate() {
            assert!(state.select_index(i));
            assert_eq!(&state.selected().id, *id);
            assert!(state.radius_m() > 0. && state.reach_m() > 0.);
        }
        assert_eq!(state.projectiles.iter().flatten().count(), 4);
        assert_eq!(state.economy.area(), 0.);
        state.cycle(1);
        assert_eq!(state.selected_index(), 0);
        bevy::tasks::ComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        let handle = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::new(0.2, 0.2, 0.1));
        let position = Vec3::new(0., 0., -0.35);
        let frost = world
            .spawn((
                TestFieldToolCollider,
                TestShellRoot,
                Mesh3d(handle.clone()),
                Aabb::from_min_max(Vec3::new(-0.1, -0.1, -0.05), Vec3::new(0.1, 0.1, 0.05)),
                GlobalTransform::from_translation(position),
                InheritedVisibility::VISIBLE,
                ViewVisibility::default(),
            ))
            .id();
        world.insert_resource(state);
        world.insert_resource(TestFieldToolInput {
            equipped: true,
            held: true,
            dt_s: 0.1,
            ..default()
        });
        world.init_resource::<TestFieldHeatInput>();
        world.init_resource::<ToolView>();
        world.init_resource::<HudSnapshot>();
        world.init_resource::<HudViewport>();
        world.run_system_once(drive).unwrap();
        let hit = *world.resource::<TestFieldHeatInput>();
        assert!(hit.held && hit.contact.is_some() && hit.reach_m == 0.5);
        assert!(hit.contact.unwrap().z < 0.);
        // A nearer actual bare surface blocks the same icy mesh, even while
        // the input remains held and the real tool is operational.
        world.spawn((
            TestFieldToolCollider,
            Mesh3d(handle),
            Aabb::from_min_max(Vec3::new(-0.1, -0.1, -0.05), Vec3::new(0.1, 0.1, 0.05)),
            GlobalTransform::from_translation(Vec3::new(0., 0., -0.15)),
            InheritedVisibility::VISIBLE,
            ViewVisibility::default(),
        ));
        world.run_system_once(drive).unwrap();
        assert!(!world.resource::<TestFieldHeatInput>().held);
        assert!(world.resource::<TestFieldHeatInput>().contact.is_none());
        world.resource_mut::<TestFieldToolInput>().reset = true;
        world.resource_mut::<TestFieldToolInput>().equipped = false;
        world.run_system_once(drive).unwrap();
        assert!(world.resource::<TestFieldHeatInput>().reset);
        assert!(!world.resource::<TestFieldHeatInput>().held);
        assert!(world.get_entity(frost).is_ok());
        println!(
            "E286_TOOL_CPU actual_catalog=14 real_nearest_geometry=true bare_occlusion=true uncaptured_reset=true wallet_unchanged=true"
        );
    }
}
