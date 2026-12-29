//! Shared exact triangle/BVH primitives from the existing E286 testfield.
//! The original endpoint collision behavior is unchanged; the bounded swept
//! capsule below is a separate surface-only query, not volume inference.
use bevy::math::{DVec3,Vec3};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    pub(crate) min: Vec3,
    pub(crate) max: Vec3,
}
impl Bounds {
    fn empty() -> Self {
        Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        }
    }
    fn push(&mut self, v: Vec3) {
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }
    fn merge(&mut self, other: Self) {
        self.push(other.min);
        self.push(other.max);
    }
    fn overlaps(self, other: Self) -> bool {
        self.min.cmple(other.max).all() && self.max.cmpge(other.min).all()
    }
    fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Triangle {
    pub(crate) points: [Vec3; 3],
    bounds: Bounds,
}
impl Triangle {
    pub(crate) fn new(points: [Vec3; 3]) -> Option<Self> {
        if points.iter().any(|v| !v.is_finite())
            || (points[1] - points[0])
                .cross(points[2] - points[0])
                .length_squared()
                < 1e-14
        {
            return None;
        }
        let mut bounds = Bounds::empty();
        for p in points {
            bounds.push(p);
        }
        Some(Self { points, bounds })
    }
}
#[derive(Clone, Copy)]
struct Node {
    bounds: Bounds,
    first: usize,
    len: usize,
    children: Option<[usize; 2]>,
}
pub(crate) struct Geometry {
    pub(crate) triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}
