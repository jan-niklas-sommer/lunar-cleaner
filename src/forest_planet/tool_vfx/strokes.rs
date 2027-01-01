//! One dynamic, world-space triangle mesh per visible outlet or pose.
//! The fixed pool is shared between the local rig and submitted extra poses.
use super::{
    AssetDirectory, Frame, IDS, ObjectPaintGate,Quality, flames,
    library::Paint,
    mist, molten,
    mount::Outlets,
    volume::{Jet, Sculpt},
};
use bevy::{asset::AssetId,camera::primitives::Aabb,diagnostic::FrameCount, light::NotShadowCaster, prelude::*};

const CAP: usize = 12;

#[derive(Resource)]
struct PaintSlotEntities([Entity;CAP]);

#[derive(Component)]
pub(crate) struct Slot {
    index: usize,
    soft: Handle<Paint>,
    liquid: Handle<Paint>,
}

pub(super) fn setup(
    mut commands: Commands,
    root: Res<AssetDirectory>,
    quality: Res<Quality>,
    meshes: Res<Assets<Mesh>>,
    mut materials: ResMut<Assets<Paint>>,
) {
    let path = root.0.join("tool_vfx/paint.wesl");
    if !path.is_file() {
        error!("E263 missing 3D shader {}", path.display());
        return;
    }
    let tone = Vec4::new(0.61, 1.32, 0.54, 0.10);
    let soft = materials.add(Paint { tone, liquid: 0 });
    let liquid = materials.add(Paint { tone, liquid: 1 });
    let entities=std::array::from_fn(|i|{
        commands.spawn((
            Slot {
                index: i,
                soft: soft.clone(),
                liquid: liquid.clone(),
            },
            // Creating an empty GPU mesh for a hidden slot produces a
            // renderer warning. Upload only on the first nonempty frame.
            Mesh3d(meshes.reserve_handle()),
            MeshMaterial3d(soft.clone()),
            Aabb::default(),
            Visibility::Hidden,
            NotShadowCaster,
            LocalDrawRead::default(),
        )).id()
    });
    commands.insert_resource(PaintSlotEntities(entities));
    info!("TOOL_VFX_READY quality={quality:?} slots={CAP} geometry=3d");
}

/// Submit once per visible pose, in the same render-origin space as the camera.
/// For direct tools the endpoints are the two limits of the visible stroke.
/// For a projectile, end is its actual body centre, start bounds the short tail.
/// No extrapolation, impact inference, or retention across frames.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub id: &'static str,
    pub start: Vec3,
    pub end: Vec3,
    pub width: f32,
    pub phase: f32,
    pub opacity: f32,
}

#[derive(Resource, Default)]
pub struct Extra {
    samples: [Option<(Stroke, Option<(Vec3, f32)>)>; CAP],
}
impl Extra {
    /// Existing fixed draw gives at most two local direct outlets priority.
    /// A successful extra submit in this conservative prefix is therefore
    /// never truncated merely by shared slot capacity. No reservation or
    /// change to actual paint ownership/culling.
    pub(crate) fn guaranteed_visible_next(&self)->bool{
        self.samples.iter().flatten().count()<CAP.saturating_sub(2)
    }
    pub fn submit(&mut self, stroke: Stroke) -> bool {
        self.push(stroke, None)
    }
    /// Surface feedback for a confirmed external impact only. Pass zero
    /// intensity for a dry surface. Nothing is retained between frames.
    pub fn submit_impact(&mut self, stroke: Stroke, normal: Vec3, flash: f32) -> bool {
        let Some(mut n) = normal.try_normalize() else {
            return false;
        };
        if !flash.is_finite() || !(0. ..=1.).contains(&flash) {
            return false;
        }
        if n.dot(stroke.end - stroke.start) > 0. {
            n = -n;
        }
        self.push(stroke, Some((n, flash)))
    }
    fn push(&mut self, stroke: Stroke, impact: Option<(Vec3, f32)>) -> bool {
        if let Some(slot) = self.samples.iter_mut().find(|s| s.is_none()) {
            *slot = Some((stroke, impact));
            true
        } else {
            false
        }
    }
}

