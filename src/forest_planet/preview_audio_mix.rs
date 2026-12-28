//! E247 opt-in loop seam and gain preparation for the existing authored PCM
//! cues. Not a sound generator, new assets, playback state or balancing owner.
//! Caller decides which *continuous* cues to treat and their individual mix
//! targets. Impulses, original WAVs and tool cadence remain unchanged.
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MixError {
    InvalidSampleRate,
    InvalidSamples,
    InvalidSettings,
    TooShortForCrossfade,
    WaveTooLong,
}
impl fmt::Display for MixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for MixError {}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PcmStats {
    pub frames: usize,
    pub peak: f32,
    pub rms: f64,
    pub dc: f64,
    pub loop_jump: f32,
    /// Greatest actual adjacent-sample change inside the clip (diagnostic).
    pub max_adjacent_jump: f32,
}
/// Same normalized mono float range as the existing PcmClip decoder.
pub fn pcm_stats(samples: &[f32]) -> Result<PcmStats, MixError> {
    if samples.is_empty() || samples.iter().any(|s| !s.is_finite() || s.abs() > 1.) {
        return Err(MixError::InvalidSamples);
    }
    let (mut peak, mut square, mut sum) = (0f32, 0f64, 0f64);
    for &s in samples {
        peak = peak.max(s.abs());
        sum += s as f64;
        square += (s as f64).powi(2);
    }
    Ok(PcmStats {
        frames: samples.len(),
        peak,
        rms: (square / samples.len() as f64).sqrt(),
        dc: sum / samples.len() as f64,
        loop_jump: (samples[0] - samples[samples.len() - 1]).abs(),
        max_adjacent_jump: samples
            .windows(2)
            .map(|p| (p[0] - p[1]).abs())
            .fold(0., f32::max),
    })
}
fn rate_valid(rate: u32) -> bool {
    (8_000..=192_000).contains(&rate)
}
fn pcm_valid(samples: &[f32], rate: u32) -> Result<PcmStats, MixError> {
    if !rate_valid(rate) {
        return Err(MixError::InvalidSampleRate);
    }
    if samples.len() > rate as usize * 120 {
        return Err(MixError::WaveTooLong);
    }
    pcm_stats(samples)
}
fn valid_peak(v: f32) -> bool {
    v.is_finite() && v > 0. && v <= 1.
}