impl Geometry {
    pub(crate) fn new(mut triangles: Vec<Triangle>) -> Option<Self> {
        if triangles.is_empty() {
            return None;
        }
        let mut nodes = Vec::new();
        Self::build(&mut triangles, 0, &mut nodes);
        Some(Self { triangles, nodes })
    }
    fn build(triangles: &mut [Triangle], first: usize, nodes: &mut Vec<Node>) -> usize {
        let mut bounds = Bounds::empty();
        for t in triangles.iter() {
            bounds.merge(t.bounds);
        }
        let id = nodes.len();
        nodes.push(Node {
            bounds,
            first,
            len: triangles.len(),
            children: None,
        });
        if triangles.len() > 12 {
            let size = bounds.max - bounds.min;
            let axis = if size.x >= size.y && size.x >= size.z {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            triangles.sort_unstable_by(|a, b| {
                a.bounds.center()[axis].total_cmp(&b.bounds.center()[axis])
            });
            let mid = triangles.len() / 2;
            let (left, right) = triangles.split_at_mut(mid);
            let a = Self::build(left, first, nodes);
            let b = Self::build(right, first + mid, nodes);
            nodes[id].children = Some([a, b]);
        }
        id
    }
    /// Visitor true short-circuits. The actual triangle is always tested.
    pub(crate) fn visit(&self, bounds: Bounds, mut visitor: impl FnMut(&Triangle) -> bool) -> bool {
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let n = self.nodes[i];
            if !n.bounds.overlaps(bounds) {
                continue;
            }
            if let Some([a, b]) = n.children {
                stack.push(a);
                stack.push(b);
            } else {
                for t in &self.triangles[n.first..n.first + n.len] {
                    if t.bounds.overlaps(bounds) && visitor(t) {
                        return true;
                    }
                }
            }
        }
        false
    }
}
fn closest_point_triangle(p: Vec3, t: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = t;
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = (va + vb + vc).recip();
    a + ab * (vb * denom) + ac * (vc * denom)
}
fn segment_segment_sq(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    let u = b - a;
    let v = d - c;
    let w = a - c;
    let aa = u.dot(u);
    let ee = v.dot(v);
    let f = v.dot(w);
    let (mut s, mut t);
    if aa <= 1e-12 && ee <= 1e-12 {
        return a.distance_squared(c);
    }
    if aa <= 1e-12 {
        s = 0.;
        t = (f / ee).clamp(0., 1.);
    } else {
        let cc = u.dot(w);
        if ee <= 1e-12 {
            t = 0.;
            s = (-cc / aa).clamp(0., 1.);
        } else {
            let bb = u.dot(v);
            let den = aa * ee - bb * bb;
            s = if den.abs() > 1e-12 {
                ((bb * f - cc * ee) / den).clamp(0., 1.)
            } else {
                0.
            };
            t = (bb * s + f) / ee;
            if t < 0. {
                t = 0.;
                s = (-cc / aa).clamp(0., 1.);
            } else if t > 1. {
                t = 1.;
                s = ((bb - cc) / aa).clamp(0., 1.);
            }
        }
    }
    (a + u * s).distance_squared(c + v * t)
}
fn segment_intersects_triangle(a: Vec3, b: Vec3, t: [Vec3; 3]) -> bool {
    let dir = b - a;
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-10 {
        return false;
    }
    let inv = det.recip();
    let s = a - t[0];
    let u = s.dot(p) * inv;
    if !(0. ..=1.).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    let z = e2.dot(q) * inv;
    v >= 0. && u + v <= 1. && (0. ..=1.).contains(&z)
}
pub(crate) fn segment_triangle_sq(a: Vec3, b: Vec3, t: [Vec3; 3]) -> f32 {
    if segment_intersects_triangle(a, b, t) {
        return 0.;
    }
    let mut d = a
        .distance_squared(closest_point_triangle(a, t))
        .min(b.distance_squared(closest_point_triangle(b, t)));
    for i in 0..3 {
        d = d.min(segment_segment_sq(a, b, t[i], t[(i + 1) % 3]));
    }
    d
}
// HD surfaces may have smaller real triangles than the older testfield's
// f32 area cut. Keep that legacy constructor and endpoint math unchanged;
// the new actual-surface constructor and precise distance retain all finite
// nonzero-area imported f32 triangles, with f64 local arithmetic.
impl Triangle {
    pub(crate) fn new_surface(points:[Vec3;3])->Option<Self>{
        if points.iter().any(|v|!v.is_finite()){return None;}
        let [a,b,c]=points.map(|v|v.as_dvec3());
        if (b-a).cross(c-a).length_squared()==0.{return None;}
        let mut bounds=Bounds::empty();for p in points {bounds.push(p);}
        Some(Self{points,bounds})
    }
}
fn point_segment_d2(p:DVec3,a:DVec3,b:DVec3)->f64{
    let v=b-a;let n=v.length_squared();if n==0.{return p.distance_squared(a);}
    p.distance_squared(a+v*((p-a).dot(v)/n).clamp(0.,1.))
}
fn point_triangle_d2(p:DVec3,t:[DVec3;3])->f64{
    let [a,b,c]=t;let n=(b-a).cross(c-a);let nn=n.length_squared();
    if nn>0.{
        // Area-oriented half-plane tests do not form the nearly singular
        // Gram denominator of a very thin actual triangle.
        let q=p-n*((p-a).dot(n)/nn);
        if n.dot((b-a).cross(q-a))>=0.&&n.dot((c-b).cross(q-b))>=0.&&n.dot((a-c).cross(q-c))>=0.{
            return p.distance_squared(q);
        }
    }
    (0..3).map(|i|point_segment_d2(p,t[i],t[(i+1)%3])).fold(f64::INFINITY,f64::min)
}
fn segment_segment_d2(a:DVec3,b:DVec3,c:DVec3,d:DVec3)->f64{
    let u=b-a;let v=d-c;let n=u.cross(v);let den=n.length_squared();
    // The constrained minimum is on an endpoint/other segment, or at the
    // two unconstrained closest line parameters when both are in [0,1].
    let mut best=point_segment_d2(a,c,d).min(point_segment_d2(b,c,d))
        .min(point_segment_d2(c,a,b)).min(point_segment_d2(d,a,b));
    if den>0.{
        let w=c-a;let s=w.cross(v).dot(n)/den;let t=w.cross(u).dot(n)/den;
        if (0. ..=1.).contains(&s)&&(0. ..=1.).contains(&t){best=best.min((a+u*s).distance_squared(c+v*t));}
    }
    best
}
pub(crate) fn surface_distance_sq(a:Vec3,b:Vec3,tri:[Vec3;3])->f64{
    surface_distance_d2(a.as_dvec3(),b.as_dvec3(),tri.map(|v|v.as_dvec3()))
}
fn surface_distance_d2(a:DVec3,b:DVec3,t:[DVec3;3])->f64{
    let e1=t[1]-t[0];let e2=t[2]-t[0];let dir=b-a;let p=dir.cross(e2);let det=e1.dot(p);
    // Two-sided actual segment/triangle test; a nonzero f64 determinant
    // preserves small actual faces. Coplanar endpoints/edges follow below.
    if det!=0.{
        let inv=det.recip();let s=a-t[0];let u=s.dot(p)*inv;
        let q=s.cross(e1);let v=dir.dot(q)*inv;let k=e2.dot(q)*inv;
        if u>=0.&&v>=0.&&u+v<=1.&&(0. ..=1.).contains(&k){return 0.;}
    }
    let mut d=point_triangle_d2(a,t).min(point_triangle_d2(b,t));
    for i in 0..3 {d=d.min(segment_segment_d2(a,b,t[i],t[(i+1)%3]));}
    d
}