fn jet(f: &Frame, q: Quality, s: Stroke, local: bool) -> Option<Jet> {
    let row = IDS.iter().position(|&id| id == s.id)?;
    let dir = (s.end - s.start).try_normalize()?;
    if !s.opacity.is_finite()
        || s.opacity <= 0.
        || !s.width.is_finite()
        || s.width <= 0.
        || !s.phase.is_finite()
        || !s.start.is_finite()
        || !s.end.is_finite()
        || ((s.start - f.eye.translation).dot(*f.eye.forward()) <= 0.
            && (s.end - f.eye.translation).dot(*f.eye.forward()) <= 0.)
    {
        return None;
    }
    let side = dir
        .cross(Vec3::Y)
        .normalize_or(dir.any_orthonormal_vector());
    let up = side.cross(dir);
    let quality = match q {
        Quality::Off => return None,
        Quality::Low => 1,
        Quality::Medium => 2,
        Quality::High => 3,
    };
    Some(Jet {
        row,
        start: s.start,
        end: s.end,
        dir,
        side,
        up,
        radius: s.width * 0.5,
        age: s.phase,
        alpha: s.opacity.clamp(0., 1.),
        quality,
        reduced: f.reduced,
        normal: if local {
            f.surface.map(|(_, n)| n)
        } else {
            None
        },
        hot: local && f.hot,
        flash: if local { f.flash } else { 0. },
    })
}

fn local(f: &Frame, tip: Vec3, i: usize, q: Quality) -> Option<Jet> {
    let end = f.end?;
    let row = IDS.iter().position(|&id| id == f.id)?;
    if !f.equipped || row >= 10 {
        return None;
    }
    let mut start = tip;
    if row == 0 {
        // Start the breath just below the lower visor edge in the ego view.
        let margin = |p: Vec3| p.dot(*f.eye.up()) + 0.46 * p.dot(*f.eye.forward());
        let lo = margin(tip - f.eye.translation);
        let hi = margin(end - f.eye.translation);
        if lo < 0. && hi > 0. {
            start = tip.lerp(end, -lo / (hi - lo));
        }
    }
    let d = (end - f.eye.translation).dot(*f.eye.forward());
    let radius = match row {
        0 => d * 0.115,
        1 => d * 0.085,
        2 => d * 0.053,
        3 => d * 0.047,
        4 => d * 0.056,
        5 => d * 0.068,
        6 => d * 0.045,
        7 => d * 0.070,
        8 => d * 0.079,
        _ => d * 0.061,
    };
    let radius = f.width.map_or(radius, |width| radius.min(width * 0.46));
    jet(
        f,
        q,
        Stroke {
            id: f.id,
            start,
            end,
            width: radius * 2.,
            phase: f.age + i as f32 * 0.19,
            opacity: f.opacity * if f.reduced { 0.78 } else { 1. },
        },
        true,
    )
}

