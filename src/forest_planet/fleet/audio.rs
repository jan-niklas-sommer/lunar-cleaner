//! One seat plays at a time. The emitter follows the vehicle even on bare ground.
//! Fresh ground and confirmed building hits place one contact voice at the impact.
use super::*;
use bevy::audio::{AddAudioSource, AudioSink, AudioSinkPlayback, GlobalVolume, Volume};
use std::sync::{Arc, Mutex};

#[path = "ufo_audio.rs"]
mod renderer;
use renderer::{Capture, Layer, SeatSource, Target};

pub(super) fn install(app: &mut App) {
    app.add_audio_source::<SeatSource>();
}

/// The one owned streaming seat sink, never other game or UI audio.
#[derive(Component)]
pub(super) struct OwnedSeatSink;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum SeatIdentity {
    Local(usize),
    Remote {world:replica::WorldIdentity,session:u64,generation:u64,tier:usize},
}
#[derive(Default)]
pub(super) struct SeatMix {
    target: Option<Arc<Mutex<Target>>>,
    capture: Option<Capture>,
    load: f32,
    seat: Option<SeatIdentity>,
}

#[derive(Clone, Copy)]
struct Perspective {
    pan: f32,
    level: f32,
    filter: f32,
}

impl Perspective {
    fn new(camera: &Transform, point: Vec3, distance: f32, cockpit: bool) -> Self {
        let offset = point - camera.translation;
        let sideways = offset.normalize_or_zero().dot(camera.rotation * Vec3::X);
        let range = offset.length() / distance;
        let (width, gain, cutoff) = if cockpit {
            (0.32, 0.72, 1250.)
        } else {
            (0.86, 1.12, 12500. / range.max(1.))
        };
        Self {
            pan: sideways * width,
            level: gain / (1. + 0.3 * range * range).sqrt(),
            filter: 1. - (-std::f32::consts::TAU * cutoff / renderer::RATE as f32).exp(),
        }
    }

    fn layer(self, gain: f32, speed: f32) -> Layer {
        let level = self.level * gain;
        Layer {
            left: level * (1. - self.pan).sqrt(),
            right: level * (1. + self.pan).sqrt(),
            speed,
            filter: self.filter,
            cabin:0.,
        }
    }
    fn engine_layer(self,gain:f32,speed:f32,original_cabin:bool)->Layer{
        let mut layer=self.layer(gain,speed);
        layer.cabin=if original_cabin{1.}else{0.};layer
    }
}

fn device_gain(index: usize, active: bool) -> f32 {
    if !active {
        return 0.;
    }
    // Transport never has a heat source, even with stale work state on a seat change.
    match index {
        2 => 0.050,
        HOVER => 0.043,
        UFO => 0.068,
        _ => 0.,
    }
}

// Building impacts do not depend on credited ground area.
fn confirmed_contact(area: f64, body: Option<DVec3>) -> bool {
    area > 0. || body.is_some()
}

