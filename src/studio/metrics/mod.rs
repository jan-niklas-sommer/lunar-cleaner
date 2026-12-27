//! E172: local, opt-in performance observatory. No gameplay, I/O or telemetry.
use bevy::{
    diagnostic::{
        DiagnosticsStore, FrameTimeDiagnosticsPlugin, SystemInformationDiagnosticsPlugin as Sys,
    },
    prelude::*,
    window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};
use std::collections::VecDeque;
mod render_timer;
pub use render_timer::MetricsGpuTimer;
const N: usize = 120;
const REFRESH: f64 = 0.25;
const ICE: Color = Color::srgb(0.50, 0.86, 0.96);
const WARM: Color = Color::srgb(1., 0.69, 0.34);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.66, 0.77, 0.83);
const LINE: Color = Color::srgb(0.21, 0.38, 0.45);

/// A network sample supplied by the game's own approved adapter; never stores address or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum NetworkSource {
    Measured,
    Demonstration,
}
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct NetworkSample {
    pub rtt_ms: f64,
    pub tx_kib_s: Option<f64>,
    pub rx_kib_s: Option<f64>,
    pub measured_window_s: f64,
    pub source: NetworkSource,
}
#[derive(Resource, Default)]
pub struct MetricsNetwork(Option<(NetworkSample, f64)>);
impl MetricsNetwork {
    /// Time is in Time<Real>::elapsed_secs_f64(). Clear on connection loss.
    pub fn set(&mut self, data: NetworkSample, now_sec: f64) {
        let finite = |v: f64| v.is_finite() && v >= 0.;
        self.0 = (finite(now_sec)
            && finite(data.rtt_ms)
            && data.measured_window_s.is_finite()
            && data.measured_window_s > 0.
            && data.tx_kib_s.is_none_or(finite)
            && data.rx_kib_s.is_none_or(finite))
        .then_some((data, now_sec));
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn current(&self, now: f64) -> Option<NetworkSample> {
        self.0
            .filter(|(v, t)| now >= *t && now - *t <= (2. * v.measured_window_s).max(3.))
            .map(|p| p.0)
    }
}
#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct FrameSummary {
    pub frames: usize,
    pub mean_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub fps: f64,
}
pub fn summarize(values: &[f64]) -> Option<FrameSummary> {
    let mut v: Vec<_> = values
        .iter()
        .copied()
        .filter(|x| x.is_finite() && *x > 0.)
        .collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let m = v.iter().sum::<f64>() / n as f64;
    let pct = |t: f64| {
        v[((n as f64 * t).ceil() as usize)
            .saturating_sub(1)
            .min(n - 1)]
    };
    Some(FrameSummary {
        frames: n,
        mean_ms: m,
        p50_ms: pct(0.50),
        p95_ms: pct(0.95),
        p99_ms: pct(0.99),
        fps: 1000. / m,
    })
}
/// A read-only local snapshot suitable for opt-in reports (E187), graph/QA and effect budgets.
/// Optional fields signal unsupported or stale sources. No fabricated zero, no network identity.
/// GPU is elapsed render-graph time in ms (not utilization, VRAM or CPU time).
#[derive(Resource, Clone, Debug, Default, serde::Serialize)]
pub struct MetricsSnapshot {
    pub frame: Option<FrameSummary>,
    pub cpu_system_percent: Option<f64>,
    pub cpu_process_percent: Option<f64>,
    pub ram_process_gib: Option<f64>,
    pub ram_system_percent: Option<f64>,
    pub gpu_render_ms: Option<f64>,
    pub gpu_age_s: Option<f64>,
    pub cpu_age_s: Option<f64>,
    pub cpu_window_s: Option<f64>,
    pub ram_age_s: Option<f64>,
    pub net: Option<NetworkSample>,
    pub graph_ms: Vec<f64>,
    pub refreshed_at_s: f64,
}
/// Latest observed raw frame duration, separate from smoothed shared snapshots.
/// Consumers choose their own sampling/reset policy, never receive addresses.
#[derive(Resource, Default, Debug)]
pub struct MetricsFrame {
    pub frame_ms: Option<f64>,
    pub sequence: u64,
}
#[derive(Resource, PartialEq)]
pub struct MetricsSettings {
    pub visible: bool,
    pub scale: f32,
}
impl Default for MetricsSettings {
    fn default() -> Self {
        Self {
            visible: false,
            scale: 1.,
        }
    }
}
impl MetricsSettings {
    /// Called every frame by the Studio adapter. Do not mark the resource changed
    /// merely by dereferencing a ResMut; identical normalized options are a no-op.
    pub(super) fn sync_diagnostics(current: &mut ResMut<Self>, feed: Option<(bool, f32)>) {
        let next = match feed {
            Some((visible, scale)) => Self {
                visible,
                scale: if scale.is_finite() {
                    scale.clamp(0.7, 1.8)
                } else {
                    1.0
                },
            },
            None => Self {
                visible: false,
                scale: current.scale,
            },
        };
        current.set_if_neq(next);
    }
}
#[derive(Resource, Default)]
struct History {
    values: VecDeque<f64>,
    next_refresh: f64,
}
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub enum MetricsSystems {
    Sample,
}
#[derive(Default)]
pub struct MetricsPlugin;
impl Plugin for MetricsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(FrameTimeDiagnosticsPlugin::new(N));
        }
        if !app.is_plugin_added::<Sys>() {
            app.add_plugins(Sys);
        }
        app.init_resource::<MetricsSettings>()
            .init_resource::<MetricsNetwork>()
            .init_resource::<MetricsSnapshot>()
            .init_resource::<MetricsFrame>()
            .init_resource::<History>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    sample.in_set(MetricsSystems::Sample),
                    view_settings,
                    refresh_values.run_if(needs_refresh),
                    viewport,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, apply_lunex.after(UiSystems::Compute));
    }
}
fn sample(
    time: Res<Time<Real>>,
    store: Res<DiagnosticsStore>,
    net: Res<MetricsNetwork>,
    mut latest: ResMut<MetricsFrame>,
    mut h: ResMut<History>,
    mut snapshot: ResMut<MetricsSnapshot>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64() * 1000.;
    latest.frame_ms = (dt > 0. && dt.is_finite()).then_some(dt);
    latest.sequence = latest.sequence.wrapping_add(1);
    if let Some(dt) = latest.frame_ms {
        if h.values.len() >= N {
            h.values.pop_front();
        }
        h.values.push_back(dt);
    }
    if now < h.next_refresh {
        return;
    }
    h.next_refresh = now + REFRESH;
    let get = |key: &bevy::diagnostic::DiagnosticPath, max_age: f64| {
        store.get(key).and_then(|d| d.measurement()).and_then(|m| {
            let age = m.time.elapsed().as_secs_f64();
            (age <= max_age && m.value.is_finite() && m.value >= 0.).then_some((m.value, age))
        })
    };
    let cpu = get(&Sys::SYSTEM_CPU_USAGE, 3.0);
    let mem = get(&Sys::PROCESS_MEM_USAGE, 3.0).filter(|(v, _)| *v > 0.);
    let pr = mem.and_then(|_| get(&Sys::PROCESS_CPU_USAGE, 3.0));
    let system_mem = get(&Sys::SYSTEM_MEM_USAGE, 3.0);
    let cpu_window = store
        .get(&Sys::SYSTEM_CPU_USAGE)
        .and_then(|d| {
            let mut previous = None;
            let mut interval = None;
            for m in d.measurements() {
                if let Some(t) = previous {
                    interval = Some(m.time.duration_since(t).as_secs_f64());
                }
                previous = Some(m.time);
            }
            interval
        })
        .filter(|x| *x > 0.);
    let gpu = store
        .iter()
        .find(|d| d.path().as_str() == "render/e172_render_graph/elapsed_gpu")
        .and_then(|d| get(d.path(), 2.))
        .filter(|(v, _)| *v > 0.);
    let vals: Vec<f64> = h.values.iter().copied().collect();
    *snapshot = MetricsSnapshot {
        frame: summarize(&vals),
        cpu_system_percent: cpu.map(|v| v.0),
        cpu_process_percent: pr.map(|v| v.0),
        ram_process_gib: mem.map(|v| v.0),
        ram_system_percent: system_mem.map(|v| v.0),
        gpu_render_ms: gpu.map(|v| v.0),
        gpu_age_s: gpu.map(|v| v.1),
        cpu_age_s: cpu.map(|v| v.1),
        cpu_window_s: cpu_window,
        ram_age_s: mem.map(|v| v.1),
        net: net.current(now),
        graph_ms: vals
            .iter()
            .rev()
            .take(40)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect(),
        refreshed_at_s: now,
    };
}
#[derive(Component)]
struct Overlay;
#[derive(Component)]
struct LayoutRoot;
#[derive(Component)]
struct LayoutPanel;
#[derive(Component, Clone, Copy)]
enum Field {
    Headline,
    Stats,
    Cpu,
    Ram,
    Gpu,
    Net,
}
#[derive(Component)]
struct Spark(usize);
fn node_text(font: Handle<Font>, text: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(text),
        TextFont::from_font_size(size).with_font(font),
        TextColor(color),
        Pickable::IGNORE,
    )
}
fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    let sans = assets.load("fonts/FiraSans-Regular.ttf");
    let bold = assets.load("fonts/FiraSans-Bold.ttf");
    let mono = assets.load("fonts/FiraMono-Medium.ttf");
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            LayoutRoot,
            Dimension::from((1280., 720.)),
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                LayoutPanel,
                Pickable::IGNORE,
                UiLayout::boundary()
                    .pos1(Rl(Vec2::new(100., 0.)) - Ab(Vec2::new(332., -12.)))
                    .pos2(Rl(Vec2::splat(100.)) - Ab(Vec2::splat(12.)))
                    .pack(),
            ));
        });
    commands
        .spawn((
            Overlay,
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: px(12),
                right: px(12),
                width: px(320),
                padding: UiRect::all(px(14)),
                border: UiRect::all(px(1)),
                flex_direction: FlexDirection::Column,
                row_gap: px(7),
                ..default()
            },
            BackgroundColor(Color::srgba(0.028, 0.063, 0.094, 0.96)),
            BorderColor::all(LINE),
            GlobalZIndex(1000),
            Pickable::IGNORE,
        ))
        .with_children(|c| {
            c.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|header| {
                header.spawn(node_text(bold.clone(), "PERFORMANCE", 15., ICE));
                header.spawn(node_text(mono.clone(), "LOKAL", 11., MUTED));
            });
            c.spawn((
                Node {
                    height: px(2),
                    width: percent(100.),
                    ..default()
                },
                BackgroundColor(ICE),
                Pickable::IGNORE,
            ));
            c.spawn((node_text(mono.clone(), "… FPS", 26., INK), Field::Headline));
            c.spawn((
                node_text(mono.clone(), "Bildzeit  •  wartet", 12., MUTED),
                Field::Stats,
            ));
            c.spawn((
                Node {
                    height: px(37),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::End,
                    column_gap: px(2),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.047, 0.094, 0.13)),
                Pickable::IGNORE,
            ))
            .with_children(|chart| {
                for n in 0..40 {
                    chart.spawn((
                        Spark(n),
                        Node {
                            width: percent(1.7),
                            height: px(1),
                            ..default()
                        },
                        BackgroundColor(LINE),
                        Pickable::IGNORE,
                    ));
                }
            });
            c.spawn(node_text(
                sans.clone(),
                "40 Bilder  ·  16,7 ms Skala  ·  Bevy Real",
                11.,
                MUTED,
            ));
            for (f, l, s) in [
                (Field::Cpu, "CPU", "Bevy / sysinfo"),
                (Field::Ram, "RAM", "Bevy / sysinfo"),
                (Field::Gpu, "GPU", "Bevy / RenderGraph"),
                (Field::Net, "NETZWERK", "Adapter · keine Telemetrie"),
            ] {
                c.spawn((
                    Node {
                        height: px(1),
                        width: percent(100.),
                        ..default()
                    },
                    BackgroundColor(LINE),
                    Pickable::IGNORE,
                ));
                c.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    row.spawn(node_text(bold.clone(), l, 12., ICE));
                    row.spawn(node_text(sans.clone(), s, 11., MUTED));
                });
                c.spawn((node_text(mono.clone(), "nicht verfügbar", 13., INK), f));
            }
        });
}
fn viewport(
    window: Query<&Window, With<PrimaryWindow>>,
    s: Res<MetricsSettings>,
    mut root: Query<&mut Dimension, With<LayoutRoot>>,
) {
    if !s.visible {
        return;
    }
    let (Ok(w), Ok(mut r)) = (window.single(), root.single_mut()) else {
        return;
    };
    let size = Vec2::new(w.width(), w.height()) / s.scale.clamp(0.6, 2.);
    if **r != size {
        **r = size;
    }
}
fn apply_lunex(
    s: Res<MetricsSettings>,
    layout: Query<&Dimension, With<LayoutPanel>>,
    mut panels: Query<&mut Node, With<Overlay>>,
) {
    if !s.visible {
        return;
    }
    let Ok(layout) = layout.single() else {
        return;
    };
    if layout.x < 220. {
        return;
    }
    for mut n in &mut panels {
        let width = px(layout.x.min(320.));
        if n.width != width {
            n.width = width;
        }
    }
}
fn show(opt: Option<f64>, unit: &str) -> String {
    opt.map(|x| format!("{x:.1}{unit}"))
        .unwrap_or_else(|| "—".into())
}
fn view_settings(s: Res<MetricsSettings>, mut panel: Query<&mut Node, With<Overlay>>) {
    if !s.is_changed() {
        return;
    }
    let display = if s.visible {
        Display::Flex
    } else {
        Display::None
    };
    for mut n in &mut panel {
        if n.display != display {
            n.display = display;
        }
    }
}
fn needs_refresh(
    s: Res<MetricsSettings>,
    snap: Res<MetricsSnapshot>,
    mut was_visible: Local<bool>,
) -> bool {
    let opened = s.visible && !*was_visible;
    *was_visible = s.visible;
    // Scale changes affect geometry, not the sampled text or chart.
    s.visible && (opened || snap.is_changed())
}
fn refresh_values(
    snap: Res<MetricsSnapshot>,
    mut fields: Query<(&Field, &mut Text)>,
    mut sparks: Query<(&Spark, &mut Node, &mut BackgroundColor)>,
) {
    for (field, mut text) in &mut fields {
        let val = match field {
            Field::Headline => snap
                .frame
                .map(|v| format!("{:.0} FPS     {:.1} ms", v.fps, v.mean_ms))
                .unwrap_or("warte auf Bildzeit".into()),
            Field::Stats => snap
                .frame
                .map(|v| {
                    format!(
                        "P50 {:.1}  P95 {:.1}  P99 {:.1} ms\n{} Bilder / max. 120 · Real",
                        v.p50_ms, v.p95_ms, v.p99_ms, v.frames
                    )
                })
                .unwrap_or("keine Messung".into()),
            Field::Cpu => {
                if snap.cpu_system_percent.is_some() || snap.cpu_process_percent.is_some() {
                    format!(
                        "System {}   Spiel {}\nIntervall {} · Alter {}",
                        show(snap.cpu_system_percent, "%"),
                        show(snap.cpu_process_percent, "%"),
                        show(snap.cpu_window_s, " s"),
                        show(snap.cpu_age_s, " s")
                    )
                } else {
                    "nicht verfügbar".into()
                }
            }
            Field::Ram => {
                if snap.ram_process_gib.is_some() || snap.ram_system_percent.is_some() {
                    format!(
                        "Spiel {}   System {}\nMomentaufnahme · Alter {}",
                        show(snap.ram_process_gib, " GiB"),
                        show(snap.ram_system_percent, "%"),
                        show(snap.ram_age_s, " s")
                    )
                } else {
                    "nicht verfügbar".into()
                }
            }
            Field::Gpu => match snap.gpu_render_ms {
                Some(v) => format!(
                    "{v:.2} ms · 1 Rendergraph\nletztes Update {}",
                    show(snap.gpu_age_s, " s")
                ),
                None => "nicht verfügbar".into(),
            },
            Field::Net => match snap.net {
                Some(n) => format!(
                    "{} · RTT {:.1} ms\nTX {}  RX {}\nFenster {:.1} s",
                    if n.source == NetworkSource::Demonstration {
                        "SIMULATION"
                    } else {
                        "Messung"
                    },
                    n.rtt_ms,
                    show(n.tx_kib_s, " KiB/s"),
                    show(n.rx_kib_s, " KiB/s"),
                    n.measured_window_s
                ),
                None => "nicht verfügbar".into(),
            },
        };
        if text.0 != val {
            text.0 = val;
        }
    }
    let missing = 40_usize.saturating_sub(snap.graph_ms.len());
    for (Spark(idx), mut node, mut bg) in &mut sparks {
        let time = idx
            .checked_sub(missing)
            .and_then(|i| snap.graph_ms.get(i))
            .copied()
            .unwrap_or(0.);
        let height = px((time / 16.667 * 37.).clamp(1., 37.) as f32);
        if node.height != height {
            node.height = height;
        }
        let color = if time > 16.667 {
            WARM
        } else if time > 0. {
            ICE
        } else {
            LINE
        };
        if bg.0 != color {
            bg.0 = color;
        }
    }
}
#[cfg(test)]
mod observer_tests;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentiles_and_bad_samples() {
        let x = summarize(&[1., 2., 3., 100., f64::NAN, -2.]).unwrap();
        assert_eq!(x.frames, 4);
        assert_eq!((x.p50_ms, x.p95_ms, x.p99_ms), (2., 100., 100.));
        assert!(summarize(&[0., f64::NAN]).is_none());
    }
    #[test]
    fn net_clears_and_expires() {
        let mut x = MetricsNetwork::default();
        x.set(
            NetworkSample {
                rtt_ms: 12.,
                tx_kib_s: Some(0.),
                rx_kib_s: None,
                measured_window_s: 1.,
                source: NetworkSource::Demonstration,
            },
            2.,
        );
        assert_eq!(x.current(3.).unwrap().source, NetworkSource::Demonstration);
        assert!(x.current(6.).is_none());
        x.clear();
        assert!(x.current(2.).is_none());
    }
    #[test]
    fn native_panel_visibility_tracks_settings() {
        let mut app = App::new();
        app.init_resource::<MetricsSettings>()
            .init_resource::<MetricsSnapshot>()
            .add_systems(Update, view_settings);
        let id = app
            .world_mut()
            .spawn((
                Overlay,
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        app.update();
        assert_eq!(app.world().get::<Node>(id).unwrap().display, Display::None);
        app.world_mut().resource_mut::<MetricsSettings>().visible = true;
        app.update();
        assert_eq!(app.world().get::<Node>(id).unwrap().display, Display::Flex);
        app.world_mut().resource_mut::<MetricsSettings>().visible = false;
        app.update();
        assert_eq!(app.world().get::<Node>(id).unwrap().display, Display::None);
    }
    #[test]
    fn rejects_nonfinite_and_negative_network_values() {
        let mut n = MetricsNetwork::default();
        n.set(
            NetworkSample {
                rtt_ms: f64::NAN,
                tx_kib_s: None,
                rx_kib_s: Some(1.),
                measured_window_s: 1.,
                source: NetworkSource::Measured,
            },
            5.,
        );
        assert!(n.current(5.).is_none());
        n.set(
            NetworkSample {
                rtt_ms: 20.,
                tx_kib_s: Some(-1.),
                rx_kib_s: None,
                measured_window_s: 1.,
                source: NetworkSource::Measured,
            },
            6.,
        );
        assert!(n.current(6.).is_none());
    }
}
