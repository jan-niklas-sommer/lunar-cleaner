//! Kugelraster des Planeten: geodätisches Goldberg-Raster aus Sechsecken und zwölf Fünfecken.
//!
//! Ein Feld ist die Voronoi-Zelle seines Zentrums auf der Einheitskugel. Gerechnet wird nur mit
//! Grundrechenarten und Wurzeln. Beides ist nach IEEE 754 exakt festgelegt, `sin` oder `atan` aus
//! der Systembibliothek dagegen nicht. So stimmen IDs, Grenzen und Flächen auf allen Rechnern
//! bitgenau überein.

use crate::session::types::HexId;
use bevy::math::{DVec2, DVec3};
use bevy::prelude::Resource;
use std::{cmp::Reverse, collections::BinaryHeap};

/// Die Felder 0 bis 11 sind die Fünfecke an den Ikosaederecken.
const PENTAGONS: usize = 12;
/// Bound the actual allocation of geodesic cells, not the desired area ratio.
/// Keep this independent of network-delta budgets and configurable world size.
const MAX_FIELDS: u64 = 100_000;

/// The one rounding and count rule for validation, generator and V4. Preserve
/// the existing arithmetic/rounding order so accepted frozen grids retain IDs.
fn checked_resolution(radius_m: f64, target_area_m2: f64) -> Result<(usize, usize), String> {
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return Err(format!(
            "Planetenradius muss positiv und endlich sein: {radius_m}"
        ));
    }
    if !target_area_m2.is_finite() || target_area_m2 <= 0.0 {
        return Err(format!(
            "Zielfläche der Felder muss positiv und endlich sein: {target_area_m2}"
        ));
    }
    let area = 4.0 * std::f64::consts::PI * radius_m * radius_m;
    if !area.is_finite() || area <= 0.0 {
        return Err("Planetenoberfläche ist nicht endlich und positiv".into());
    }
    let wanted = area / target_area_m2;
    if !wanted.is_finite() {
        return Err(format!("ergibt mehr als {MAX_FIELDS} geodätische Felder"));
    }
    let rounded = ((wanted - 2.0).max(0.0) / 10.0).sqrt().round().max(1.0);
    // Reject extreme subdivisions before any float-to-integer saturation or
    // allocation. Even this conservative n bound keeps the u64 product exact.
    if rounded > MAX_FIELDS as f64 {
        return Err(format!("ergibt mehr als {MAX_FIELDS} geodätische Felder"));
    }
    let n = rounded as u64;
    let count = 10 * n * n + 2;
    if count > MAX_FIELDS {
        return Err(format!(
            "ergibt {count} geodätische Felder, höchstens {MAX_FIELDS} sind erlaubt"
        ));
    }
    Ok((n as usize, count as usize))
}

#[derive(Resource, Clone, Debug)]
pub struct PlanetGrid {
    radius_m: f64,
    centers: Vec<DVec3>,
    /// Bei Fünfecken ist der sechste Eintrag ungenutzt, ebenso bei `corners`.
    neighbors: Vec<[HexId; 6]>,
    corners: Vec<[DVec3; 6]>,
    bases: Vec<(DVec3, DVec3)>,
    areas_m2: Vec<f64>,
    total_area_m2: f64,
    /// Startfelder für `hex_at`: Würfelkarte mit sechs Seiten zu je `lookup_size`² Zellen.
    lookup: Vec<HexId>,
    lookup_size: usize,
}

impl PlanetGrid {
    /// Exact number of generated cells after subdivision rounding, without
    /// creating any grid. Validates the same bounds as the constructor.
    pub(crate) fn checked_field_count(radius_m: f64, target_area_m2: f64) -> Result<usize, String> {
        checked_resolution(radius_m, target_area_m2).map(|(_, count)| count)
    }