const REMOTE_RANGE_M:f32=32.;
fn remote_distance_gain(distance:f32)->f32{
    if !distance.is_finite()||distance<0.||distance>=REMOTE_RANGE_M{return 0.;}
    let t=((distance-20.)/(REMOTE_RANGE_M-20.)).clamp(0.,1.);
    1.-t*t*(3.-2.*t)
}
#[derive(Clone,Copy)]
struct RemoteSeatAudio {
    identity:SeatIdentity,tier:usize,origin:Vec3,speed_fraction:f32,camera_m:f32,
    attenuation:f32,work:bool,contact:Option<Vec3>,
}
/// Current already-published and locally visible V6 chassis, not a local
/// Fleet/economy/seat. The same read-only catalogue and accepted control
/// snapshot drive the existing original sound bank only; there is no remote
/// input, new actor or synthesized receipt.
fn remote_seat_audio(play:&NativeSessionPlay,art:&RemoteFleetArtRead,pilot:&Pilot,
    stream:&GlobalStreamRender,world:&WorldView,camera:&Transform,
    roots:&Query<(&Transform,&Visibility,&InheritedVisibility)>)->Option<RemoteSeatAudio>{
    let bridge=&play.bridge;
    if bridge.role()!=SessionRole::Guest||!bridge.fleet_pose_capability()||bridge.fault().is_some()
        ||play.fatal_visual||!play.history_ready||!play.snow_ready||play.shop
        ||play.guest_camera_frame!=Some(pilot.frame)||play.object_scene_frame!=Some(pilot.frame)
        ||play.object_guest_session!=bridge.guest_session()||world.center!=Some(pilot.dir)
        ||!stream.observers_ready()||!camera.translation.is_finite()||!camera.rotation.is_finite(){return None;}
    let marks=bridge.confirmed_object_read()?.presentation_stamp()?;
    if play.object_stamp!=Some(marks){return None;}
    let source=bridge.source_sequence()?;
    let (profiles,row)=art.read()?;
    if !row.driven||!profiles.player_motor_available(row.rig.battery_kwh)
        ||bridge.extended_world_identity()!=Some(row.world)||bridge.network_world()!=Some(row.world)
        ||bridge.guest_session()!=Some(row.session)||row.confirmed_frame==0{return None;}
    let hud=play.controls.hud(bridge).ok()?;
    let confirmed=hud.confirmed_remote_fleet?;
    let body=hud.confirmed_local_pose?;
    // Current rendered local camera, not an earlier interpolated/object pose.
    let eye=pilot.frame.local_to_body(camera.translation.as_dvec3());
    if !eye.is_finite()||eye.distance(DVec3::from_array(body.camera_origin))>0.025{return None;}
    let mut actual=confirmed.vehicle?;
    if confirmed.confirmed_frame!=row.confirmed_frame||confirmed.source_sequence>source
        ||!matches!(confirmed.host,crate::transport::HostPresence::Driver{rig_generation} if rig_generation==row.rig.generation){return None;}
    // Local contact visibility may deliberately strip the wire work row.
    // Revalidate all remaining actual mechanical/pose/equipment scalars.
    actual.work=row.rig.work;
    if actual!=row.rig{return None;}
    let (transform,visibility,inherited)=roots.get(row.root).ok()?;
    if *visibility!=Visibility::Inherited||!inherited.get()||*transform!=row.pose||!row.pose.translation.is_finite(){return None;}
    let tier=row.rig.tier.index();let profile=profiles.tiers.get(tier)?;
    if !profile.travel_speed_m_s.is_finite()||profile.travel_speed_m_s<=0.
        ||!profile.camera_m.is_finite()||profile.camera_m<=0.||!row.rig.speed_m_s.is_finite(){return None;}
    let origin=row.pose.translation;
    let attenuation=remote_distance_gain(camera.translation.distance(origin));
    if attenuation<=0.{return None;}
    let work=profile.can_heat()&&row.rig.work.active;
    // These local points have already passed the real visible remote-art
    // source/object/contact gate. Require its same frontier here as well;
    // active free-air or stale/missing contact never creates a hiss.
    let contact=if work&&confirmed.source_sequence==source&&confirmed.object_revision==marks.revision
        &&confirmed.contacts_ready(source,Some(marks.revision)){
        [row.front,row.auxiliary].into_iter().flatten().filter(|p|p.is_finite()
            &&remote_distance_gain(camera.translation.distance(*p))>0.)
            .min_by(|a,b|camera.translation.distance_squared(*a).total_cmp(&camera.translation.distance_squared(*b)))
    }else{None};
    Some(RemoteSeatAudio{identity:SeatIdentity::Remote{world:row.world,session:row.session,
        generation:row.rig.generation,tier},tier,origin,
        speed_fraction:(row.rig.speed_m_s.abs()/profile.travel_speed_m_s).clamp(0.,1.) as f32,
        camera_m:profile.camera_m as f32,attenuation,work,contact})
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sound(
    mut commands: Commands,
    f: Option<Res<Fleet>>,
    play: PlayRead,
    pilot: Res<Pilot>,
    time: Res<Time<Real>>,
    world: Res<WorldView>,
    camera: Single<(&Camera,&Transform), With<GlobalCamera>>,
    mut clips: ResMut<Assets<SeatSource>>,
    mut mix: Local<SeatMix>,
    master: Option<Res<GlobalVolume>>,
    mut sinks: Query<&mut AudioSink, With<OwnedSeatSink>>,
    remote_context:(Option<Res<NativeSessionPlay>>,Option<Res<RemoteFleetArtRead>>,Option<Res<GlobalStreamRender>>,
        Option<Res<cozy_menu::FieldState>>,Option<Res<native_interface::NativeMapFrame>>,
        Query<&Window,With<PrimaryWindow>>,Query<(&Transform,&Visibility,&InheritedVisibility)>,
        Option<Res<crate::native_audio::NativeAudioGroups>>,Query<(&Rig,&Transform),Without<GlobalCamera>>),
) {
    // Bevy applies GlobalVolume to *new* sinks at creation. The streaming
    // seat source lives through seat changes, so set its actual sink to the
    // current absolute master gain (PlaybackSettings::ONCE is unity). Never
    // multiply its decoder target gains by master as well.
    let gain = master.as_deref().map_or(1., |volume| volume.volume.to_linear());
    let gain = if gain.is_finite() && gain >= 0. { gain } else { 0. };
    for mut sink in &mut sinks {
        if sink.volume().to_linear() != gain { sink.set_volume(Volume::Linear(gain)); }
    }
    let (camera_state,camera)=*camera;
    let (native,remote_art,stream,book,map,windows,roots,groups,local_rigs)=remote_context;
    let local=play.view();
    let local_seat=local.as_ref().zip(f.as_deref()).and_then(|(play,f)|f.index.filter(|&i|{
        f.driven&&pilot.captured&&!f.menu&&!f.charging&&f.recall==0.
            &&!play.shop&&!play.fatal_visual&&f.profiles.player_motor_available(f.garage.battery[i])
    }));
    // Guest has no ForestEconomy, so PlayRead::view() intentionally returns
    // None there. The read-only V6 visible chassis supplies its separate
    // audio observation. Exactly the same one streaming source, never both.
    let remote=if local.is_none()&&camera_state.is_active&&windows.single().is_ok_and(|w|w.focused)
        &&book.as_deref().is_none_or(|b|b.is_hidden())&&map.as_deref().is_none_or(|m|!m.blocks_input()){
        (||remote_seat_audio(native.as_deref()?,remote_art.as_deref()?,&pilot,stream.as_deref()?,&world,camera,&roots))()
    }else{None};
    let seat=local_seat.map(SeatIdentity::Local).or_else(||remote.map(|r|r.identity));
    let mix=&mut *mix;
    if mix.target.is_none() {
        if seat.is_none(){return;}
        let Some(root)=local.as_ref().map(|p|p.root).or_else(||remote.and_then(|_|native.as_deref().map(|p|p.root.as_path())))else{return;};
        // A single native Fieldbook source can survive Guest -> later local
        // Solo/Host. Load the exact optional cabin pairs once here, but use
        // them only in the actual local cockpit below. Legacy proof keeps
        // the prior original outside/LP bank without extra PCM loads.
        let source = SeatSource::load(root,native.is_some()&&book.is_some());
        mix.target = Some(source.target.clone());
        mix.capture = source.capture();
        // One streaming source for the local or confirmed remote seat. The decoder
        // handles crossfades internally, including mute, resume and re-entry.
        commands.spawn((OwnedSeatSink, AudioPlayer(clips.add(source)), PlaybackSettings::ONCE));
    }
    if mix.seat != seat {
        mix.seat = seat;
        mix.load = 0.;
    }
    let mut target = Target::default();
    if let (Some(i),Some(play),Some(f)) = (local_seat,local.as_ref(),f.as_deref()) {
        let p = &f.profiles.tiers[i];
        let speed = (f.speed.abs() / p.travel_speed_m_s).clamp(0., 1.) as f32;
        mix.load += (speed - mix.load) * (1. - (-time.delta_secs() / 0.12).exp());
        let load = mix.load;
        let perspective = |at: DVec3| {
            Perspective::new(
                camera,
                pilot.frame.body_to_local(at).as_vec3(),
                p.camera_m as f32,
                f.cockpit,
            )
        };
        // A wheel contact gap is not the chassis height. Emit from the exact
        // rendered road-car origin during compression, crest and landing;
        // never run another suspension solve for the mixer. During the first
        // asset frame the existing authoritative pose is the same art source.
        let seat = if f.unified && matches!(i,0|2) {
            let at=local_rigs.iter().find(|(rig,_)|rig.tier()==i).map(|(_,t)|t.translation)
                .unwrap_or_else(||f.pose(&world,pilot.frame,play.frost,0.).translation);
            Perspective::new(camera,at,p.camera_m as f32,f.cockpit)
        } else { perspective(drive::surface(&world, play.frost, f.dir) + f.dir * f.altitude) };
        let layers = &mut target[i];
        let original_cabin=f.cockpit&&i!=UFO&&!play.legacy&&native.is_some()&&book.is_some();
        layers[0] = seat.engine_layer(0.085 * (1. - load).sqrt(), 0.96 + 0.11 * load,original_cabin);
        layers[1] = seat.engine_layer(0.115 * load.sqrt(), 0.85 + 0.26 * load,original_cabin);
        let gain = device_gain(i, p.can_heat() && f.work.active);
        if gain > 0. {
            layers[2] = seat.layer(gain, if i == UFO { 1. } else { 0.82 });
            // A pair of nozzles still shares a single bounded contact voice.
            if let Some(hit) = f
                .work
                .contacts
                .iter()
                .filter(|h| confirmed_contact(h.area, h.body))
                .max_by(|a, b| a.area.total_cmp(&b.area))
            {
                let impact = hit
                    .body
                    .unwrap_or_else(|| drive::surface(&world, play.frost, hit.dir));
                layers[3] = perspective(impact).layer(0.12, 0.95);
            }
        }
    } else if let Some(r)=remote {
        mix.load+=(r.speed_fraction-mix.load)*(1.-(-time.delta_secs()/0.12).exp());
        let load=mix.load;
        let seat=Perspective::new(camera,r.origin,r.camera_m,false);
        let layers=&mut target[r.tier];
        // Same approved Firing Order idle/load or original UFO hover/flight
        // clips. Outside perspective only: Guest is never in the Host seat.
        layers[0]=seat.layer(0.085*(1.-load).sqrt()*r.attenuation,0.96+0.11*load);
        layers[1]=seat.layer(0.115*load.sqrt()*r.attenuation,0.85+0.26*load);
        let gain=device_gain(r.tier,r.work);
        if gain>0.{
            layers[2]=seat.layer(gain*r.attenuation,if r.tier==UFO{1.}else{0.82});
            if let Some(impact)=r.contact{
                let a=remote_distance_gain(camera.translation.distance(impact));
                layers[3]=Perspective::new(camera,impact,r.camera_m,false).layer(0.12*a,0.95);
            }
        }
    }
    if let Some(groups)=groups.as_deref(){
        let engines=groups.gain(crate::native_audio::AudioGroup::Machines);
        let work=groups.gain(crate::native_audio::AudioGroup::Tools);
        for layers in &mut target{
            for (index,layer) in layers.iter_mut().enumerate(){
                // Same one sampleclock: engine/flight layer vs real device
                // and contact channels, both subordinate to World. Master
                // still belongs only to the actual OwnedSeatSink above.
                let scale=if index<2{engines}else{work};
                layer.left*=scale;layer.right*=scale;
            }
        }
    }
    if let Some(control) = &mix.target {
        *control.lock().unwrap() = target;
    }
    if let Some(capture) = &mut mix.capture {
        if let Err(e) = capture.flush() {
            warn!("Sitzmix-Beleg abgebrochen: {e}");
            mix.capture = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_building_impacts_need_no_ground_credit() {
        assert!(confirmed_contact(0., Some(DVec3::Y)));
        assert!(confirmed_contact(1., None));
        assert!(!confirmed_contact(0., None));
    }

    #[test]
    fn only_working_devices_are_audible_over_dry_ground() {
        assert_eq!(device_gain(0, true), 0.);
        assert_eq!(device_gain(PLANE, true), 0.);
        for i in [2, HOVER, UFO] {
            assert!(device_gain(i, true) > 0.);
            assert_eq!(device_gain(i, false), 0.);
        }
    }

    #[test]
    fn confirmed_remote_range_has_soft_bounded_edge() {
        assert_eq!(remote_distance_gain(f32::NAN),0.);
        assert_eq!(remote_distance_gain(0.),1.);
        assert_eq!(remote_distance_gain(20.),1.);
        assert!(remote_distance_gain(25.)>remote_distance_gain(30.));
        assert!(remote_distance_gain(30.)>0.);
        assert_eq!(remote_distance_gain(32.),0.);
        assert_eq!(remote_distance_gain(80.),0.);
    }
    #[test]
    fn camera_controls_position_level_and_cabin_filter() {
        let camera = Transform::IDENTITY;
        let near = Perspective::new(&camera, Vec3::X, 10., false);
        let far = Perspective::new(&camera, 20. * Vec3::X, 10., false);
        let inside = Perspective::new(&camera, Vec3::X, 10., true);
        let right = near.layer(1., 1.);
        assert!(right.right > right.left);
        assert!(near.level > far.level && near.filter > far.filter);
        assert!(inside.filter < near.filter && inside.level < near.level);
    }
}
