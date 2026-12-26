//! Glutchen: local, decorative heater companion.
//! All actions and tutorial instructions stay with existing native UI.
use crate::{
    input::{HudLines, InputMode},
    planet::ice::IceWorld,
    preferences::Preferences,
    session::{GameState, SnapshotEpoch},
};
use bevy::{
    image::{TextureAtlas, TextureAtlasLayout},
    prelude::*,
};

const ATLAS: &str = "ui/svg/heater/raster/heater-atlas.png";
const FRAMES: usize = 16;
const FPS: f32 = 12.;
const SIZE: u32 = 192;
const CHEER_SECS: f32 = 3.8;
const STARTLE_SECS: f32 = 2.2;

/// Indices match the exported atlas manifest (one 16-frame bank per pose).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mood {
    Shiver = 0,
    Explain = 1,
    Cheer = 2,
    Startle = 3,
    Sleep = 4,
}
impl Mood {
    fn index(self, time: f32, reduced_motion: bool) -> usize {
        let local = if reduced_motion {
            0
        } else {
            (time * FPS) as usize % FRAMES
        };
        self as usize * FRAMES + local
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Component)]
pub enum Placement {
    Home,
    Pause,
    Hint,
    Event,
}

#[derive(Component, Default)]
struct Animator {
    mood: Option<Mood>,
    elapsed: f32,
}

#[derive(Resource)]
struct HeaterAtlas {
    texture: Handle<Image>,
    layout: Handle<TextureAtlasLayout>,
}

#[derive(Resource, Default)]
struct HeaterMemory {
    epoch: Option<u64>,
    last_completed: u32,
    seen_first: bool,
    cheer: f32,
    startle: f32,
}
impl HeaterMemory {
    /// Baseline a loaded/resynchronized round. A snapshot is not a new
    /// completion; no celebratory replay for guests or reopened saves.
    fn observe(&mut self, epoch: u64, completed: u32, dt: f32) {
        if self.epoch != Some(epoch) {
            *self = Self {
                epoch: Some(epoch),
                last_completed: completed,
                seen_first: completed > 0,
                ..default()
            };
            return;
        }
        self.cheer = (self.cheer - dt).max(0.);
        self.startle = (self.startle - dt).max(0.);
        if !self.seen_first && self.last_completed == 0 && completed > 0 {
            self.seen_first = true;
            self.cheer = CHEER_SECS;
        }
        self.last_completed = completed;
    }
    fn event(&self) -> Option<Mood> {
        if self.startle > 0. {
            Some(Mood::Startle)
        } else if self.cheer > 0. {
            Some(Mood::Cheer)
        } else {
            None
        }
    }
}

/// Future hook for Mini-Sun: only emit after confirmed ignition.
/// Kept separate from gameplay and not replicated by E149.
#[derive(Message, Clone, Copy, Debug)]
pub enum HeaterCue {
    MiniSunIgnited,
}

pub struct HeaterPlugin;
impl Plugin for HeaterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeaterMemory>()
            .add_message::<HeaterCue>()
            .add_systems(Startup, load_atlas)
            .add_systems(OnEnter(GameState::Playing), spawn_event_slot)
            .add_systems(OnExit(GameState::Playing), clear_memory)
            .add_systems(Update, (update_memory, update_slots).chain());

        // The normal player never injects synthetic progress. The explicit
        // existing screenshot harness may request one isolated authoritative
        // developer thaw hit to demonstrate the first-completion transition.
        if std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
            && matches!(
                std::env::var("EISPLANET_REVIEW_CASE").as_deref(),
                Ok("heater:first-field"
                    | "heater:startle"
                    | "heater:settings"
                    | "heater:settings-off")
            )
        {
            app.init_resource::<review::Witness>()
                .add_systems(
                    FixedUpdate,
                    review::first_field.in_set(crate::session::SimSet::Tools),
                )
                .add_systems(Update, (review::advance, review::send_startle).chain())
                .add_systems(
                    PreUpdate,
                    review::keyboard_options.before(bevy::input::InputSystems),
                );
        }
    }
}

fn load_atlas(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
) {
    let layout =
        TextureAtlasLayout::from_grid(UVec2::splat(SIZE), 8, 10, Some(UVec2::splat(2)), None);
    debug_assert_eq!(layout.size, UVec2::new(1550, 1938));
    debug_assert_eq!(layout.len(), 5 * FRAMES);
    commands.insert_resource(HeaterAtlas {
        texture: assets.load(ATLAS),
        layout: layouts.add(layout),
    });
}