/// An oriented enclosure in one proven metric coordinate frame. The axes
/// may use either handedness (the original GLB forward basis is left-handed).
/// Used read-only for a conservative actual vehicle envelope, never a new
/// tree body or a physics volume. Only real wood triangles are queried.
#[derive(Clone,Copy,Debug)]
pub(crate) struct OrientedBox {
    pub center:DVec3,
    pub axes:[DVec3;3],
    pub half:DVec3,
}
impl OrientedBox {
    pub(crate) fn valid(self)->bool {
        let [x,y,z]=self.axes;
        self.center.is_finite()&&self.half.is_finite()&&self.half.min_element()>0.&&self.half.max_element()<=128.
            &&self.axes.iter().all(|v|v.is_finite()&&(v.length_squared()-1.).abs()<=1e-8)
            &&x.dot(y).abs()<=1e-8&&x.dot(z).abs()<=1e-8&&y.dot(z).abs()<=1e-8
    }
    fn bounds(self)->Option<Bounds>{
        if !self.valid(){return None;}
        let extent=self.axes[0].abs()*self.half.x+self.axes[1].abs()*self.half.y+self.axes[2].abs()*self.half.z;
        // BVH stores f32 source vertex bounds. Expand the f64->f32 query
        // conversion outward so the broad phase cannot hide a real face.
        let pad=8.*f64::from(f32::EPSILON)*(self.center.abs().max_element()+extent.max_element()+1.)+0.00001;
        let min=(self.center-extent-DVec3::splat(pad)).as_vec3();
        let max=(self.center+extent+DVec3::splat(pad)).as_vec3();
        (min.is_finite()&&max.is_finite()).then_some(Bounds{min,max})
    }
}
/// Exact two-sided triangle vs the oriented conservative box enclosure via
/// separating axes. Tiny actual triangles remain valid. A mere broad tree
/// AABB overlap or near-direction match is never a narrow-phase hit.
fn triangle_box_overlap(b:OrientedBox,t:Triangle)->Option<bool>{
    let p=t.points.map(|v|{
        let d=v.as_dvec3()-b.center;
        DVec3::new(d.dot(b.axes[0]),d.dot(b.axes[1]),d.dot(b.axes[2]))
    });
    if p.iter().any(|v|!v.is_finite()){return None;}
    let edges=[p[1]-p[0],p[2]-p[1],p[0]-p[2]];
    let basis=[DVec3::X,DVec3::Y,DVec3::Z];
    let mut axes=[DVec3::ZERO;13];
    axes[..3].copy_from_slice(&basis);axes[3]=edges[0].cross(edges[1]);
    for (i,e) in edges.into_iter().enumerate(){for (j,a) in basis.into_iter().enumerate(){axes[4+i*3+j]=e.cross(a);}}
    for axis in axes {
        let magnitude=axis.length();
        if !magnitude.is_finite(){return None;}
        // Zero/dependent separating axes have no independent information.
        // Dropping numerically tiny axes is conservative, not a false clear.
        if magnitude<=1e-14{continue;}
        let n=axis/magnitude;
        let limit=b.half.dot(n.abs())+0.00001;
        let values=p.map(|v|v.dot(n));
        if !limit.is_finite()||values.iter().any(|v|!v.is_finite()){return None;}
        if values.iter().all(|&v|v>limit)||values.iter().all(|&v|v < -limit){return Some(false);}
    }
    Some(true)
}

