//! E81: dieselbe begehbare Station im Menü und in der echten Heimatzone.
//! Reine Darstellung aus der autoritativen E80-Geometrie. Ein Mesh je
//! Werkstoff statt tausender einzelner Roststäbe/Schrauben.
use crate::{
    balancing::Balancing,
    game::home_base::{HomeBase, HomeBaseSettings},
    palette,
    planet::grid::PlanetGrid,
    session::GameState,
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    math::{DVec3, Vec2},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::collections::BTreeMap;

pub(crate) mod daylight;
mod review;
mod shutter;
mod trim;

/// Ein reines Vorschaumodell: niemals den gespeicherten Stationsanker oder
/// Spielerstand im Menü erzeugen oder verändern.
pub fn preview_base(grid: &PlanetGrid, spec: &HomeBaseSettings) -> HomeBase {
    HomeBase::preview(grid, spec)
}

/// E76: Kamera entlang der freien Ausgangsachse, mit warmem Metall im
/// Vordergrund und erster Eisfläche im Hintergrund. Absolute Weltkoordinaten.
pub fn menu_view(base: &HomeBase) -> (DVec3, DVec3, DVec3) {
    // Opt-in native-render QA cameras. Production still uses the normal
    // opening camera. They also work in a baseline with this camera alone.
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_some() {
        let c = base.workbench_center();
        let h = base.spec.deck_height_m;
        match std::env::var("EISPLANET_REVIEW_CASE").as_deref() {
            Ok("station:bench") | Ok("station:cover-open") => {
                let eye = base.point(DVec3::new(c.x + 1.00, h + 1.35, c.y - 2.25));
                let target = base.point(DVec3::new(c.x + 0.65, h + 0.55, c.y - 0.18));
                return (eye, target, base.anchor);
            }
            Ok("station:oblique") => {
                let eye = base.point(DVec3::new(
                    base.deck_half_width() - 0.55,
                    h + 1.22,
                    -base.deck_half_length() + 0.9,
                ));
                let target = base.point(DVec3::new(-2.2, h + 0.42, base.deck_half_length() - 1.6));
                return (eye, target, base.anchor);
            }
            _ => {}
        }
    }
    let y = base.spec.deck_height_m;
    let eye = base.point(DVec3::new(
        -0.9 * base.deck_half_width(),
        y + 1.55,
        0.70 * base.deck_half_length(),
    ));
    let target = base.point(DVec3::new(
        0.05 * base.deck_half_width(),
        y - 1.40,
        base.ramp_front_z() - 7.,
    ));
    (eye, target, base.anchor)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Art {
    Steel,
    Flange,
    Galvanized,
    Deck,
    Walkway,
    Parking,
    Mark,
    Roof,
    Ceiling,
    Cabinet,
    Rubber,
    Lens,
    Status,
    Utility,
    WorkSurface,
    RoofExterior,
    TrimStation,
    TrimWalkway,
    TrimParking,
    PaintedDecal,
}

const ART: [Art; 20] = [
    Art::Steel,
    Art::Flange,
    Art::Galvanized,
    Art::Deck,
    Art::Walkway,
    Art::Parking,
    Art::Mark,
    Art::Roof,
    Art::Ceiling,
    Art::Cabinet,
    Art::Rubber,
    Art::Lens,
    Art::Status,
    Art::Utility,
    Art::WorkSurface,
    Art::RoofExterior,
    Art::TrimStation,
    Art::TrimWalkway,
    Art::TrimParking,
    Art::PaintedDecal,
];

fn material(kind: Art, server: &AssetServer) -> StandardMaterial {
    if matches!(
        kind,
        Art::TrimStation | Art::TrimWalkway | Art::TrimParking | Art::PaintedDecal
    ) {
        return trim::material(server, kind);
    }
    let (base_color, metallic, perceptual_roughness) = match kind {
        Art::Steel => (palette::STEEL_DARK, 0.38, 0.58),
        Art::Flange => (Color::srgb_u8(0x40, 0x58, 0x69), 0.55, 0.42),
        Art::Galvanized => (Color::srgb_u8(0x8B, 0xA1, 0xA7), 0.61, 0.53),
        Art::Deck => (Color::srgb_u8(0x6B, 0x7F, 0x85), 0.18, 0.76),
        Art::Walkway => (Color::srgb_u8(0x49, 0x61, 0x6C), 0.12, 0.84),
        Art::Parking => (Color::srgb_u8(0x56, 0x6D, 0x74), 0.16, 0.79),
        Art::Mark => (palette::SIGNAL_AMBER, 0.08, 0.66),
        Art::Roof | Art::RoofExterior => (palette::INSULATION, 0.12, 0.76),
        Art::Ceiling => (Color::srgb_u8(0x91, 0xA1, 0xA5), 0.05, 0.82),
        Art::Cabinet => (Color::srgb_u8(0x6D, 0x82, 0x89), 0.25, 0.58),
        Art::Rubber => (palette::RUBBER, 0.0, 0.95),
        Art::Lens => (palette::WARM_LIGHT, 0., 0.34),
        Art::Status => (palette::ACCENT_TEAL, 0.08, 0.4),
        Art::Utility => (palette::STEEL_DARK, 0.38, 0.58),
        Art::WorkSurface => (Color::srgb_u8(0x8B, 0xA1, 0xA7), 0.48, 0.57),
        Art::TrimStation | Art::TrimWalkway | Art::TrimParking | Art::PaintedDecal => {
            unreachable!()
        }
    };
    let mut mat = StandardMaterial {
        base_color,
        metallic,
        perceptual_roughness,
        ..default()
    };
    match kind {
        Art::Lens => mat.emissive = LinearRgba::rgb(3.2, 1.66, 0.62),
        Art::Status => mat.emissive = LinearRgba::rgb(0.05, 0.45, 0.30),
        _ => {}
    }
    mat
}

#[derive(Default)]
struct Batch {
    p: Vec<[f32; 3]>,
    n: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    tan: Vec<[f32; 4]>,
    indices: Vec<u32>,
}
impl Batch {
    fn append(&mut self, p: &[Vec3], normal: Vec3, uv: &[[f32; 2]], tangent: [f32; 4]) {
        if p.len() < 3 {
            return;
        }
        debug_assert_eq!(p.len(), uv.len());
        let base = self.p.len() as u32;
        self.p.extend(p.iter().map(|q| q.to_array()));
        self.n
            .extend(std::iter::repeat_n(normal.to_array(), p.len()));
        self.uv.extend(uv);
        self.tan.extend(std::iter::repeat_n(tangent, p.len()));
        for i in 1..p.len() - 1 {
            self.indices
                .extend([base, base + i as u32, base + i as u32 + 1]);
        }
    }
    fn face(&mut self, p: &[Vec3]) {
        if let Some(n) = trim::normal(p) {
            let axis = if n.x.abs() < 0.8 { Vec3::X } else { Vec3::Y };
            let t = (axis - n * n.dot(axis)).normalize_or_zero();
            self.append(p, n, &vec![[0., 0.]; p.len()], [t.x, t.y, t.z, 1.]);
        }
    }
    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.p)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.n)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, self.tan)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}
#[derive(Default)]
struct Geometry(BTreeMap<Art, Batch>);
impl Geometry {
    fn face(&mut self, mat: Art, p: &[Vec3]) {
        if !trim::face(self, mat, p) {
            self.0.entry(mat).or_default().face(p);
        }
    }

    /// Achtseitige, geschlossene Prismen mit echten Fasen im Grundriss.
    /// Oberseite kann geneigt sein (Rampenplatte); Unterseite liegt stets
    /// exakt um die spezifizierte vertikale Dicke darunter.
    fn prism(
        &mut self,
        mat: Art,
        lo: Vec2,
        hi: Vec2,
        top: impl Fn(f32) -> f32,
        thickness: f32,
        chamfer: f32,
        tr: Transform,
    ) {
        self.prism_marked(mat, lo, hi, top, thickness, chamfer, tr, None);
    }

