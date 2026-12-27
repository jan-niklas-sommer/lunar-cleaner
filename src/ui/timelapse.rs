//! E125 native victory playback: one immutable authoritative field history,
//! two opposite orthographic hemispheres, no writes to world/map/clock/ledger.
use super::{
    VictoryPanel,
    timelapse::{HistoryArchive, MapField, MilestoneKind, Playback},
};
use crate::{
    menu::{
        theme::{self, ButtonStyle, TypeRole},
        widgets::{ShellPanel, UiSignal, UiSignals, WidgetKey},
    },
    planet::grid::PlanetGrid,
    preferences::{LocalLanguage, Preferences},
    session::{GameState, SnapshotEpoch, TICK_HZ, types::HexId},
    ui::locale,
};
use bevy::{
    asset::RenderAssetUsages,
    input_focus::{
        AutoFocus,
        tab_navigation::{TabGroup, TabIndex},
    },
    math::DVec3,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui_widgets::{Activate, Button, ScrollArea, observe},
};

// One fixed-resolution local texture, no remote assets nor duplicate globe mesh.
const SIDE: usize = 256;
const W: usize = 2 * SIDE;
const H: usize = SIDE;
const SPEEDS: [f64; 5] = [30., 120., 600., 1800., 6000.];
const BACKGROUND: [u8; 4] = [0, 0, 0, 0];
const OUTLINE: [u8; 4] = [39, 82, 89, 255];
const FROZEN: [u8; 3] = [153, 211, 219];
const PARTIAL: [u8; 3] = [247, 187, 115];
const REVEALED: [u8; 3] = [92, 165, 126];