    /// Wählt die Rasterfeinheit so, dass die mittlere Feldfläche nahe an `target_area_m2` liegt.
    pub fn new(radius_m: f64, target_area_m2: f64) -> Self {
        let (n, count) = checked_resolution(radius_m, target_area_m2)
            .unwrap_or_else(|error| panic!("Ungültiges Planetenraster: {error}"));
        let (centers, triangles) = geodesic_mesh(n);
        assert_eq!(
            centers.len(),
            count,
            "Geodätische Feldzahl muss exakt übereinstimmen"
        );

        // Umkreismittelpunkte nur einmal je Dreieck, damit angrenzende Felder dieselben Ecken haben.
        let circumcenters: Vec<DVec3> = triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| centers[i]);
                (b - a).cross(c - a).normalize()
            })
            .collect();

        // Pro Feld die Dreiecke als (Nachbar davor, Nachbar danach, Dreieck) gegen den Uhrzeigersinn.
        let mut fans = vec![[(0, 0, 0); 6]; count];
        let mut fan_len = vec![0; count];
        for (index, &[a, b, c]) in triangles.iter().enumerate() {
            for (v, from, to) in [(a, b, c), (b, c, a), (c, a, b)] {
                fans[v][fan_len[v]] = (from, to, index);
                fan_len[v] += 1;
            }
        }

        let mut neighbors = vec![[HexId(0); 6]; count];
        let mut corners = vec![[DVec3::ZERO; 6]; count];
        let mut areas_m2 = Vec::with_capacity(count);
        for v in 0..count {
            let sides = side_count(v);
            debug_assert_eq!(fan_len[v], sides);
            let fan = &fans[v][..sides];
            let mut current = fan[0];
            for i in 0..sides {
                // Das Dreieck endet am Nachbarn, dessen Kante an dieser Ecke beginnt.
                corners[v][i] = circumcenters[current.2];
                neighbors[v][i] = HexId(current.1 as u32);
                current = *fan
                    .iter()
                    .find(|t| t.0 == current.1)
                    .expect("Dreiecke um ein Feld sind geschlossen");
            }
            let solid_angle: f64 = (0..sides)
                .map(|i| triangle_area(centers[v], corners[v][i], corners[v][(i + 1) % sides]))
                .sum();
            areas_m2.push(solid_angle * radius_m * radius_m);
        }

        let mut grid = Self {
            radius_m,
            bases: centers.iter().map(|&c| tangent_basis(c)).collect(),
            total_area_m2: areas_m2.iter().sum(),
            centers,
            neighbors,
            corners,
            areas_m2,
            lookup: Vec::new(),
            lookup_size: (count as f64).sqrt().ceil() as usize,
        };
        grid.lookup = grid.build_lookup();
        grid
    }

    pub fn radius(&self) -> f64 {
        self.radius_m
    }

    pub fn len(&self) -> usize {
        self.centers.len()
    }

    pub fn ids(&self) -> impl Iterator<Item = HexId> + '_ {
        (0..self.centers.len() as u32).map(HexId)
    }

    /// Feld unter einer Richtung vom Planetenmittelpunkt. Die Länge ist egal, null ist sie nie.
    /// Bei Gleichstand gewinnt die kleinere ID.
    pub fn hex_at(&self, dir: DVec3) -> HexId {
        self.hex_at_from(self.lookup[lookup_index(dir, self.lookup_size)], dir)
    }

    /// Wie `hex_at`, sucht aber ab `start`. Lohnt sich, wenn das Feld in der Nähe liegt.
    pub fn hex_at_from(&self, start: HexId, dir: DVec3) -> HexId {
        // Die Zentren bilden ein Delaunay-Netz: Wer nicht am nächsten liegt, hat einen näheren Nachbarn.
        let mut best = start;
        let mut best_dot = dir.dot(self.center(start));
        loop {
            let current = best;
            for &next in self.neighbors(current) {
                let dot = dir.dot(self.center(next));
                if dot > best_dot || (dot == best_dot && next < best) {
                    best = next;
                    best_dot = dot;
                }
            }
            if best == current {
                return best;
            }
        }
    }

    /// Nächstes Feld, das der Filter akzeptiert. Solange die Suche lokal
    /// bleibt, folgt sie dem Delaunay-Netz vom nächstgelegenen Zentrum.
    /// Bei einer großen fertiggestellten Region ist der lineare Rückfall
    /// günstiger als eine globale Heap-Suche und bleibt exakt.
    pub fn nearest_where(
        &self,
        dir: DVec3,
        mut accepts: impl FnMut(HexId) -> bool,
    ) -> Option<HexId> {
        // Monotoner Integer-Schlüssel für endliche f64-Werte; weder
        // Rundung durch Offsets noch eine nichttotale Heap-Ordnung.
        let score = |id| {
            let dot = dir.dot(self.center(id));
            let bits = if dot == 0.0 {
                0.0f64.to_bits()
            } else {
                dot.to_bits()
            };
            if bits >> 63 == 0 {
                bits ^ (1 << 63)
            } else {
                !bits
            }
        };
        let start = self.hex_at(dir);
        if accepts(start) {
            return Some(start);
        }
        let mut visited = vec![false; self.len()];
        visited[start.0 as usize] = true;
        let mut frontier = BinaryHeap::new();
        let mut expand = |id, frontier: &mut BinaryHeap<_>| {
            for &n in self.neighbors(id) {
                if !std::mem::replace(&mut visited[n.0 as usize], true) {
                    frontier.push((score(n), Reverse(n)));
                }
            }
        };
        expand(start, &mut frontier);
        let mut best = None;
        const LOCAL_LIMIT: usize = 96;
        for _ in 0..LOCAL_LIMIT {
            let Some((distance_key, Reverse(id))) = frontier.pop() else {
                return best.map(|(_, id)| id);
            };
            if best.is_some_and(|(key, _)| distance_key < key) {
                return best.map(|(_, id)| id);
            }
            if accepts(id)
                && best.is_none_or(|(key, prev)| {
                    distance_key > key || (distance_key == key && id < prev)
                })
            {
                best = Some((distance_key, id));
            }
            expand(id, &mut frontier);
        }
        self.ids()
            .filter(|&id| accepts(id))
            .max_by_key(|&id| (score(id), Reverse(id)))
    }

    /// Feldzentrum als Einheitsvektor.
    pub fn center(&self, id: HexId) -> DVec3 {
        self.centers[id.0 as usize]
    }

    /// Ecken als Einheitsvektoren, von außen gesehen gegen den Uhrzeigersinn.
    pub fn corners(&self, id: HexId) -> &[DVec3] {
        let i = id.0 as usize;
        &self.corners[i][..side_count(i)]
    }

    /// `neighbors[i]` liegt hinter der Kante von `corners[i]` nach `corners[i + 1]`.
    pub fn neighbors(&self, id: HexId) -> &[HexId] {
        let i = id.0 as usize;
        &self.neighbors[i][..side_count(i)]
    }

    pub fn area_m2(&self, id: HexId) -> f64 {
        self.areas_m2[id.0 as usize]
    }

    /// Summe aller Feldflächen.
    pub fn total_area_m2(&self) -> f64 {
        self.total_area_m2
    }

    /// Flächentreue Azimutalprojektion nach Lambert um das Feldzentrum, in Metern.
    pub fn to_local(&self, id: HexId, dir: DVec3) -> DVec2 {
        let center = self.center(id);
        let (x, y) = self.basis(id);
        let dir = dir.normalize_or(center);
        let tangent = DVec2::new(dir.dot(x), dir.dot(y));
        let depth = 1.0 + dir.dot(center);
        if depth <= 1e-15 {
            // Der Gegenpol wird zum Randkreis. Ein fester Randpunkt hält das Ergebnis endlich.
            return DVec2::new(2.0 * self.radius_m, 0.0);
        }
        tangent * ((2.0 / depth).sqrt() * self.radius_m)
    }

    /// Umkehrung von `to_local`. Punkte außerhalb der Projektion landen am Gegenpol.
    pub fn from_local(&self, id: HexId, p: DVec2) -> DVec3 {
        let center = self.center(id);
        let (x, y) = self.basis(id);
        let p = p / self.radius_m;
        let quarter = p.length_squared() / 4.0;
        if quarter >= 1.0 {
            return -center;
        }
        let tangent = p * (1.0 - quarter).sqrt();
        (x * tangent.x + y * tangent.y + center * (1.0 - 2.0 * quarter)).normalize()
    }

    /// Tangenten für die lokale x- und y-Achse, `x × y = center`.
    pub fn basis(&self, id: HexId) -> (DVec3, DVec3) {
        self.bases[id.0 as usize]
    }

    fn build_lookup(&self) -> Vec<HexId> {
        let size = self.lookup_size;
        let mut lookup = Vec::with_capacity(6 * size * size);
        let mut id = HexId(0);
        let coord = |i: usize| (2 * i + 1) as f64 / size as f64 - 1.0;
        for face in 0..6 {
            let major = if face % 2 == 0 { 1.0 } else { -1.0 };
            for row in 0..size {
                for column in 0..size {
                    let (u, v) = (coord(column), coord(row));
                    let dir = match face / 2 {
                        0 => DVec3::new(major, u, v),
                        1 => DVec3::new(u, major, v),
                        _ => DVec3::new(u, v, major),
                    };
                    id = self.hex_at_from(id, dir);
                    lookup.push(id);
                }
            }
        }
        lookup
    }
}