    fn prism_marked(
        &mut self,
        mat: Art,
        lo: Vec2,
        hi: Vec2,
        top: impl Fn(f32) -> f32,
        thickness: f32,
        chamfer: f32,
        tr: Transform,
        mark: Option<(Vec3, usize)>,
    ) {
        if hi.x - lo.x < 1e-4 || hi.y - lo.y < 1e-4 || thickness < 1e-4 {
            return;
        }
        let c = chamfer
            .min((hi.x - lo.x) * 0.20)
            .min((hi.y - lo.y) * 0.20)
            .max(0.001);
        let ring = [
            Vec2::new(lo.x + c, lo.y),
            Vec2::new(lo.x, lo.y + c),
            Vec2::new(lo.x, hi.y - c),
            Vec2::new(lo.x + c, hi.y),
            Vec2::new(hi.x - c, hi.y),
            Vec2::new(hi.x, hi.y - c),
            Vec2::new(hi.x, lo.y + c),
            Vec2::new(hi.x - c, lo.y),
        ];
        let t: Vec<_> = ring
            .iter()
            .map(|p| tr.transform_point(Vec3::new(p.x, top(p.y), p.y)))
            .collect();
        let b: Vec<_> = ring
            .iter()
            .map(|p| tr.transform_point(Vec3::new(p.x, top(p.y) - thickness, p.y)))
            .collect();
        let draw = |g: &mut Geometry, p: &[Vec3], fallback: Art| {
            if let Some((dir, row)) = mark
                && trim::normal(p).is_some_and(|n| n.dot(dir) > 0.999)
            {
                trim::printed(g, p, row);
            } else {
                g.face(fallback, p);
            }
        };
        draw(
            self,
            &t,
            if mat == Art::Roof {
                Art::RoofExterior
            } else {
                mat
            },
        );
        draw(self, &b.iter().rev().copied().collect::<Vec<_>>(), mat);
        for i in 0..ring.len() {
            let j = (i + 1) % ring.len();
            draw(self, &[t[i], b[i], b[j], t[j]], mat);
        }
    }

    /// The print occupies the actual exterior face of this solid panel.
    /// No second, offset polygon is placed over the surface.
    fn marked_block(
        &mut self,
        mat: Art,
        center: Vec3,
        size: Vec3,
        bevel: f32,
        normal: Vec3,
        row: usize,
    ) {
        self.prism_marked(
            mat,
            Vec2::new(-size.x, -size.z) * 0.5,
            Vec2::new(size.x, size.z) * 0.5,
            |_| size.y * 0.5,
            size.y,
            bevel,
            Transform::from_translation(center),
            Some((normal, row)),
        );
    }

    fn block(&mut self, mat: Art, center: Vec3, size: Vec3, bevel: f32) {
        self.oriented(mat, Transform::from_translation(center), size, bevel);
    }

    fn oriented(&mut self, mat: Art, tr: Transform, size: Vec3, bevel: f32) {
        self.prism(
            mat,
            Vec2::new(-size.x, -size.z) * 0.5,
            Vec2::new(size.x, size.z) * 0.5,
            |_| size.y * 0.5,
            size.y,
            bevel,
            tr,
        );
    }

    fn beam(&mut self, mat: Art, a: Vec3, b: Vec3, width: f32, depth: f32) {
        let v = b - a;
        if v.length_squared() < 1e-7 {
            return;
        }
        self.oriented(
            mat,
            Transform::from_translation((a + b) * 0.5)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, v.normalize())),
            Vec3::new(width, v.length(), depth),
            width.min(depth) * 0.12,
        );
    }
}

fn cuts(min: f32, max: f32, spacing: f32, extras: &[f32]) -> Vec<f32> {
    let n = ((max - min) / spacing).ceil().max(1.) as usize;
    let mut v = (0..=n)
        .map(|i| min + (max - min) * i as f32 / n as f32)
        .collect::<Vec<_>>();
    v.extend(
        extras
            .iter()
            .copied()
            .filter(|x| *x > min + 0.006 && *x < max - 0.006),
    );
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.006);
    v
}

fn decking(g: &mut Geometry, base: &HomeBase) {
    let s = &base.spec;
    let (w, l, h, t) = (
        base.deck_half_width() as f32,
        base.deck_half_length() as f32,
        s.deck_height_m as f32,
        s.deck_thickness_m as f32,
    );
    let r = (s.ramp_width_m * 0.5) as f32;
    let front = base.ramp_front_z() as f32;
    let toe = base.ramp_toe_y() as f32;
    let plate = t * 0.20;
    // Durchgehendes dunkles Tragdeck, darüber echte getrennte Rostsegmente.
    // Die Oberkante der Roststäbe ist die E80-Bodenebene, die Zwischenräume
    // besitzen einen zurückgesetzten geschlossenen Boden.
    g.prism(
        Art::Steel,
        Vec2::new(-w, -l),
        Vec2::new(w, l),
        |_| h - plate,
        t * 0.78 - plate,
        0.012,
        Transform::IDENTITY,
    );
    let inner = r + 0.28;
    let outer = w - 0.52;
    let park_z0 = -l * 0.24;
    let park_z1 = l * 0.42;
    let stripes = 0.075_f32;
    let xextra = [
        -outer - stripes,
        -outer,
        -inner,
        -inner + stripes,
        -r - 0.09,
        -r,
        r,
        r + 0.09,
        inner - stripes,
        inner,
        outer,
        outer + stripes,
    ];
    let zextra = [park_z0 - stripes, park_z0, park_z1, park_z1 + stripes];
    let xs = cuts(-w, w, 0.95, &xextra);
    let zs = cuts(-l, l, 1.08, &zextra);
    for a in xs.windows(2) {
        for b in zs.windows(2) {
            let x = (a[0] + a[1]) * 0.5;
            let z = (b[0] + b[1]) * 0.5;
            let ax = x.abs();
            // Warnmarkierung ist die tatsächliche obere Metallfläche,
            // keine zweite Fläche über einem Deck-Plane.
            let park = outer > inner + 0.65
                && ax >= inner - stripes
                && ax <= outer + stripes
                && z >= park_z0 - stripes
                && z <= park_z1 + stripes;
            let mark = (ax > r && ax < r + 0.09)
                || (park && (ax < inner || ax > outer || z < park_z0 || z > park_z1));
            let mat = if mark {
                Art::Mark
            } else if ax < r {
                Art::Walkway
            } else if park {
                Art::Parking
            } else {
                Art::Deck
            };
            let n = if !mark && a[1] - a[0] > 0.54 && b[1] - b[0] > 0.40 {
                3
            } else {
                1
            };
            for i in 0..n {
                let x0 = a[0] + (a[1] - a[0]) * i as f32 / n as f32;
                let x1 = a[0] + (a[1] - a[0]) * (i + 1) as f32 / n as f32;
                let gx = ((x1 - x0) * 0.08).min(0.009);
                let gz = ((b[1] - b[0]) * 0.07).min(0.009);
                g.prism(
                    mat,
                    Vec2::new(x0 + gx, b[0] + gz),
                    Vec2::new(x1 - gx, b[1] - gz),
                    |_| h,
                    plate,
                    0.009,
                    Transform::IDENTITY,
                );
            }
        }
    }
    // Rampe exakt dieselbe lineare y(z)-Fläche wie E80, Fuß endet radial
    // im Eis. Unterseite parallel in vertikaler Dicke, nicht ein gedrehtes
    // flaches Brett mit abweichender Endkante.
    let top = |z: f32| toe + (h - toe) * (z - front) / (-l - front);
    g.prism(
        Art::Steel,
        Vec2::new(-r, front),
        Vec2::new(r, -l),
        |z| top(z) - plate,
        t - plate,
        0.012,
        Transform::IDENTITY,
    );
    let xs = cuts(-r, r, 0.75, &[-r + 0.085, r - 0.085]);
    let zs = cuts(front, -l, 0.46, &[]);
    for a in xs.windows(2) {
        for b in zs.windows(2) {
            let x = (a[0] + a[1]) * 0.5;
            let mat = if x.abs() > r - 0.085 {
                Art::Mark
            } else {
                Art::Galvanized
            };
            let gx = ((a[1] - a[0]) * 0.06).min(0.008);
            let gz = ((b[1] - b[0]) * 0.05).min(0.008);
            g.prism(
                mat,
                Vec2::new(a[0] + gx, b[0] + gz),
                Vec2::new(a[1] - gx, b[1] - gz),
                top,
                plate,
                0.007,
                Transform::IDENTITY,
            );
        }
    }
    // Seitliche Randträger innerhalb der Kollisionsplatte, Oberseite nicht
    // doppelt. Gerahmte Unteransicht nimmt die Kräfte in die Eckpfosten auf.
    for sign in [-1., 1.] {
        g.block(
            Art::Flange,
            Vec3::new(sign * (w - 0.028), h - t * 0.52, 0.),
            Vec3::new(0.08, t * 0.92, 2. * l - 0.03),
            0.008,
        );
        // Rahmen im Rampenquerschnitt, nicht unter die begehbare Platte
        g.prism(
            Art::Flange,
            Vec2::new(sign * r - 0.035, front + 0.02),
            Vec2::new(sign * r + 0.035, -l - 0.02),
            |z| top(z) - plate - 0.004_f32.min(plate * 0.25),
            t * 0.60,
            0.008,
            Transform::IDENTITY,
        );
    }
    for z in cuts(-l + 0.08, l - 0.08, 1.7, &[]) {
        // Nuten im Bodenrahmen bleiben innerhalb der berechneten Unterkante.
        g.block(
            Art::Flange,
            Vec3::new(0., h - t + t * 0.125, z),
            Vec3::new(w * 2. - 0.16, t * 0.25, 0.075),
            0.006,
        );
    }
}

