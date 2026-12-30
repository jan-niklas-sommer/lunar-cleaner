//! Opt-in evidence from Bevy's own render output only. No desktop capture,
//! no audio device and no operating-system pointer or automation.
use super::{Proof, Step};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub(super) struct Frames {
    origin: Option<Instant>,
    last: Option<Instant>,
    pub hold: Option<Instant>,
    pub pending: bool,
    count: usize,
    times: String,
}

impl Frames {
    pub fn new(out: &Path) -> Result<Self, String> {
        fs::create_dir(out.join("frames")).map_err(|e| format!("proof frame directory: {e}"))?;
        Ok(Self {
            origin: None,
            last: None,
            hold: None,
            pending: false,
            count: 0,
            times: String::new(),
        })
    }
    pub fn finish(&self, out: &Path) -> Result<(), &'static str> {
        use std::io::Write;
        if self.count < 2 {
            return Err("insufficient native frames");
        }
        fs::File::create_new(out.join("frames").join("time-ms.txt"))
            .and_then(|mut file| file.write_all(self.times.as_bytes()))
            .map_err(|_| "could not save native frame timing")
    }
}

pub(super) fn request(world: &mut World, proof: &mut Proof) {
    let Some(clip) = proof.frames.as_mut() else {
        return;
    };
    if matches!(
        proof.step,
        Step::Home | Step::Acquire | Step::Loading | Step::Panorama | Step::Finish | Step::Stopped
    ) || proof.waiting.is_some()
        || clip.pending
        || clip.count >= 360
    {
        return;
    }
    let now = Instant::now();
    if clip
        .last
        .is_some_and(|last| now.duration_since(last) < Duration::from_secs_f64(1. / 18.))
    {
        return;
    }
    let ts = now
        .duration_since(*clip.origin.get_or_insert(now))
        .as_millis();
    let i = clip.count;
    clip.pending = true;
    clip.last = Some(now);
    let path = proof.out.join("frames").join(format!("{i:04}.png"));
    world.spawn(Screenshot::primary_window()).observe(
        move |evt: On<ScreenshotCaptured>, mut proof: ResMut<Proof>| {
            if proof.step == Step::Stopped {
                return;
            }
            let Some(image) = evt
                .image
                .clone()
                .try_into_dynamic()
                .ok()
                .filter(|img| (img.width(), img.height()) == proof.size)
            else {
                proof.bad = Some("frame readback unavailable");
                return;
            };
            if !super::absent(&path) || image.to_rgb8().save(&path).is_err() {
                proof.bad = Some("frame write failed");
                return;
            }
            let clip = proof.frames.as_mut().expect("explicit recording");
            clip.pending = false;
            clip.count += 1;
            clip.times.push_str(&format!("{ts}\n"));
        },
    );
}