/// Exact local draw geometry from the SAME `local` jet code below. No new
/// stroke, tip or radius derivation in the authority/geometry adapter.
#[derive(Clone,Copy)]
pub(crate) struct NativeObjectStrokeRead{
    pub tip:Vec3,pub start:Vec3,pub end:Vec3,pub width:f32,pub normal:Vec3,
}
/// Full receiver paint retains the actual original plane. A neutral prefix
/// is a bounded current optical path only: no impact accent or heat receipt.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) enum NativeObjectStrokePermit{
    Full,NeutralPrefix{end:Vec3,width:f32,ray_only:bool},
    /// A fresh late blocked/miss replaces the old object witness this frame.
    /// Guarded draw stays on its actual short muzzle path, no object/impact.
    NeutralTransition{end:Vec3,width:f32},
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct NativeVisibleLocalStroke{
    pub entity:Entity,pub mesh:AssetId<Mesh>,pub native_frame:u32,pub id:&'static str,
    pub outlet:Vec3,pub start:Vec3,pub end:Vec3,pub width:f32,
    pub object_receiver:bool,pub impact_receiver:bool,pub neutral_transition:bool,
}
#[derive(Component,Default)]
pub(super) struct LocalDrawRead(Option<(usize,NativeVisibleLocalStroke)>);
pub(crate) fn native_visible_local_strokes(world:&World)->[Option<NativeVisibleLocalStroke>;2]{
    let mut out=[None;2];
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return out;};
    let Some(slots)=world.get_resource::<PaintSlotEntities>()else{return out;};
    let Some(frame)=world.get_resource::<FrameCount>()else{return out;};
    for entity in slots.0{
        let Ok(e)=world.get_entity(entity)else{continue;};
        let Some((i,read))=e.get::<LocalDrawRead>().and_then(|r|r.0)else{continue;};
        if e.id()!=read.entity||read.native_frame!=frame.0||e.get::<Visibility>().is_none_or(|v|*v==Visibility::Hidden)
            ||e.get::<InheritedVisibility>().is_none_or(|v|!v.get())
            ||e.get::<Mesh3d>().is_none_or(|m|m.0.id()!=read.mesh)||meshes.get(read.mesh).is_none(){continue;}
        if i<out.len(){out[i]=Some(read);}
    }
    out
}
fn permitted_local(mut j:Jet,permit:NativeObjectStrokePermit)->Option<Jet>{
    if let Some((end,width,ray_only))=match permit{
        NativeObjectStrokePermit::Full=>None,
        NativeObjectStrokePermit::NeutralPrefix{end,width,ray_only}=>Some((end,width,ray_only)),
        NativeObjectStrokePermit::NeutralTransition{end,width}=>Some((end,width,true)),
    }{
        let len=j.start.distance(end);
        if !end.is_finite()||!len.is_finite()||len<=0.015||len>=j.start.distance(j.end)
            ||!width.is_finite()||width<=0.||width>j.radius*2.{return None;}
        j.end=end;
        j.dir=(j.end-j.start).try_normalize()?;
        j.side=j.dir.cross(Vec3::Y).normalize_or(j.dir.any_orthonormal_vector());j.up=j.side.cross(j.dir);
        j.radius=width*0.5;j.normal=None;j.hot=false;j.flash=0.;
        if ray_only{j.reduced=true;} // bounded small core only, no detached material
    }
    Some(j)
}
pub(super) fn native_object_stroke(f:&Frame,tip:Vec3,i:usize,q:Quality)->Option<NativeObjectStrokeRead>{
    let j=local(f,tip,i,q)?;
    Some(NativeObjectStrokeRead{tip,start:j.start,end:j.end,width:2.*j.radius,normal:j.normal?})
}
fn sculpt(mesh: &mut Sculpt, j: &Jet) {
    mesh.reset(j.normal.map(|n| (j.end, n)));
    match j.row {
        0 | 1 => mist::emit(mesh, j),
        2..=8 => flames::emit(mesh, j),
        _ => molten::emit(mesh, j),
    }
}

