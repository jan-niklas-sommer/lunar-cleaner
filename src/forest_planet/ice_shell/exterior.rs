//! Selection on the original static GLB triangles, in unscaled building space.
//! The authored wall boxes only locate rooms and openings. They never become
//! render geometry, collision or frost targets.
use bevy::prelude::*;

#[allow(dead_code)]
#[path = "../preview_building_data.rs"]
mod building_data;
use building_data::{BoxData, CABIN_DATA};

#[cfg(test)]
pub(super) fn models() -> impl Iterator<Item = &'static str> {
    CABIN_DATA.iter().map(|c| c.model)
}

#[derive(Clone, Copy, Debug)]
struct Room {
    // Wall axes split the outside of each round log from its inside.
    min: Vec2,
    max: Vec2,
    outer_min: Vec2,
    outer_max: Vec2,
}

impl Room {
    fn from_walls(floor: [f32; 6], walls: impl Iterator<Item = &'static BoxData>) -> Option<Self> {
        let min = Vec2::new(floor[0], floor[4]);
        let max = Vec2::new(floor[1], floor[5]);
        // The wing has no back wall. Its floor ends at the main room.
        let mut room = Self {
            min,
            max,
            outer_min: min,
            outer_max: max,
        };
        let mut found = false;
        for wall in walls {
            // The baker and weaver have rotated walls. Use the short dimension
            // of each segment instead of interpreting the local name suffix.
            let [x0, x1, _, _, z0, z1] = wall.bounds;
            let (axis, lo, hi) = if x1 - x0 < z1 - z0 {
                (0, x0, x1)
            } else {
                (1, z0, z1)
            };
            let mid = 0.5 * (lo + hi);
            if mid < 0.5 * (min[axis] + max[axis]) {
                room.min[axis] = mid;
                room.outer_min[axis] = lo;
            } else {
                room.max[axis] = mid;
                room.outer_max[axis] = hi;
            }
            found = true;
        }
        found.then_some(room)
    }

    fn outside(&self, lo: Vec2, hi: Vec2, normal: Vec2) -> bool {
        // Require all three corners on the same side of the wall.
        // Free-standing objects beyond the wall (e.g. porch posts) have
        // exposed faces on both sides.
        (0..2).any(|i| {
            (hi[i] <= self.min[i] && (normal[i] <= 0. || hi[i] < self.outer_min[i]))
                || (lo[i] >= self.max[i] && (normal[i] >= 0. || lo[i] > self.outer_max[i]))
        })
    }

    fn spans(&self, lo: Vec2, hi: Vec2) -> bool {
        (0..2).any(|i| lo[i] <= self.min[i] && hi[i] >= self.max[i])
    }
}

#[derive(Clone, Debug)]
pub(super) struct Exterior {
    main: Room,
    wing: Option<Room>,
    upper: Option<(f32, Room)>,
    floor: f32,
    eaves: f32,
    lintels: Vec<[f32; 6]>,
    ridge: &'static str,
}

fn shingles(name: &str) -> bool {
    name.ends_with("_Schindel") || name.ends_with("_Schindelfeld")
}

impl Exterior {
    pub(super) fn for_model(model: &str) -> Option<Self> {
        let cabin = CABIN_DATA.iter().find(|c| c.model == model)?;
        let boxes = cabin.boxes;
        let bounds = |name| boxes.iter().find(|b| b.name == name).map(|b| b.bounds);
        let floor = bounds("Boden")?;
        let walls = boxes.iter().filter(|b| b.name.starts_with("Wand_"));
        let main = Room::from_walls(floor, walls.clone())?;
        let mut eaves = walls.map(|b| b.bounds[3]).reduce(f32::min)?;
        let wing = if let Some(base) = bounds("Fluegel_Boden") {
            Some(Room::from_walls(
                base,
                boxes.iter().filter(|b| b.name.starts_with("Fluegel_Wand_")),
            )?)
        } else {
            None
        };
        let upper = if let Some([x0, x1, y0, y1, z0, z1]) = bounds("Obergeschoss") {
            // The lookout balcony ends exactly at the upper facade axis.
            let inset = Vec2::splat(bounds("Balkon")?[5] - z0);
            let outer_min = Vec2::new(x0, z0);
            let outer_max = Vec2::new(x1, z1);
            eaves = y1;
            Some((
                y0,
                Room {
                    min: outer_min + inset,
                    max: outer_max - inset,
                    outer_min,
                    outer_max,
                },
            ))
        } else {
            None
        };
        let ridge = match model {
            "villages/haeuser/huette_fischer" => "Tank",
            "villages/haeuser/huette_kraeuter" => "WoodDark",
            _ => "Cream",
        };
        let lintels = boxes
            .iter()
            .filter(|b| b.name.starts_with("Sturz_"))
            .map(|b| {
                // All eight originals face -Z. The outer hinges on the barn
                // and shed also sweep across the jambs. Reserve the authored
                // door depth around the opening for their moving fittings.
                let [x0, x1, y0, y1, z0, z1] = b.bounds;
                if let Some(door) = cabin
                    .doors
                    .iter()
                    .find(|door| door.hinge[2] < z0 && (x0..=x1).contains(&door.hinge[0]))
                {
                    let depth = door.depth[0].abs().max(door.depth[1].abs());
                    [x0 - depth, x1 + depth, y0, y1, door.hinge[2] - depth, z1]
                } else {
                    b.bounds
                }
            })
            .collect();
        Some(Self {
            main,
            wing,
            upper,
            floor: floor[3],
            eaves,
            lintels,
            ridge,
        })
    }

