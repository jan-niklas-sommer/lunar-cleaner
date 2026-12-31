//! Seat renderer. A single stereo Bevy source keeps the engine, emitter and
//! snow contact on one sample clock. File I/O is confined to the game thread.
use crate::pcm::PcmClip;
use bevy::{
    audio::{ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
    reflect::TypePath,
};
use std::{
    fs::File,
    io::{self, Seek, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

pub(super) const RATE: u32 = 48000;
const BLOCK: usize = 128;
const ENGINES: [&str; 4] = [
    "road/g_klasse",
    "air/cessna",
    "road/unimog",
    "air/hovercraft",
];
const DEVICES: [Option<&str>; 4] = [None, None, Some("grosser_flammenwerfer"), Some("lava_gun")];

#[derive(Clone, Copy, Default)]
pub(super) struct Layer {
    pub left: f32,
    pub right: f32,
    pub speed: f32,
    pub filter: f32,
    // Only the real local Fieldbook cockpit requests original cabin PCM.
    // All outside/device/contact/UFO/legacy targets leave this zero.
    pub cabin: f32,
}

pub(super) type Target = [[Layer; 4]; 5];
type Bank = [[Option<Clip>; 4]; 5];

#[derive(Clone)]
struct Clip {
    samples: Arc<[f32]>,
    step: f64,
    // Original corresponding cabin take, sharing the SAME phase index and
    // loop period, not an independently started engine voice.
    cabin: Option<Arc<[f32]>>,
    // Only canonical heat/contact Foley retains a predecoded variant bank.
    // Cloned contact clips share its one atomic bag; engine/cabin/UFO originals
    // have None and retain their existing sample clock.
    variants: Option<PcmClip>,
}

fn load(path: &Path,variant_path:Option<&str>) -> Option<Clip> {
    let clip = std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| PcmClip::from_wav(&bytes).and_then(|clip|match variant_path{
            Some(relative)=>clip.with_variants(relative),None=>Ok(clip),
        }).map_err(str::to_string))
        .map_err(|e| {
            warn!(
                "Fahrzeugton {} fehlt oder ist unlesbar: {e}",
                path.display()
            )
        })
        .ok()?;
    // Loading is not a voice start. Never consume a bag draw here, and keep
    // all decoded storage alive until the seat bank is destroyed.
    Some(Clip {
        step: clip.sample_rate_hz() as f64 / RATE as f64,
        samples: clip.original_arc(),
        cabin: None,
        variants: variant_path.map(|_|clip),
    })
}

// The eight actual original Firing Order idle/load cabin/outside pairs each
// have PCM16 mono 48 kHz, 129600 samples, full 2.7 s loop and identical
// state RPM/throttle metadata (not a claim of live simulated engine RPM).
const ENGINE_PAIR_FRAMES:usize=129_600;
const ENGINE_PAIR_BYTES:u64=259_244;
fn engine_pair(root:&Path,engine:&str,state:&str,original_cabin:bool)->Option<Clip>{
    let mut outside=load(&root.join(format!("engines/{engine}_{state}_outside.wav")),None)?;
    if !original_cabin{return Some(outside);}
    let path=root.join(format!("engines/{engine}_{state}_cabin.wav"));
    // Preserve the deployed original outside clip and historical cockpit LP
    // whenever the matching bounded cabin payload is absent/incompatible.
    if !std::fs::metadata(&path).is_ok_and(|m|m.is_file()&&m.len()==ENGINE_PAIR_BYTES){
        warn!("Originaler Kabinenklang fehlt oder hat andere Groesse: {}",path.display());
        return Some(outside);
    }
    if outside.step!=1.||outside.samples.len()!=ENGINE_PAIR_FRAMES{
        warn!("Originaler Aussenklang passt nicht zum Kabinenpaar: {engine}/{state}");
        return Some(outside);
    }
    if let Some(cabin)=load(&path,None).filter(|c|c.step==outside.step&&c.samples.len()==outside.samples.len()){
        outside.cabin=Some(cabin.samples);
    }else{
        warn!("Originaler Kabinenklang passt nicht zum Aussenloop: {}",path.display());
    }
    Some(outside)
}

#[derive(Asset, TypePath, Clone)]
pub(in super::super) struct SeatSource {
    bank: Arc<Bank>,
    pub(super) target: Arc<Mutex<Target>>,
    tap: Option<Tap>,
}

impl SeatSource {
    pub(super) fn load(root: &Path, original_cabin:bool) -> Self {
        let root = root.join("audio");
        let contact = load(&root.join("tools/ice_hiss.wav"),Some("audio/tools/ice_hiss.wav"));
        let bank = std::array::from_fn(|i| {
            if i == super::UFO {
                let read = |name| load(&root.join(format!("waldflotte/ufo_{name}.wav")),None);
                return [read("hover"), read("flight"), read("beam"), contact.clone()];
            }
            let engine=|name|engine_pair(&root,ENGINES[i],name,original_cabin);
            [
                engine("idle"),
                engine("load"),
                DEVICES[i].and_then(|name|load(&root.join(format!("tools/{name}.wav")),Some(&format!("audio/tools/{name}.wav")))),
                DEVICES[i].and(contact.clone()),
            ]
        });
        Self {
            bank: Arc::new(bank),
            target: default(),
            tap: std::env::var_os("FOREST_FLEET_AUDIO_PROOF")
                .map(|_| Arc::new(Mutex::new(Vec::with_capacity(RATE as usize * 8)))),
        }
    }

    pub(super) fn capture(&self) -> Option<Capture> {
        let tap = self.tap.clone()?;
        let root = std::env::var_os("FOREST_FLEET_AUDIO_PROOF")?;
        let path = Path::new(&root).join("sitzmix.wav");
        let file = std::fs::create_dir_all(root)
            .and_then(|_| File::create(&path))
            .map_err(|e| warn!("Sitzmix-Beleg {}: {e}", path.display()))
            .ok()?;
        Some(Capture {
            tap,
            file,
            bytes: 0,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    at: f64,
    now: Layer,
    low: f32,
    // None until the actual audible layer starts; an ongoing release tail
    // still owns its selection, including if the desired gain reverses.
    take: Option<usize>,
}

impl Voice {
    fn next(&mut self, clip: &Clip, goal: Layer, slew: f32) -> (f32, f32) {
        let v = &mut self.now;
        let audible = goal.left + goal.right > 0.;
        if !audible && v.left + v.right < 0.00001 {
            *v = Layer::default();
            self.low = 0.;
            self.take = None;
            return (0., 0.);
        }
        // Keep playing at the last speed while fading, never pitch down to DC.
        if audible {
            if self.take.is_none(){
                // First sample of a genuine audible start after the previous
                // layer went fully idle. No draw for held loops/fade reversal.
                self.take=clip.variants.as_ref().map(PcmClip::start_take);
            }
            let cabin=if clip.cabin.is_some()&&goal.cabin>0.5{1.}else{0.};
            // The authored cabin file already contains the separate cabin
            // transfer/engine coloration. Do not double-filter it with the
            // old simulated cockpit LP. No pair -> exact old filter path.
            let filter=if cabin>0.{1.}else{goal.filter};
            if v.speed == 0. {
                v.speed = goal.speed;
                v.filter = filter;
                v.cabin = cabin;
            }
            v.speed += (goal.speed - v.speed) * slew;
            v.filter += (filter - v.filter) * slew;
            v.cabin += (cabin - v.cabin) * slew;
            if (v.cabin-cabin).abs()<0.00001{v.cabin=cabin;}
        }
        v.left += (goal.left - v.left) * slew;
        v.right += (goal.right - v.right) * slew;
        let data: &[f32] = match (self.take,clip.variants.as_ref()){
            (Some(index),Some(bank))=>bank.samples_for_take(index),
            _=>clip.samples.as_ref(),
        };
        let i = self.at as usize;
        let next = if i + 1 == data.len() { 0 } else { i + 1 };
        let fraction=(self.at-i as f64) as f32;
        let outside=data[i]+(data[next]-data[i])*fraction;
        // Convex sample blend on the one existing playhead. During a real
        // camera transition both original takes use this same interpolation
        // index; no extra decoder, rate, stereo source or second loop onset.
        let x=if v.cabin>0.{
            if let Some(cabin)=clip.cabin.as_ref(){
                let inside=cabin[i]+(cabin[next]-cabin[i])*fraction;
                if v.cabin>=1.{inside}else{outside+(inside-outside)*v.cabin}
            }else{outside}
        }else{outside};
        self.at += clip.step * v.speed as f64;
        if self.at >= data.len() as f64 {
            self.at %= data.len() as f64;
        }
        self.low += (x - self.low) * v.filter;
        (self.low * v.left, self.low * v.right)
    }
}

pub(in super::super) struct SeatStream {
    source: SeatSource,
    goal: Target,
    voices: [[Voice; 4]; 5],
    right: Option<f32>,
    // Short, unequal hull reflections for the saucer only.
    reflection: [f32; 887],
    cursor: usize,
    frame: usize,
    proof: [u8; BLOCK * 4],
}

impl Decodable for SeatSource {
    type Decoder = SeatStream;
    fn decoder(&self) -> SeatStream {
        SeatStream {
            source: self.clone(),
            goal: default(),
            voices: default(),
            right: None,
            reflection: [0.; 887],
            cursor: 0,
            frame: 0,
            proof: [0; BLOCK * 4],
        }
    }
}

impl Iterator for SeatStream {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.right.take() {
            return Some(right);
        }
        if self.frame == 0 {
            if let Ok(target) = self.source.target.try_lock() {
                self.goal = *target;
            }
        }
        let (mut left, mut right) = (0., 0.);
        let mut hull = 0.;
        for (i, bank) in self.source.bank.iter().enumerate() {
            for (lane, clip) in bank.iter().enumerate() {
                let Some(clip) = clip else { continue };
                // Slow, soft energy release. Contact reacts more quickly.
                let slew = [0.0008, 0.0008, 0.00068, 0.002][lane];
                let (l, r) = self.voices[i][lane].next(clip, self.goal[i][lane], slew);
                left += l;
                right += r;
                if i == super::UFO && lane != 3 {
                    hull += (l + r) * 0.5;
                }
            }
        }
        let n = self.reflection.len();
        left += 0.14 * self.reflection[(self.cursor + 368) % n];
        right += 0.13 * self.reflection[self.cursor];
        self.reflection[self.cursor] = hull;
        self.cursor = (self.cursor + 1) % n;
        if let Some(tap) = &self.source.tap {
            let frame = &mut self.proof[self.frame * 4..][..4];
            for (dst, sample) in frame.chunks_exact_mut(2).zip([left, right]) {
                dst.copy_from_slice(&((sample * 32767.) as i16).to_le_bytes());
            }
            if self.frame + 1 == BLOCK {
                if let Ok(mut buf) = tap.try_lock() {
                    if buf.len() + self.proof.len() <= buf.capacity() {
                        buf.extend_from_slice(&self.proof);
                    }
                }
            }
        }
        self.frame = (self.frame + 1) % BLOCK;
        self.right = Some(right);
        Some(left)
    }
}

impl Source for SeatStream {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).unwrap()
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

// Optional, bounded proof tap immediately before Bevy's global bus. The
// audio callback never waits for disk. Each flush leaves a playable WAV.
type Tap = Arc<Mutex<Vec<u8>>>;
pub(super) struct Capture {
    tap: Tap,
    file: File,
    bytes: u32,
}

impl Capture {
    pub(super) fn flush(&mut self) -> io::Result<()> {
        let mut buf = self.tap.lock().unwrap();
        if buf.is_empty() {
            return Ok(());
        }
        let data = buf.clone();
        buf.clear();
        drop(buf);
        self.bytes = self
            .bytes
            .checked_add(data.len() as u32)
            .filter(|&n| n <= u32::MAX - 36)
            .ok_or_else(|| io::Error::other("WAV-Datei zu groß"))?;
        self.file.rewind()?;
        self.file.write_all(b"RIFF")?;
        self.file.write_all(&(36 + self.bytes).to_le_bytes())?;
        self.file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
        self.file.write_all(&RATE.to_le_bytes())?;
        self.file.write_all(&(RATE * 4).to_le_bytes())?;
        self.file.write_all(b"\x04\0\x10\0data")?;
        self.file.write_all(&self.bytes.to_le_bytes())?;
        self.file.seek(io::SeekFrom::End(0))?;
        self.file.write_all(&data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_and_resume_are_bounded_on_the_audio_clock() {
        let clip = Clip {
            samples: Arc::from([1., 1., 1.]),
            step: 1.,
            cabin:None,variants:None,
        };
        let goal = Layer {
            left: 0.1,
            right: 0.2,
            speed: 1.11,
            filter: 1.,
            cabin:0.,
        };
        let mut voice = Voice::default();
        for _ in 0..2 {
            let first = voice.next(&clip, goal, 0.00068);
            assert!(first.0 > 0. && first.1 < 0.001);
            for _ in 0..12000 {
                voice.next(&clip, goal, 0.00068);
            }
            assert!((voice.now.left - 0.1).abs() < 0.0001);
            let releasing = voice.next(&clip, Layer::default(), 0.00068);
            assert!(releasing.0 > 0.099 && releasing.0 < 0.1);
            for _ in 0..18000 {
                voice.next(&clip, Layer::default(), 0.00068);
            }
            assert_eq!(voice.now.left + voice.now.right, 0.);
        }
    }

    #[test]
    fn original_cabin_uses_same_playhead_and_bounded_transition() {
        let clip=Clip{samples:Arc::from([0.8,0.8,0.8,0.8]),step:1.,
            cabin:Some(Arc::from([0.2,0.2,0.2,0.2])),variants:None};
        let outside=Layer{left:0.1,right:0.1,speed:1.,filter:1.,cabin:0.};
        let mut inside=outside;inside.cabin=1.;
        let mut voice=Voice::default();
        voice.next(&clip,outside,0.5);
        assert_eq!(voice.at,1.);assert_eq!(voice.now.cabin,0.);
        voice.next(&clip,inside,0.5);
        assert_eq!(voice.at,2.);assert_eq!(voice.now.cabin,0.5);
        voice.next(&clip,inside,0.5);
        assert_eq!(voice.at,3.);assert_eq!(voice.now.cabin,0.75);
        voice.next(&clip,outside,0.5);
        assert_eq!(voice.at,0.);assert_eq!(voice.now.cabin,0.375);
        // Missing pair, including all historical/device/UFO clips: use the
        // previous cockpit filter and unchanged original outside samples.
        let old=Clip{samples:clip.samples.clone(),step:1.,cabin:None,variants:None};
        let mut fallback=Voice::default();inside.filter=0.25;
        fallback.next(&old,inside,0.5);
        assert_eq!(fallback.now.cabin,0.);assert_eq!(fallback.now.filter,0.25);
    }
    #[test]
    fn actual_vehicle_foley_keeps_one_take_through_wrap_fade_and_reversal() {
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let goal=Layer{left:0.1,right:0.2,speed:1.,filter:1.,cabin:0.};
        for path in ["audio/tools/ice_hiss.wav","audio/tools/grosser_flammenwerfer.wav","audio/tools/lava_gun.wav"] {
            let clip=load(&root.join(path),Some(path)).unwrap();
            let twin=clip.clone(); // real shared immutable contact bank semantics
            let bank=clip.variants.as_ref().unwrap();
            assert!(Arc::ptr_eq(&clip.samples,&bank.original_arc()));
            assert_eq!(clip.step,1.);
            let mut voice=Voice::default();
            let mut previous=None;
            for _ in 0..2 {
                let mut used=0u32;
                for n in 0..4 {
                    let source=if n%2==0{&clip}else{&twin};
                    for _ in 0..32 {voice.next(source,Layer::default(),0.5);}
                    assert!(voice.take.is_none());
                    let at=voice.at;
                    voice.next(source,goal,0.5);
                    let take=voice.take.unwrap();
                    assert_ne!(previous,Some(take),"adjacent repeated {path}");
                    assert_eq!(used&(1<<take),0,"repeat within bag {path}");
                    used|=1<<take;previous=Some(take);
                    assert_eq!(bank.samples_for_take(take).len(),clip.samples.len());
                    assert_eq!(voice.at,(at+1.)%clip.samples.len() as f64);
                    for _ in 0..(clip.samples.len()+1) {voice.next(source,goal,0.5);}
                    assert_eq!(voice.take,Some(take),"held loop redrew {path}");
                    voice.next(source,Layer::default(),0.5);
                    assert_eq!(voice.take,Some(take));
                    voice.next(source,goal,0.5); // early reversal, not a new voice
                    assert_eq!(voice.take,Some(take),"release reversal redrew {path}");
                    let release_before=voice.at;
                    for _ in 0..32 {voice.next(source,Layer::default(),0.5);}
                    assert!(voice.take.is_none()&&voice.now.left+voice.now.right==0.);
                    assert_ne!(voice.at,release_before,"release must retain old playback clock");
                }
                assert_eq!(used,15);
            }
        }
    }
    #[test]
    fn shared_vehicle_contact_clone_and_normal_decoder_use_same_take_chooser() {
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let path="audio/tools/ice_hiss.wav";
        let a=load(&root.join(path),Some(path)).unwrap();let b=a.clone();
        let goal=Layer{left:0.1,right:0.2,speed:1.,filter:1.,cabin:0.};
        let mut one=Voice::default();let mut two=Voice::default();
        one.next(&a,goal,0.5);two.next(&b,goal,0.5);
        assert_ne!(one.take,two.take);
        let bank=a.variants.as_ref().unwrap();
        let c=bank.clone().decoder().collect::<Vec<_>>();
        let third=(0..4).find(|&i|bank.samples_for_take(i)==c.as_slice()).unwrap();
        let fourth=bank.start_take();
        let mask=(1<<one.take.unwrap())|(1<<two.take.unwrap())|(1<<third)|(1<<fourth);
        assert_eq!(mask,15);
        assert_ne!(bank.start_take(),fourth,"bag boundary repeated last take");
        // Non-variant signals stay exactly on original PCM and no take state.
        let fixed=load(&root.join(path),None).unwrap();let mut original=Voice::default();
        original.next(&fixed,goal,0.5);assert!(original.take.is_none()&&fixed.variants.is_none());
        assert_eq!(fixed.samples.as_ref(),bank.samples_for_take(0));
    }
    #[test]
    fn actual_seat_source_routes_variants_only_to_ordinary_heat_and_contact_lanes() {
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let seat=SeatSource::load(&root,true);
        for (i,lanes) in seat.bank.iter().enumerate(){
            for (lane,clip) in lanes.iter().enumerate(){
                let expected=(i==2||i==3)&&lane>=2||i==super::super::UFO&&lane==3;
                if expected {assert!(clip.as_ref().is_some_and(|c|c.variants.is_some()),"{i}/{lane}");}
                else {assert!(clip.as_ref().is_none_or(|c|c.variants.is_none()),"{i}/{lane}");}
            }
        }
        assert!(seat.bank[0][0].as_ref().is_some_and(|c|c.cabin.is_some()));
        assert!(seat.bank[super::super::UFO][0].as_ref().is_some_and(|c|c.cabin.is_none()));
        let mut target=Target::default();
        let goal=Layer{left:0.1,right:0.2,speed:1.,filter:1.,cabin:0.};
        target[2][2]=goal;target[2][3]=goal;target[3][3]=goal;
        *seat.target.lock().unwrap()=target;
        let mut stream=seat.decoder();
        // Stereo next() executes real frame logic, also using the existing
        // current block target snapshot. Distinct shared contact starts.
        for _ in 0..BLOCK*4 {assert!(stream.next().unwrap().is_finite());}
        let device=stream.voices[2][2].take.unwrap();
        let a=stream.voices[2][3].take.unwrap();let b=stream.voices[3][3].take.unwrap();
        assert_ne!(a,b);
        for _ in 0..BLOCK*8 {stream.next();}
        assert_eq!((stream.voices[2][2].take,stream.voices[2][3].take,stream.voices[3][3].take),(Some(device),Some(a),Some(b)));
        // Early block-level reversal still belongs to the same audible start.
        *seat.target.lock().unwrap()=Target::default();
        for _ in 0..BLOCK*2 {stream.next();}
        *seat.target.lock().unwrap()=target;
        for _ in 0..BLOCK*4 {stream.next();}
        assert_eq!((stream.voices[2][2].take,stream.voices[2][3].take,stream.voices[3][3].take),(Some(device),Some(a),Some(b)));
        *seat.target.lock().unwrap()=Target::default();
        for _ in 0..48_000 {stream.next();}
        assert!(stream.voices[2][2].take.is_none()&&stream.voices[2][3].take.is_none()&&stream.voices[3][3].take.is_none());
        *seat.target.lock().unwrap()=target;
        for _ in 0..BLOCK*4 {stream.next();}
        assert_ne!(stream.voices[2][2].take,Some(device));
        let next_a=stream.voices[2][3].take.unwrap();let next_b=stream.voices[3][3].take.unwrap();
        assert_eq!((1<<a)|(1<<b)|(1<<next_a)|(1<<next_b),15);
    }
    #[test]
    fn transport_has_no_device_or_contact_clip() {
        assert!(DEVICES[..2].iter().all(Option::is_none));
        assert!(DEVICES[2..].iter().all(Option::is_some));
    }
}