fn column(g: &mut Geometry, base: &HomeBase, x: f32, z: f32) {
    let d2 = f64::from(x * x + z * z);
    let ground = ((base.radius_m * base.radius_m - d2).max(0.).sqrt() - base.radius_m) as f32;
    let h = base.spec.deck_height_m as f32;
    let roof = base.roof_top_y() as f32;
    let pw = base.spec.post_width_m as f32;
    let start = ground - 0.08;
    let end = roof - base.spec.roof_thickness_m as f32 * 0.77;
    g.block(
        Art::Steel,
        Vec3::new(x, (start + end) * 0.5, z),
        Vec3::new(pw, end - start, pw),
        pw * 0.11,
    );
    // Auflager real in der E80-Stützengrundfläche. Bodenplatte greift
    // leicht ins Eis; kein frei schwebendes Modell am Krümmungsrand.
    g.block(
        Art::Flange,
        Vec3::new(x, ground + 0.025, z),
        Vec3::new(pw * 1.35, 0.09, pw * 1.35),
        0.012,
    );
    for y in [
        h - 0.09,
        h + 0.095,
        roof - base.spec.roof_thickness_m as f32 - 0.09,
    ] {
        g.block(
            Art::Flange,
            Vec3::new(x, y, z),
            Vec3::new(pw * 1.10, 0.10, pw * 1.10),
            0.012,
        );
    }
    // Gelbe knappe Warnbinde sitzt als stehender Teil des Pfostens, nicht
    // als freischwebendes HUD-Element.
    g.block(
        Art::Mark,
        Vec3::new(x, h + 0.21, z),
        Vec3::new(pw * 1.025, 0.09, pw * 1.025),
        0.008,
    );
}

fn rail(g: &mut Geometry, posts: &mut Vec<Vec3>, a: Vec3, b: Vec3, y: f32, thickness: f32) {
    let width = thickness;
    let along = b - a;
    if along.length() < 0.03 {
        return;
    }
    let n = (along.length() / 1.6).ceil() as usize;
    let stop = along.normalize() * (width * 0.46).min(along.length() * 0.20);
    // Tragender geschlossener Handlauf und kniehoher zweiter Holm.
    for offset in [y - width * 0.50, y * 0.49] {
        g.beam(
            Art::Galvanized,
            a + Vec3::Y * offset + stop,
            b + Vec3::Y * offset - stop,
            width,
            width,
        );
    }
    for i in 0..=n {
        let p = a.lerp(b, i as f32 / n as f32);
        if posts.iter().any(|v| v.distance_squared(p) < 0.0004) {
            continue;
        }
        posts.push(p);
        g.beam(
            Art::Steel,
            p + Vec3::Y * 0.015,
            p + Vec3::Y * (y - width * 0.42),
            width,
            width,
        );
        g.block(
            Art::Flange,
            p + Vec3::Y * 0.026,
            Vec3::new(width * 1.5, 0.05, width * 1.5),
            0.008,
        );
    }
}

fn structure(g: &mut Geometry, base: &HomeBase) {
    let s = &base.spec;
    let (w, l, h, r, t) = (
        base.deck_half_width() as f32,
        base.deck_half_length() as f32,
        s.deck_height_m as f32,
        s.ramp_width_m as f32 * 0.5,
        s.roof_thickness_m as f32,
    );
    let rh = s.rail_height_m as f32;
    let rt = s.rail_thickness_m as f32;
    let toe = base.ramp_toe_y() as f32;
    let front = base.ramp_front_z() as f32;
    let roof = base.roof_top_y() as f32;
    let underside = roof - t;
    for c in base.post_centers() {
        column(g, base, c.x as f32, c.y as f32);
    }
    // Offene Seiten, exakt E80-Geländerachsen, kein Modell im Mittelweg.
    let mut rail_posts = Vec::new();
    for sign in [-1., 1.] {
        rail(
            g,
            &mut rail_posts,
            Vec3::new(sign * w, h, -l),
            Vec3::new(sign * w, h, l),
            rh,
            rt,
        );
        rail(
            g,
            &mut rail_posts,
            Vec3::new(sign * (r + 0.1), h, -l),
            Vec3::new(sign * w, h, -l),
            rh,
            rt,
        );
        rail(
            g,
            &mut rail_posts,
            Vec3::new(sign * (r + 0.1), toe, front),
            Vec3::new(sign * (r + 0.1), h, -l),
            rh,
            rt,
        );
    }
    rail(
        g,
        &mut rail_posts,
        Vec3::new(-w, h, l),
        Vec3::new(w, h, l),
        rh,
        rt,
    );
    // Dach ist die E80-Dachplatte. Die helle obere Isolierung und dunkle
    // Unterseite teilen sich den definierten Querschnitt. Lamellen und
    // Lamphalter sitzen bündig im Dach, nicht im Rucksack-Laufraum.
    let skin = t * 0.22;
    let liner = t * 0.20;
    // Matte abgehängte Kassettendecke: sichtbar beleuchtete Innenfläche
    // und echte Fugen *innerhalb* der E80-Dachplatte, nicht eine zweite
    // koplanare Haut. Alle Aufbauten bleiben oberhalb der Kopffreiheit.
    g.prism(
        Art::Steel,
        Vec2::new(-w, -l),
        Vec2::new(w, l),
        |_| roof - skin,
        t - skin - liner,
        0.02,
        Transform::IDENTITY,
    );
    let xs = cuts(-w, w, 1.85, &[]);
    let zs = cuts(-l, l, 1.95, &[]);
    for a in xs.windows(2) {
        for b in zs.windows(2) {
            g.prism(
                Art::Roof,
                Vec2::new(a[0] + 0.011, b[0] + 0.011),
                Vec2::new(a[1] - 0.011, b[1] - 0.011),
                |_| roof,
                skin,
                0.015,
                Transform::IDENTITY,
            );
            g.prism(
                Art::Ceiling,
                Vec2::new(a[0] + 0.014, b[0] + 0.014),
                Vec2::new(a[1] - 0.014, b[1] - 0.014),
                |_| underside + liner,
                liner,
                0.012,
                Transform::IDENTITY,
            );
        }
    }
    for sign in [-1., 1.] {
        g.block(
            Art::Flange,
            Vec3::new(sign * (w - 0.034), underside + t * 0.45, 0.),
            Vec3::new(0.09, t * 0.90, l * 2. - 0.035),
            0.009,
        );
    }
    // Eingezogene Lamellentür am vorderen Dachfalz: Laufweg im
    // offenen Zustand vollständig frei, keine versteckte aktive Türe.
    for i in 0..5 {
        let yy = underside + t * (0.11 + i as f32 * 0.185);
        g.block(
            Art::Galvanized,
            Vec3::new(0., yy, -l - 0.018),
            Vec3::new((2. * r + 0.21).min(2. * w - 0.02), t * 0.105, 0.036),
            0.004,
        );
    }
    // Actual raised plaque in the existing rail footprint; printed front
    // replaces the exterior face instead of an epsilon-offset decoration.
    let plaque_x = (w * 0.3).min(1.7);
    let plaque_h = rh * 0.34;
    let plaque_w = (plaque_h * (512. / 96.) + 0.02).min((w * 0.5).clamp(0.9, 2.4));
    let cy = h + rh * 0.73;
    g.marked_block(
        Art::Rubber,
        Vec3::new(plaque_x, cy, l),
        Vec3::new(plaque_w, plaque_h, rt * 0.75),
        0.008,
        Vec3::NEG_Z,
        0,
    );
}

fn bench(g: &mut Geometry, base: &HomeBase) {
    let c = base.workbench_center();
    let (x, z) = (c.x as f32, c.y as f32);
    let s = &base.spec;
    let (h, w, d, bh) = (
        s.deck_height_m as f32,
        s.bench_width_m as f32,
        s.bench_depth_m as f32,
        s.bench_height_m as f32,
    );
    let top = h + bh;
    let rim = (bh * 0.09).min(0.10);
    // Closed outer envelope with a genuine service recess in the right
    // half. The retracting inspection cover remains inside the collision
    // cabinet, never across the player or hangar path.
    shutter::cabinet(g, x, z, h, w, d, bh, rim);
    // Echte aufliegende Arbeitsplatte mit zentraler versenkter Statusfläche.
    let sx = w * 0.35;
    let sz = d * 0.52;
    for (lo, hi) in [
        (
            Vec2::new(x - w * 0.5, z - d * 0.5),
            Vec2::new(x - sx * 0.5, z + d * 0.5),
        ),
        (
            Vec2::new(x + sx * 0.5, z - d * 0.5),
            Vec2::new(x + w * 0.5, z + d * 0.5),
        ),
        (
            Vec2::new(x - sx * 0.5, z - d * 0.5),
            Vec2::new(x + sx * 0.5, z - sz * 0.5),
        ),
        (
            Vec2::new(x - sx * 0.5, z + sz * 0.5),
            Vec2::new(x + sx * 0.5, z + d * 0.5),
        ),
    ] {
        g.prism(
            Art::WorkSurface,
            lo,
            hi,
            |_| top,
            rim,
            0.009,
            Transform::IDENTITY,
        );
    }
    g.block(
        Art::Rubber,
        Vec3::new(x, top - rim * 0.55, z),
        Vec3::new(sx, rim * 0.74, sz),
        0.012,
    );
    let label_depth = (sx * 0.96 / (512. / 96.)).min(sz * 0.44);
    // Solid enamel insert rests on the status plate, inside the top opening.
    // Flat painted label remains at the correct ratio independent of bench size.
    g.marked_block(
        Art::Steel,
        Vec3::new(x, top - rim * 0.15, z + sz * 0.12),
        Vec3::new(sx * 0.96, rim * 0.06, label_depth),
        0.003,
        Vec3::Y,
        1,
    );
    // Sparsame statusfähige Leiste, keine Weltfortschrittsfälschung.
    g.block(
        Art::Status,
        Vec3::new(x, top - rim * 0.18, z - sz * 0.455),
        Vec3::new(sx * 0.60, rim * 0.16, sz * 0.055),
        0.004,
    );
}

