//! E177 independent first-person cosmetic feedback. No raycasts, input, gameplay,
//! heat, damage, movement, camera-controller or networking systems.
use bevy::{
    camera::visibility::NoFrustumCulling, light::NotShadowCaster, math::DVec3, prelude::*,
    window::PrimaryWindow,
};
pub const MAX_RESIDUE: usize = 6;
const MAX_PENDING: usize = 12;
/// The existing BreathPlugin owns mouth-to-contact puffs for 0.6 s plus 0.11 s stagger.
/// Residue starts at the confirmed END point only, AFTER this interval.
pub const PRIMARY_BREATH_S: f32 = 0.72;
pub const RESIDUE_LIFE_S: f32 = 0.65;
pub const KICK_MAX_RAD: f32 = 0.014; // 0.8 degree roll-only visual response.
const KICK_S: f32 = 0.30;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewContext {
    #[default]
    Menu,
    OnFoot,
    Vehicle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmedKind {
    Breath,
    Burner,
    NearbyExplosion,
}
#[derive(Clone, Copy, Debug)]
pub struct ConfirmedPresentation {
    pub epoch: u64,
    pub sequence: u64,
    pub kind: ConfirmedKind,
    /// Already-confirmed contact, relative to the render origin in effect at submit().
    pub contact: Vec3,
    /// Radial surface up from the authoritative contact, not camera aim.
    pub radial_up: Vec3,
    /// Local 0..1 presentation strength chosen from confirmed event.
    pub strength: f32,
    /// Distance from confirmed event to the local viewer in metres.
    pub viewer_distance_m: f32,
}
#[derive(Resource, Default)]
pub struct VisorInput {
    epoch: Option<u64>,
    last: Option<u64>,
    context: ViewContext,
    view: Option<Vec3>,
    render_origin: DVec3,
    pending: Vec<(ConfirmedPresentation, DVec3)>,
    reset_generation: u64,
}
impl VisorInput {
    /// On round join/reconnect, seed from current authoritative receipt;
    /// never replay previously observed visual feedback.
    pub fn reset_epoch(&mut self, epoch: u64, current_sequence: Option<u64>) {
        // A feed can disappear and reattach without starting a new round. The
        // locally consumed high-water mark must not roll back in that case.
        self.last = if self.epoch == Some(epoch) {
            self.last.max(current_sequence)
        } else {
            current_sequence
        };
        self.epoch = Some(epoch);
        self.pending.clear();
        self.reset_generation = self.reset_generation.wrapping_add(1);
    }
    pub fn context(&mut self, next: ViewContext) {
        if next != self.context {
            self.context = next;
            self.pending.clear();
            self.reset_generation = self.reset_generation.wrapping_add(1);
        }
    }
    /// Use for a fixed origin or to detach the camera. For a moving origin use viewer_in_frame.
    pub fn viewer(&mut self, pos: Option<Vec3>) {
        self.view = pos.filter(|p| p.is_finite());
    }
    /// Atomically supply the local camera and the absolute f64 origin that owns
    /// that pose. Call before submit() even on the first frame across a shift.
    /// No new event, epoch transition, effect timer restart or aim modification.
    pub fn viewer_in_frame(&mut self, local_eye: Vec3, render_origin: DVec3) {
        if local_eye.is_finite() && render_origin.is_finite() {
            self.render_origin = render_origin;
            self.viewer(Some(local_eye));
        } else {
            self.viewer(None);
        }
    }
    /// Offer a confirmed event once, in the same frame as the supplied viewer.
    pub fn submit(&mut self, e: ConfirmedPresentation) -> bool {
        if self.epoch != Some(e.epoch)
            || self.last.is_some_and(|s| e.sequence <= s)
            || !e.contact.is_finite()
            || !e.radial_up.is_finite()
            || e.radial_up.length_squared() < 0.0001
            || !e.strength.is_finite()
            || !(0.0..=1.0).contains(&e.strength)
            || !e.viewer_distance_m.is_finite()
            || e.viewer_distance_m < 0.
        {
            return false;
        }
        self.last = Some(e.sequence);
        if self.context != ViewContext::OnFoot || self.pending.len() >= MAX_PENDING {
            return false;
        }
        self.pending.push((e, self.render_origin));
        true
    }
}
/// Accessibility settings are independent. If the HUD occupies NE, supply
/// frost_corner=false; the thin outer edge(s) are unaffected.
#[derive(Resource, Clone, Copy, Debug)]
pub struct VisorSettings {
    pub frost: bool,
    pub camera_reaction: bool,
    pub residue: bool,
    pub reduced_motion: bool,
    pub frost_corner: bool,
}
impl Default for VisorSettings {
    fn default() -> Self {
        Self {
            frost: true,
            camera_reaction: true,
            residue: true,
            reduced_motion: false,
            frost_corner: true,
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Residue {
    age: f32,
    delay: f32,
    contact: Vec3,
    origin: DVec3,
    up: Vec3,
    tangent: Vec3,
    strength: f32,
    phase: f32,
}
impl Default for Residue {
    fn default() -> Self {
        Self {
            age: 10.,
            delay: 0.,
            contact: Vec3::ZERO,
            origin: DVec3::ZERO,
            up: Vec3::Y,
            tangent: Vec3::X,
            strength: 0.,
            phase: 0.,
        }
    }
}
/// Subtract the f64 origins before adding the small local position: this also
/// retains local detail when both origins are identical and very far from zero.
fn in_frame(local: Vec3, sampled_origin: DVec3, current_origin: DVec3) -> Option<Vec3> {
    let point = ((sampled_origin - current_origin) + local.as_dvec3()).as_vec3();
    point.is_finite().then_some(point)
}
impl Residue {
    fn alive(self) -> bool {
        self.age < self.delay + RESIDUE_LIFE_S
    }
    fn pose(self, reduced: bool, current_origin: DVec3) -> Option<(Vec3, f32, f32)> {
        if !self.alive() || self.age < self.delay {
            return None;
        }
        let t = ((self.age - self.delay) / RESIDUE_LIFE_S).clamp(0., 1.);
        let fade = (t * 8.).min(1.) * (1. - t).powf(1.7);
        let drift = if reduced { 0.12 } else { 1. };
        let pos = in_frame(self.contact, self.origin, current_origin)?
            + self.up * (0.035 + (0.075 + 0.07 * self.phase) * t * drift)
            + self.tangent * ((0.03 + 0.055 * t) * self.phase * drift);
        let size = (0.105 + 0.075 * t) * (0.8 + 0.3 * self.strength);
        let alpha = self.strength * (if reduced { 0.18 } else { 0.46 }) * fade;
        Some((pos, size, alpha))
    }
}
#[derive(Resource, Default)]
struct Feedback {
    epoch_generation: u64,
    context: ViewContext,
    target: f32,
    frost: f32,
    kick_age: f32,
    kick_power: f32,
    kick_sign: f32,
    residue: [Residue; MAX_RESIDUE],
    cursor: usize,
}
/// Measured presentation output. The controller must keep its aim pose untouched.
/// The example demonstrates using only a separate render-camera copy.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct VisorFrame {
    pub frost_alpha: f32,
    pub roll_rad: f32,
    pub visible_residue: usize,
    pub queued_residue: usize,
}
impl VisorFrame {
    pub fn render_copy(self, authoritative: Transform) -> Transform {
        // Pure optical-axis roll: forward vector and position are identical.
        Transform {
            rotation: authoritative.rotation * Quat::from_rotation_z(self.roll_rad),
            ..authoritative
        }
    }
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VisorSystems {
    Advance,
    Draw,
}
pub struct VisorPlugin;
impl Plugin for VisorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VisorInput>()
            .init_resource::<VisorSettings>()
            .init_resource::<VisorFrame>()
            .init_resource::<Feedback>()
            .add_systems(Startup, setup)
            .configure_sets(Update, (VisorSystems::Advance, VisorSystems::Draw).chain())
            .add_systems(Update, advance.in_set(VisorSystems::Advance))
            .add_systems(Update, render_feedback.in_set(VisorSystems::Draw));
    }
}
fn evolve(
    dt: f32,
    s: &VisorSettings,
    input: &mut VisorInput,
    states: &mut Feedback,
    frame: &mut VisorFrame,
) {
    let dt = if dt.is_finite() {
        dt.clamp(0., 0.12)
    } else {
        0.
    };
    if states.epoch_generation != input.reset_generation {
        // Leaving the visor drains visible residue and frost quickly. Re-entering,
        // reconnecting or origin reset cannot resurrect an old breath/explosion.
        if input.context == ViewContext::OnFoot {
            states.residue = [Residue::default(); MAX_RESIDUE];
            states.frost = 0.;
            states.target = 0.;
        } else {
            states.target = 0.;
            for p in &mut states.residue {
                if p.age < p.delay {
                    p.age = p.delay + RESIDUE_LIFE_S;
                } else {
                    p.age = p.age.max(p.delay + RESIDUE_LIFE_S * 0.68);
                }
            }
        }
        states.kick_power = 0.;
        states.kick_age = KICK_S;
        states.context = input.context;
        states.epoch_generation = input.reset_generation;
    }
    for (e, sampled_origin) in input.pending.drain(..) {
        let v = e.strength;
        match e.kind {
            ConfirmedKind::Breath => {
                if s.frost {
                    states.target = (states.target + v * 0.46).min(1.);
                }
                if s.residue
                    && let (Some(eye), Some(contact)) = (
                        input.view,
                        in_frame(e.contact, sampled_origin, input.render_origin),
                    )
                {
                    let count = if s.reduced_motion { 1 } else { 3 };
                    let up = e.radial_up.normalize();
                    let tangent = up
                        .cross(if up.dot(Vec3::X).abs() < 0.85 {
                            Vec3::X
                        } else {
                            Vec3::Z
                        })
                        .normalize();
                    for i in 0..count {
                        let phase = match i {
                            0 => -0.7,
                            1 => 0.75,
                            _ => 0.13,
                        };
                        states.residue[states.cursor] = Residue {
                            age: 0.,
                            delay: PRIMARY_BREATH_S + i as f32 * 0.035,
                            contact: contact + (eye - contact).normalize_or_zero() * 0.055,
                            origin: input.render_origin,
                            up,
                            tangent,
                            strength: v,
                            phase,
                        };
                        states.cursor = (states.cursor + 1) % MAX_RESIDUE;
                    }
                }
            }
            // Heat drives condensation away; no secondary ray, flame, heat or spark.
            ConfirmedKind::Burner => {
                states.target = (states.target - v * 0.78).max(0.);
            }
            ConfirmedKind::NearbyExplosion => {
                // Only a nearby confirmed large event, never button input nor remote hit.
                if s.camera_reaction && !s.reduced_motion && e.viewer_distance_m <= 4. && v >= 0.4 {
                    let power = v * (1. - e.viewer_distance_m / 5.);
                    states.kick_power = power.min(1.);
                    states.kick_age = 0.;
                    states.kick_sign = if e.sequence % 2 == 0 { 1. } else { -1. };
                }
            }
        }
    }
    let walking = input.context == ViewContext::OnFoot;
    states.target = (states.target - dt * if walking { 0.16 } else { 5. }).max(0.);
    if s.frost {
        states.frost +=
            (states.target - states.frost) * (1. - (-dt * if walking { 6.5 } else { 16. }).exp());
    } else {
        states.frost = 0.;
        states.target = 0.;
    }
    if states.frost < 0.003 {
        states.frost = 0.;
    }
    states.kick_age = (states.kick_age + dt).min(KICK_S);
    if !s.camera_reaction || s.reduced_motion || !walking {
        states.kick_power = 0.;
    }
    let k = states.kick_age / KICK_S;
    let roll = if k < 1. {
        states.kick_sign
            * KICK_MAX_RAD
            * states.kick_power
            * (k * std::f32::consts::TAU * 1.35).sin()
            * (1. - k).powf(2.)
    } else {
        0.
    };
    let mut visible = 0;
    let mut queued = 0;
    for p in &mut states.residue {
        if !s.residue {
            p.age = 10.;
            continue;
        }
        p.age = (p.age + dt * if walking { 1. } else { 2.5 }).min(10.);
        if p.alive() {
            queued += 1;
            if p.pose(s.reduced_motion, input.render_origin).is_some() {
                visible += 1;
            }
        }
    }
    *frame = VisorFrame {
        frost_alpha: states.frost * if s.reduced_motion { 0.55 } else { 0.90 },
        roll_rad: roll,
        visible_residue: visible,
        queued_residue: queued,
    };
}
fn advance(
    time: Res<Time<Real>>,
    s: Res<VisorSettings>,
    mut input: ResMut<VisorInput>,
    mut state: ResMut<Feedback>,
    mut frame: ResMut<VisorFrame>,
) {
    evolve(time.delta_secs(), &s, &mut input, &mut state, &mut frame);
}
/// Absolute anchor of a Studio-owned, unparented terminal-residue render root.
/// When production recenters in PostUpdate, the E191 adapter must mirror this
/// to the existing WorldOriginPlugin's AbsolutePosition after VisorSystems::Draw
/// in Update. This covers the *same* displayed frame as the recenter, before
/// Transform propagation. Hidden / transparent warmup roots are not contacts.
#[derive(Component, Default, Clone, Copy, Debug, PartialEq)]
pub struct VisorWorldAnchor(pub DVec3);

#[derive(Component)]
struct MistSlot(usize);
#[derive(Component, Clone, Copy)]
enum FrostPart {
    Corner,
    Right,
    Left,
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let tex = server.load("studio/e177/steam.png");
    let mesh = meshes.add(Rectangle::new(1., 1.));
    for i in 0..MAX_RESIDUE {
        let mat = mats.add(StandardMaterial {
            base_color: Color::NONE,
            base_color_texture: Some(tex.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        let mut entity = commands.spawn((
            Name::new("E177 terminal residue"),
            MistSlot(i),
            VisorWorldAnchor::default(),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
        // One fully transparent slot primes the native alpha-mesh pipeline
        // before any real residue (cold first use); all six remain bounded.
        if i == 0 {
            entity.insert(NoFrustumCulling);
        }
    }
    let edge = server.load("studio/e177/frost_edge.png");
    let corner = server.load("studio/e177/frost_corner_ne.png");
    for part in [FrostPart::Corner, FrostPart::Right, FrostPart::Left] {
        let image = match part {
            FrostPart::Corner => ImageNode::new(corner.clone()),
            FrostPart::Right => ImageNode::new(edge.clone()),
            FrostPart::Left => {
                let mut n = ImageNode::new(edge.clone());
                n.flip_x = true;
                n
            }
        };
        commands.spawn((
            Name::new("E177 visor frost"),
            part,
            ImageNode {
                color: Color::NONE,
                ..image
            },
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                ..default()
            },
            GlobalZIndex(-50),
            Pickable::IGNORE,
        ));
    }
}
fn render_feedback(
    s: Res<VisorSettings>,
    input: Res<VisorInput>,
    state: Res<Feedback>,
    frame: Res<VisorFrame>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut frost: Query<(&FrostPart, &mut Node, &mut ImageNode)>,
    mut mist: Query<(
        &MistSlot,
        &mut VisorWorldAnchor,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    mut warm_frames: Local<u32>,
) {
    if let Ok(w) = window.single() {
        let h = w.height();
        for (part, mut node, mut img) in &mut frost {
            let visible = s.frost
                && frame.frost_alpha > 0.003
                && (!matches!(part, FrostPart::Corner) || s.frost_corner);
            let display = if visible {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
            if !visible {
                continue;
            }
            let alpha = match part {
                FrostPart::Corner => frame.frost_alpha,
                FrostPart::Right => frame.frost_alpha * 0.78,
                FrostPart::Left => frame.frost_alpha * 0.75,
            };
            let color = Color::WHITE.with_alpha(alpha);
            if img.color != color {
                img.color = color;
            }
            let (l, r, t, width, height) = match part {
                FrostPart::Corner => (
                    Val::Auto,
                    px(0),
                    px(0),
                    px((h * 0.36).clamp(130., 340.)),
                    px((h * 0.36).clamp(130., 340.)),
                ),
                FrostPart::Right => (
                    Val::Auto,
                    px(0),
                    percent(24),
                    px((h * 0.06).clamp(18., 54.)),
                    percent(34),
                ),
                FrostPart::Left => (px(0), Val::Auto, percent(17), px(11), percent(65)),
            };
            if (node.left, node.right, node.top, node.width, node.height)
                != (l, r, t, width, height)
            {
                node.left = l;
                node.right = r;
                node.top = t;
                node.width = width;
                node.height = height;
            }
        }
    }
    for (slot, mut anchor, mut tr, mut vis, mat) in &mut mist {
        let pose = state.residue[slot.0].pose(s.reduced_motion, input.render_origin);
        let Some((pos, size, alpha)) = pose.filter(|_| input.view.is_some()) else {
            // Keep a single tiny, alpha-zero out-of-view draw queued during initial
            // asset/pipeline warmup. No visible residue and no camera/aim dependence.
            let ready = mats
                .get(&mat.0)
                .and_then(|m| m.base_color_texture.as_ref())
                .is_some_and(|h| server.is_loaded_with_dependencies(h.id()));
            if slot.0 == 0 && s.residue && *warm_frames < 120 && ready {
                *warm_frames += 1;
                *vis = Visibility::Visible;
                tr.translation = input.view.unwrap_or(Vec3::ZERO) + Vec3::new(0., -50., 0.);
                anchor.set_if_neq(VisorWorldAnchor(
                    input.render_origin + tr.translation.as_dvec3(),
                ));
                tr.scale = Vec3::splat(0.01);
                if let Some(mut m) = mats.get_mut(&mat.0) {
                    if m.base_color != Color::NONE {
                        m.base_color = Color::NONE;
                    }
                }
            } else if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        };
        let eye = input.view.unwrap();
        let dir = (eye - pos).normalize_or_zero();
        if dir.length_squared() < 0.5 {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Visible;
        tr.translation = pos;
        anchor.set_if_neq(VisorWorldAnchor(input.render_origin + pos.as_dvec3()));
        tr.rotation = Quat::from_rotation_arc(Vec3::Z, dir);
        tr.scale = Vec3::new(size * 1.4, size, 1.);
        if let Some(mut m) = mats.get_mut(&mat.0) {
            m.base_color = Color::WHITE.with_alpha(alpha);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn e(k: ConfirmedKind, seq: u64) -> ConfirmedPresentation {
        ConfirmedPresentation {
            epoch: 3,
            sequence: seq,
            kind: k,
            contact: Vec3::new(0., 0., -1.),
            radial_up: Vec3::Y,
            strength: 1.,
            viewer_distance_m: 1.,
        }
    }
    fn fixture() -> (VisorInput, Feedback, VisorFrame, VisorSettings) {
        let mut i = VisorInput::default();
        i.context(ViewContext::OnFoot);
        i.reset_epoch(3, Some(0));
        i.viewer(Some(Vec3::Y));
        (
            i,
            Feedback::default(),
            VisorFrame::default(),
            VisorSettings::default(),
        )
    }
    fn advance_n(
        n: usize,
        i: &mut VisorInput,
        f: &mut Feedback,
        v: &mut VisorFrame,
        s: &VisorSettings,
    ) {
        for _ in 0..n {
            evolve(1. / 60., s, i, f, v);
        }
    }
    #[test]
    fn active_and_delayed_contacts_keep_absolute_anchor_and_age_across_rebases() {
        let (mut i, mut f, mut v, s) = fixture();
        let base = DVec3::new(1_850_000., -310_000., 4_125_000.);
        let jump = DVec3::new(1008.5, 23.75, -114.25);
        let eye = Vec3::new(1008.5, 24.75, -114.25);
        let mut old = e(ConfirmedKind::Breath, 1);
        old.contact = eye + Vec3::NEG_Z;
        i.viewer_in_frame(eye, base);
        assert!(i.submit(old));
        // The event is queued in the OLD frame. Consume it only after the shift.
        i.viewer_in_frame(eye - jump.as_vec3(), base + jump);
        evolve(0., &s, &mut i, &mut f, &mut v);
        let expected = old.contact + Vec3::Z * 0.055;
        assert!(
            ((f.residue[0].origin - base) + f.residue[0].contact.as_dvec3() - expected.as_dvec3())
                .length()
                < 0.0001
        );
        assert_eq!(v.queued_residue, 3);
        assert_eq!(v.visible_residue, 0);
        advance_n(49, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.visible_residue, 3);
        let previous = f.residue[0].pose(false, base + jump).unwrap();
        let age = f.residue[0].age;
        let next = base + jump + DVec3::new(-590., 50., 935.);
        i.viewer_in_frame((base - next + eye.as_dvec3()).as_vec3(), next);
        assert!(!i.submit(old)); // same confirmation even if resampled after a shift
        evolve(0., &s, &mut i, &mut f, &mut v);
        let after = f.residue[0].pose(false, next).unwrap();
        assert!(
            ((next - (base + jump)) + after.0.as_dvec3() - previous.0.as_dvec3()).length() < 0.0001
        );
        assert_eq!(
            (after.1, after.2, f.residue[0].age),
            (previous.1, previous.2, age)
        );
        assert_eq!(v.visible_residue, 3);
        assert!(i.submit(e(ConfirmedKind::Breath, 2)));
        evolve(0., &s, &mut i, &mut f, &mut v);
        assert_eq!((v.visible_residue, v.queued_residue), (3, 6));
    }
    #[test]
    fn no_second_ray_or_duplicate() {
        let (mut i, mut f, mut v, s) = fixture();
        assert!(i.submit(e(ConfirmedKind::Breath, 1)));
        assert!(!i.submit(e(ConfirmedKind::Breath, 1)));
        advance_n(34, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.visible_residue, 0);
        advance_n(10, &mut i, &mut f, &mut v, &s);
        assert!(v.visible_residue > 0 && v.visible_residue <= 3);
        advance_n(70, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.visible_residue, 0);
    }
    #[test]
    fn isolated_camera_roll_preserves_aim() {
        let (mut i, mut f, mut v, s) = fixture();
        assert!(i.submit(e(ConfirmedKind::NearbyExplosion, 2)));
        advance_n(4, &mut i, &mut f, &mut v, &s);
        assert!(v.roll_rad.abs() > 0.001 && v.roll_rad.abs() < KICK_MAX_RAD);
        let original = Transform::from_xyz(3., 4., 5.).with_rotation(Quat::from_euler(
            EulerRot::XYZ,
            0.2,
            0.6,
            0.4,
        ));
        let render = v.render_copy(original);
        assert_eq!(render.translation, original.translation);
        assert!((render.rotation * Vec3::NEG_Z - original.rotation * Vec3::NEG_Z).length() < 1e-6);
        advance_n(24, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.roll_rad, 0.);
    }
    #[test]
    fn options_and_context_fade() {
        let (mut i, mut f, mut v, mut s) = fixture();
        i.submit(e(ConfirmedKind::Breath, 1));
        advance_n(18, &mut i, &mut f, &mut v, &s);
        assert!(v.frost_alpha > 0.);
        s.camera_reaction = false;
        i.submit(e(ConfirmedKind::NearbyExplosion, 2));
        advance_n(4, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.roll_rad, 0.);
        assert!(v.frost_alpha > 0.);
        s.camera_reaction = true;
        s.frost = false;
        i.submit(e(ConfirmedKind::NearbyExplosion, 3));
        advance_n(4, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.frost_alpha, 0.);
        assert!(v.roll_rad.abs() > 0.);
        s.frost = true;
        i.submit(e(ConfirmedKind::Breath, 4));
        advance_n(20, &mut i, &mut f, &mut v, &s);
        i.context(ViewContext::Vehicle);
        assert!(!i.submit(e(ConfirmedKind::Breath, 5)));
        advance_n(35, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.queued_residue, 0);
        assert_eq!(v.roll_rad, 0.);
        assert_eq!(v.frost_alpha, 0.);
        i.context(ViewContext::OnFoot);
        advance_n(1, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.queued_residue, 0);
        assert!(!i.submit(e(ConfirmedKind::Breath, 5)));
    }
    #[test]
    fn burner_and_reduced_motion() {
        let (mut i, mut f, mut v, mut s) = fixture();
        i.submit(e(ConfirmedKind::Breath, 1));
        advance_n(30, &mut i, &mut f, &mut v, &s);
        let frosty = v.frost_alpha;
        assert!(frosty > 0.);
        i.submit(e(ConfirmedKind::Burner, 2));
        advance_n(30, &mut i, &mut f, &mut v, &s);
        assert!(v.frost_alpha < frosty * 0.1);
        s.reduced_motion = true;
        i.submit(e(ConfirmedKind::NearbyExplosion, 3));
        advance_n(4, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.roll_rad, 0.);
        let mut far = e(ConfirmedKind::NearbyExplosion, 4);
        far.viewer_distance_m = 8.;
        s.reduced_motion = false;
        i.submit(far);
        advance_n(4, &mut i, &mut f, &mut v, &s);
        assert_eq!(v.roll_rad, 0.);
    }
}