pub(super) fn draw(
    f: Res<Frame>,
    tips: Res<Outlets>,
    quality: Res<Quality>,
    object_gate:Res<ObjectPaintGate>,
    mut extra: ResMut<Extra>,
    mut slots: Query<(
        Entity,&Slot,&mut LocalDrawRead,
        &mut Visibility,
        &Mesh3d,
        &mut Aabb,
        &mut MeshMaterial3d<Paint>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shape: Local<Sculpt>,native_frame:Option<Res<FrameCount>>,
) {
    let mut batch = [None; CAP];
    let direct = tips
        .0
        .iter()
        .enumerate()
        .filter_map(|(i, tip)|{
            let tip=(*tip)?;let mut j=local(&f,tip,i,*quality)?;
            let permit=object_gate.0[i];
            let impact=f.object_receiver&&permit==Some(NativeObjectStrokePermit::Full);
            let transition=f.object_receiver&&matches!(permit,Some(NativeObjectStrokePermit::NeutralTransition{..}));
            if f.object_receiver{j=permitted_local(j,permit?)?;}
            Some((j,Some((i,tip,f.object_receiver&&!transition,impact,transition))))
        });
    let poses = std::mem::take(&mut extra.samples)
        .into_iter()
        .flatten()
        .filter_map(|(s, impact)| {
            let mut j = jet(
                &f,
                *quality,
                Stroke {
                    width: s.width * 0.43,
                    ..s
                },
                false,
            )?;
            if let Some((n, flash)) = impact {
                j.normal = Some(n);
                j.hot = flash > 0.;
                j.flash = flash;
            }
            Some((j,None))
        });
    for (slot, job) in batch.iter_mut().zip(direct.chain(poses)) {
        *slot = Some(job);
    }
    for (entity,slot,mut read,mut visibility,handle,mut bounds,mut material) in &mut slots {
        read.0=None;
        let visible = batch[slot.index].and_then(|(j,local)| {
            let paint = if IDS[j.row] == "lava_gun" {
                &slot.liquid
            } else {
                &slot.soft
            };
            if material.0 != *paint {
                material.0.clone_from(paint);
            }
            sculpt(&mut shape, &j);
            let aabb = shape.bounds()?;
            let mut mesh = meshes
                .get_or_insert_with(handle.0.id(), Sculpt::mesh)
                .expect("live effect slot owns its reserved mesh handle");
            shape.upload(&mut mesh);
            *bounds = aabb;
            if let Some(((i,outlet,object_receiver,impact_receiver,neutral_transition),frame))=local.zip(native_frame.as_deref()){
                read.0=Some((i,NativeVisibleLocalStroke{entity,mesh:handle.0.id(),native_frame:frame.0,id:IDS[j.row],outlet,start:j.start,end:j.end,width:j.radius*2.,object_receiver,impact_receiver,neutral_transition}));
            }
            Some(Visibility::Inherited)
        });
        visibility.set_if_neq(visible.unwrap_or(Visibility::Hidden));
    }
}

#[cfg(test)]
mod neutral_stroke_tests{
    use super::*;
    #[test]
    fn neutral_prefix_never_keeps_the_old_impact_or_lengthens_draw(){
        let j=Jet{row:9,start:Vec3::ZERO,end:Vec3::X*5.,dir:Vec3::X,side:Vec3::Z,up:Vec3::Y,
            radius:0.3,age:1.,alpha:1.,quality:3,reduced:false,normal:Some(-Vec3::X),hot:true,flash:1.};
        let end=Vec3::new(2.,0.2,0.);
        let n=permitted_local(j,NativeObjectStrokePermit::NeutralPrefix{end,width:0.2,ray_only:false}).unwrap();
        assert_eq!(n.end,end);assert_eq!(n.radius,0.1);assert_eq!(n.age,j.age);assert_eq!(n.alpha,j.alpha);
        assert!(n.normal.is_none()&&!n.hot&&n.flash==0.);
        assert!(permitted_local(j,NativeObjectStrokePermit::NeutralPrefix{end:Vec3::X*6.,width:0.2,ray_only:false}).is_none());
        assert!(permitted_local(j,NativeObjectStrokePermit::NeutralPrefix{end,width:0.7,ray_only:false}).is_none());
        let t=permitted_local(j,NativeObjectStrokePermit::NeutralTransition{end,width:0.08}).unwrap();
        assert_eq!(t.end,end);assert!(t.reduced&&t.normal.is_none()&&!t.hot&&t.flash==0.);
    }
}