fn side_count(index: usize) -> usize {
    if index < PENTAGONS { 5 } else { 6 }
}

/// Zelle der Würfelkarte, passend zur Reihenfolge in `build_lookup`.
fn lookup_index(dir: DVec3, size: usize) -> usize {
    let a = dir.abs();
    let (axis, major, u, v) = if a.x >= a.y && a.x >= a.z {
        (0, dir.x, dir.y, dir.z)
    } else if a.y >= a.z {
        (1, dir.y, dir.x, dir.z)
    } else {
        (2, dir.z, dir.x, dir.y)
    };
    let face = 2 * axis + usize::from(major < 0.0);
    let cell = |c: f64| (((c / major.abs() + 1.0) * 0.5 * size as f64) as usize).min(size - 1);
    (face * size + cell(v)) * size + cell(u)
}

/// Teilt jede Ikosaederkante in `n` Stücke. Liefert die Punkte in ID-Reihenfolge (Ecken, Kanten,
/// Flächen) und die Dreiecke gegen den Uhrzeigersinn.
fn geodesic_mesh(n: usize) -> (Vec<DVec3>, Vec<[usize; 3]>) {
    let phi = (1.0 + 5f64.sqrt()) / 2.0;
    let mut points = Vec::with_capacity(10 * n * n + 2);
    for (a, b) in [(1.0, phi), (1.0, -phi), (-1.0, phi), (-1.0, -phi)] {
        points.push(DVec3::new(0.0, a, b).normalize());
        points.push(DVec3::new(a, b, 0.0).normalize());
        points.push(DVec3::new(b, 0.0, a).normalize());
    }
    let ico: Vec<DVec3> = points.clone();
    let adjacent = |a: usize, b: usize| ico[a].dot(ico[b]) > 0.0;

    // Sinusgewichte teilen Kanten in gleiche Winkel und halten die Feldflächen ähnlich groß.
    let edge_angle = atan(2.0);
    let weights: Vec<f64> = (0..=n)
        .map(|i| sin(edge_angle * i as f64 / n as f64))
        .collect();

    let mut edge_start = [[0; PENTAGONS]; PENTAGONS];
    for a in 0..PENTAGONS {
        for b in a + 1..PENTAGONS {
            if adjacent(a, b) {
                edge_start[a][b] = points.len();
                for i in 1..n {
                    points.push((ico[a] * weights[n - i] + ico[b] * weights[i]).normalize());
                }
            }
        }
    }
    // Punkt `i` Schritte von `a` nach `b`, unabhängig von der Laufrichtung derselbe.
    let on_edge = |a: usize, b: usize, i: usize| {
        if a < b {
            edge_start[a][b] + i - 1
        } else {
            edge_start[b][a] + n - i - 1
        }
    };

    let mut triangles = Vec::with_capacity(20 * n * n);
    for a in 0..PENTAGONS {
        for b in a + 1..PENTAGONS {
            for c in b + 1..PENTAGONS {
                if !(adjacent(a, b) && adjacent(b, c) && adjacent(a, c)) {
                    continue;
                }
                let outward = (ico[b] - ico[a]).cross(ico[c] - ico[a]).dot(ico[a]) > 0.0;
                let (b, c) = if outward { (b, c) } else { (c, b) };

                // rows[j][i]: i Schritte Richtung b, j Schritte Richtung c.
                let mut rows: Vec<Vec<usize>> = Vec::with_capacity(n + 1);
                for j in 0..=n {
                    let mut row = Vec::with_capacity(n - j + 1);
                    for i in 0..=n - j {
                        let k = n - i - j;
                        row.push(if k == n {
                            a
                        } else if i == n {
                            b
                        } else if j == n {
                            c
                        } else if j == 0 {
                            on_edge(a, b, i)
                        } else if i == 0 {
                            on_edge(a, c, j)
                        } else if k == 0 {
                            on_edge(b, c, j)
                        } else {
                            let point =
                                ico[a] * weights[k] + ico[b] * weights[i] + ico[c] * weights[j];
                            points.push(point.normalize());
                            points.len() - 1
                        });
                    }
                    rows.push(row);
                }
                for j in 0..n {
                    for i in 0..n - j {
                        triangles.push([rows[j][i], rows[j][i + 1], rows[j + 1][i]]);
                        if i + 1 < n - j {
                            triangles.push([rows[j][i + 1], rows[j + 1][i + 1], rows[j + 1][i]]);
                        }
                    }
                }
            }
        }
    }
    (points, triangles)
}

