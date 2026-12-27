use super::*;
use std::time::Duration;

/// Runs the real sampler, formatter and Bevy change ticks; only inputs/counters
/// are synthetic. No diagnostic instrumentation is compiled into the game.
#[derive(Resource, Default)]
struct Feed(Option<(bool, f32)>);
#[derive(Resource, Default)]
struct Counts {
    settings: u32,
    samples: u32,
    paints: u32,
    graph_writes: u32,
}
fn receive(feed: Res<Feed>, mut settings: ResMut<MetricsSettings>) {
    MetricsSettings::sync_diagnostics(&mut settings, feed.0);
}
fn count_paint(_: In<()>, mut counts: ResMut<Counts>) {
    counts.paints += 1;
}
fn observe(
    s: Res<MetricsSettings>,
    snap: Res<MetricsSnapshot>,
    sparks: Query<(), (With<Spark>, Or<(Changed<Node>, Changed<BackgroundColor>)>)>,
    mut c: ResMut<Counts>,
) {
    c.settings += u32::from(s.is_changed());
    c.samples += u32::from(snap.is_changed());
    c.graph_writes += sparks.iter().count() as u32;
}

fn fixture() -> (App, Entity, Entity) {
    let mut a = App::new();
    a.init_resource::<Feed>()
        .init_resource::<Counts>()
        .init_resource::<DiagnosticsStore>()
        .init_resource::<MetricsNetwork>()
        .init_resource::<MetricsSettings>()
        .init_resource::<MetricsSnapshot>()
        .init_resource::<MetricsFrame>()
        .init_resource::<History>()
        .init_resource::<Time<Real>>()
        .add_systems(PreUpdate, receive)
        .add_systems(
            Update,
            (
                sample,
                view_settings,
                refresh_values.pipe(count_paint).run_if(needs_refresh),
                observe,
            )
                .chain(),
        );
    let panel = a.world_mut().spawn((Overlay, Node::default())).id();
    let headline = a.world_mut().spawn((Field::Headline, Text::new(""))).id();
    for field in [Field::Stats, Field::Cpu, Field::Ram, Field::Gpu, Field::Net] {
        a.world_mut().spawn((field, Text::new("")));
    }
    for n in 0..40 {
        a.world_mut()
            .spawn((Spark(n), Node::default(), BackgroundColor(LINE)));
    }
    (a, panel, headline)
}
fn frames(a: &mut App, n: usize) {
    for _ in 0..n {
        // Exactly 64 Hz so a 250 ms sample interval is exactly 16 updates.
        a.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_nanos(15_625_000));
        a.update();
    }
}

#[test]
fn overlay_observer_counts_real_samples_and_idle_frames() {
    for visible in [false, true] {
        let (mut a, _, headline) = fixture();
        a.world_mut().resource_mut::<Feed>().0 = Some((visible, 1.));
        frames(&mut a, 128);
        let c = a.world().resource::<Counts>();
        assert_eq!(
            (c.settings, c.samples, c.paints),
            (1, 8, if visible { 8 } else { 0 })
        );
        if visible {
            assert!(
                a.world()
                    .get::<Text>(headline)
                    .unwrap()
                    .0
                    .starts_with("64 FPS")
            );
        } else {
            assert!(a.world().get::<Text>(headline).unwrap().0.is_empty());
        }
        let writes = c.graph_writes;
        // The entire sparkline is now stable (headroom/colour unchanged).
        // Even four more visible physical samples must not dirty its UI nodes.
        frames(&mut a, 64);
        let c = a.world().resource::<Counts>();
        assert_eq!(c.graph_writes, writes);
        assert_eq!(
            (c.settings, c.samples, c.paints),
            (1, 12, if visible { 12 } else { 0 })
        );
        eprintln!(
            "E233 overlay visible={visible} ecs_frames=192 settings_ticks={} samples={} format_passes={} stable_graph_writes={}",
            c.settings,
            c.samples,
            c.paints,
            c.graph_writes - writes
        );
    }
}

#[test]
fn overlay_options_normalize_scale_and_reopen_from_latest_sample() {
    let (mut a, panel, headline) = fixture();
    frames(&mut a, 32);
    let initial = a.world().resource::<Counts>().settings;
    let feed = |a: &mut App, f| a.world_mut().resource_mut::<Feed>().0 = f;

    // Not a sample frame? Frame 33 is a sample; first open paints just once.
    feed(&mut a, Some((true, f32::NAN)));
    frames(&mut a, 1);
    assert_eq!(a.world().resource::<Counts>().paints, 1);
    assert_eq!(a.world().get::<Node>(panel).unwrap().display, Display::Flex);
    assert_eq!(a.world().resource::<MetricsSettings>().scale, 1.);
    feed(&mut a, Some((true, 20.)));
    frames(&mut a, 1);
    assert_eq!(a.world().resource::<MetricsSettings>().scale, 1.8);
    feed(&mut a, Some((true, 90.)));
    frames(&mut a, 1);
    assert_eq!(a.world().resource::<Counts>().settings, initial + 2);
    assert_eq!(a.world().resource::<Counts>().paints, 1); // Resize is layout, not a resample.

    feed(&mut a, None);
    frames(&mut a, 1);
    assert_eq!(a.world().get::<Node>(panel).unwrap().display, Display::None);
    assert_eq!(a.world().resource::<MetricsSettings>().scale, 1.8);

    // Data changes while hidden: stale text stays untouched until reopened.
    a.world_mut()
        .resource_mut::<MetricsSnapshot>()
        .frame
        .as_mut()
        .unwrap()
        .fps = 77.;
    frames(&mut a, 1);
    assert!(
        a.world()
            .get::<Text>(headline)
            .unwrap()
            .0
            .starts_with("64 FPS")
    );
    feed(&mut a, Some((true, 1.8)));
    frames(&mut a, 1);
    assert!(
        a.world()
            .get::<Text>(headline)
            .unwrap()
            .0
            .starts_with("77 FPS")
    );
    assert_eq!(a.world().resource::<Counts>().paints, 2);
}