    // Some original window and fire materials are opaque. Alpha is not a
    // reliable role filter. Keep thin metal fittings (Trim) clear of the
    // animated barn and shed doors, including the static halves of hinges.
    pub(super) fn accepts_material(&self, name: &str) -> bool {
        shingles(name)
            || matches!(
                name,
                "Wood"
                    | "Holz2"
                    | "WoodDark"
                    | "Putz"
                    | "Putz_Hirnholz"
                    | "Stone"
                    | "StoneDark"
                    | "Fels"
                    | "FelsWarm"
                    | "Cream"
                    | "Accent"
                    | "Tank"
                    | "TankDeep"
                    | "Paint"
                    | "Himmel"
                    | "Mustard"
                    | "Plum"
                    | "Brass"
                    | "Meadow"
                    | "Moos"
                    | "Moss"
            )
    }

    fn room(&self, top: f32) -> Room {
        self.upper
            .filter(|(y, _)| top > *y)
            .map_or(self.main, |(_, room)| room)
    }

    fn opening(&self, lo: Vec3, hi: Vec3) -> bool {
        hi.y > self.floor
            && self.lintels.iter().any(|&[x0, x1, y, _, z0, z1]| {
                lo.y <= y && hi.x > x0 && lo.x < x1 && hi.z > z0 && lo.z < z1
            })
    }

    /// The caller checks the material once per static primitive.
    pub(super) fn emit(&self, name: &str, triangle: [Vec3; 3], mut push: impl FnMut([Vec3; 3])) {
        let [a, b, c] = triangle;
        let normal = (b - a).cross(c - a);
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        // The dark underside of a raised balcony beam joins two bevels.
        // Include that face only above the floor and outside the room.
        let beam_bottom = name == "WoodDark" && normal.y < 0. && lo.y > self.floor;
        if !normal.is_finite()
            || (normal.x == 0. && normal.z == 0. && normal.y <= 0. && !beam_bottom)
            || self.opening(lo, hi)
        {
            return;
        }

        let whole = self.exposed_material(name, normal, lo, hi);
        // Long, axis-aligned planks can span both roof overhangs and the
        // full attic. Projecting logs have the same topology. Require a
        // longitudinal edge and a full wall thickness inside the room to
        // distinguish these from short end caps and ornamental bevels.
        let size = hi - lo;
        let (axis, k) = if size.x > size.z { (0, 0) } else { (1, 2) };
        let room = self.room(hi.y);
        let min = room.min[axis];
        let max = room.max[axis];
        let left = lo[k] < room.outer_min[axis] && hi[k] > min + 2. * (min - room.outer_min[axis]);
        let right = hi[k] > room.outer_max[axis] && lo[k] < max - 2. * (room.outer_max[axis] - max);
        let parallel = |p: Vec3, q: Vec3| p.y == q.y && p[2 - k] == q[2 - k];
        if !(left || right)
            || !matches!(name, "Wood" | "Holz2")
            || size[k] < size.y
            || normal[k] != 0.
            || !(parallel(a, b) || parallel(b, c) || parallel(c, a))
        {
            if whole {
                push(triangle);
            }
            return;
        }

        // Cut the adjoining exterior face at the same points. Leaving its
        // edge intact would put overlapping return strips along each log.
        let mut accept = |part: [Vec3; 3]| {
            let [a, b, c] = part;
            if whole || self.exposed_material(name, normal, a.min(b).min(c), a.max(b).max(c)) {
                push(part);
            }
        };
        if left {
            clip(triangle, k, lo[k], min, &mut accept);
        }
        if whole {
            clip(
                triangle,
                k,
                if left { min } else { lo[k] },
                if right { max } else { hi[k] },
                &mut accept,
            );
        }
        if right {
            clip(triangle, k, max, hi[k], &mut accept);
        }
    }