fn tangent_basis(center: DVec3) -> (DVec3, DVec3) {
    let helper = if center.y.abs() < 0.9 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let x = helper.cross(center).normalize();
    (x, center.cross(x))
}

/// Fläche eines Kugeldreiecks auf der Einheitskugel (Van Oosterom und Strackee).
fn triangle_area(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let volume = a.dot((b - a).cross(c - a));
    2.0 * atan(volume / (1.0 + a.dot(b) + b.dot(c) + c.dot(a)))
}

/// Arkustangens ohne Systembibliothek: Winkel dreimal halbieren, dann Taylorreihe.
fn atan(x: f64) -> f64 {
    let mut t = x;
    for _ in 0..3 {
        t /= 1.0 + (1.0 + t * t).sqrt();
    }
    let mut sum = 0.0;
    for k in (0..14).rev() {
        sum = 1.0 / (2 * k + 1) as f64 - t * t * sum;
    }
    8.0 * t * sum
}

/// Sinus ohne Systembibliothek als Taylorreihe, genau für Winkel bis etwa π/2.
fn sin(x: f64) -> f64 {
    let mut sum = 1.0;
    for k in (1..12).rev() {
        sum = 1.0 - x * x / (2 * k * (2 * k + 1)) as f64 * sum;
    }
    x * sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Gleichmäßig verteilte Richtungen (Fibonacci-Spirale) plus Pole und Achsen.
    fn directions(count: usize) -> Vec<DVec3> {
        let mut dirs = vec![
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            DVec3::NEG_X,
            DVec3::NEG_Y,
            DVec3::NEG_Z,
        ];
        dirs.extend((0..count).map(|i| {
            let y = 1.0 - (2 * i + 1) as f64 / count as f64;
            let (s, c) = (i as f64 * 2.399963229728653).sin_cos();
            let r = (1.0 - y * y).sqrt();
            DVec3::new(r * c, y, r * s)
        }));
        dirs
    }

    fn nearest(grid: &PlanetGrid, dir: DVec3) -> HexId {
        grid.ids()
            .reduce(|a, b| {
                if dir.dot(grid.center(b)) > dir.dot(grid.center(a)) {
                    b
                } else {
                    a
                }
            })
            .unwrap()
    }

    fn grids() -> [PlanetGrid; 4] {
        [
            PlanetGrid::new(10.0, 1e9),
            PlanetGrid::new(100.0, 3000.0),
            PlanetGrid::new(1000.0, 20_000.0),
            PlanetGrid::new(1000.0, 2_000.0),
        ]
    }

    #[test]
    fn e90_weltgroesse_unabhaengige_varianten_und_kanten() {
        for (r, target, n) in [
            (1000.0, 20_000.0, 642),
            (2000.0, 20_000.0, 2562),
            (1000.0, 10_000.0, 1212),
            (2000.0, 10_000.0, 4842),
        ] {
            let grid = PlanetGrid::new(r, target);
            assert_eq!(grid.len(), n);
            assert!((grid.total_area_m2() / (4.0 * PI * r * r) - 1.0).abs() < 1e-12);
            assert_eq!(
                grid.ids()
                    .filter(|&id| grid.neighbors(id).len() == 5)
                    .count(),
                12
            );
            for id in grid.ids() {
                assert_eq!(grid.hex_at(grid.center(id)), id);
                let corners = grid.corners(id);
                for (i, &other) in grid.neighbors(id).iter().enumerate() {
                    let back = grid.neighbors(other).iter().position(|&n| n == id).unwrap();
                    let theirs = grid.corners(other);
                    assert_eq!(theirs[back], corners[(i + 1) % corners.len()]);
                    assert_eq!(theirs[(back + 1) % theirs.len()], corners[i]);
                }
            }
            for dir in directions(256) {
                assert_eq!(grid.hex_at(dir), nearest(&grid, dir));
            }
        }
        let settings = crate::balancing::Balancing::load();
        assert_eq!(settings.welt.radius_m, 2000.0);
        assert_eq!(settings.welt.hex_ziel_m2, 10_000.0);
    }

    #[test]
    fn e232_rounded_field_limit_matches_mesh_and_rejects_before_allocation() {
        let radius = 2000.;
        let area = 4. * PI * radius * radius;
        // Largest admissible subdivision is 99 (98,012 fields). The half
        // step at wanted=99,004.5 rounds to n=100 (100,002 fields).
        let below = area / 99_004.49;
        let (n, count) = checked_resolution(radius, below).unwrap();
        assert_eq!((n, count), (99, 98_012));
        let (centers, triangles) = geodesic_mesh(n);
        assert_eq!(centers.len(), count);
        assert_eq!(triangles.len(), 20 * n * n);
        drop((centers, triangles));
        for wanted in [99_004.5, 99_004.51, 99_800., 100_001.] {
            let target = area / wanted;
            let error = PlanetGrid::checked_field_count(radius, target).unwrap_err();
            assert!(
                error.contains("100002 geodätische Felder"),
                "{wanted}: {error}"
            );
        }
        assert!(std::panic::catch_unwind(|| PlanetGrid::new(radius, area / 99_800.)).is_err());
        assert!(PlanetGrid::checked_field_count(radius, f64::MIN_POSITIVE).is_err());
        assert!(PlanetGrid::checked_field_count(f64::MAX, 1.).is_err());
        assert!(PlanetGrid::checked_field_count(f64::NAN, 1.).is_err());
        assert!(PlanetGrid::checked_field_count(radius, 0.).is_err());
        assert_eq!(PlanetGrid::checked_field_count(radius, 1e30), Ok(12));
        assert_eq!(PlanetGrid::checked_field_count(radius, 10_000.), Ok(4_842));
        let standard = PlanetGrid::new(radius, 10_000.);
        assert_eq!(standard.len(), 4_842);
        assert_eq!(
            standard.ids().filter(|&id| standard.neighbors(id).len() == 5).count(),
            12
        );
    }

    #[test]
    fn e90_naechstes_offenes_feld_gegen_vollsuche() {
        let grid = PlanetGrid::new(2000.0, 10_000.0);
        for dir in directions(240) {
            let here = grid.hex_at(dir);
            let near = grid.neighbors(here);
            for stride in [1, 2, 17, 137, 2000, 5000] {
                let open = |id: HexId| id != here && id.0 % stride == 0;
                let brute = grid.ids().filter(|&id| open(id)).max_by(|&a, &b| {
                    dir.dot(grid.center(a))
                        .total_cmp(&dir.dot(grid.center(b)))
                        .then_with(|| b.cmp(&a))
                });
                assert_eq!(grid.nearest_where(dir, open), brute);
            }
            assert_eq!(grid.nearest_where(dir, |_| true), Some(here));
            assert_eq!(
                grid.nearest_where(dir, |id| near.contains(&id)),
                near.iter().copied().max_by(|&a, &b| dir
                    .dot(grid.center(a))
                    .total_cmp(&dir.dot(grid.center(b)))
                    .then_with(|| b.cmp(&a)))
            );
        }
        assert_eq!(grid.nearest_where(DVec3::Y, |_| false), None);
    }

    #[test]
    fn eigene_winkelfunktionen_sind_genau() {
        for i in 0..=200 {
            let x = i as f64 / 100.0;
            assert!((atan(x) - x.atan()).abs() < 1e-15);
            assert!(x > PI / 2.0 || (sin(x) - x.sin()).abs() < 1e-15);
        }
    }

    #[test]
    fn flaechen_ergeben_die_kugel() {
        for grid in grids() {
            let sphere = 4.0 * PI * grid.radius() * grid.radius();
            assert!((grid.total_area_m2() / sphere - 1.0).abs() < 1e-12);
            let areas = || grid.ids().map(|id| grid.area_m2(id));
            let (min, max) = (
                areas().fold(f64::MAX, f64::min),
                areas().fold(0.0, f64::max),
            );
            assert!(min > 0.0);
            println!("{} Felder, {min:.1} bis {max:.1} m²", grid.len());
        }
        assert_eq!(PlanetGrid::new(1000.0, 20_000.0).len(), 642);
    }

    #[test]
    fn zuordnung_entspricht_dem_naechsten_zentrum() {
        for grid in grids() {
            let far = HexId(grid.len() as u32 - 1);
            for dir in directions(5000) {
                let expected = nearest(&grid, dir);
                assert_eq!(grid.hex_at(dir), expected);
                assert_eq!(grid.hex_at_from(far, dir), expected);
                assert_eq!(grid.hex_at(dir * 1024.0), expected);
            }
            for id in grid.ids() {
                assert_eq!(grid.hex_at(grid.center(id)), id);
                // Genau auf Ecken und Kanten entscheidet jeder Einstieg gleich.
                let corners = grid.corners(id);
                for (i, &corner) in corners.iter().enumerate() {
                    for dir in [corner, corner + corners[(i + 1) % corners.len()]] {
                        let found = grid.hex_at(dir);
                        assert_eq!(found, nearest(&grid, dir));
                        assert_eq!(found, grid.hex_at_from(id, dir));
                        assert!(found == id || grid.neighbors(id).contains(&found));
                    }
                }
            }
        }
    }

    #[test]
    fn nachbarn_liegen_hinter_ihrer_kante() {
        for grid in grids() {
            for id in grid.ids() {
                let (center, corners) = (grid.center(id), grid.corners(id));
                assert_eq!(corners.len(), grid.neighbors(id).len());
                for (i, &other) in grid.neighbors(id).iter().enumerate() {
                    let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
                    assert!(center.dot(a.cross(b)) > 0.0);
                    assert!(grid.center(other).dot(a.cross(b)) < 0.0);
                    assert!((a.dot(center) - a.dot(grid.center(other))).abs() < 1e-14);
                    // Der Nachbar hat bitgleich dieselbe Kante in Gegenrichtung.
                    let back = grid.neighbors(other).iter().position(|&n| n == id).unwrap();
                    let theirs = grid.corners(other);
                    assert_eq!(theirs[back], b);
                    assert_eq!(theirs[(back + 1) % theirs.len()], a);
                }
            }
        }
    }

    #[test]
    fn projektion_ist_umkehrbar_und_flaechentreu() {
        let grid = PlanetGrid::new(1000.0, 20_000.0);
        for id in grid.ids() {
            let (x, y) = grid.basis(id);
            assert!((x.cross(y) - grid.center(id)).length() < 1e-14);
            assert!(grid.to_local(id, grid.center(id)).length() < 1e-9);
            for &corner in grid.corners(id) {
                let p = grid.to_local(id, corner * 7.0);
                assert!((grid.from_local(id, p) - corner).length() < 1e-14);
            }
        }
        for dir in directions(2000) {
            let p = grid.to_local(HexId(20), dir);
            assert!((grid.from_local(HexId(20), p) - dir).length() < 1e-9);
            // Kugelkappe und projizierter Kreis sind gleich groß.
            let cap = 2.0 * PI * 1e6 * (1.0 - dir.dot(grid.center(HexId(20))));
            assert!((PI * p.length_squared() - cap).abs() < 1e-3);
        }
    }

    #[test]
    #[ignore = "Zeitmessung, bei Bedarf mit --release"]
    fn zeit_fuer_hex_at() {
        let grid = PlanetGrid::new(1000.0, 20_000.0);
        let dirs = directions(1_000_000);
        let start = std::time::Instant::now();
        let sum: u64 = dirs.iter().map(|&d| grid.hex_at(d).0 as u64).sum();
        println!("{:?} für {} Aufrufe ({sum})", start.elapsed(), dirs.len());
    }
}