/// Actual straight sweep of two capsule-axis endpoints in one proven local
/// metric coordinate frame. Curved motion may supply a *proved* small bound
/// on the difference, never a speculative broad radius. No winding test.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CapsuleSweep {
    pub start: [Vec3; 2],
    pub end: [Vec3; 2],
    pub radius: f32,
    pub curve_margin: f32,
    pub tolerance: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceSweepStatus {Clear,Contact,ConservativeBlocked,BudgetExceeded,Invalid}
#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceSweepRead {
    pub status: SurfaceSweepStatus,
    pub visited_nodes: usize,
    pub tested_triangles: usize,
    pub interval_tests: usize,
}
impl SurfaceSweepRead {
    fn new(status:SurfaceSweepStatus)->Self {Self{status,visited_nodes:0,tested_triangles:0,interval_tests:0}}
    pub(crate) fn blocked(self)->bool {self.status!=SurfaceSweepStatus::Clear}
}
const MAX_NODES:usize=8192;
const MAX_TRIANGLES:usize=4096;
const MAX_INTERVAL_TESTS:usize=32768;
const MAX_INTERVAL_DEPTH:u8=16;
const DISTANCE_EPS:f32=0.00001;
impl CapsuleSweep {
    fn valid(self)->bool {
        self.start.into_iter().chain(self.end).all(|v|v.is_finite())
            &&self.radius.is_finite()&&self.radius>0.
            &&self.tolerance.is_finite()&&self.tolerance>=DISTANCE_EPS&&self.tolerance<=self.radius*0.1
            &&self.curve_margin.is_finite()&&self.curve_margin>=0.&&self.curve_margin<=self.tolerance
            &&self.motion().is_finite()&&self.motion()<=64.
    }
    fn motion(self)->f32 {self.start[0].distance(self.end[0]).max(self.start[1].distance(self.end[1]))}
    fn bounds(self)->Bounds {
        let mut b=Bounds::empty();for p in self.start.into_iter().chain(self.end){b.push(p);}
        let extent=Vec3::splat(self.radius+self.curve_margin+DISTANCE_EPS);
        Bounds{min:b.min-extent,max:b.max+extent}
    }
}
/// The minimum distance to a fixed triangle is Lipschitz in the maximum
/// displacement of either endpoint of the axis. Midpoint distance therefore
/// bounds the ENTIRE interval (not just discrete endpoint overlap). Only an
/// observed sample strictly inside the physical radius is labelled Contact.
fn interval(s:CapsuleSweep,triangle:&Triangle,lo:f32,hi:f32,depth:u8,
    motion:f32,read:&mut SurfaceSweepRead)->SurfaceSweepStatus {
    if read.interval_tests>=MAX_INTERVAL_TESTS{return SurfaceSweepStatus::BudgetExceeded;}
    read.interval_tests+=1;
    let t=(lo+hi)*0.5;
    let a=s.start[0].as_dvec3().lerp(s.end[0].as_dvec3(),f64::from(t));
    let b=s.start[1].as_dvec3().lerp(s.end[1].as_dvec3(),f64::from(t));
    let d2=surface_distance_d2(a,b,triangle.points.map(|v|v.as_dvec3()));
    if !d2.is_finite()||d2<0.{return SurfaceSweepStatus::Invalid;}
    let d=d2.sqrt();
    if d+f64::from(s.curve_margin)+f64::from(DISTANCE_EPS)<f64::from(s.radius){return SurfaceSweepStatus::Contact;}
    let bound=motion*(hi-lo)*0.5;
    if d>f64::from(s.radius+s.curve_margin+bound+DISTANCE_EPS){return SurfaceSweepStatus::Clear;}
    // Even an ambiguous tangency is not permission to move. The geometric
    // uncertainty is at most tolerance (plus explicit curve/numeric bound).
    if bound<=s.tolerance{return SurfaceSweepStatus::ConservativeBlocked;}
    if depth>=MAX_INTERVAL_DEPTH{return SurfaceSweepStatus::BudgetExceeded;}
    let first=interval(s,triangle,lo,t,depth+1,motion,read);
    if first!=SurfaceSweepStatus::Clear{return first;}
    interval(s,triangle,t,hi,depth+1,motion,read)
}
impl Geometry {
    pub(crate) fn actual_bounds(&self)->Bounds {self.nodes[0].bounds}
    /// Real wood triangle vs a conservative already-swept vehicle envelope.
    /// The envelope is not the vehicle mesh, so an overlap is honestly a
    /// conservative block, not exact metal-to-wood physical contact.
    pub(crate) fn box_surface(&self,query:OrientedBox,remaining:[usize;3])->SurfaceSweepRead {
        let Some(b)=query.bounds()else{return SurfaceSweepRead::new(SurfaceSweepStatus::Invalid);};
        let (nodes,triangles,tests)=(remaining[0].min(MAX_NODES),remaining[1].min(MAX_TRIANGLES),remaining[2].min(MAX_INTERVAL_TESTS));
        let mut read=SurfaceSweepRead::new(SurfaceSweepStatus::Clear);
        let mut stack=vec![0];
        while let Some(i)=stack.pop(){
            if read.visited_nodes>=nodes{read.status=SurfaceSweepStatus::BudgetExceeded;return read;}
            read.visited_nodes+=1;
            let n=self.nodes[i];if !n.bounds.overlaps(b){continue;}
            if let Some([a,b])=n.children {stack.push(a);stack.push(b);continue;}
            for triangle in &self.triangles[n.first..n.first+n.len] {
                if !triangle.bounds.overlaps(b){continue;}
                if read.tested_triangles>=triangles||read.interval_tests>=tests{
                    read.status=SurfaceSweepStatus::BudgetExceeded;return read;
                }
                read.tested_triangles+=1;read.interval_tests+=1;
                match triangle_box_overlap(query,*triangle){
                    Some(false)=>{},Some(true)=>{read.status=SurfaceSweepStatus::ConservativeBlocked;return read;},
                    None=>{read.status=SurfaceSweepStatus::Invalid;return read;},
                }
            }
        }
        read
    }
    pub(crate) fn sweep_surface(&self,s:CapsuleSweep)->SurfaceSweepRead {
        if !s.valid(){return SurfaceSweepRead::new(SurfaceSweepStatus::Invalid);}
        let mut read=SurfaceSweepRead::new(SurfaceSweepStatus::Clear);
        let b=s.bounds();let motion=s.motion();
        let mut stack=vec![0];
        while let Some(i)=stack.pop(){
            if read.visited_nodes>=MAX_NODES{read.status=SurfaceSweepStatus::BudgetExceeded;return read;}
            read.visited_nodes+=1;
            let n=self.nodes[i];if !n.bounds.overlaps(b){continue;}
            if let Some([a,b])=n.children {stack.push(a);stack.push(b);continue;}
            for triangle in &self.triangles[n.first..n.first+n.len] {
                if !triangle.bounds.overlaps(b){continue;}
                if read.tested_triangles>=MAX_TRIANGLES{read.status=SurfaceSweepStatus::BudgetExceeded;return read;}
                read.tested_triangles+=1;
                let result=interval(s,triangle,0.,1.,0,motion,&mut read);
                if result!=SurfaceSweepStatus::Clear{read.status=result;return read;}
            }
        }
        read
    }
}