fn clear_memory(mut memory: ResMut<HeaterMemory>) {
    *memory = default();
}

/// Placed by the actual menu/HUD shell; no hitbox, no focus and no keyboard path.
pub fn slot(placement: Placement, logical_px: f32) -> impl Bundle {
    (
        Name::new(match placement {
            Placement::Home => "Glutchen: Stationskopf",
            Placement::Pause => "Glutchen: Ruhe in Spielpause",
            Placement::Hint => "Glutchen: Einstiegshilfe",
            Placement::Event => "Glutchen: Ereignisreaktion",
        }),
        placement,
        Animator::default(),
        Node {
            width: px(logical_px),
            height: px(logical_px),
            min_width: px(logical_px),
            flex_shrink: 0.,
            display: Display::None,
            ..default()
        },
        ImageNode::default(),
        Pickable::IGNORE,
    )
}

fn spawn_event_slot(mut commands: Commands) {
    // Separate short feedback in the otherwise empty upper-right HUD corner.
    // Does not hide/replace the existing completion banner or tutorial.
    commands
        .spawn((
            Name::new("Glutchen: Ereignisse"),
            Node {
                position_type: PositionType::Absolute,
                top: px(14.),
                right: px(22.),
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(-1),
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|root| {
            root.spawn(slot(Placement::Hint, 90.));
            root.spawn(slot(Placement::Event, 122.));
        });
}

fn update_memory(
    game: Res<State<GameState>>,
    epoch: Res<SnapshotEpoch>,
    ice: Option<Res<IceWorld>>,
    time: Res<Time<Real>>,
    mut memory: ResMut<HeaterMemory>,
    mut cues: MessageReader<HeaterCue>,
) {
    let startle = cues
        .read()
        .any(|cue| matches!(cue, HeaterCue::MiniSunIgnited));
    if *game.get() != GameState::Playing {
        *memory = default();
        return;
    }
    if let Some(ice) = ice {
        let before = memory.seen_first;
        memory.observe(epoch.0, ice.completed_count(), time.delta_secs());
        if !before
            && memory.cheer == CHEER_SECS
            && std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
        {
            info!(
                "E149_FIRST_FIELD: authoritative completed_count={} epoch={}",
                ice.completed_count(),
                epoch.0
            );
        }
        if startle {
            memory.startle = STARTLE_SECS;
        }
    }
}

fn desired(
    placement: Placement,
    game: GameState,
    mode: InputMode,
    enabled: bool,
    hints: bool,
    memory: &HeaterMemory,
) -> Option<Mood> {
    if !enabled {
        return None;
    }
    match placement {
        Placement::Home if game == GameState::Menu => Some(Mood::Shiver),
        Placement::Pause if game == GameState::Playing && mode == InputMode::Menu => {
            Some(Mood::Sleep)
        }
        Placement::Hint
            if game == GameState::Playing
                && mode == InputMode::Play
                && hints
                && memory.event().is_none() =>
        {
            Some(Mood::Explain)
        }
        Placement::Event if game == GameState::Playing && mode == InputMode::Play => memory.event(),
        _ => None,
    }
}

fn update_slots(
    game: Res<State<GameState>>,
    mode: Res<InputMode>,
    prefs: Res<Preferences>,
    lines: Res<HudLines>,
    time: Res<Time<Real>>,
    memory: Res<HeaterMemory>,
    atlas: Res<HeaterAtlas>,
    mut slots: Query<(&Placement, &mut Animator, &mut Node, &mut ImageNode)>,
) {
    let hints = prefs.hints
        && ["erste_schritte", "homebase_start"]
            .iter()
            .any(|key| lines.0.get(key).is_some_and(|s| !s.is_empty()));
    for (placement, mut animator, mut node, mut image) in &mut slots {
        let want = desired(
            *placement,
            *game.get(),
            *mode,
            prefs.heater_companion,
            hints,
            &memory,
        );
        let Some(mood) = want else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            if animator.mood.is_some() {
                *animator = default();
            }
            continue;
        };
        if animator.mood != Some(mood) {
            if std::env::var_os("EISPLANET_REVIEW_PNG").is_some() {
                info!(
                    "E149_MOOD: {:?} {:?} reduced_motion={}",
                    placement, mood, prefs.reduced_motion
                );
            }
            animator.mood = Some(mood);
            animator.elapsed = 0.;
        } else if !prefs.reduced_motion {
            // Keep the frame accumulator bounded without breaking a loop.
            animator.elapsed = (animator.elapsed + time.delta_secs()).rem_euclid(256.);
        }
        let index = mood.index(animator.elapsed, prefs.reduced_motion);
        if image
            .texture_atlas
            .as_ref()
            .is_none_or(|a| a.index != index)
        {
            *image = ImageNode::from_atlas_image(
                atlas.texture.clone(),
                TextureAtlas {
                    layout: atlas.layout.clone(),
                    index,
                },
            );
        }
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }
}

mod review {
    use super::*;
    use crate::{
        planet::grid::PlanetGrid,
        session::{
            LocalPlayer, Players, Role, TickHits,
            types::{Cause, HitShape, SurfaceHit},
        },
    };

    #[derive(Resource, Default)]
    pub(super) struct Witness {
        frame: u32,
        fired: bool,
    }

    fn due(witness: &Witness, lead: u32) -> bool {
        let end = std::env::var("EISPLANET_REVIEW_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(100)
            .clamp(100, 6000);
        witness.frame >= end.saturating_sub(lead)
    }
    pub(super) fn advance(mut witness: ResMut<Witness>) {
        witness.frame = witness.frame.saturating_add(1);
    }
    pub(super) fn first_field(
        game: Res<State<GameState>>,
        role: Res<Role>,
        local: Res<LocalPlayer>,
        players: Res<Players>,
        grid: Option<Res<PlanetGrid>>,
        ice: Option<Res<IceWorld>>,
        mut hits: ResMut<TickHits>,
        mut witness: ResMut<Witness>,
    ) {
        if std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("heater:first-field")
            || *game.get() != GameState::Playing
            || *role != Role::Solo
            || witness.fired
        {
            return;
        }
        if !due(&witness, 18) {
            return;
        }
        let (Some(grid), Some(ice), Some(player)) = (grid, ice, players.get(local.0)) else {
            return;
        };
        if ice.completed_count() != 0 {
            return;
        }
        let hex = grid.hex_at(player.pose.pos);
        let center = grid.center(hex);
        let radius_m = grid
            .corners(hex)
            .iter()
            .map(|&corner| center.dot(corner).clamp(-1., 1.).acos() * grid.radius())
            .fold(0., f64::max)
            + 0.25;
        hits.0.push(SurfaceHit {
            cause: Cause::Dev,
            shape: HitShape::Disc { center, radius_m },
            max_area_m2: None, thermal: None,
        });
        witness.fired = true;
        info!(
            "E149_REVIEW: actual developer hit through TickHits for first field {:?}",
            hex
        );
    }

    /// Native Enter path in the actual accessibility settings menu. In the
    /// screenshot-only fixture the focus is chosen by its semantic WidgetKey;
    /// the setting itself still changes through the player's normal UI action.
    pub(super) fn keyboard_options(
        game: Res<State<GameState>>,
        witness: Res<Witness>,
        mut focus: ResMut<bevy::input_focus::InputFocus>,
        widgets: Query<(Entity, &crate::menu::widgets::WidgetKey)>,
        window: Query<Entity, With<bevy::window::PrimaryWindow>>,
        mut keys: MessageWriter<bevy::input::keyboard::KeyboardInput>,
    ) {
        use bevy::input::{
            ButtonState,
            keyboard::{Key, KeyboardInput},
        };
        let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
        if *game.get() != GameState::Menu
            || !matches!(case.as_str(), "heater:settings" | "heater:settings-off")
        {
            return;
        }
        let Ok(window) = window.single() else { return };
        let turn_off = case == "heater:settings-off";
        let action = match witness.frame {
            40 => Some(("menu:Options", true)),
            82 => Some(("menu:Change(Heater, 1)", turn_off)),
            145 if turn_off => Some(("menu:ApplyOptions", true)),
            _ => None,
        };
        let state = if let Some((id, press)) = action {
            let Some((entity, _)) = widgets.iter().find(|(_, key)| key.0 == id) else {
                warn!("E149_REVIEW: native action unavailable {id}");
                return;
            };
            focus.set(entity, bevy::input_focus::FocusCause::Navigated);
            info!("E149_REVIEW: focused native action {id} press={press}");
            if !press {
                return;
            }
            ButtonState::Pressed
        } else if witness.frame == 41 || (turn_off && matches!(witness.frame, 83 | 146)) {
            ButtonState::Released
        } else {
            return;
        };
        keys.write(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state,
            text: None,
            repeat: false,
            window,
        });
    }
    pub(super) fn send_startle(
        game: Res<State<GameState>>,
        role: Res<Role>,
        mut witness: ResMut<Witness>,
        mut cues: MessageWriter<HeaterCue>,
    ) {
        if std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("heater:startle")
            || *game.get() != GameState::Playing
            || *role != Role::Solo
            || witness.fired
        {
            return;
        }
        if due(&witness, 12) {
            witness.fired = true;
            cues.write(HeaterCue::MiniSunIgnited);
            info!("E149_REVIEW: preview of future ignition reaction only");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        planet::grid::PlanetGrid,
        session::types::{Cause, HexId, HitShape, SurfaceHit},
    };
    #[test]
    fn actual_completed_field_cheers_once_and_loading_does_not_replay() {
        let grid = PlanetGrid::new(4.0, 12.0);
        let mut ice = IceWorld::new(&grid, 98.);
        let mut mem = HeaterMemory::default();
        mem.observe(18, ice.completed_count(), 0.);
        let hex = HexId(0);
        let center = grid.center(hex);
        let radius_m = grid
            .corners(hex)
            .iter()
            .map(|v| center.dot(*v).clamp(-1., 1.).acos() * grid.radius())
            .fold(0., f64::max)
            + 0.1;
        let delta = ice.apply(
            &grid,
            &[SurfaceHit {
                cause: Cause::Dev,
                shape: HitShape::Disc { center, radius_m },
                max_area_m2: None, thermal: None,
            }],
        );
        assert!(delta.iter().any(|d| d.completed));
        mem.observe(18, ice.completed_count(), 0.1);
        assert_eq!(mem.event(), Some(Mood::Cheer));
        mem.observe(18, ice.completed_count(), 4.);
        assert_eq!(mem.event(), None);
        mem.observe(19, ice.completed_count(), 0.);
        assert_eq!(mem.event(), None);
    }
    #[test]
    fn local_settings_and_context_choose_only_the_intended_pose() {
        let mut mem = HeaterMemory::default();
        use Placement::*;
        assert_eq!(
            desired(Home, GameState::Menu, InputMode::Menu, true, false, &mem),
            Some(Mood::Shiver)
        );
        assert_eq!(
            desired(Home, GameState::Menu, InputMode::Menu, false, false, &mem),
            None
        );
        assert_eq!(
            desired(
                Pause,
                GameState::Playing,
                InputMode::Menu,
                true,
                false,
                &mem
            ),
            Some(Mood::Sleep)
        );
        assert_eq!(
            desired(Hint, GameState::Playing, InputMode::Play, true, true, &mem),
            Some(Mood::Explain)
        );
        mem.startle = 1.;
        assert_eq!(
            desired(Hint, GameState::Playing, InputMode::Play, true, true, &mem),
            None
        );
        assert_eq!(
            desired(
                Event,
                GameState::Playing,
                InputMode::Play,
                true,
                false,
                &mem
            ),
            Some(Mood::Startle)
        );
        assert_eq!(
            desired(
                Event,
                GameState::Playing,
                InputMode::Shop,
                true,
                false,
                &mem
            ),
            None
        );
    }
    #[test]
    fn atlas_indices_are_bounded_and_reduced_motion_is_exactly_static() {
        for pose in [
            Mood::Shiver,
            Mood::Explain,
            Mood::Cheer,
            Mood::Startle,
            Mood::Sleep,
        ] {
            for i in 0..500 {
                let t = i as f32 / 30.;
                assert!(pose.index(t, false) < 80);
                assert_eq!(pose.index(t, true), pose as usize * 16);
            }
        }
        let layout =
            TextureAtlasLayout::from_grid(UVec2::splat(SIZE), 8, 10, Some(UVec2::splat(2)), None);
        assert_eq!(layout.size, UVec2::new(1550, 1938));
    }
}