    fn exposed_material(&self, name: &str, normal: Vec3, lo: Vec3, hi: Vec3) -> bool {
        // Dormer roof panels meet at coincident vertical end faces. Keep
        // panel ends only on the perimeter, using the room test below.
        // Individual shingles have their own rolled edges.
        if shingles(name) && (normal.y != 0. || name.ends_with("_Schindel")) {
            return normal.y >= 0.;
        }
        let room = self.room(hi.y);
        let (min, max) = (lo.xz(), hi.xz());
        if lo.y > self.eaves {
            // The forester's raised sign ornament has intersecting spokes.
            // Keep the solid sign behind it, leave the fine motif alone.
            if name == "Accent" {
                return false;
            }
            if self.ridge == "WoodDark" && matches!(name, "Meadow" | "Moos" | "Moss") {
                return normal.y >= 0.;
            }
            // Only the ridge spans the roof. Barn window trim uses the
            // same paint, as do several pieces inside the loft.
            if name == self.ridge
                && (room.spans(min, max) || self.wing.is_some_and(|r| r.spans(min, max)))
            {
                return self.ridge != "WoodDark" || normal.y >= 0.;
            }
        }
        room.outside(min, max, normal.xz())
            && self.wing.is_none_or(|r| r.outside(min, max, normal.xz()))
    }
}