#[cfg(test)]
mod surface_sweep_tests {
    use super::*;
    fn wall(z0:f32,z1:f32)->[Triangle;2]{
        let a=Vec3::new(0.,0.,z0);let b=Vec3::new(0.,2.,z0);
        let c=Vec3::new(0.,2.,z1);let d=Vec3::new(0.,0.,z1);
        [Triangle::new([a,b,c]).unwrap(),Triangle::new([a,c,d]).unwrap()]
    }
    fn axis(x:f32,z:f32)->[Vec3;2]{[Vec3::new(x,0.30,z),Vec3::new(x,1.44,z)]}
    fn sweep(start:[Vec3;2],end:[Vec3;2])->CapsuleSweep{CapsuleSweep{start,end,radius:0.30,curve_margin:0.,tolerance:0.002}}
    #[test]
    fn actual_rotated_envelope_rejects_broad_only_corner_and_blocks_real_triangle(){
        let c=std::f64::consts::FRAC_1_SQRT_2;
        let q=OrientedBox{center:DVec3::ZERO,axes:[DVec3::new(c,0.,c),DVec3::Y,DVec3::new(-c,0.,c)],
            half:DVec3::new(2.,0.3,0.2)};
        let corner=Triangle::new([Vec3::new(1.,-0.1,-1.),Vec3::new(1.05,0.1,-1.),Vec3::new(1.,0.1,-1.05)]).unwrap();
        let near=Geometry::new(vec![corner]).unwrap();
        assert_eq!(near.box_surface(q,[MAX_NODES,MAX_TRIANGLES,MAX_INTERVAL_TESTS]).status,SurfaceSweepStatus::Clear);
        let hit=Triangle::new([Vec3::new(0.,-0.1,0.),Vec3::new(0.1,0.1,0.),Vec3::new(0.,0.1,0.1)]).unwrap();
        assert_eq!(Geometry::new(vec![hit]).unwrap().box_surface(q,[MAX_NODES,MAX_TRIANGLES,MAX_INTERVAL_TESTS]).status,SurfaceSweepStatus::ConservativeBlocked);
        assert_eq!(near.box_surface(OrientedBox{half:DVec3::ZERO,..q},[MAX_NODES,MAX_TRIANGLES,MAX_INTERVAL_TESTS]).status,SurfaceSweepStatus::Invalid);
        let exhausted=near.box_surface(q,[0,0,0]);
        assert_eq!(exhausted.status,SurfaceSweepStatus::BudgetExceeded);assert_eq!(exhausted.visited_nodes,0);
    }
    #[test]
    fn continuous_two_sided_thin_surface_not_endpoints(){
        let geometry=Geometry::new(wall(-1.,1.).to_vec()).unwrap();let a=axis(-1.,0.);let b=axis(1.,0.);
        assert_eq!(geometry.sweep_surface(sweep(a,a)).status,SurfaceSweepStatus::Clear);
        assert_eq!(geometry.sweep_surface(sweep(b,b)).status,SurfaceSweepStatus::Clear);
        assert_eq!(geometry.sweep_surface(sweep(a,b)).status,SurfaceSweepStatus::Contact);
        assert_eq!(geometry.sweep_surface(sweep(b,a)).status,SurfaceSweepStatus::Contact);
    }
    #[test]
    fn genuine_open_gap_not_filled_by_bounds(){
        let geometry=Geometry::new(wall(-2.,-0.60).into_iter().chain(wall(0.60,2.)).collect()).unwrap();
        let query=sweep(axis(-1.,0.),axis(1.,0.));
        assert_eq!(geometry.sweep_surface(query).status,SurfaceSweepStatus::Clear);
        assert!(geometry.sweep_surface(sweep(axis(-1.,0.80),axis(1.,0.80))).blocked());
        assert_eq!(geometry.sweep_surface(CapsuleSweep{curve_margin:0.50,..query}).status,SurfaceSweepStatus::Invalid);
    }
    #[test]
    fn tiny_real_triangle_kept_without_legacy_area_cut(){
        let p=[Vec3::new(0.,0.70,0.),Vec3::new(0.,0.70001,0.),Vec3::new(0.,0.70,0.00001)];
        assert!(Triangle::new(p).is_none());
        let geometry=Geometry::new(vec![Triangle::new_surface(p).unwrap()]).unwrap();
        assert_eq!(geometry.sweep_surface(sweep(axis(-1.,0.),axis(1.,0.))).status,SurfaceSweepStatus::Contact);
        assert!(Triangle::new_surface([p[0];3]).is_none());
    }
    #[test]
    fn ambiguous_grazing_is_not_permission_to_cross(){
        let geometry=Geometry::new(wall(-1.,1.).to_vec()).unwrap();
        let tangent=sweep(axis(0.30,0.),axis(0.30,0.1));
        assert!(geometry.sweep_surface(tangent).blocked());
        let shallow=sweep(axis(0.299,0.),axis(0.299,0.1));
        assert_eq!(geometry.sweep_surface(shallow).status,SurfaceSweepStatus::Contact);
        assert_eq!(geometry.sweep_surface(CapsuleSweep{curve_margin:0.002,..shallow}).status,SurfaceSweepStatus::ConservativeBlocked);
        assert_eq!(geometry.sweep_surface(sweep(axis(0.35,0.),axis(0.35,0.1))).status,SurfaceSweepStatus::Clear);
    }
}
