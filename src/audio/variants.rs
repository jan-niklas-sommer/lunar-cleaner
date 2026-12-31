//! Short Foley alternates. Decode once on load, select once per new voice.
//! A looping source keeps its selected samples until the next real start.
use super::PcmClip;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub(super) struct Takes {
    other: [Arc<[f32]>; 3],
    state: AtomicU32,
}

// Low nibble = remaining takes, bits 4..5 = previous take. Use a shuffled
// bag so all four get a turn, excluding the previous take at bag boundaries.
// First play retains the approved original, also for the PCM identity audit.
fn draw(state: u32) -> (usize, u32) {
    let remaining = state & 15;
    let last = (state >> 4) & 3;
    let bag = if remaining == 0 { 15 } else { remaining };
    let allowed = if remaining == 15 {
        1
    } else if remaining == 0 {
        bag & !(1 << last)
    } else {
        bag
    };
    let seed = (state >> 6).wrapping_mul(1664525).wrapping_add(1013904223) & 0x03ff_ffff;
    let rank = ((seed as u64 * allowed.count_ones() as u64) >> 26) as usize;
    let index = (0usize..4)
        .filter(|&i| allowed & (1 << i) != 0)
        .nth(rank)
        .unwrap();
    (
        index,
        (seed << 6) | ((index as u32) << 4) | (bag & !(1 << index)),
    )
}

impl Takes {
    pub(super) fn select(&self, original: &Arc<[f32]>) -> Arc<[f32]> {
        // A clip may be shared between local and remote playback. Only the
        // draw needs atomicity. Sample arrays never change after loading.
        let mut old = self.state.load(Ordering::Relaxed);
        loop {
            let (index, new) = draw(old);
            match self
                .state
                .compare_exchange_weak(old, new, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => {
                    return if index == 0 {
                        original.clone()
                    } else {
                        self.other[index - 1].clone()
                    };
                }
                Err(seen) => old = seen,
            }
        }
    }
}

macro_rules! bank {
    ($($dir:literal => [$($name:literal),+]),+ $(,)?) => {
        const BANK: &[(&str, &[u8])] = &[
            $($((
                concat!("audio/", $dir, "/", $name, ".wav"),
                include_bytes!(concat!("../../assets/audio/variants/", $name, ".pcm")),
            ),)+)+
        ];
    };
}

bank! {
    "world" => ["step_ice", "step_ground", "jetpack_ignite", "jetpack_cool"],
    "tools" => ["feuerzeug_ignite", "ice_hiss", "atem", "feuerstock",
        "feuerzeug", "sturmfeuerzeug", "bunsenbrenner", "unkrautbrenner",
        "doppel_unkrautbrenner", "flammenwerfer", "grosser_flammenwerfer", "lava_gun",
        "lavawerfer", "impact_lava", "plasmapistole", "plasmagewehr",
        "impact_plasma", "plasmawerfer", "impact_plasmaball"],
    "menu" => ["focus", "activate", "back"],
}

impl PcmClip {
    pub fn with_variants(mut self, path: &str) -> Result<Self, &'static str> {
        let Some(&(_, bytes)) = BANK.iter().find(|entry| entry.0 == path) else {
            return Ok(self);
        };
        let size = self.data.len() * 2;
        if self.rate.get() != 48000 || bytes.len() != 3 * size {
            return Err("Foley-Varianten passen nicht zur Länge oder Abtastrate");
        }
        let other = std::array::from_fn(|i| {
            bytes[i * size..(i + 1) * size]
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.)
                .collect::<Vec<_>>()
                .into()
        });
        let seed = path
            .bytes()
            .fold(0u32, |v, b| v.wrapping_mul(31).wrapping_add(b as u32));
        // A full initial bag forces A first. Subsequent bags start with mask zero.
        self.takes = Some(Arc::new(Takes {
            other,
            state: AtomicU32::new((seed << 6) | 15),
        }));
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    #[test]
    fn original_then_balanced_non_repeating_bags() {
        let mut state = 15;
        let (first, next) = draw(state);
        assert_eq!(first, 0);
        assert_eq!(next & 15, 14);
        let mut last = 4;
        for _ in 0..256 {
            let mut used = 0;
            for _ in 0..4 {
                let (i, next) = draw(state);
                assert_ne!(last, i);
                used |= 1u32 << i;
                last = i;
                state = next;
            }
            assert_eq!(used, 15);
        }
    }

    #[test]
    fn shared_handles_preserve_first_take_and_timing() {
        assert_eq!(BANK.len(), 26);
        for &(path, _) in BANK {
            let raw = std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("assets")
                    .join(path),
            )
            .unwrap();
            let original = PcmClip::from_wav(&raw).unwrap();
            let clip = original.clone().with_variants(path).unwrap();
            assert!(clip.decoder().eq(original.decoder()), "{path}");
            let second = clip.clone().decoder().collect::<Vec<_>>();
            assert_eq!(second.len(), original.data.len());
            assert_ne!(second.as_slice(), original.data.as_ref(), "{path}");
        }
    }
}
