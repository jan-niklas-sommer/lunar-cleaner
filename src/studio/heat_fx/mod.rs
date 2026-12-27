//! E179: confirmed-contact-only local heat art. No game/host/hit/clock ownership.
//! The caller supplies authoritative observations; this module only returns visual samples.
mod sparks;
use bevy::{
    camera::visibility::{NoFrustumCulling, RenderLayers},
    light::{NotShadowCaster, NotShadowReceiver},
    math::DVec3,
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use sparks::Spark;

pub const MAX_OWNERS: usize = 16;
pub const MAX_SPARKS: usize = 256;
pub const MAX_SPARKS_PER_OWNER: usize = 24;
pub const MAX_PARTICLE_BURST: usize = 5;
pub const MAX_LIGHTS: usize = 4;
pub const SHADER: &str = "studio/e179/spark.wesl";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeatMode {
    #[default]
    Off,
    /// Keep a slowly varying, limited glow; no moving particles or dynamic local light.
    Reduced,
    Full,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeatOwner {
    /// Stable source slot, e.g. one player's mounted tool or a machine.
    pub source: u64,
    /// New generation for each mounted device/instance, never reused in an epoch.
    pub device: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactMaterial {
    Metal,
    Ice,
    Stone,
    #[default]
    Other,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparkOwner {
    /// Default: existing E53, E119 or other effect publisher owns this contact.
    #[default]
    Existing,
    /// Explicit exclusive ownership transferred by the game's presentation adapter.
    StudioHeat,
}
/// Absolute world contact plane; normal points *out* of the actual solid.
/// Not a raycast, simulation collision or modified gameplay hit.
#[derive(Clone, Copy, Debug)]
pub struct ContactPlane {
    pub point: DVec3,
    pub normal: Vec3,
}
impl ContactPlane {
    fn valid(self) -> Option<Self> {
        let normal = self.normal.try_normalize()?;
        self.point.is_finite().then_some(Self {
            point: self.point,
            normal,
        })
    }
    fn clearance(self, p: DVec3) -> f64 {
        (p - self.point).dot(self.normal.as_dvec3())
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ConfirmedContact {
    /// Monotonic contact serial per mounted source/generation/epoch.
    pub serial: u64,
    pub surface: ContactMaterial,
    pub spark_owner: SparkOwner,
    pub plane: ContactPlane,
    /// Preferred ejection direction (world space, tangentially projected).
    pub ejection: Vec3,
    /// Local planet up, world space. This is cosmetic ballistic gravity only.
    pub radial_up: Vec3,
    /// Optional additional known geometric plane to prevent sparks crossing ground/bench.
    pub floor: Option<ContactPlane>,
}
#[derive(Clone, Copy, Debug)]
pub struct HeatSource {
    pub owner: HeatOwner,
    /// Already acknowledged serial on mount/resubscribe. Prevent replay of history.
    pub serial_floor: u64,
    /// True authorized hot metal terminal surface, with outward normal.
    /// Omit for nonmetal/unknown surfaces. No guessing from material color.
    pub metal_anchor: Option<ContactPlane>,
    /// Confirmed sustained work/load, normalized 0..1. Zero on release.
    pub load: f32,
    /// Authoritative cooling-strength input 0..1, not a local weather simulation.
    pub cooling: f32,
    /// Latest confirmed actual contact, None when no event was delivered.
    pub contact: Option<ConfirmedContact>,
    /// Shadowless near light is opt-in only at an open, unobstructed exposed surface.
    pub open_light: bool,
}
#[derive(Resource, Clone, Debug)]
pub struct HeatPresentation {
    pub mode: HeatMode,
    pub reduce_flashes: bool,
    pub epoch: u64,
    /// Caller-provided visual seconds delta, max 0.2; no game clock.
    pub visual_dt_s: f32,
    pub render_origin: DVec3,
    pub camera_absolute: DVec3,
    pub camera_right_world: Vec3,
    /// The local camera/world layers selected by the real camera owner.
    pub render_layers: RenderLayers,
    /// Active mount/device list only; at most 16 stable-priority sources.
    pub sources: Vec<HeatSource>,
}
impl Default for HeatPresentation {
    fn default() -> Self {
        Self {
            mode: HeatMode::Off,
            reduce_flashes: false,
            epoch: 0,
            visual_dt_s: 0.,
            render_origin: DVec3::ZERO,
            camera_absolute: DVec3::new(0., 0., 1.),
            camera_right_world: Vec3::X,
            render_layers: RenderLayers::layer(0),
            sources: Vec::new(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatVisualSample {
    pub owner: HeatOwner,
    /// Cosmetic local impulse for an existing semantically authorized E154 hot lip.
    pub heat: f32,
}
impl HeatVisualSample {
    /// Call on the FRESH E154 packed_for(flags) baseline, not a previous E179 tag.
    /// Preserves frost/soot/wet. Does not create a new material or change its class.
    pub fn extend_e154_tag(self, baseline: u32, flags: u8) -> u32 {
        const E154_HOT: u8 = 8;
        if flags & E154_HOT == 0 || !self.heat.is_finite() {
            return baseline;
        }
        let hot =
            (((self.heat.clamp(0., 1.) * 255.).round() as u32).max((baseline >> 8) & 255)) << 8;
        (baseline & !0x0000_ff00) | hot
    }
}
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct HeatFxStats {
    pub owners: usize,
    pub particles: usize,
    pub visible_quads: usize,
    pub local_lights: usize,
    /// Per-frame count of accepted novel E179 metal contacts (not physical hits).
    pub contacts: usize,
    pub spawned: usize,
    pub dropped_budget: usize,
    pub deduplicated: usize,
    pub other_owner_or_material: usize,
    pub max_heat: f32,
}
#[derive(Clone, Copy)]
struct Slot {
    owner: HeatOwner,
    latest: u64,
    heat: f32,
    anchor: Option<ContactPlane>,
    open_light: bool,
}
/// Reusable fixed-capacity CPU side pool. The Bevy adapter uses one shared mesh and
/// four lights, not one entity/material per spark. No network/playback/side effects.
#[derive(Resource)]
pub struct HeatFxState {
    epoch: Option<u64>,
    slots: Vec<Slot>,
    particles: Vec<Spark>,
    stats: HeatFxStats,
}
impl Default for HeatFxState {
    fn default() -> Self {
        Self {
            epoch: None,
            slots: Vec::with_capacity(MAX_OWNERS),
            particles: Vec::with_capacity(MAX_SPARKS),
            stats: HeatFxStats::default(),
        }
    }
}
fn unit(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0., 1.) } else { 0. }
}
impl HeatFxState {
    pub fn stats(&self) -> HeatFxStats {
        self.stats
    }
    pub fn sample(&self, owner: HeatOwner) -> Option<HeatVisualSample> {
        self.slots
            .iter()
            .find(|s| s.owner == owner && s.heat > 0.)
            .map(|s| HeatVisualSample {
                owner,
                heat: s.heat,
            })
    }
    /// Fresh E154 base is restored if the owner changed, was absent, or E179 is OFF.
    pub fn extend_e154_tag(&self, owner: HeatOwner, baseline: u32, flags: u8) -> u32 {
        self.sample(owner)
            .map_or(baseline, |v| v.extend_e154_tag(baseline, flags))
    }
    pub fn advance(&mut self, f: &HeatPresentation) {
        self.stats = HeatFxStats::default();
        let same_epoch = self.epoch == Some(f.epoch);
        if !same_epoch {
            self.slots.clear();
            self.particles.clear();
            self.epoch = Some(f.epoch);
        }
        let dt = if f.visual_dt_s.is_finite() {
            f.visual_dt_s.clamp(0., 0.2)
        } else {
            0.
        };
        // At most one active generation per logical source; first in the explicitly
        // prioritized list wins, including invalid/unknown input (fail closed).
        let candidates = &f.sources[..f.sources.len().min(MAX_OWNERS)];
        let wanted = |owner: HeatOwner| {
            candidates
                .iter()
                .find(|s| s.owner.source == owner.source)
                .is_some_and(|s| s.owner == owner)
        };
        self.slots.retain(|s| wanted(s.owner));
        self.particles.retain(|p| wanted(p.owner));
        let particles_on = f.mode == HeatMode::Full && !f.reduce_flashes;
        if !particles_on {
            self.particles.clear();
        }
        for p in &mut self.particles {
            p.age += dt;
        }
        self.particles.retain(|p| p.alive());
        // Dedupe before any emission, including when OFF or another system owns the spark.
        for (i, input) in candidates.iter().enumerate() {
            if candidates[..i]
                .iter()
                .any(|s| s.owner.source == input.owner.source)
            {
                continue;
            }
            let serial = input.contact.map(|e| e.serial);
            let ix = self
                .slots
                .iter()
                .position(|s| s.owner == input.owner)
                .unwrap_or_else(|| {
                    self.slots.push(Slot {
                        owner: input.owner,
                        latest: if same_epoch {
                            input.serial_floor
                        } else {
                            serial.unwrap_or(0).max(input.serial_floor)
                        },
                        heat: 0.,
                        anchor: None,
                        open_light: false,
                    });
                    self.slots.len() - 1
                });
            let slot = &mut self.slots[ix];
            slot.latest = slot.latest.max(input.serial_floor);
            slot.anchor = input.metal_anchor.and_then(ContactPlane::valid);
            slot.open_light = input.open_light;
            let load = unit(input.load);
            let cool = unit(input.cooling);
            // Fast rise under confirmed load, slower visible decay. Snap to zero after
            // reaching target; no infinite exponential tail. These are art times alone.
            if f.mode == HeatMode::Off || slot.anchor.is_none() {
                slot.heat = 0.;
            } else {
                let cap = if f.reduce_flashes || f.mode == HeatMode::Reduced {
                    0.55
                } else {
                    1.
                };
                let target = (load * (1. - 0.45 * cool)).min(cap);
                // Immediate cap on accessibility switch, smooth monotonic transition otherwise.
                slot.heat = slot.heat.min(cap);
                let rate = if target > slot.heat {
                    2.8
                } else {
                    0.85 + 2.0 * cool
                };
                let step = rate * dt;
                if target > slot.heat {
                    slot.heat = (slot.heat + step).min(target);
                } else {
                    slot.heat = (slot.heat - step).max(target);
                }
            }
            if let Some(event) = input.contact {
                if event.serial <= slot.latest {
                    self.stats.deduplicated += 1;
                    continue;
                }
                slot.latest = event.serial;
                if event.surface != ContactMaterial::Metal
                    || event.spark_owner != SparkOwner::StudioHeat
                {
                    self.stats.other_owner_or_material += 1;
                    continue;
                }
                if !particles_on || load <= 0.03 {
                    continue;
                }
                let requested = (1 + (load * (MAX_PARTICLE_BURST - 1) as f32).round() as usize)
                    .min(MAX_PARTICLE_BURST);
                let owned = self
                    .particles
                    .iter()
                    .filter(|p| p.owner == input.owner)
                    .count();
                let accepted = requested
                    .min(MAX_SPARKS - self.particles.len())
                    .min(MAX_SPARKS_PER_OWNER.saturating_sub(owned));
                let Some(burst) = sparks::Burst::new(input.owner, event, load) else {
                    continue;
                };
                self.stats.contacts += 1;
                self.stats.dropped_budget += requested - accepted;
                for n in 0..accepted {
                    self.particles.push(burst.spark(n));
                    self.stats.spawned += 1;
                }
            }
        }
        self.stats.owners = self.slots.len();
        self.stats.particles = self.particles.len();
        self.stats.max_heat = self.slots.iter().map(|s| s.heat).fold(0., f32::max);
    }
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct SparkMaterial {
    #[uniform(0)]
    params: Vec4,
}
impl Material for SparkMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
}
#[derive(Component)]
struct SparkMesh;
#[derive(Component)]
struct HeatLamp(usize);
#[derive(Resource)]
struct FxArt(Handle<Mesh>);
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub enum HeatFxSet {
    Advance,
    Visual,
}
pub struct StudioHeatPlugin;
impl Plugin for StudioHeatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeatPresentation>()
            .init_resource::<HeatFxState>()
            .init_resource::<HeatFxStats>()
            .add_plugins(MaterialPlugin::<SparkMaterial>::default())
            .add_systems(Startup, setup)
            .add_systems(
                PostUpdate,
                (
                    advance.in_set(HeatFxSet::Advance),
                    redraw.in_set(HeatFxSet::Visual),
                )
                    .chain()
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SparkMaterial>>,
) {
    let mesh = meshes.add(sparks::empty_mesh());
    commands.spawn((
        Name::new("E179 shared directed spark pool"),
        SparkMesh,
        Mesh3d(mesh.clone()),
        MeshMaterial3d(materials.add(SparkMaterial { params: Vec4::ZERO })),
        Transform::default(),
        Visibility::Hidden,
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
        RenderLayers::layer(0),
    ));
    for i in 0..MAX_LIGHTS {
        commands.spawn((
            Name::new("E179 bounded contact warmth"),
            HeatLamp(i),
            Transform::default(),
            PointLight {
                color: Color::srgb(1., 0.46, 0.12),
                intensity: 0.,
                range: 0.85,
                radius: 0.014,
                shadow_maps_enabled: false,
                ..default()
            },
            Visibility::Hidden,
            RenderLayers::layer(0),
        ));
    }
    commands.insert_resource(FxArt(mesh));
}
fn advance(f: Res<HeatPresentation>, mut pool: ResMut<HeatFxState>) {
    pool.advance(&f);
}
fn redraw(
    f: Res<HeatPresentation>,
    mut pool: ResMut<HeatFxState>,
    mut stats: ResMut<HeatFxStats>,
    art: Res<FxArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shape: Single<(&mut Visibility, &mut RenderLayers), (With<SparkMesh>, Without<HeatLamp>)>,
    mut lights: Query<
        (
            &HeatLamp,
            &mut PointLight,
            &mut Transform,
            &mut Visibility,
            &mut RenderLayers,
        ),
        Without<SparkMesh>,
    >,
) {
    if *shape.1 != f.render_layers {
        *shape.1 = f.render_layers.clone();
    }
    let valid_view = f.render_origin.is_finite()
        && f.camera_absolute.is_finite()
        && f.camera_right_world.is_finite();
    let visible = if valid_view && !pool.particles.is_empty() {
        let (mesh, count) = sparks::geometry(&pool.particles, &f);
        if count > 0 {
            if let Some(mut slot) = meshes.get_mut(&art.0) {
                *slot = mesh;
            }
        }
        count
    } else {
        0
    };
    *shape.0 = if visible > 0 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    pool.stats.visible_quads = visible;
    // At most four hottest nearby exposed contacts, stable tie break. No flashes,
    // extra shadow maps, mutation of ambient/key light or unrelated material.
    let mut hot = [None; MAX_OWNERS];
    let mut n = 0;
    if valid_view && f.mode == HeatMode::Full && !f.reduce_flashes {
        for slot in &pool.slots {
            if let Some(anchor) = slot.anchor.filter(|a| {
                slot.open_light && slot.heat > 0.025 && a.point.distance(f.camera_absolute) < 14.
            }) {
                hot[n] = Some((slot.heat, slot.owner, anchor));
                n += 1;
            }
        }
    }
    hot[..n].sort_by(|a, b| {
        let a = a.unwrap();
        let b = b.unwrap();
        b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1))
    });
    let count = n.min(MAX_LIGHTS);
    for (id, mut light, mut t, mut v, mut layers) in &mut lights {
        if *layers != f.render_layers {
            *layers = f.render_layers.clone();
        }
        if let Some((heat, _, a)) = (id.0 < count).then(|| hot[id.0]).flatten() {
            t.translation = (a.point - f.render_origin).as_vec3() + a.normal * 0.055;
            light.intensity = 135. * heat * heat;
            *v = Visibility::Visible;
        } else {
            light.intensity = 0.;
            *v = Visibility::Hidden;
        }
    }
    pool.stats.local_lights = count;
    *stats = pool.stats;
}
#[cfg(test)]
mod tests {
    use super::*;
    fn owner(device: u64) -> HeatOwner {
        HeatOwner { source: 1, device }
    }
    fn source(device: u64, serial: u64) -> HeatSource {
        let a = ContactPlane {
            point: DVec3::ZERO,
            normal: Vec3::Y,
        };
        HeatSource {
            owner: owner(device),
            serial_floor: 0,
            metal_anchor: Some(a),
            load: 1.,
            cooling: 0.,
            contact: Some(ConfirmedContact {
                serial,
                surface: ContactMaterial::Metal,
                spark_owner: SparkOwner::StudioHeat,
                plane: a,
                ejection: Vec3::X,
                radial_up: Vec3::Y,
                floor: Some(a),
            }),
            open_light: true,
        }
    }
    fn frame() -> HeatPresentation {
        HeatPresentation {
            mode: HeatMode::Full,
            visual_dt_s: 0.03,
            sources: vec![source(1, 1)],
            ..default()
        }
    }
    #[test]
    fn replay_duplicate_switch_off_and_epoch_are_neutral() {
        let mut f = frame();
        let mut p = HeatFxState::default();
        p.advance(&f);
        // Initial snapshot does not replay a historical impact.
        assert_eq!(p.stats.spawned, 0);
        f.sources[0].contact.as_mut().unwrap().serial = 2;
        p.advance(&f);
        assert!(p.stats.spawned > 0);
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        f.sources[0].contact.as_mut().unwrap().serial = 1;
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        f.sources[0] = source(2, 2);
        f.sources[0].serial_floor = 2;
        f.sources[0].load = 0.;
        p.advance(&f);
        assert_eq!(p.stats.particles, 0);
        assert!(p.sample(owner(1)).is_none());
        assert!(p.sample(owner(2)).is_none());
        f.mode = HeatMode::Off;
        p.advance(&f);
        assert_eq!(p.stats.max_heat, 0.);
        f.mode = HeatMode::Full;
        f.epoch = 44;
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        f.sources.clear();
        p.advance(&f);
        assert!(p.slots.is_empty());
    }
    #[test]
    fn nonmetal_and_existing_pool_are_not_double_emitted() {
        let mut f = frame();
        let mut p = HeatFxState::default();
        p.advance(&f);
        for (i, m, spark_owner) in [
            (2, ContactMaterial::Ice, SparkOwner::StudioHeat),
            (3, ContactMaterial::Metal, SparkOwner::Existing),
            (4, ContactMaterial::Stone, SparkOwner::StudioHeat),
        ] {
            let e = f.sources[0].contact.as_mut().unwrap();
            e.serial = i;
            e.surface = m;
            e.spark_owner = spark_owner;
            p.advance(&f);
            assert_eq!(p.stats.spawned, 0);
            assert_eq!(p.stats.other_owner_or_material, 1);
        }
    }
    #[test]
    fn duration_and_global_and_per_owner_caps_and_reduced() {
        let mut f = frame();
        let mut p = HeatFxState::default();
        for serial in 1..1200 {
            f.sources = (0..MAX_OWNERS + 3)
                .map(|id| {
                    let mut s = source(1, serial);
                    s.owner.source = id as u64;
                    s
                })
                .collect();
            p.advance(&f);
            assert!(p.stats.particles <= MAX_SPARKS);
            assert!(p.slots.len() <= MAX_OWNERS);
            assert!(p.slots.iter().all(
                |s| p.particles.iter().filter(|q| q.owner == s.owner).count()
                    <= MAX_SPARKS_PER_OWNER
            ));
        }
        assert!(p.stats.max_heat > 0.95);
        f.mode = HeatMode::Reduced;
        p.advance(&f);
        assert_eq!(p.stats.particles, 0);
        assert!(p.stats.max_heat <= 0.55);
        f.sources.iter_mut().for_each(|s| {
            s.load = 0.;
            s.cooling = 1.;
            s.contact = None
        });
        for _ in 0..40 {
            p.advance(&f);
        }
        assert_eq!(p.stats.max_heat, 0.);
        f.mode = HeatMode::Off;
        p.advance(&f);
        assert_eq!(p.stats.particles, 0);
    }
    #[test]
    fn e154_preserves_non_heat_bytes_and_unknown_surfaces() {
        let s = HeatVisualSample {
            owner: owner(1),
            heat: 0.8,
        };
        let tag = 0x5f_21_10_a4;
        assert_eq!(s.extend_e154_tag(tag, 3), tag);
        assert_eq!(s.extend_e154_tag(tag, 8), 0x5f_21_cc_a4);
        assert_eq!(s.extend_e154_tag(0xff_11_ff_03, 8), 0xff_11_ff_03);
        assert_eq!(
            HeatFxState::default().extend_e154_tag(owner(1), tag, 8),
            tag
        );
    }
    #[test]
    fn disabled_consumes_contact_and_resubscribe_floor_prevents_replay() {
        let mut f = frame();
        let mut p = HeatFxState::default();
        p.advance(&f);
        f.mode = HeatMode::Off;
        f.sources[0].contact.as_mut().unwrap().serial = 2;
        p.advance(&f);
        f.mode = HeatMode::Full;
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        f.sources.clear();
        p.advance(&f);
        f.sources.push(source(1, 2));
        f.sources[0].serial_floor = 2;
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        f.sources[0].contact.as_mut().unwrap().serial = 3;
        p.advance(&f);
        assert!(p.stats.spawned > 0);
        f.reduce_flashes = true;
        p.advance(&f);
        assert_eq!(p.stats.particles, 0);
        assert!(p.stats.max_heat <= 0.55);
    }
    #[test]
    fn invalid_inputs_do_not_spawn() {
        let mut f = frame();
        let mut p = HeatFxState::default();
        p.advance(&f);
        f.sources[0].metal_anchor = Some(ContactPlane {
            point: DVec3::ZERO,
            normal: Vec3::ZERO,
        });
        f.sources[0].contact.as_mut().unwrap().serial = 2;
        f.sources[0].contact.as_mut().unwrap().plane.normal = Vec3::splat(f32::NAN);
        p.advance(&f);
        assert_eq!(p.stats.spawned, 0);
        assert_eq!(p.stats.max_heat, 0.);
    }
}
