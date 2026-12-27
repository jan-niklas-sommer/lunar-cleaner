//! E187 isolated report workflow. The core game owns the real view classification and E191 registration.
pub mod data;
pub mod ui;
pub use data::*;

use super::metrics::{MetricsSnapshot, NetworkSource};
/// Explicit adapter: no serde serialization of the complete E172 snapshot or histories.
/// Demonstration network samples are never exported as measurements.
pub fn selected_numeric_snapshot(snapshot: &MetricsSnapshot) -> NumericMetrics {
    let valid_age =
        |age: Option<f64>| age.is_some_and(|x| x.is_finite() && (0.0..=5.0).contains(&x));
    let frame = snapshot.frame;
    let net = snapshot.net.filter(|v| v.source == NetworkSource::Measured);
    NumericMetrics {
        frame_count: frame.map(|f| f.frames),
        mean_ms: frame.map(|f| f.mean_ms),
        p95_ms: frame.map(|f| f.p95_ms),
        fps: frame.map(|f| f.fps),
        gpu_render_ms: snapshot
            .gpu_render_ms
            .filter(|_| valid_age(snapshot.gpu_age_s)),
        cpu_process_percent: snapshot
            .cpu_process_percent
            .filter(|_| valid_age(snapshot.cpu_age_s)),
        ram_process_gib: snapshot
            .ram_process_gib
            .filter(|_| valid_age(snapshot.ram_age_s)),
        net_rtt_ms: net.map(|n| n.rtt_ms),
        net_tx_kib_s: net.and_then(|n| n.tx_kib_s),
        net_rx_kib_s: net.and_then(|n| n.rx_kib_s),
    }
}