#[derive(Clone, Copy, Debug)]
struct Pixel {
    field: Option<HexId>,
    shade: f32,
    rim: bool,
    boundary: bool,
}
struct Projection {
    pixels: Vec<Pixel>,
    count: usize,
}
impl Projection {
    fn new(grid: &PlanetGrid) -> Self {
        let mut pixels = Vec::with_capacity(W * H);
        let rad = SIDE as f64 / 2. - 5.;
        let light = DVec3::new(-0.45, 0.65, 0.70).normalize();
        // Both views share the same +Y north axis, and their horizontal basis
        // is mirrored so each actual field belongs to its correct hemisphere.
        for y in 0..H {
            for x in 0..W {
                let front = x < SIDE;
                let u = ((x % SIDE) as f64 + 0.5 - SIDE as f64 / 2.) / rad;
                let v = (SIDE as f64 / 2. - y as f64 - 0.5) / rad;
                let r2 = u * u + v * v;
                if r2 > 1. {
                    pixels.push(Pixel {
                        field: None,
                        shade: 1.,
                        rim: r2 <= 1.032,
                        boundary: false,
                    });
                    continue;
                }
                let z = (1. - r2).sqrt();
                let local = DVec3::new(u, v, z);
                let direction = if front { local } else { DVec3::new(-u, v, -z) };
                pixels.push(Pixel {
                    field: Some(grid.hex_at(direction)),
                    shade: (0.74 + 0.26 * light.dot(local).max(0.)) as f32,
                    rim: false,
                    boundary: false,
                });
            }
        }
        // Thin true field edges. Never invent vertex rows, terrain or hidden
        // cells. Raster aliasing is bounded by the local projection pixels.
        for y in 0..H {
            for x in 0..W {
                let i = y * W + x;
                let f = pixels[i].field;
                if f.is_none() {
                    continue;
                }
                pixels[i].boundary =
                    (x % SIDE > 0 && pixels[i - 1].field.is_some() && pixels[i - 1].field != f)
                        || (y > 0 && pixels[i - W].field.is_some() && pixels[i - W].field != f);
            }
        }
        Self {
            pixels,
            count: grid.len(),
        }
    }
    fn paint(&self, replay: &Playback) -> Vec<u8> {
        // No BTreeMap lookup for each texel, and at most one lookup per
        // observed field. Empty archive regions retain the true frozen zero.
        let mut fields = vec![FROZEN; self.count];
        for hex in replay.observed_fields() {
            if let Some(c) = fields.get_mut(hex.0 as usize) {
                *c = field_color(replay.field(hex));
            }
        }
        let mut rgba = Vec::with_capacity(W * H * 4);
        for p in &self.pixels {
            let out = if p.rim {
                OUTLINE
            } else if let Some(hex) = p.field {
                let c = fields[hex.0 as usize];
                let shade = p.shade * (if p.boundary { 0.80 } else { 1. });
                [
                    (c[0] as f32 * shade).round() as u8,
                    (c[1] as f32 * shade).round() as u8,
                    (c[2] as f32 * shade).round() as u8,
                    255,
                ]
            } else {
                BACKGROUND
            };
            rgba.extend_from_slice(&out);
        }
        rgba
    }
}
fn field_color(f: MapField) -> [u8; 3] {
    if f.completed {
        return REVEALED;
    }
    if f.fraction_removed <= 0. {
        return FROZEN;
    }
    // Tiny genuine holes are visible even early in a multi-km2 field, while
    // exact fractional values remain available in the archive/tick statistics.
    let t = (f.fraction_removed.clamp(0., 1.).sqrt() * 0.8 + 0.2) as f32;
    std::array::from_fn(|i| (FROZEN[i] as f32 * (1. - t) + PARTIAL[i] as f32 * t).round() as u8)
}
#[derive(Component)]
pub(super) struct ReplayWindow;
#[derive(Component)]
pub(super) struct PlaybackStatus;
#[derive(Component)]
pub(super) struct PlaybackBar;
struct Viewer {
    epoch: u64,
    replay: Playback,
    projection: Projection,
    image: Handle<Image>,
    last_revision: usize,
    update_accum: f64,
}
#[derive(Resource, Default)]
pub(super) struct PlaybackUi {
    pub requested: bool,
    viewer: Option<Viewer>,
}
impl PlaybackUi {
    pub fn close(&mut self) {
        self.requested = false;
        self.viewer = None;
    }
    pub fn begin(
        &mut self,
        epoch: u64,
        archive: HistoryArchive,
        grid: &PlanetGrid,
        images: &mut Assets<Image>,
    ) -> Result<(), String> {
        if self.viewer.as_ref().is_some_and(|v| v.epoch == epoch) {
            return Ok(());
        }
        if archive.field_count() as usize != grid.len() {
            return Err("E125 map and history field count differ".into());
        }
        let replay = Playback::new(archive)?;
        let projection = Projection::new(grid);
        let data = projection.paint(&replay);
        let image = images.add(Image::new(
            Extent3d {
                width: W as u32,
                height: H as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        ));
        self.viewer = Some(Viewer {
            epoch,
            last_revision: replay.frame_revision(),
            replay,
            projection,
            image,
            update_accum: 0.,
        });
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Toggle,
    Restart,
    Back,
    Seek(i8),
    Speed(usize),
    Jump(MilestoneKind),
}
fn perform(ui: &mut PlaybackUi, action: Action) {
    if action == Action::Back {
        ui.close();
        return;
    }
    let Some(v) = ui.viewer.as_mut() else {
        return;
    };
    let r = &mut v.replay;
    match action {
        Action::Toggle => {
            if r.playing() {
                r.pause()
            } else {
                if r.tick() == r.archive().latest_tick() {
                    r.restart();
                }
                r.play();
            }
        }
        Action::Restart => r.restart(),
        Action::Back => {}
        Action::Seek(direction) => {
            let span = r.archive().latest_tick() - r.archive().first_tick();
            let step = (span / 10).max(1);
            let tick = if direction < 0 {
                r.tick().saturating_sub(step)
            } else {
                r.tick().saturating_add(step)
            };
            r.pause();
            r.seek(tick);
        }
        Action::Speed(n) => {
            if let Some(&v) = SPEEDS.get(n) {
                let _ = r.set_speed(v);
            }
        }
        Action::Jump(m) => {
            r.pause();
            r.jump(m);
        }
    }
    // User input refreshes immediately; automatic playback uploads at most
    // ten times per second, only when the confirmed frame actually changes.
    v.update_accum = 1.;
}
fn native_button(
    p: &mut ChildSpawnerCommands,
    action: Action,
    caption: &str,
    style: ButtonStyle,
    first: bool,
) {
    let mut b = p.spawn((
        Button,
        TabIndex(0),
        WidgetKey(format!("victory:replay:{action:?}")),
        theme::button_node(style),
        observe(
            move |_: On<Activate>,
                  mut ui: ResMut<PlaybackUi>,
                  mut signals: Option<ResMut<UiSignals>>| {
                perform(&mut ui, action);
                if let Some(s) = signals.as_deref_mut() {
                    s.emit(if action == Action::Back {
                        UiSignal::Back
                    } else {
                        UiSignal::Activate
                    });
                }
            },
        ),
    ));
    if first {
        b.insert(AutoFocus);
    }
    b.with_children(|b| theme::button_content(b, caption, None, style));
}
fn milestone_label(l: LocalLanguage, k: MilestoneKind) -> &'static str {
    use MilestoneKind::*;
    match k {
        ObservedBaseline => l.text("Startmarke", "Recorded start"),
        FirstRecordedThaw => l.text("Erstes Loch", "First thaw"),
        FirstParallelFronts => l.text("Parallele Fronten", "Parallel fronts"),
        FirstCompletedField => l.text("Erstes freies Feld", "First field"),
        QuarterFields => "25 %",
        HalfFields => "50 %",
        ThreeQuarterFields => "75 %",
        Victory => l.text("Sieg", "Victory"),
    }
}
fn status(l: LocalLanguage, r: &Playback) -> String {
    let time = |t: u64| {
        let s = t / TICK_HZ.round() as u64;
        format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    };
    let completed = r
        .observed_fields()
        .filter(|&h| r.exact_field_state(h).completed)
        .count();
    format!(
        "{} · {} / {} · {} / {} {} · {}×",
        if r.playing() {
            l.text("Läuft", "Playing")
        } else {
            l.text("Pausiert", "Paused")
        },
        time(r.tick()),
        time(r.archive().latest_tick()),
        completed,
        r.archive().field_count(),
        l.text("Felder", "fields"),
        r.speed()
    )
}
fn progress(r: &Playback) -> f32 {
    let start = r.archive().first_tick();
    let end = r.archive().latest_tick();
    if start == end {
        1.
    } else {
        ((r.tick() - start) as f64 / (end - start) as f64) as f32
    }
}
/// Construct the actual native modal on the existing map camera. The normal
/// VictoryPanel is removed first by its current owner, so no duplicate
/// victory buttons, focus group or input mode compete with playback.
pub(super) fn spawn(commands: &mut Commands, camera: Entity, l: LocalLanguage, ui: &PlaybackUi) {
    let Some(v) = ui.viewer.as_ref() else {
        return;
    };
    let r = &v.replay;
    commands.spawn((VictoryPanel,ReplayWindow,DespawnOnExit(GameState::Playing),UiTargetCamera(camera),TabGroup::modal(),GlobalZIndex(100),
        Node{position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),align_items:AlignItems::Center,justify_content:JustifyContent::Center,..default()})).with_children(|root|{
        let(mut shell,fill,border)=theme::surface_node();shell.max_width=px(900.);shell.row_gap=px(9.);shell.padding=px(18.).all();
        root.spawn((ShellPanel,ScrollArea,shell,fill,border,BoxShadow::new(Color::srgba(0.,0.,0.,0.4),px(0.),px(7.),px(1.),px(24.)))).with_children(|panel|{
            panel.spawn(theme::row_node()).with_children(|row|{
                theme::label_color(row,l.text("Eiskern · Zeitraffer","Ice journal · Timelapse"),TypeRole::Display,theme::ICE);
                native_button(row,Action::Back,l.text("Zur Bilanz","Back to results"),ButtonStyle::Quiet,true);
            });
            theme::label(panel,l.text("Bestätigter Feldverlauf · zwei gegenüberliegende Hemisphären","Confirmed field history · two opposite hemispheres"),TypeRole::Body);
            if r.archive().observed_baseline(){theme::label(panel,l.text("Aufzeichnung begann in einem bestehenden Spielstand; frühere Schmelze war bereits vorhanden.","Recording started in an existing save; previous thaw was already present."),TypeRole::Caption);}
            panel.spawn((ImageNode::new(v.image.clone()),Node{width:percent(100.),max_width:px(620.),aspect_ratio:Some(2.),align_self:AlignSelf::Center,flex_shrink:0.,..default()},Pickable::IGNORE));
            panel.spawn(theme::row_node()).with_children(|legend|{
                for(c,txt) in [(FROZEN,l.text("Eis","Frozen")),(PARTIAL,l.text("Schmilzt","Thawing")),(REVEALED,l.text("Frei","Clear"))]{
                    legend.spawn((Node{width:px(13.),height:px(13.),border_radius:BorderRadius::all(px(3.)),..default()},BackgroundColor(Color::srgb_u8(c[0],c[1],c[2]))));
                    theme::label(legend,txt,TypeRole::Caption);
                }
            });
            panel.spawn((PlaybackStatus,Text::new(status(l,r)),TextFont::from_font_size(15.),TextColor(theme::INK),TypeRole::Metric,Pickable::IGNORE));
            panel.spawn((Node{width:percent(100.),height:px(9.),border_radius:BorderRadius::all(px(4.)),overflow:Overflow::clip(),..default()},BackgroundColor(theme::CARD))).with_children(|b|{
                b.spawn((PlaybackBar,Node{width:percent(progress(r)*100.),height:percent(100.),..default()},BackgroundColor(theme::ICE)));
            });
            panel.spawn(theme::row_node()).with_children(|row|{
                native_button(row,Action::Toggle,l.text("Start / Pause","Play / pause"),ButtonStyle::Primary,false);
                native_button(row,Action::Restart,l.text("Neu starten","Restart"),ButtonStyle::Secondary,false);
                native_button(row,Action::Seek(-1),"−10 %",ButtonStyle::Quiet,false);native_button(row,Action::Seek(1),"+10 %",ButtonStyle::Quiet,false);
            });
            panel.spawn(theme::row_node()).with_children(|row|{
                theme::label(row,l.text("TEMPO","SPEED"),TypeRole::Overline);
                for(i,s) in SPEEDS.into_iter().enumerate(){native_button(row,Action::Speed(i),&format!("{s}×"),ButtonStyle::Quiet,false);}
            });
            panel.spawn(theme::row_node()).with_children(|row|{
                theme::label(row,l.text("MEILENSTEINE","MILESTONES"),TypeRole::Overline);
                for m in r.archive().milestones(){native_button(row,Action::Jump(m.kind),milestone_label(l,m.kind),ButtonStyle::Secondary,false);}
            });
            if r.archive().resolution_ticks()>1{theme::label(panel,l.text("Verdichtete Zwischenstände, keine erfundenen Frames; markierte Ereignisse sind exakt.","Compacted history, no invented frames; marked events are exact."),TypeRole::Caption);}
        });
    });
}
pub(super) fn refresh(
    mut ui: ResMut<PlaybackUi>,
    epoch: Res<SnapshotEpoch>,
    time: Res<Time<Real>>,
    prefs: Option<Res<Preferences>>,
    mut images: Option<ResMut<Assets<Image>>>,
    window: Query<(), With<ReplayWindow>>,
    mut labels: Query<&mut Text, With<PlaybackStatus>>,
    mut bars: Query<&mut Node, With<PlaybackBar>>,
) {
    if ui.viewer.as_ref().is_some_and(|v| v.epoch != epoch.0) {
        ui.close();
        return;
    }
    if window.is_empty() {
        return;
    }
    let Some(v) = ui.viewer.as_mut() else {
        return;
    };
    let dt = time.delta_secs_f64();
    let _ = v.replay.advance(dt);
    v.update_accum += dt;
    if v.update_accum < 0.1 {
        return;
    }
    v.update_accum = 0.;
    if v.last_revision != v.replay.frame_revision() {
        if let Some(mut image) = images.as_deref_mut().and_then(|i| i.get_mut(&v.image)) {
            image.data = Some(v.projection.paint(&v.replay));
            v.last_revision = v.replay.frame_revision();
        }
    }
    let l = locale::active(prefs.as_deref());
    let text = status(l, &v.replay);
    for mut t in &mut labels {
        if t.0 != text {
            t.0 = text.clone();
        }
    }
    for mut node in &mut bars {
        node.width = percent(progress(&v.replay) * 100.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        game::home_base::HomeBase,
        planet::{excavation::VolumeHit, volume_round::VolumeRound},
        session::types::{Cause, HitShape, PlayerId, SurfaceHit},
        tools::thermal::ThermalHit,
        victory::timelapse::HistoryRecorder,
    };
    #[test]
    fn e125_native_orbital_projection_real_archived_field_changes_and_controls() {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ledger = Ledger::default();
        let mut history = HistoryRecorder::begin(&grid, &volume).unwrap();
        let h = HexId(0);
        let dir = grid.center(h);
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.1,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        let (report, receipt) = volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        history
            .record_confirmed(&volume, &report, receipt.as_ref())
            .unwrap();
        let mut assets = Assets::<Image>::default();
        let mut ui = PlaybackUi {
            requested: true,
            ..default()
        };
        ui.begin(1, history.snapshot(), &grid, &mut assets).unwrap();
        let v = ui.viewer.as_ref().unwrap();
        let before = v.projection.paint(&v.replay);
        assert_eq!(before.len(), W * H * 4);
        let pixel = v
            .projection
            .pixels
            .iter()
            .position(|p| p.field == Some(h))
            .unwrap();
        let wallet = ledger.money;
        let tick = volume.simulation_tick;
        perform(&mut ui, Action::Jump(MilestoneKind::FirstRecordedThaw));
        let v = ui.viewer.as_ref().unwrap();
        let after = v.projection.paint(&v.replay);
        assert_ne!(before, after);
        assert_ne!(
            &before[pixel * 4..pixel * 4 + 4],
            &after[pixel * 4..pixel * 4 + 4]
        );
        assert_eq!(
            v.replay.exact_field_state(h).removed_mm_cells,
            volume.excavation.field(h).unwrap().removed_mm_cells
        );
        assert_eq!(progress(&v.replay), 1.);
        assert_eq!(volume.simulation_tick, tick);
        assert_eq!(ledger.money, wallet);
        perform(&mut ui, Action::Restart);
        assert_eq!(
            ui.viewer
                .as_ref()
                .unwrap()
                .projection
                .paint(&ui.viewer.as_ref().unwrap().replay),
            before
        );
        perform(&mut ui, Action::Speed(4));
        assert_eq!(ui.viewer.as_ref().unwrap().replay.speed(), 6000.);
        perform(&mut ui, Action::Seek(1));
        assert_eq!(ui.viewer.as_ref().unwrap().replay.tick(), tick);
        perform(&mut ui, Action::Back);
        assert!(!ui.requested && ui.viewer.is_none());
        // A genuine native VictoryPanel navigation fixture drives the same
        // show_victory owner as production. The result-screen flag is injected
        // here only to test modal lifecycle; the timeline itself is real E101.
        use crate::{
            input::{HudLines, InputMode},
            planet::ice::IceWorld,
            session::Role,
            victory::{Dismissed, Victory, timelapse::HistoryRuntime},
        };
        let archived = HistoryRuntime::loaded(1, Some(history));
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(volume);
        let mut app = App::new();
        app.insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(ledger)
            .insert_resource(Role::Host)
            .insert_resource(SnapshotEpoch(1))
            .insert_resource(archived)
            .insert_resource(Victory {
                won: true,
                final_money: wallet,
            })
            .insert_resource(InputMode::Map)
            .init_resource::<HudLines>()
            .init_resource::<Dismissed>()
            .init_resource::<PlaybackUi>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, (super::super::show_victory, refresh).chain());
        app.world_mut().spawn(crate::planet_map::MapCamera);
        app.update();
        let find = |w: &mut World, key: &str| {
            w.query::<(Entity, &WidgetKey)>()
                .iter(w)
                .find_map(|(e, k)| (k.0 == key).then_some(e))
                .unwrap()
        };
        let root_count = |w: &mut World| {
            w.query_filtered::<Entity, With<VictoryPanel>>()
                .iter(w)
                .count()
        };
        let open = find(app.world_mut(), "victory:replay");
        app.world_mut().trigger(Activate { entity: open });
        app.update();
        app.update();
        assert_eq!(root_count(app.world_mut()), 1);
        let back = find(app.world_mut(), "victory:replay:Back");
        let jump = find(app.world_mut(), "victory:replay:Jump(FirstRecordedThaw)");
        app.world_mut().trigger(Activate { entity: jump });
        app.update();
        assert_eq!(
            app.world()
                .resource::<PlaybackUi>()
                .viewer
                .as_ref()
                .unwrap()
                .replay
                .tick(),
            tick
        );
        assert_eq!(app.world().resource::<Ledger>().money, wallet);
        app.world_mut().trigger(Activate { entity: back });
        app.update();
        app.update();
        assert_eq!(root_count(app.world_mut()), 1);
        find(app.world_mut(), "victory:map");
        assert_eq!(*app.world().resource::<InputMode>(), InputMode::Map);
    }
}