/// A triangle between two parallel planes has at most five corners.
/// Always interpolate from the lesser coordinate so opposite windings
/// produce identical points for the shell weld.
fn clip(tri: [Vec3; 3], axis: usize, low: f32, high: f32, emit: &mut impl FnMut([Vec3; 3])) {
    let mut polygon = [Vec3::ZERO; 5];
    let mut count = 0;
    let mut a = tri[2];
    for b in tri {
        let (u, v, planes) = if a[axis] < b[axis] {
            (a, b, [low, high])
        } else {
            (b, a, [high, low])
        };
        for plane in planes {
            if u[axis] < plane && plane < v[axis] {
                let t = (plane - u[axis]) / (v[axis] - u[axis]);
                let mut p = u + (v - u) * t;
                p[axis] = plane;
                polygon[count] = p;
                count += 1;
            }
        }
        if (low..=high).contains(&b[axis]) {
            polygon[count] = b;
            count += 1;
        }
        a = b;
    }
    for i in 2..count {
        emit([polygon[0], polygon[i - 1], polygon[i]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Exterior {
        fn includes(&self, name: &str, triangle: [Vec3; 3]) -> bool {
            let mut included = false;
            self.emit(name, triangle, |_| included = true);
            included
        }
    }

    #[test]
    fn only_the_protruding_ends_of_continuous_roof_boards_and_logs_are_coated() {
        let hut = Exterior::for_model("villages/haeuser/huette_foerster").unwrap();
        for (tri, axis, wall) in [
            (
                [
                    [0.823, 4.641, -4.708],
                    [1.234, 4.251, -4.708],
                    [1.234, 4.251, 3.178],
                ],
                2,
                2.6,
            ),
            (
                [
                    [-2.805, 1.29, 2.435],
                    [-2.805, 1.382, 2.512],
                    [2.805, 1.382, 2.512],
                ],
                0,
                2.5,
            ),
        ] {
            let tri = tri.map(Vec3::from_array);
            let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
            let mut pieces = Vec::new();
            hut.emit("Wood", tri, |part| pieces.push(part));
            assert_eq!(pieces.len(), 3);
            for [a, b, c] in pieces {
                assert!((b - a).cross(c - a).dot(normal) > 0.);
                assert!(
                    [a, b, c].iter().all(|p| p[axis] <= -wall)
                        || [a, b, c].iter().all(|p| p[axis] >= wall)
                );
            }
        }
    }

    #[test]
    fn adjoining_outside_strip_keeps_its_area_with_a_cut_at_both_ends() {
        let hut = Exterior::for_model("villages/haeuser/huette_foerster").unwrap();
        // A hypothetical continuous front log at this height crosses the
        // swinging door. Only the matching rear wall can keep its full area.
        let front = [
            [-2.805, 1., -2.77],
            [-2.805, 1.2, -2.77],
            [2.805, 1.2, -2.77],
        ]
        .map(Vec3::from_array);
        assert!(!hut.includes("Wood", front));
        let mut tri = front.map(|v| Vec3::new(v.x, v.y, -v.z));
        tri.swap(1, 2);
        let mut pieces = Vec::new();
        hut.emit("Wood", tri, |part| pieces.push(part));
        assert_eq!(pieces.len(), 5);
        let area = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a).length();
        assert!((pieces.into_iter().map(area).sum::<f32>() - area(tri)).abs() < 1e-5);
    }

    fn front(x: f32, y: f32, z: f32) -> [Vec3; 3] {
        let p = Vec3::new(x, y, z);
        [p, p + Vec3::Y * 0.05, p + Vec3::X * 0.05]
    }

    #[test]
    fn published_models_keep_rooms_and_doorways_clear() {
        assert_eq!(CABIN_DATA.len(), 8);
        for cabin in CABIN_DATA {
            let exterior = Exterior::for_model(cabin.model).unwrap();
            assert!(
                !exterior.includes("Wood", front(0., 1., 0.)),
                "{}",
                cabin.model
            );
            assert!(!exterior.lintels.is_empty());
            for [x0, x1, _, _, z0, z1] in &exterior.lintels {
                assert!(
                    !exterior.includes("Wood", front((x0 + x1) * 0.5, 1., (z0 + z1) * 0.5)),
                    "{}",
                    cabin.model
                );
            }
            for name in [
                "Glow",
                "Lamp_Fenster",
                "LavaHell",
                "Snow",
                "Ice",
                "COL",
                "Trim",
                "",
            ] {
                assert!(!exterior.accepts_material(name));
            }
        }
        assert!(Exterior::for_model("villages/haeuser/unknown").is_none());
    }

    #[test]
    fn barn_lintel_stays_clear_of_the_swinging_gate() {
        let barn = Exterior::for_model("villages/nebengebaeude/scheune").unwrap();
        assert!(!barn.includes("Paint", front(0., 3.05, -4.63)));
        assert!(barn.includes("Paint", front(0., 3.15, -4.63)));
        assert!(!barn.includes("Cream", front(-1.6, 1., -4.675)));
        assert!(barn.includes("Cream", front(-1.8, 1., -4.675)));
    }

    #[test]
    fn both_sides_of_porch_but_only_outward_side_of_rounded_wall() {
        let hut = Exterior::for_model("villages/haeuser/huette_fischer").unwrap();
        let [a, b, c] = front(-1., 1., -2.7);
        assert!(hut.includes("Wood", [a, b, c]));
        assert!(!hut.includes("Wood", [a, c, b]));
        assert!(!hut.includes("Wood", [a, b, c + Vec3::Z * 0.2]));
        let [a, b, c] = front(-1., 1., -4.);
        assert!(hut.includes("Wood", [a, b, c]));
        assert!(hut.includes("Wood", [a, c, b]));
        let [a, b, c] = [Vec3::Y * 4., Vec3::Y * 4. + Vec3::Z, Vec3::Y * 4. + Vec3::X];
        for name in ["Holz2_Schindel", "Holz2_Schindelfeld"] {
            assert!(hut.accepts_material(name));
            assert!(hut.includes(name, [a, b, c]));
            assert!(!hut.includes(name, [a, c, b]));
        }
    }

    #[test]
    fn no_double_layer_on_dormer_seams_or_the_raised_sign_motif() {
        let baker = Exterior::for_model("villages/haeuser/huette_baecker").unwrap();
        assert!(!baker.includes("Tank_Schindelfeld", front(1.75, 5., -1.86)));
        assert!(baker.includes("Tank_Schindelfeld", front(1.75, 5., -3.1)));
        let ranger = Exterior::for_model("villages/haeuser/huette_foerster").unwrap();
        let sign = front(0., 3.82, -4.46);
        assert!(!ranger.includes("Accent", sign));
        assert!(ranger.includes("Wood", sign));
    }

    #[test]
    fn wing_and_overhanging_storey_have_their_own_wall_axes() {
        let weaver = Exterior::for_model("villages/haeuser/huette_weber").unwrap();
        assert!(!weaver.includes("Wood", front(-1., 1., -3.5)));
        assert!(weaver.includes("Wood", front(-1., 1., -4.6)));
        assert!(weaver.includes("Wood", front(2.5, 1., -2.4)));
        let lookout = Exterior::for_model("villages/haeuser/huette_ausguck").unwrap();
        assert!(lookout.includes("Wood", front(-1., 1., -2.4)));
        assert!(!lookout.includes("Wood", front(-1., 4., -2.4)));
        assert!(lookout.includes("Wood", front(-1., 4., -2.6)));
    }
}
