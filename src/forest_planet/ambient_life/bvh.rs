//! E330 exact opaque triangles of one loaded mesh, arranged for a few dozen
//! sight lines per frame. Built once per mesh, off the main thread.
use bevy::math::Vec3;

const LEAF: usize = 6;

struct Node {
    lo: Vec3,
    hi: Vec3,
    /// Leaf: first triangle. Inner: index of the right child (left is next).
    at: u32,
    /// Zero for inner nodes.
    count: u32,
}
pub struct Bvh {
    nodes: Vec<Node>,
    triangles: Vec<[Vec3; 3]>,
    /// Rendered from behind as well?
    two_sided: bool,
}

impl Bvh {
    pub fn new(mut triangles: Vec<[Vec3; 3]>, two_sided: bool) -> Self {
        triangles.retain(|t| t.iter().all(|p| p.is_finite()));
        let mut nodes = Vec::new();
        if !triangles.is_empty() {
            let n = triangles.len();
            split(&mut nodes, &mut triangles, 0, n);
        }
        Self { nodes, triangles, two_sided }
    }
    /// Does a drawn face cross the open segment between `a` and `b`?
    pub fn crosses(&self, a: Vec3, b: Vec3) -> bool {
        if self.nodes.is_empty() || !a.is_finite() || !b.is_finite() {
            return false;
        }
        let d = b - a;
        let inverse = d.recip();
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top] as usize;
            let node = &self.nodes[i];
            let (p, q) = ((node.lo - a) * inverse, (node.hi - a) * inverse);
            // NaN from 0 * inf never closes a slab: `max`/`min` drop it.
            let near = p.min(q).max_element().max(0.);
            let far = p.max(q).min_element().min(1.);
            if near > far {
                continue;
            }
            if node.count > 0 {
                let from = node.at as usize;
                if self.triangles[from..from + node.count as usize].iter().any(|t| self.hit(t, a, d)) {
                    return true;
                }
            } else {
                if top + 2 > stack.len() {
                    return false; // Unknown means visible.
                }
                stack[top] = node.at;
                stack[top + 1] = i as u32 + 1;
                top += 2;
            }
        }
        false
    }
    fn hit(&self, t: &[Vec3; 3], a: Vec3, d: Vec3) -> bool {
        let (e, f) = (t[1] - t[0], t[2] - t[0]);
        let p = d.cross(f);
        let det = e.dot(p);
        if det.abs() < 1e-12 || !self.two_sided && det < 0. {
            return false;
        }
        let s = a - t[0];
        let u = s.dot(p) / det;
        let q = s.cross(e);
        let v = d.dot(q) / det;
        let k = f.dot(q) / det;
        u >= 0. && v >= 0. && u + v <= 1. && k > 0. && k < 1.
    }
}

fn split(nodes: &mut Vec<Node>, all: &mut [[Vec3; 3]], from: usize, to: usize) {
    let part = &mut all[from..to];
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in part.iter().flatten() {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let me = nodes.len();
    let grow = Vec3::splat(1e-5);
    nodes.push(Node { lo: lo - grow, hi: hi + grow, at: from as u32, count: (to - from) as u32 });
    if to - from <= LEAF {
        return;
    }
    let size = hi - lo;
    let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
    let key = |t: &[Vec3; 3]| t[0][axis] + t[1][axis] + t[2][axis];
    let half = part.len() / 2;
    part.select_nth_unstable_by(half, |a, b| key(a).total_cmp(&key(b)));
    split(nodes, all, from, from + half);
    let right = nodes.len() as u32;
    split(nodes, all, from + half, to);
    nodes[me].at = right;
    nodes[me].count = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn soup(n: usize) -> Vec<[Vec3; 3]> {
        let mut x = 7u32;
        let mut r = || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 8) as f32 / (1 << 24) as f32 * 2. - 1.
        };
        (0..n)
            .map(|_| {
                let c = Vec3::new(r(), r(), r()) * 5.;
                [(); 3].map(|_| c + Vec3::new(r(), r(), r()) * 0.4)
            })
            .collect()
    }
    #[test]
    fn it_agrees_with_testing_every_triangle() {
        for two_sided in [false, true] {
            let all = soup(3000);
            let tree = Bvh::new(all.clone(), two_sided);
            let (mut hits, rays) = (0, soup(500));
            for r in rays {
                let (a, b) = (r[0] * 1.6, -r[1] * 1.6);
                let slow = all.iter().any(|t| tree.hit(t, a, b - a));
                assert_eq!(tree.crosses(a, b), slow);
                hits += usize::from(slow);
            }
            assert!(hits > 20 && hits < 500, "{hits}");
        }
    }
    #[test]
    fn faces_that_are_not_drawn_hide_nothing() {
        let wall = vec![[Vec3::new(-2., -2., 0.), Vec3::new(2., -2., 0.), Vec3::new(0., 3., 0.)]];
        let (front, back) = (Vec3::Z * 2., Vec3::NEG_Z * 2.);
        let one = Bvh::new(wall.clone(), false);
        assert!(one.crosses(front, back) && !one.crosses(back, front));
        assert!(!one.crosses(front, Vec3::Z * 0.1), "behind the target");
        assert!(Bvh::new(wall, true).crosses(back, front));
        assert!(!Bvh::new(Vec::new(), true).crosses(front, back));
    }
}