/// The caller controls the actual crossfade duration and allowable timing
/// deviation. The 100ms/10% guards are algorithmic limits, not recommended
/// settings: longer changes must be authored intentionally, not hidden here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopSettings {
    pub crossfade_seconds: f64,
    pub max_shorten_fraction: f64,
    pub peak_ceiling: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopReport {
    pub before: PcmStats,
    pub after: PcmStats,
    pub sample_rate: u32,
    pub overlap_frames: usize,
    pub removed_frames: usize,
    /// Uniform gain applied only if needed for coherent equal-power overlap or
    /// caller headroom. There is no sample-by-sample clipping or compression.
    pub headroom_gain: f64,
}
impl LoopReport {
    pub fn original_seconds(self) -> f64 {
        self.before.frames as f64 / self.sample_rate as f64
    }
    pub fn treated_seconds(self) -> f64 {
        self.after.frames as f64 / self.sample_rate as f64
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedLoop {
    pub samples: Vec<f32>,
    pub report: LoopReport,
}

/// Overlap the last N frames with the first N frames using cos/sin equal-power
/// weights. Preserve the middle unchanged (unless global headroom is needed).
/// Then rotate the resulting period to the middle of the overlap, duplicating
/// only that one sample: both exact cyclic endpoints equal, zero DC step, with
/// one natural one-sample hold rather than a hard phase reset. Output is
/// len-N+1; original cadence differs by at most the caller's short cap.
pub fn prepare_loop(
    samples: &[f32],
    sample_rate: u32,
    settings: LoopSettings,
) -> Result<PreparedLoop, MixError> {
    let before = pcm_valid(samples, sample_rate)?;
    if !settings.crossfade_seconds.is_finite()
        || settings.crossfade_seconds <= 0.
        || settings.crossfade_seconds > 0.1
        || !settings.max_shorten_fraction.is_finite()
        || settings.max_shorten_fraction <= 0.
        || settings.max_shorten_fraction > 0.1
        || !valid_peak(settings.peak_ceiling)
    {
        return Err(MixError::InvalidSettings);
    }
    let length = samples.len();
    let requested = (settings.crossfade_seconds * sample_rate as f64).round() as usize;
    let allowed = (length as f64 * settings.max_shorten_fraction).floor() as usize + 1;
    let n = requested.min(allowed).min(length.saturating_sub(2) / 2);
    if n < 3 {
        return Err(MixError::TooShortForCrossfade);
    }
    let mut overlap = Vec::with_capacity(n);
    for i in 0..n {
        let tail = samples[length - n + i] as f64;
        let head = samples[i] as f64;
        let v = if i == 0 {
            tail
        } else if i == n - 1 {
            head
        } else {
            let t = i as f64 / (n - 1) as f64 * std::f64::consts::FRAC_PI_2;
            tail * t.cos() + head * t.sin()
        };
        overlap.push(v);
    }
    let core = &samples[n..length - n];
    let peak = overlap
        .iter()
        .map(|x| x.abs())
        .fold(0., f64::max)
        .max(core.iter().map(|s| s.abs() as f64).fold(0., f64::max));
    let headroom_gain = if peak > settings.peak_ceiling as f64 {
        settings.peak_ceiling as f64 / peak
    } else {
        1.
    };
    let mid = n / 2;
    let mut out = Vec::with_capacity(length - n + 1);
    out.extend(overlap[mid..].iter().map(|x| (x * headroom_gain) as f32));
    out.extend(core.iter().map(|x| (*x as f64 * headroom_gain) as f32));
    out.extend(overlap[..=mid].iter().map(|x| (x * headroom_gain) as f32));
    let after = pcm_stats(&out)?;
    Ok(PreparedLoop {
        samples: out,
        report: LoopReport {
            before,
            after,
            sample_rate,
            overlap_frames: n,
            removed_frames: n - 1,
            headroom_gain,
        },
    })
}

/// Tune each cue separately. Partial log-domain blend preserves authored
/// dynamics instead of forcing all tools equally loud. `min_gain` and
/// `max_gain` bound adjustments; peak safety may always lower gain further.
/// `target_rms` is caller-specified per tool, not a production default here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainSettings {
    pub target_rms: f64,
    pub strength: f64,
    pub min_gain: f64,
    pub max_gain: f64,
    pub peak_ceiling: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GainReport {
    pub before: PcmStats,
    pub target_rms: f64,
    pub requested_gain: f64,
    pub applied_gain: f64,
    pub expected_rms: f64,
    pub expected_peak: f64,
    pub peak_limited: bool,
}
pub fn calibrate_gain(samples: &[f32], settings: GainSettings) -> Result<GainReport, MixError> {
    let before = pcm_stats(samples)?;
    if !settings.target_rms.is_finite()
        || settings.target_rms <= 0.
        || settings.target_rms > 1.
        || !settings.strength.is_finite()
        || !(0.0..=1.0).contains(&settings.strength)
        || !settings.min_gain.is_finite()
        || !settings.max_gain.is_finite()
        || settings.min_gain <= 0.
        || settings.max_gain < settings.min_gain
        || settings.max_gain > 16.
        || !valid_peak(settings.peak_ceiling)
    {
        return Err(MixError::InvalidSettings);
    }
    let requested_gain = if before.rms == 0. {
        1.
    } else {
        ((settings.target_rms / before.rms).ln() * settings.strength)
            .exp()
            .clamp(settings.min_gain, settings.max_gain)
    };
    let safe = if before.peak > 0. {
        settings.peak_ceiling as f64 / before.peak as f64
    } else {
        requested_gain
    };
    let applied_gain = requested_gain.min(safe);
    Ok(GainReport {
        before,
        target_rms: settings.target_rms,
        requested_gain,
        applied_gain,
        expected_rms: before.rms * applied_gain,
        expected_peak: before.peak as f64 * applied_gain,
        peak_limited: applied_gain < requested_gain,
    })
}
/// Bake a calibrated level before passing the clip to the existing playback
/// (whose runtime gain is bounded to <=1). Reject clipping rather than clip.
pub fn apply_gain(samples: &[f32], gain: f64) -> Result<Vec<f32>, MixError> {
    let stats = pcm_stats(samples)?;
    if !gain.is_finite() || gain < 0. || gain > 16. || stats.peak as f64 * gain > 1. + f64::EPSILON
    {
        return Err(MixError::InvalidSettings);
    }
    let out = samples
        .iter()
        .map(|x| (*x as f64 * gain) as f32)
        .collect::<Vec<_>>();
    pcm_stats(&out)?;
    Ok(out)
}
/// Lossless normalized float32 mono RIFF/WAVE bytes accepted by the existing
/// PcmClip::from_wav. Original tracked WAVs stay unchanged. Use only in memory
/// at asset setup; never on audio thread or on a per-frame/per-heat receipt.
pub fn encode_float_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, MixError> {
    pcm_valid(samples, sample_rate)?;
    let data_len = samples
        .len()
        .checked_mul(4)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(MixError::WaveTooLong)?;
    let riff_len = data_len.checked_add(36).ok_or(MixError::WaveTooLong)?;
    let mut wav = Vec::with_capacity(data_len as usize + 44);
    wav.extend(b"RIFF");
    wav.extend(riff_len.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(3u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(sample_rate.to_le_bytes());
    wav.extend((sample_rate * 4).to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(32u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_len.to_le_bytes());
    for x in samples {
        wav.extend(x.to_le_bytes());
    }
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> LoopSettings {
        LoopSettings {
            crossfade_seconds: 0.020,
            max_shorten_fraction: 0.025,
            peak_ceiling: 0.95,
        }
    }
    #[test]
    fn equal_power_endpoint_headroom_and_exact_core() {
        let input = (0..48000)
            .map(|i| if i < 24000 { 0.95 } else { -0.95 })
            .collect::<Vec<_>>();
        let prepared = prepare_loop(&input, 48000, settings()).unwrap();
        let rep = prepared.report;
        assert_eq!(rep.before.loop_jump, 1.9);
        assert_eq!(rep.after.loop_jump, 0.);
        assert_eq!(prepared.samples.first(), prepared.samples.last());
        assert_eq!(rep.overlap_frames, 960);
        assert_eq!(rep.removed_frames, 959);
        assert!(
            rep.treated_seconds()
                >= rep.original_seconds() * (1. - settings().max_shorten_fraction)
        );
        assert_eq!(rep.headroom_gain, 1.);
        let core_start = rep.overlap_frames - rep.overlap_frames / 2;
        assert_eq!(
            &prepared.samples[core_start..core_start + input.len() - 2 * rep.overlap_frames],
            &input[rep.overlap_frames..input.len() - rep.overlap_frames]
        );
        let coherent = prepare_loop(&vec![1.; 48000], 48000, settings()).unwrap();
        assert!(coherent.report.headroom_gain < 0.7);
        assert!(coherent.report.after.peak <= 0.95);
        assert_eq!(coherent.report.after.loop_jump, 0.);
        assert!(coherent.samples.iter().all(|s| s.is_finite() && *s > 0.));
        let silence = prepare_loop(&vec![0.; 4800], 48000, settings()).unwrap();
        assert_eq!(silence.report.after.rms, 0.);
        assert_eq!(silence.report.headroom_gain, 1.);
    }
    #[test]
    fn calibration_respects_individual_targets_and_no_clipping() {
        let quiet = vec![0.015f32; 4800];
        let loud = vec![0.25f32; 4800];
        let base = GainSettings {
            target_rms: 0.045,
            strength: 0.75,
            min_gain: 0.5,
            max_gain: 4.,
            peak_ceiling: 0.9,
        };
        let q = calibrate_gain(&quiet, base).unwrap();
        let l = calibrate_gain(
            &loud,
            GainSettings {
                target_rms: 0.13,
                ..base
            },
        )
        .unwrap();
        assert!(q.applied_gain > 1. && l.applied_gain < 1. && l.expected_rms > q.expected_rms);
        assert!(l.expected_rms / q.expected_rms < 0.25 / 0.015);
        let mut spiky = vec![0.001; 4800];
        spiky[12] = 1.;
        let r = calibrate_gain(
            &spiky,
            GainSettings {
                target_rms: 0.9,
                min_gain: 2.,
                max_gain: 16.,
                ..base
            },
        )
        .unwrap();
        assert!(r.peak_limited && r.applied_gain < 2.);
        let scaled = apply_gain(&spiky, r.applied_gain).unwrap();
        assert!(pcm_stats(&scaled).unwrap().peak <= 0.9);
        assert!(apply_gain(&spiky, 1.1).is_err());
        assert!(calibrate_gain(&[f32::NAN], base).is_err());
        assert!(prepare_loop(&[0.; 4], 48000, settings()).is_err());
        assert!(prepare_loop(&[0.; 4], 1, settings()).is_err());
        let quiet_bytes =
            encode_float_wav(&apply_gain(&quiet, q.applied_gain).unwrap(), 48000).unwrap();
        assert_eq!(&quiet_bytes[..4], b"RIFF");
        assert_eq!(&quiet_bytes[8..12], b"WAVE");
        assert_eq!(
            u16::from_le_bytes(quiet_bytes[20..22].try_into().unwrap()),
            3
        );
        assert_eq!(quiet_bytes.len(), quiet.len() * 4 + 44);
    }
    // Test only: decode actual tracked original PCM16 fixture (production
    // uses existing PcmClip decoder; don't add a second production WAV parser).
    fn pcm16_fixture(path: &std::path::Path) -> (Vec<f32>, u32) {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(&bytes[..4], b"RIFF");
        let mut i = 12;
        let mut rate = 0;
        let mut channels = 0;
        let mut samples = Vec::new();
        while i + 8 <= bytes.len() {
            let n = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
            let start = i + 8;
            let b = &bytes[start..start + n];
            if &bytes[i..i + 4] == b"fmt " {
                assert_eq!(u16::from_le_bytes(b[0..2].try_into().unwrap()), 1);
                channels = u16::from_le_bytes(b[2..4].try_into().unwrap()) as usize;
                rate = u32::from_le_bytes(b[4..8].try_into().unwrap());
                assert_eq!(u16::from_le_bytes(b[14..16].try_into().unwrap()), 16);
            }
            if &bytes[i..i + 4] == b"data" {
                for frame in b.chunks_exact(2 * channels) {
                    samples.push(
                        frame
                            .chunks_exact(2)
                            .map(|x| i16::from_le_bytes(x.try_into().unwrap()) as f32 / 32768.)
                            .sum::<f32>()
                            / channels as f32,
                    );
                }
            }
            i = start + n + n % 2;
        }
        (samples, rate)
    }
    #[test]
    fn actual_original_effect_loops_seam_and_mix_measurements() {
        let root = std::env::var_os("FOREST_AUDIO_TEST_ROOT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/audio")
            });
        let cues = [
            "world/burner.wav",
            "tools/feuerzeug.wav",
            "tools/sturmfeuerzeug.wav",
            "tools/bunsenbrenner.wav",
            "tools/unkrautbrenner.wav",
            "tools/doppel_unkrautbrenner.wav",
            "tools/flammenwerfer.wav",
            "tools/grosser_flammenwerfer.wav",
            "tools/lava_gun.wav",
        ];
        let mut measurements = Vec::new();
        for cue in cues {
            let (samples, rate) = pcm16_fixture(&root.join(cue));
            let p = prepare_loop(&samples, rate, settings()).unwrap();
            let r = p.report;
            assert_eq!(r.after.loop_jump, 0.);
            assert!(r.after.peak <= 0.95);
            assert!(r.treated_seconds() >= r.original_seconds() * 0.975);
            assert_eq!(r.before.frames - r.after.frames, r.removed_frames);
            let rel = (r.before.rms - r.after.rms).abs() / r.before.rms.max(1e-8);
            assert!(rel < 0.08, "{cue} crossfade changed RMS by {rel}");
            println!(
                "LOOP_PCM {cue} duration={:.6}->{:.6}s seam={:.7}->{:.7} rms={:.7}->{:.7} peak={:.7} gain={:.7}",
                r.original_seconds(),
                r.treated_seconds(),
                r.before.loop_jump,
                r.after.loop_jump,
                r.before.rms,
                r.after.rms,
                r.after.peak,
                r.headroom_gain
            );
            measurements.push((cue, p.samples));
        }
        let q = &measurements
            .iter()
            .find(|(name, _)| *name == "tools/feuerzeug.wav")
            .unwrap()
            .1;
        let l = &measurements
            .iter()
            .find(|(name, _)| *name == "tools/grosser_flammenwerfer.wav")
            .unwrap()
            .1;
        let g = GainSettings {
            target_rms: 0.045,
            strength: 0.75,
            min_gain: 0.45,
            max_gain: 4.,
            peak_ceiling: 0.9,
        };
        let q = calibrate_gain(q, g).unwrap();
        let l = calibrate_gain(
            l,
            GainSettings {
                target_rms: 0.13,
                ..g
            },
        )
        .unwrap();
        assert!(
            q.expected_rms > q.before.rms
                && l.expected_rms < l.before.rms
                && l.expected_rms > q.expected_rms
        );
        println!(
            "CALIBRATION_FIXTURE quiet={:.7}->{:.7} loud={:.7}->{:.7}; targets test-only, not production balance",
            q.before.rms, q.expected_rms, l.before.rms, l.expected_rms
        );
    }
}