#[derive(Clone, Copy)]
struct Lamp {
    pos: Vec3,
    aim: Vec3,
    intensity: f32,
    range: f32,
    cone: f32,
    shadow: bool,
}

fn lamps(g: &mut Geometry, base: &HomeBase) -> Vec<Lamp> {
    let w = base.deck_half_width() as f32;
    let l = base.deck_half_length() as f32;
    let y = (base.roof_top_y() - base.spec.roof_thickness_m) as f32;
    let rh = base.spec.hangar_clear_height_m as f32;
    let mut lights = Vec::new();
    for sign in [-1., 1.] {
        let x = sign * (w * 0.35);
        let z = -l * 0.36;
        // Lichtschiene sitzt bündig am Dach; kein untergebauter Kasten
        // in der freien Kopfhöhe. Mattschwarze Leuchtenfassung ist baulich.
        g.block(
            Art::Rubber,
            Vec3::new(x, y + 0.010, z),
            Vec3::new(0.26, 0.028, l * 0.31),
            0.012,
        );
        g.block(
            Art::Lens,
            Vec3::new(x, y - 0.006, z),
            Vec3::new(0.18, 0.008, l * 0.27),
            0.008,
        );
        lights.push(Lamp {
            pos: Vec3::new(x, y - 0.075, z),
            aim: Vec3::new(-sign * 0.28, -1., -0.27),
            // Bevy interpretiert Lumen als Leistung in alle Richtungen.
            // Die 11klm im ersten GPU-Bild ergaben unter 2,45m Lichtweg
            // kaum 150 lx; breite Arbeitsleuchte als sichtbarer Lichtpool.
            intensity: 250_000. * (rh / 2.45).powi(2),
            range: rh + 3.1,
            cone: 0.82,
            shadow: true,
        });
    }
    let b = base.workbench_center();
    let (x, z) = (b.x as f32, b.y as f32);
    g.block(
        Art::Rubber,
        Vec3::new(x, y + 0.010, z),
        Vec3::new(0.50, 0.028, 0.24),
        0.012,
    );
    g.block(
        Art::Lens,
        Vec3::new(x, y - 0.006, z),
        Vec3::new(0.44, 0.008, 0.17),
        0.01,
    );
    // Kurzer Werkbankspot ohne Schatten, Reichweite kürzer als Deck-Unterseite.
    // Er beleuchtet nur die Werkbank, nicht den darunterliegenden Eisraum.
    lights.push(Lamp {
        pos: Vec3::new(x, y - 0.075, z),
        aim: Vec3::NEG_Y,
        intensity: 65_000.,
        range: (rh - 0.10).max(1.0),
        cone: 0.66,
        shadow: false,
    });
    // E153: recessed under-lip inspection fixture for the actual service
    // cover. A smooth worktop receives the existing overhead task light;
    // this small additional fixture only illuminates the cabinet front,
    // where the first native image showed unreadable printed markings.
    let spec = &base.spec;
    let bh = spec.bench_height_m as f32;
    let bw = spec.bench_width_m as f32;
    let bd = spec.bench_depth_m as f32;
    let lip_y = spec.deck_height_m as f32 + bh - (bh * 0.09).min(0.10) - 0.008;
    let lip_z = z - bd * 0.49;
    let mount_depth = (bd * 0.024).min(0.020);
    g.block(
        Art::Rubber,
        Vec3::new(x, lip_y, lip_z),
        Vec3::new(bw * 0.82, 0.016, mount_depth),
        0.002,
    );
    g.block(
        Art::Lens,
        Vec3::new(x, lip_y - 0.009, lip_z),
        Vec3::new(bw * 0.76, 0.004, mount_depth * 0.80),
        0.001,
    );
    for side in [-1., 1.] {
        lights.push(Lamp {
            pos: Vec3::new(x + side * bw * 0.23, lip_y - 0.020, lip_z),
            aim: Vec3::new(0., -1., 0.12),
            intensity: 5_500. * (bh / 1.10).powi(2),
            range: (bh * 0.80).max(0.38),
            cone: 0.72,
            shadow: false,
        });
    }
    // Zwei sichtbare Uplights an den vorderen tragenden Pfosten.
    // Ihre gerichteten Kegel gehen *oberhalb* des Horizonts in die
    // neuen matten Deckenkassetten, damit kein Licht durch das Deck
    // in den Unterraum gelangt. Keine zusätzlichen Schattenmaps.
    let pw = base.spec.post_width_m as f32;
    let h = base.spec.deck_height_m as f32;
    for center in base.post_centers().into_iter().filter(|c| c.y < 0.) {
        let sign = (center.x as f32).signum();
        let x = center.x as f32 - sign * pw * 0.5;
        let z = center.y as f32;
        let ly = h + rh * 0.51;
        g.block(
            Art::Rubber,
            Vec3::new(x, ly, z),
            Vec3::new(0.06, 0.19, pw * 0.86),
            0.015,
        );
        g.block(
            Art::Lens,
            Vec3::new(x - sign * 0.035, ly + 0.052, z),
            Vec3::new(0.016, 0.08, pw * 0.69),
            0.006,
        );
        lights.push(Lamp {
            pos: Vec3::new(x - sign * 0.075, ly + 0.065, z),
            aim: Vec3::new(-sign * 0.70, 0.96, 0.13),
            intensity: 110_000. * (rh / 2.45).powi(2),
            range: rh + 2.0,
            cone: 0.54,
            shadow: false,
        });
    }
    lights
}

fn geometry(base: &HomeBase) -> (Geometry, Vec<Lamp>) {
    let mut g = Geometry::default();
    decking(&mut g, base);
    structure(&mut g, base);
    bench(&mut g, base);
    let lights = lamps(&mut g, base);
    (g, lights)
}

#[derive(Resource)]
struct Materials(BTreeMap<Art, Handle<StandardMaterial>>);
fn setup(
    mut commands: Commands,
    mut mats: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    commands.insert_resource(Materials(
        ART.into_iter()
            .map(|m| (m, mats.add(material(m, &server))))
            .collect(),
    ));
}

#[derive(Component)]
struct StationVisual {
    radius: f64,
    spec: HomeBaseSettings,
}

