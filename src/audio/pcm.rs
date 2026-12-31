//! Kleine, überprüfte PCM-WAV-Einlesung. Kein Codec-Download: fertig
//! dekodierte Samples liegen im Asset, der Audiothread liest nur noch Arc-Daten.
#[path = "variants.rs"]
mod variants;

use bevy::{
    audio::{ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
    reflect::TypePath,
};
use std::{sync::Arc, time::Duration};

#[derive(Asset, TypePath, Clone)]
pub struct PcmClip {
    takes: Option<Arc<variants::Takes>>,
    data: Arc<[f32]>,
    rate: SampleRate,
    start_frame: usize,
}
impl PcmClip {
    pub fn from_wav(bytes: &[u8]) -> Result<Self, &'static str> {
        fn u16_at(b: &[u8], i: usize) -> Option<u16> {
            Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
        }
        fn u32_at(b: &[u8], i: usize) -> Option<u32> {
            Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
        }
        if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err("kein RIFF/WAVE");
        }
        let mut i = 12usize;
        let mut fmt = None;
        let mut raw = None;
        while i.checked_add(8).is_some_and(|end| end <= bytes.len()) {
            let id = &bytes[i..i + 4];
            let len = u32_at(bytes, i + 4).ok_or("Chunklänge")? as usize;
            let start = i + 8;
            let end = start
                .checked_add(len)
                .filter(|v| *v <= bytes.len())
                .ok_or("abgebrochener Chunk")?;
            if id == b"fmt " {
                fmt = Some(&bytes[start..end]);
            } else if id == b"data" {
                raw = Some(&bytes[start..end]);
            }
            i = end.checked_add(len % 2).ok_or("Chunklänge")?;
        }
        let fmt = fmt.ok_or("fmt fehlt")?;
        let raw = raw.ok_or("data fehlt")?;
        let mut typ = u16_at(fmt, 0).ok_or("Format")?;
        let channels = u16_at(fmt, 2).ok_or("Kanäle")? as usize;
        let rate = SampleRate::new(u32_at(fmt, 4).ok_or("Samplerate")?).ok_or("Samplerate null")?;
        let align = u16_at(fmt, 12).ok_or("Blockgröße")? as usize;
        let bits = u16_at(fmt, 14).ok_or("Bittiefe")?;
        // WAVE_FORMAT_EXTENSIBLE mit PCM- oder Float-GUID.
        if typ == 0xfffe {
            typ = u16_at(fmt, 24).ok_or("Subformat")?;
        }
        if !(channels == 1 || channels == 2) || !(8_000..=192_000).contains(&rate.get()) {
            return Err("unbekannte Kanalzahl/Samplerate");
        }
        if !matches!((typ, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
            return Err("nicht unterstütztes PCM-Format");
        }
        let stride = bits as usize / 8;
        if align != channels * stride || raw.is_empty() || raw.len() % align != 0 {
            return Err("fehlerhafte Sampleblöcke");
        }
        // Soundeffekte und Motorloops sind kurz; beschädigte riesige Dateien abweisen.
        if raw.len() / align > rate.get() as usize * 120 {
            return Err("Clip länger als 120 s");
        }
        let mut data = Vec::with_capacity(raw.len() / align);
        for frame in raw.chunks_exact(align) {
            let mut sum = 0.0f32;
            for x in frame.chunks_exact(stride) {
                let sample = match (typ, bits) {
                    (1, 8) => (x[0] as f32 - 128.0) / 128.0,
                    (1, 16) => i16::from_le_bytes(x.try_into().unwrap()) as f32 / 32768.0,
                    (1, 24) => i32::from_le_bytes([0, x[0], x[1], x[2]]) as f32 / 2147483648.0,
                    (1, 32) => i32::from_le_bytes(x.try_into().unwrap()) as f32 / 2147483648.0,
                    (3, 32) => f32::from_le_bytes(x.try_into().unwrap()),
                    _ => unreachable!(),
                };
                if !sample.is_finite() {
                    return Err("nicht endlicher Samplewert");
                }
                sum += sample.clamp(-1.0, 1.0);
            }
            data.push(sum / channels as f32); // Mono-Quellen für räumliche Wiedergabe.
        }
        Ok(Self {
            data: data.into(),
            takes: None,
            rate,
            start_frame: 0,
        })
    }
    // Inspect the exact loaded WAV without consuming a randomized playback slot.
    #[cfg(test)]
    pub(crate) fn original_samples(&self) -> &[f32] {
        &self.data
    }
    pub fn seconds(&self) -> f32 {
        self.data.len() as f32 / self.rate.get() as f32
    }
    pub(super) fn frames(&self) -> usize {
        self.data.len()
    }
    pub(super) fn sample_rate_hz(&self) -> u32 {
        self.rate.get()
    }
    /// Full original PCM handle for the existing streaming seat mixer. This
    /// is an Arc clone on the loader, not a decoder start or copied samples.
    pub(crate) fn original_arc(&self) -> Arc<[f32]> {self.data.clone()}
    /// Choose one take exactly once at a genuine layer start, using the same
    /// atomic shuffled bag as the ordinary decoder. No allocation or I/O.
    pub(crate) fn start_take(&self) -> usize {self.takes.as_ref().map_or(0,|bank|bank.select_index())}
    /// Read immutable PCM for an already selected take. No redraw or Arc
    /// refcount traffic on the per-sample seat callback.
    pub(crate) fn samples_for_take(&self,index:usize)->&[f32] {
        self.takes.as_ref().and_then(|bank|bank.samples(index)).unwrap_or(&self.data).as_ref()
    }
    /// A cheap rotated full-length PCM view. Bevy's normal LOOP repeats
    /// the entire decoder sequence, offset -> end -> zero -> offset.
    /// No seek of a running voice or loop of only the remaining tail.
    pub(super) fn at_phase(&self, frame: u32) -> Self {
        Self {
            data: self.data.clone(),
            rate: self.rate,
            takes: self.takes.clone(),
            start_frame: frame as usize % self.data.len(),
        }
    }
}
pub struct PcmStream {
    data: Arc<[f32]>,
    rate: SampleRate,
    at: usize,
    start_frame: usize,
}
impl Iterator for PcmStream {
    type Item = f32;
    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.data.len() {
            return None;
        }
        let index = self.start_frame + self.at;
        let x = self.data[if index >= self.data.len() {
            index - self.data.len()
        } else {
            index
        }];
        self.at += 1;
        Some(x)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.data.len().saturating_sub(self.at);
        (n, Some(n))
    }
}
impl Source for PcmStream {
    fn current_span_len(&self) -> Option<usize> {
        if self.at >= self.data.len() {
            Some(0)
        } else {
            None
        }
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(1).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.data.len() as f64 / self.rate.get() as f64,
        ))
    }
}
impl Decodable for PcmClip {
    type Decoder = PcmStream;
    fn decoder(&self) -> Self::Decoder {
        PcmStream {
            data: self.takes.as_ref().map_or_else(|| self.data.clone(), |bank| bank.select(&self.data)),
            rate: self.rate,
            at: 0,
            start_frame: self.start_frame,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_mono_dauer_und_samplefluss() {
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend(40u32.to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(48000u32.to_le_bytes());
        wav.extend(96000u32.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend(4u32.to_le_bytes());
        wav.extend(16384i16.to_le_bytes());
        wav.extend((-16384i16).to_le_bytes());
        let clip = PcmClip::from_wav(&wav).unwrap();
        assert_eq!(clip.decoder().collect::<Vec<_>>(), vec![0.5, -0.5]);
        let rotated = clip.at_phase(1);
        assert!(std::sync::Arc::ptr_eq(&rotated.data, &clip.data));
        assert_eq!(rotated.decoder().collect::<Vec<_>>(), vec![-0.5, 0.5]);
        assert_eq!(rotated.decoder().collect::<Vec<_>>(), vec![-0.5, 0.5]);
        assert_eq!(rotated.seconds(), clip.seconds());
        assert_eq!(rotated.frames(), 2);
        assert_eq!(
            clip.at_phase(3).decoder().collect::<Vec<_>>(),
            vec![-0.5, 0.5]
        );
        assert!(PcmClip::from_wav(&wav[..45]).is_err());
    }
}