/// Puffert lokale Geometrie, unabhängig vom absoluten Stationsanker.
/// Ein Menü→Solo-Wechsel mit gleichbleibenden Maßen erzeugt kein zweites
/// Meshpaket und keinen Fortschritt. Rejoin/Load platziert die vorhandene
/// Instanz am autoritativen Ort; bei Maßwechsel werden alte Meshes gelöst.
fn sync_station(
    mut commands: Commands,
    state: Res<State<GameState>>,
    base: Option<Res<HomeBase>>,
    grid: Option<Res<PlanetGrid>>,
    values: Res<Balancing>,
    origin: Res<WorldOrigin>,
    art: Res<Materials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut stations: Query<(
        Entity,
        &StationVisual,
        &mut AbsolutePosition,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let Some(grid) = grid else {
        return;
    };
    let preview;
    let desired = if *state.get() == GameState::Menu {
        preview = preview_base(&grid, &values.homebase);
        &preview
    } else {
        let Some(base) = base.as_deref() else {
            return;
        };
        base
    };
    let mut have = false;
    for (entity, visual, mut absolute, mut tr, mut visible) in &mut stations {
        if !desired.initialized || !desired.enabled {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        if visual.radius != desired.radius_m || visual.spec != desired.spec {
            commands.entity(entity).despawn();
        } else if !have {
            if absolute.0 != desired.origin() {
                absolute.0 = desired.origin();
            }
            let rotation = desired.rotation();
            let translation = render_translation(desired.origin(), origin.0);
            if tr.rotation != rotation {
                tr.rotation = rotation;
            }
            if tr.translation != translation {
                tr.translation = translation;
            }
            visible.set_if_neq(Visibility::Inherited);
            have = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if have || !desired.enabled || !desired.initialized {
        return;
    }
    let (geo, lights) = geometry(desired);
    let root = commands
        .spawn((
            Name::new("Homebase / Hangar"),
            StationVisual {
                radius: desired.radius_m,
                spec: desired.spec.clone(),
            },
            AbsolutePosition(desired.origin()),
            Transform::from_translation(render_translation(desired.origin(), origin.0))
                .with_rotation(desired.rotation()),
            Visibility::Inherited,
        ))
        .id();
    for (kind, batch) in geo.0 {
        if batch.indices.is_empty() {
            continue;
        }
        let mut draw = commands.spawn((
            Name::new(format!("Hangar / {kind:?}")),
            Mesh3d(meshes.add(batch.mesh())),
            MeshMaterial3d(art.0[&kind].clone()),
            Transform::IDENTITY,
            ChildOf(root),
        ));
        // E154: the exterior roof top is already a distinct planar batch.
        // Do not infer this marker from shared material or inherited ancestry:
        // the cached station visual is reused for menu and real gameplay.
        if kind == Art::RoofExterior {
            draw.insert(crate::models::wear::WearStationRoof);
        }
    }
    shutter::attach(&mut commands, root, desired, &art, &mut meshes);
    for lamp in lights {
        // Die zwei gerichteten, schattenwerfenden Arbeitsleuchten bleiben
        // im A/B-Aus-Schalter mit gleichem Licht, lediglich ohne Shadowmaps.
        commands.spawn((
            Name::new("Homebase / Warmes Arbeitslicht"),
            daylight::StationLamp::new(lamp.intensity),
            SpotLight {
                color: palette::WARM_LIGHT,
                intensity: lamp.intensity,
                range: lamp.range,
                radius: 0.14,
                shadow_maps_enabled: lamp.shadow && palette::review_effects_enabled(),
                inner_angle: lamp.cone * 0.52,
                outer_angle: lamp.cone,
                ..default()
            },
            Transform::from_translation(lamp.pos).looking_to(lamp.aim, Vec3::Z),
            ChildOf(root),
        ));
    }
}

// E129/E130: only actual approved GLB modules are ever staged. Nothing is
// constructed here from cubes, and the unchanged E81 base remains visible.
mod expansion_import {
    use super::*;
    use crate::{
        game::{
            base_hangar::{BerthId, HangarMeasurement, HangarPlan, HangarState},
            home_base::{StationCollision, StationShape},
            station_runtime::{self as runtime, AssetGate, StationAssets},
        },
        models::{
            base_workshop::{
                InstalledWorkshopMeasurement, LocalBounds, StationStage, WorkshopPlan,
                WorkshopState, WorkshopZone,
            },
            registry::{ModelReady, ModelSlot},
        },
        session::{FrozenCampaignProfile, SnapshotEpoch},
    };
    use bevy::{
        gltf::GltfAssetLabel,
        math::Affine3A,
        mesh::VertexAttributeValues,
        world_serialization::{WorldAsset, WorldAssetRoot},
    };
    use std::collections::{BTreeMap, BTreeSet};
    const TOL: f64 = 0.02;
    #[derive(Component, Clone, Copy)]
    struct ModuleVisual {
        workshop: bool,
        path: &'static str,
        epoch: u64,
        checked: Option<Entity>,
        stamp: FileStamp,
        invalidated: bool,
    }
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FileStamp {
        len: u64,
        modified: std::time::SystemTime,
    }
    fn file_stamp(path: &str) -> Option<FileStamp> {
        let m = std::fs::symlink_metadata(std::path::Path::new("assets").join(path)).ok()?;
        if !m.is_file() {
            return None;
        }
        Some(FileStamp {
            len: m.len(),
            modified: m.modified().ok()?,
        })
    }
    fn nodes(world: &World, root: Entity) -> Vec<Entity> {
        let mut todo = vec![root];
        let mut out = Vec::new();
        while let Some(e) = todo.pop() {
            if out.len() > 10_000 {
                break;
            }
            out.push(e);
            if let Some(c) = world.get::<Children>(e) {
                todo.extend(c.into_iter().copied());
            }
        }
        out
    }
    /// Refuse a bounded traversal rather than silently truncating duplicate
    /// nodes/geometry beyond the existing scene budget.
    fn validate_tree(world: &World, root: Entity) -> Result<(), String> {
        let mut todo = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(e) = todo.pop() {
            if seen.len() >= 10_000 || !seen.insert(e) || world.get_entity(e).is_err() {
                return Err("E129/E130 invalid or oversized imported hierarchy".into());
            }
            if let Some(children) = world.get::<Children>(e) {
                todo.extend(children.into_iter().copied());
            }
        }
        Ok(())
    }
    fn named(world: &World, import: Entity, name: &str) -> Result<Entity, String> {
        let all: Vec<_> = nodes(world, import)
            .into_iter()
            .filter(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == name))
            .collect();
        if all.len() != 1 {
            Err(format!("eindeutiger GLB-Knoten {name} fehlt"))
        } else {
            Ok(all[0])
        }
    }
    fn relative(world: &World, root: Entity, mut node: Entity) -> Option<Affine3A> {
        let mut a = Affine3A::IDENTITY;
        for _ in 0..24 {
            if node == root {
                return a.to_cols_array().iter().all(|v| v.is_finite()).then_some(a);
            }
            let t = world.get::<Transform>(node)?;
            if !t.translation.is_finite() || !t.rotation.is_finite() || !t.scale.is_finite() {
                return None;
            }
            a = t.compute_affine() * a;
            node = world.get::<ChildOf>(node)?.parent();
        }
        None
    }
    fn anchor(world: &World, root: Entity, import: Entity, name: &str) -> Result<DVec3, String> {
        let e = named(world, import, name)?;
        relative(world, root, e)
            .map(|a| a.transform_point3(Vec3::ZERO).as_dvec3())
            .ok_or_else(|| format!("{name} ungültige lokale Transformkette"))
    }
    fn measured_anchors(
        world: &World,
        root: Entity,
        import: Entity,
        want: &BTreeMap<String, DVec3>,
    ) -> Result<BTreeMap<String, DVec3>, String> {
        let mut actual = BTreeMap::new();
        for (name, p) in want {
            let q = anchor(world, root, import, name)?;
            if !q.is_finite() || q.distance(*p) > TOL {
                return Err(format!("{name} Abweichung {}m", q.distance(*p)));
            }
            actual.insert(name.clone(), q);
        }
        Ok(actual)
    }
    fn verify_bounds(
        world: &World,
        root: Entity,
        import: Entity,
        name: &str,
        want: LocalBounds,
    ) -> Result<(), String> {
        let a = anchor(world, root, import, &format!("{name}_Min"))?;
        let b = anchor(world, root, import, &format!("{name}_Max"))?;
        if !a.is_finite()
            || !b.is_finite()
            || !want.min.is_finite()
            || !want.max.is_finite()
            || a.cmpgt(b).any()
            || a.distance(want.min) > TOL
            || b.distance(want.max) > TOL
        {
            return Err(format!("{name} tatsächliche Grenzen weichen ab"));
        }
        Ok(())
    }
    fn mesh_vertices(world: &World, root: Entity, e: Entity) -> Option<(Vec<DVec3>, Vec<usize>)> {
        let handle = world.get::<Mesh3d>(e)?;
        let meshes = world.get_resource::<Assets<Mesh>>()?;
        let mesh = meshes.get(&handle.0)?;
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
            return None;
        };
        let a = relative(world, root, e)?;
        if p.is_empty() {
            return None;
        }
        let vertices: Vec<_> = p
            .iter()
            .map(|p| a.transform_point3(Vec3::from_array(*p)).as_dvec3())
            .collect();
        let idx = mesh
            .indices()
            .map_or_else(|| (0..p.len()).collect::<Vec<_>>(), |i| i.iter().collect());
        if vertices.iter().any(|v| !v.is_finite())
            || idx.len() < 3
            || idx.len() % 3 != 0
            || idx.iter().any(|i| *i >= vertices.len())
        {
            return None;
        }
        if !idx.chunks_exact(3).any(|i| {
            (vertices[i[1]] - vertices[i[0]])
                .cross(vertices[i[2]] - vertices[i[0]])
                .length_squared()
                > 1e-14
        }) {
            return None;
        }
        Some((vertices, idx))
    }
    /// Candidate root stays intentionally hidden prior to paid approval; an
    /// authored hidden ancestor INSIDE it must not count as real visible art.
    fn visible_inside(world: &World, import: Entity, mut e: Entity) -> bool {
        for _ in 0..24 {
            if e == import {
                return true;
            }
            if world.get::<Visibility>(e) == Some(&Visibility::Hidden) {
                return false;
            }
            let Some(p) = world.get::<ChildOf>(e) else {
                return false;
            };
            e = p.parent();
        }
        false
    }
    fn loaded_material(world: &World, e: Entity) -> bool {
        world
            .get::<MeshMaterial3d<StandardMaterial>>(e)
            .is_some_and(|m| {
                world
                    .get_resource::<Assets<StandardMaterial>>()
                    .is_some_and(|a| a.get(&m.0).is_some())
            })
    }
    fn subtree_bounds(
        world: &World,
        root: Entity,
        import: Entity,
        node: Entity,
    ) -> Option<LocalBounds> {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        let mut present = false;
        for e in nodes(world, node) {
            if world.get::<Mesh3d>(e).is_some() && visible_inside(world, import, e) {
                // Hidden authoring helpers cannot count as visible moving
                // geometry. Every visible part must actually be loaded.
                let (v, _) = mesh_vertices(world, root, e)?;
                if !loaded_material(world, e) {
                    return None;
                }
                for p in v {
                    if !p.is_finite() {
                        return None;
                    }
                    min = min.min(p);
                    max = max.max(p);
                    present = true;
                }
            }
        }
        present.then_some(LocalBounds { min, max })
    }
    /// Real collider mesh must be closed, have all eight contractual corner
    /// witnesses incl. sloping ramp faces, and actual enclosed solid volume.
    /// Safety envelopes (parking/sweep rooms) are deliberately not colliders.
    fn measured_collision(
        world: &World,
        root: Entity,
        import: Entity,
        shape: &StationShape,
    ) -> Result<Entity, String> {
        let e = named(world, import, &shape.collider)?;
        let b = shape.bounds;
        let mut corners = Vec::new();
        for x in [b.min.x, b.max.x] {
            for z in [b.min.z, b.max.z] {
                for y in [shape.bottom(z), shape.top(z)] {
                    corners.push(DVec3::new(x, y, z));
                }
            }
        }
        let mut seen = [false; 8];
        let mut edges: BTreeMap<([i64; 3], [i64; 3]), u32> = BTreeMap::new();
        let mut volume = 0.;
        let mut faces = 0usize;
        let origin = (b.min + b.max) * 0.5;
        let key = |p: DVec3| (p * 1000.).round().as_i64vec3().to_array();
        for n in nodes(world, e) {
            if world.get::<Mesh3d>(n).is_none() {
                continue;
            }
            let (v, idx) = mesh_vertices(world, root, n)
                .ok_or_else(|| format!("{} keine geladenen Meshvertices", shape.collider))?;
            if idx.len() % 3 != 0 || v.len() > 50_000 || idx.len() > 150_000 {
                return Err(format!("{} ungültige Colliderindices", shape.collider));
            }
            for p in &v {
                if !p.is_finite()
                    || p.x < b.min.x - TOL
                    || p.x > b.max.x + TOL
                    || p.z < b.min.z - TOL
                    || p.z > b.max.z + TOL
                    || p.y < shape.bottom(p.z) - TOL
                    || p.y > shape.top(p.z) + TOL
                {
                    return Err(format!(
                        "{} reicht über gemessene Geometrie hinaus",
                        shape.collider
                    ));
                }
                for (i, c) in corners.iter().enumerate() {
                    if p.distance(*c) < TOL {
                        seen[i] = true;
                    }
                }
            }
            for row in idx.chunks_exact(3) {
                let (Some(a), Some(b), Some(c)) = (v.get(row[0]), v.get(row[1]), v.get(row[2]))
                else {
                    return Err("Stationscollider ungültiger Index".into());
                };
                let ks = [key(*a), key(*b), key(*c)];
                if ks[0] == ks[1] || ks[1] == ks[2] || ks[2] == ks[0] {
                    return Err(format!("{} Nullfläche", shape.collider));
                }
                for (u, v) in [(ks[0], ks[1]), (ks[1], ks[2]), (ks[2], ks[0])] {
                    *edges.entry((u.min(v), u.max(v))).or_default() += 1;
                }
                volume += (*a - origin).dot((*b - origin).cross(*c - origin)) / 6.;
                faces += 1;
            }
        }
        let thickness =
            shape.top((b.min.z + b.max.z) * 0.5) - shape.bottom((b.min.z + b.max.z) * 0.5);
        let expected = (b.max.x - b.min.x) * (b.max.z - b.min.z) * thickness;
        if faces < 12
            || !seen.into_iter().all(|v| v)
            || edges.values().any(|count| *count != 2)
            || expected <= 0.
            || (volume.abs() - expected).abs() > expected * 0.03 + 0.001
        {
            return Err(format!(
                "{} nicht geschlossener tatsächlicher Colliderkörper",
                shape.collider
            ));
        }
        Ok(e)
    }
    fn overlaps(a: LocalBounds, b: LocalBounds) -> bool {
        a.min.x < b.max.x - TOL
            && a.max.x > b.min.x + TOL
            && a.min.z < b.max.z - TOL
            && a.max.z > b.min.z + TOL
            && a.min.y < b.max.y - TOL
            && a.max.y > b.min.y + TOL
    }
    fn real_visible_art(
        world: &World,
        root: Entity,
        import: Entity,
        colliders: &[Entity],
        top: f64,
    ) -> bool {
        let hidden: BTreeSet<_> = colliders.iter().flat_map(|id| nodes(world, *id)).collect();
        let mut count = 0;
        let mut y = f64::NEG_INFINITY;
        for e in nodes(world, import) {
            if !hidden.contains(&e)
                && visible_inside(world, import, e)
                && world.get::<Mesh3d>(e).is_some()
            {
                if !loaded_material(world, e) {
                    return false;
                }
                let Some((p, _)) = mesh_vertices(world, root, e) else {
                    return false;
                };
                count += 1;
                y = y.max(p.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max));
            }
        }
        count >= 3 && y >= top - TOL
    }
    fn workshop(
        world: &World,
        root: Entity,
        import: Entity,
        p: &WorkshopPlan,
    ) -> Result<(InstalledWorkshopMeasurement, Vec<Entity>), String> {
        let anchors = measured_anchors(world, root, import, &p.anchors)?;
        for zone in &p.zones {
            verify_bounds(
                world,
                root,
                import,
                &format!("Zone_{:?}", zone.kind),
                zone.bounds,
            )?;
        }
        let contract = StationCollision::workshop(p);
        let colliders = contract
            .shapes
            .iter()
            .map(|s| measured_collision(world, root, import, s))
            .collect::<Result<Vec<_>, _>>()?;
        // Both actual moving assemblies must exist and start in a physically
        // clear, flush/open state. No synthetic pose or guessed door opening.
        let lift = named(world, import, "Joint_Lift")?;
        let door = named(world, import, "Joint_GarageDoor")?;
        let lift = subtree_bounds(world, root, import, lift)
            .ok_or("Joint_Lift ohne vollständige sichtbare reale Meshes")?;
        let door = subtree_bounds(world, root, import, door)
            .ok_or("Joint_GarageDoor ohne vollständige sichtbare reale Meshes")?;
        let zone = p
            .zones
            .iter()
            .find(|z| z.kind == WorkshopZone::DoorTravel)
            .ok_or("Türvertrag fehlt")?;
        let travel = p
            .zones
            .iter()
            .find(|z| z.kind == WorkshopZone::LiftTravel)
            .ok_or("Liftvertrag fehlt")?;
        if overlaps(door, zone.bounds)
            || !overlaps(lift, travel.bounds)
            || lift.max.y > p.deck.max.y + TOL
            || !real_visible_art(world, root, import, &colliders, p.roof_y)
        {
            return Err(
                "reale Tür, bündige Lift-Ruhestellung oder tragende Sichtgeometrie fehlt".into(),
            );
        }
        Ok((
            InstalledWorkshopMeasurement {
                model_asset: runtime::workshop_path(p).into(),
                anchors,
                zones: p.zones.clone(),
            },
            colliders,
        ))
    }
    fn hangar(
        world: &World,
        root: Entity,
        import: Entity,
        p: &HangarPlan,
    ) -> Result<(HangarMeasurement, Vec<Entity>, BTreeSet<BerthId>), String> {
        let anchors = measured_anchors(world, root, import, &p.anchors)?;
        verify_bounds(world, root, import, "Zone_Roof", p.roof)?;
        let mut open = BTreeSet::new();
        for (id, b) in &p.bays {
            let k = format!("Bay_{id:?}");
            verify_bounds(world, root, import, &format!("{k}_Corridor"), b.corridor)?;
            verify_bounds(world, root, import, &format!("{k}_Berth"), b.berth)?;
            if let Some(sweep) = b.door_sweep {
                verify_bounds(world, root, import, &format!("{k}_DoorSweep"), sweep)?;
                let node = named(world, import, &format!("Joint_Door_{id:?}"))?;
                let leaf = subtree_bounds(world, root, import, node)
                    .ok_or("physischer sichtbarer Türflügel fehlt")?;
                if overlaps(leaf, sweep) {
                    return Err(format!(
                        "echter Türflügel {id:?} ist nicht aus dem Fahrweg geöffnet"
                    ));
                }
                open.insert(*id);
            }
        }
        let colliders = StationCollision::hangar(p)
            .shapes
            .iter()
            .map(|s| measured_collision(world, root, import, s))
            .collect::<Result<Vec<_>, _>>()?;
        if !real_visible_art(world, root, import, &colliders, p.roof.max.y) {
            return Err("Hangar: native sichtbare Tragstruktur fehlt".into());
        }
        Ok((
            HangarMeasurement {
                asset: runtime::hangar_path(p).into(),
                anchors,
                bays: p.bays.clone(),
                roof: p.roof,
            },
            colliders,
            open,
        ))
    }
    fn active_import(world: &World, root: Entity, path: &str) -> Result<Option<Entity>, String> {
        if !world.get::<ModelSlot>(root).is_some_and(|s| s.path == path) {
            return Err("E129/E130 unexpected station ModelSlot".into());
        }
        if world.get::<ModelReady>(root).is_none() {
            return Ok(None);
        }
        let mut matches = world
            .get::<Children>(root)
            .into_iter()
            .flat_map(|c| c.into_iter().copied())
            .filter(|e| {
                world.get::<WorldAssetRoot>(*e).is_some()
                    && world.get::<Visibility>(*e) != Some(&Visibility::Hidden)
            });
        let Some(first) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Err("E129/E130 ambiguous active station import".into());
        }
        let handle = &world.get::<WorldAssetRoot>(first).unwrap().0;
        let server = world
            .get_resource::<AssetServer>()
            .ok_or("E129/E130 missing actual AssetServer")?;
        if server.get_path(handle.id()).as_ref()
            != Some(&GltfAssetLabel::Scene(0).from_asset(path.to_owned()))
        {
            return Err("E129/E130 station is not exact authored GLB Scene(0)".into());
        }
        if !server.is_loaded_with_dependencies(handle.id())
            || !world
                .get_resource::<Assets<WorldAsset>>()
                .is_some_and(|w| w.get(handle).is_some())
        {
            return Ok(None);
        }
        Ok(Some(first))
    }
    fn hide_and_clear(world: &mut World, entity: Option<Entity>, workshop: bool, gate: AssetGate) {
        if let Some(e) = entity {
            if let Some(mut visibility) = world.get_mut::<Visibility>(e) {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
        let mut art = world.resource_mut::<StationAssets>();
        if workshop {
            art.clear_workshop(gate);
        } else {
            art.clear_hangar(gate);
        }
    }
    pub(super) fn sync_modules(world: &mut World) {
        if !world.contains_resource::<StationAssets>() {
            return;
        }
        let epoch = world.get_resource::<SnapshotEpoch>().map_or(0, |e| e.0);
        if world.resource::<StationAssets>().epoch != epoch {
            world.resource_mut::<StationAssets>().reset(epoch);
            world.remove_resource::<crate::vehicles::upgrade_runtime::GarageProof>();
        }
        let playing = world
            .get_resource::<State<GameState>>()
            .is_some_and(|s| *s.get() == GameState::Playing)
            && world.contains_resource::<FrozenCampaignProfile>();
        let base = world
            .get_resource::<HomeBase>()
            .cloned()
            .filter(|b| playing && b.initialized && b.enabled);
        let w = world.get_resource::<WorkshopState>().cloned();
        let h = world.get_resource::<HangarState>().cloned();
        let mut desired = Vec::new();
        if let (Some(_), Some(w)) = (&base, &w) {
            desired.push((
                true,
                runtime::workshop_path(w.plan()),
                w.stage() >= StationStage::Workshop,
            ));
            if let Some(h) = &h {
                desired.push((
                    false,
                    runtime::hangar_path(h.plan()),
                    h.stage(w) >= StationStage::Hangar,
                ));
            }
        }
        let existing: Vec<_> = {
            let mut q = world.query::<(Entity, &ModuleVisual)>();
            q.iter(world).map(|(e, m)| (e, *m)).collect()
        };
        for (e, m) in existing.iter().copied() {
            if !desired
                .iter()
                .any(|(is_w, path, _)| *is_w == m.workshop && *path == m.path && m.epoch == epoch)
            {
                let _ = world.despawn(e);
            }
        }
        for is_w in [true, false] {
            let Some((_, path, paid)) = desired.iter().find(|v| v.0 == is_w).copied() else {
                let mut a = world.resource_mut::<StationAssets>();
                if is_w {
                    a.clear_workshop(AssetGate::Missing)
                } else {
                    a.clear_hangar(AssetGate::Missing)
                };
                continue;
            };
            let existing_entity = existing
                .iter()
                .find(|(e, m)| m.path == path && m.epoch == epoch && world.get_entity(*e).is_ok())
                .map(|(e, _)| *e);
            let Some(stamp) = file_stamp(path) else {
                if let Some(e) = existing_entity {
                    world.get_mut::<ModuleVisual>(e).unwrap().invalidated = true;
                }
                hide_and_clear(world, existing_entity, is_w, AssetGate::Missing);
                continue;
            };
            let base = base.as_ref().unwrap();
            let origin = world.resource::<WorldOrigin>().0;
            let entity = existing_entity.unwrap_or_else(|| {
                world
                    .spawn((
                        ModuleVisual {
                            workshop: is_w,
                            path,
                            epoch,
                            checked: None,
                            stamp,
                            invalidated: false,
                        },
                        ModelSlot::new(
                            if is_w {
                                "station_workshop"
                            } else {
                                "station_hangar"
                            },
                            path,
                        ),
                        AbsolutePosition(base.origin()),
                        Transform::from_translation(render_translation(base.origin(), origin))
                            .with_rotation(base.rotation()),
                        Visibility::Hidden,
                        DespawnOnExit(GameState::Playing),
                    ))
                    .id()
            });
            // Never confer paid visibility on a cached scene after the local
            // model changed during/after its import. A fresh world/asset
            // binding + exact approved original must be verified again.
            let module = world.get::<ModuleVisual>(entity).unwrap();
            if module.invalidated || module.stamp != stamp {
                if !module.invalidated {
                    warn!("Station {path}: original changed after binding; restart asset review");
                }
                world.get_mut::<ModuleVisual>(entity).unwrap().invalidated = true;
                hide_and_clear(world, Some(entity), is_w, AssetGate::Invalid);
                continue;
            }
            let import = match active_import(world, entity, path) {
                Ok(Some(import)) => import,
                Ok(None) => {
                    world.get_mut::<ModuleVisual>(entity).unwrap().checked = None;
                    hide_and_clear(world, Some(entity), is_w, AssetGate::Loading);
                    continue;
                }
                Err(error) => {
                    if !world.get::<ModuleVisual>(entity).unwrap().invalidated {
                        warn!("Station {path}: {error}");
                    }
                    world.get_mut::<ModuleVisual>(entity).unwrap().invalidated = true;
                    hide_and_clear(world, Some(entity), is_w, AssetGate::Invalid);
                    continue;
                }
            };
            let already = world.get::<ModuleVisual>(entity).and_then(|m| m.checked) == Some(import);
            if !already {
                let result = validate_tree(world,import).and_then(|_|if is_w {
                    workshop(world, entity, import, w.as_ref().unwrap().plan()).and_then(
                        |(measurement, colliders)| {
                            runtime::verify_approved_path(path).map_err(|e|format!("structural workshop checks pass; native identity not approved: {e}"))?;
                            world
                                .resource_mut::<StationAssets>()
                                .set_workshop(w.as_ref().unwrap().plan(), measurement)?;
                            Ok(colliders)
                        },
                    )
                } else {
                    hangar(world, entity, import, h.as_ref().unwrap().plan()).and_then(
                        |(measurement, colliders, doors)| {
                            runtime::verify_approved_path(path).map_err(|e|format!("structural hangar checks pass; native identity not approved: {e}"))?;
                            world.resource_mut::<StationAssets>().set_hangar(
                                h.as_ref().unwrap().plan(),
                                measurement,
                                doors,
                            )?;
                            Ok(colliders)
                        },
                    )
                });
                match result {
                    Ok(colliders) => {
                        for id in colliders {
                            world.entity_mut(id).insert(Visibility::Hidden);
                        }
                    }
                    Err(error) => {
                        warn!("Station {path}: {error}");
                        let mut a = world.resource_mut::<StationAssets>();
                        if is_w {
                            a.clear_workshop(AssetGate::Invalid)
                        } else {
                            a.clear_hangar(AssetGate::Invalid)
                        };
                    }
                }
                world.get_mut::<ModuleVisual>(entity).unwrap().checked = Some(import);
            }
            let art = world.resource::<StationAssets>();
            let valid = if is_w {
                art.workshop_gate == AssetGate::Verified
            } else {
                art.hangar_gate == AssetGate::Verified
            };
            world
                .get_mut::<Visibility>(entity)
                .unwrap()
                .set_if_neq(if paid && valid {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
        }
        // Exact E132/E133 service proof from the real installed local mesh and
        // paid workshop. Vehicle identity/parked/actor checks stay with its
        // existing authoritative garage adapter; no duplicative new garage.
        let proof = if let Some(w) = &w
            && w.stage() >= StationStage::Workshop
            && world
                .get_resource::<runtime::StationDriveIntegration>()
                .is_some_and(|r| r.workshop(epoch, w.plan()))
        {
            world
                .resource::<StationAssets>()
                .workshop
                .as_ref()
                .and_then(|(m, _)| {
                    crate::vehicles::upgrade_runtime::GarageProof::from_measurement(
                        epoch,
                        w.plan(),
                        m,
                    )
                    .ok()
                })
        } else {
            None
        };
        if let Some(proof) = proof {
            if !world.contains_resource::<crate::vehicles::upgrade_runtime::GarageProof>() {
                world.insert_resource(proof);
            }
        } else {
            world.remove_resource::<crate::vehicles::upgrade_runtime::GarageProof>();
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn e129_e130_import_measures_finite_actual_meshes_and_rejects_hidden_or_unloaded_art() {
            let mut world = World::new();
            world.insert_resource(Assets::<Mesh>::default());
            world.insert_resource(Assets::<StandardMaterial>::default());
            let mesh = world
                .resource_mut::<Assets<Mesh>>()
                .add(Cuboid::new(1., 1., 1.));
            let mat = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial::default());
            let root = world.spawn((Transform::IDENTITY, Visibility::Hidden)).id();
            let import = world
                .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(root)))
                .id();
            let door = world
                .spawn((
                    Name::new("Joint_GarageDoor"),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(import),
                ))
                .id();
            for x in [-1., 0., 1.] {
                world.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_xyz(x, 1., 0.),
                    Visibility::Inherited,
                    ChildOf(door),
                ));
            }
            assert!(validate_tree(&world, import).is_ok());
            let b = subtree_bounds(&world, root, import, door).unwrap();
            assert_eq!(b.min, DVec3::new(-1.5, 0.5, -0.5));
            assert_eq!(b.max, DVec3::new(1.5, 1.5, 0.5));
            assert!(real_visible_art(&world, root, import, &[], 1.5));
            world.entity_mut(door).insert(Visibility::Hidden);
            assert!(subtree_bounds(&world, root, import, door).is_none());
            assert!(!real_visible_art(&world, root, import, &[], 1.5));
            world.entity_mut(door).insert(Visibility::Inherited);
            let broken = world
                .spawn((
                    Mesh3d(Handle::default()),
                    MeshMaterial3d(mat.clone()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(door),
                ))
                .id();
            assert!(subtree_bounds(&world, root, import, door).is_none());
            assert!(!real_visible_art(&world, root, import, &[], 1.5));
            // An explicitly hidden authoring helper is never counted but
            // does not prevent real visible geometry from being measured.
            world.entity_mut(broken).insert(Visibility::Hidden);
            assert!(subtree_bounds(&world, root, import, door).is_some());
            assert!(real_visible_art(&world, root, import, &[], 1.5));
            world
                .resource_mut::<Assets<StandardMaterial>>()
                .remove(mat.id());
            assert!(subtree_bounds(&world, root, import, door).is_none());
            assert!(!real_visible_art(&world, root, import, &[], 1.5));
        }
        #[test]
        fn e129_e130_import_rejects_nan_bounds_duplicate_anchor_and_unbound_scene() {
            let mut world = World::new();
            let path = runtime::WORKSHOP_RIGHT;
            let root = world
                .spawn((
                    ModelSlot::new("station_workshop", path),
                    Transform::IDENTITY,
                    Visibility::Hidden,
                ))
                .id();
            let import = world
                .spawn((
                    WorldAssetRoot(Handle::default()),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id();
            let lo = world
                .spawn((
                    Name::new("Zone_Min"),
                    Transform::from_xyz(-1., 0., -1.),
                    ChildOf(import),
                ))
                .id();
            world.spawn((
                Name::new("Zone_Max"),
                Transform::from_xyz(1., 1., 1.),
                ChildOf(import),
            ));
            let want = LocalBounds {
                min: DVec3::new(-1., 0., -1.),
                max: DVec3::ONE,
            };
            assert!(verify_bounds(&world, root, import, "Zone", want).is_ok());
            world.get_mut::<Transform>(lo).unwrap().translation.x = f32::NAN;
            assert!(verify_bounds(&world, root, import, "Zone", want).is_err());
            world.get_mut::<Transform>(lo).unwrap().translation.x = -1.;
            world.spawn((
                Name::new("Zone_Min"),
                Transform::from_xyz(-1., 0., -1.),
                ChildOf(import),
            ));
            assert!(verify_bounds(&world, root, import, "Zone", want).is_err());
            assert_eq!(active_import(&world, root, path).unwrap(), None);
            world.entity_mut(root).insert(ModelReady);
            assert!(
                active_import(&world, root, path).is_err(),
                "an imported-looking child is not an AssetServer-verified scene"
            );
            assert!(runtime::verify_approved_path(path).is_err());
            assert!(runtime::verify_approved_path("models/home_base/home-sign.png").is_err());
        }
    }
}
pub struct HomeBaseModelsPlugin;
impl Plugin for HomeBaseModelsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup).add_systems(
            Update,
            (sync_station, shutter::animate, expansion_import::sync_modules).chain(),
        ).add_plugins(daylight::StationDaylightPlugin);
        review::install(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn station_mesh_closed_faces_finite_and_collision_dimensions() {
        for radius in [1000., 2000.] {
            let grid = PlanetGrid::new(radius, 20_000.);
            let base = preview_base(&grid, &Default::default());
            assert!(base.enabled);
            let (g, lamps) = geometry(&base);
            assert!(g.0.len() <= ART.len());
            assert!(g.0.values().map(|m| m.indices.len() / 3).sum::<usize>() < 110_000);
            for b in g.0.values() {
                assert_eq!(b.p.len(), b.n.len());
                assert_eq!(b.p.len(), b.uv.len());
                assert_eq!(b.p.len(), b.tan.len());
                assert!(b.p.iter().flatten().all(|v| v.is_finite()));
                assert!(
                    b.n.iter()
                        .all(|n| (Vec3::from_array(*n).length() - 1.).abs() < 1e-4)
                );
                assert!(b.indices.iter().all(|i| (*i as usize) < b.p.len()));
            }
            assert_eq!(lamps.iter().filter(|l| l.shadow).count(), 2);
            let uplights: Vec<_> = lamps.iter().filter(|l| l.aim.y > 0.).collect();
            assert_eq!(uplights.len(), 2);
            assert!(
                uplights
                    .iter()
                    .all(|l| l.aim.normalize().angle_between(Vec3::Y) + l.cone
                        < std::f32::consts::FRAC_PI_2)
            );
            let h = base.spec.deck_height_m;
            let front = base.ramp_front_z();
            let top = |z: f64| {
                base.ramp_toe_y()
                    + (h - base.ramp_toe_y()) * (z - front) / (-base.deck_half_length() - front)
            };
            for z in [
                front + 0.1,
                front + 1.,
                front + 5.,
                -base.deck_half_length(),
            ] {
                let pos = base.point(DVec3::new(0., top(z), z));
                let up = pos.normalize();
                let expected = (pos.length() - radius).max(0.);
                let actual = base.support_floor(up, up, expected + 0.04);
                assert!(
                    (actual - expected).abs() < 1e-7,
                    "ramp collision {actual} != {expected}"
                );
            }
            let (eye, target, up) = menu_view(&base);
            assert!((eye - target).length() > 10.);
            assert!(up.is_normalized());
        }
    }

    #[test]
    fn station_frost_class_is_actual_roof_only() {
        for radius in [1000., 2000.] {
            let grid = PlanetGrid::new(radius, 20_000.);
            let base = preview_base(&grid, &Default::default());
            let (g, _) = geometry(&base);
            let roof = &g.0[&Art::RoofExterior];
            let edges = &g.0[&Art::Roof];
            let ceiling = &g.0[&Art::Ceiling];
            assert!(!roof.indices.is_empty());
            assert!(roof.n.iter().all(|n| n[1] > 0.999));
            assert!(edges.n.iter().any(|n| n[1] < -0.999));
            assert!(edges.n.iter().all(|n| n[1] < 0.95));
            let roof_y = base.roof_top_y() as f32;
            assert!(roof.p.iter().all(|p| (p[1] - roof_y).abs() < 1e-4));
            let lowest_roof = roof.p.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
            let highest_ceiling = ceiling
                .p
                .iter()
                .map(|p| p[1])
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(lowest_roof > highest_ceiling);
            assert!(ceiling.n.iter().any(|n| n[1] < -0.999));
        }
    }

    #[test]
    fn preview_tiny_world_is_disabled_and_no_saved_state_mutation() {
        let grid = PlanetGrid::new(5., 10.);
        let base = preview_base(&grid, &Default::default());
        assert!(base.initialized && !base.enabled);
    }
}
