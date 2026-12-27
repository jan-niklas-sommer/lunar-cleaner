//! Teilflächen: quadratische Kacheln in der flächentreuen Feldprojektion,
//! dazu das zeilenweise Rastern von Flächen auf diese Kacheln.
//!
//! Gerechnet wird wie in `grid.rs` nur mit Grundrechenarten und Wurzeln, damit
//! Host und Gast aus denselben Treffern bitgleiche Spuren erhalten.

use super::grid::PlanetGrid;
use crate::session::types::HexId;
use bevy::math::{DVec2, DVec3};

/// Kantenlänge einer Zelle. Technische Auflösung, kein Spielwert.
pub const CELL_M: f64 = 0.025;
/// Zellen je Quadratmeter. Als Ganzzahl exakt, daher `Zellen / CELLS_PER_M2`.
pub const CELLS_PER_M2: f64 = 1600.0;
/// Zellen je Kachelkante
pub const PATCH_CELLS: usize = 64;
pub const PATCH_M: f64 = CELL_M * PATCH_CELLS as f64;

/// Kachel deckt in `PlanetGrid::to_local` [x, x+1) × [y, y+1) mal `PATCH_M` ab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PatchKey {
    pub hex: HexId,
    pub x: i16,
    pub y: i16,
}

/// Bit x der Zeile y: gesetzt = frei. Zellen außerhalb des Feldes sind 0.
pub type PatchBits = [u64; PATCH_CELLS];

pub enum PatchView<'a> {
    Ice,
    Free,
    Mixed(&'a PatchBits),
}

pub(super) const EMPTY: PatchBits = [0; PATCH_CELLS];

/// Mittelpunkt einer Zelle in der Feldprojektion.
pub(super) fn cell_center(x: i32, y: i32) -> DVec2 {
    DVec2::new(x as f64 + 0.5, y as f64 + 0.5) * CELL_M
}
// Cross-module tests must use the exact production raster cell area/centre
// without making the internal Rows storage part of the production API.
#[cfg(test)]
pub(crate) fn fixture_cell_area(grid: &crate::planet::grid::PlanetGrid, hex: crate::session::types::HexId) -> f64 {
    grid.area_m2(hex) / Rows::of_hex(grid, hex).cells() as f64
}
#[cfg(test)]
pub(crate) fn fixture_cell_center(x: i32, y: i32) -> DVec2 { cell_center(x, y) }


pub(super) fn count(bits: &PatchBits) -> u64 {
    bits.iter().map(|row| row.count_ones() as u64).sum()
}

/// Bits [a, b), beides auf 0..=64 begrenzt.
pub(super) fn span_mask(a: i32, b: i32) -> u64 {
    let below = |n: i32| {
        if n >= 64 { !0 } else { (1u64 << n.max(0)) - 1 }
    };
    below(b) & !below(a)
}

/// Fläche mit höchstens einem Zellbereich [x0, x1) je Zeile, ab Zeile `y0`.
#[derive(Clone, Debug, Default)]
pub(super) struct Rows {
    pub y0: i32,
    pub spans: Vec<(i32, i32)>,
}

impl Rows {
    pub fn end(&self) -> i32 {
        self.y0 + self.spans.len() as i32
    }

    pub fn span(&self, y: i32) -> (i32, i32) {
        if y < self.y0 || y >= self.end() {
            return (0, 0);
        }
        self.spans[(y - self.y0) as usize]
    }

    pub fn cells(&self) -> u64 {
        self.spans.iter().map(|&(a, b)| (b - a).max(0) as u64).sum()
    }

    /// Zellen der Fläche innerhalb einer Kachel.
    pub fn mask(&self, px: i16, py: i16) -> PatchBits {
        let (x, y) = (px as i32 * 64, py as i32 * 64);
        std::array::from_fn(|row| {
            let (a, b) = self.span(y + row as i32);
            span_mask(a - x, b - x)
        })
    }

    /// Ruft `f(px, py, maske)` für jede Kachel mit mindestens einer Zelle auf, wahlweise nur
    /// innerhalb eines Kreises (Mitte, Radius).
    pub fn for_each_patch(
        &self,
        circle: Option<(DVec2, f64)>,
        mut f: impl FnMut(i16, i16, &PatchBits),
    ) {
        let (mut y, mut end) = (self.y0, self.end());
        if let Some((c, r)) = circle {
            y = y.max(((c.y - r) / CELL_M - 0.5).ceil() as i32);
            end = end.min(((c.y + r) / CELL_M - 0.5).floor() as i32 + 1);
        }
        while y < end {
            let py = y >> 6;
            let stop = end.min((py + 1) << 6);
            let mut band = [(0, 0); PATCH_CELLS];
            let (mut min, mut max) = (i32::MAX, i32::MIN);
            for row in y..stop {
                let (mut a, mut b) = self.spans[(row - self.y0) as usize];
                if let Some((c, r)) = circle {
                    let dy = (row as f64 + 0.5) * CELL_M - c.y;
                    let half = (r * r - dy * dy).max(0.0).sqrt();
                    a = a.max(((c.x - half) / CELL_M - 0.5).ceil() as i32);
                    b = b.min(((c.x + half) / CELL_M - 0.5).floor() as i32 + 1);
                }
                if a < b {
                    band[(row & 63) as usize] = (a, b);
                    min = min.min(a);
                    max = max.max(b);
                }
            }
            if min < max {
                for px in min >> 6..=(max - 1) >> 6 {
                    let x = px * 64;
                    let mut any = 0;
                    let mask = band.map(|(a, b)| {
                        let bits = span_mask(a - x, b - x);
                        any |= bits;
                        bits
                    });
                    if any != 0 {
                        f(px as i16, py as i16, &mask);
                    }
                }
            }
            y = stop;
        }
    }

    /// Alle Zellen eines Feldes, genau nach `PlanetGrid::hex_at` am Zellmittelpunkt.
    pub fn of_hex(grid: &PlanetGrid, hex: HexId) -> Self {
        // Die Kanten sind in der Projektion leicht gekrümmt, daher unterteilt.
        const PARTS: usize = 16;
        let corners = grid.corners(hex);
        let mut outline = Vec::with_capacity(corners.len() * PARTS);
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            outline.extend((0..PARTS).map(|k| grid.to_local(hex, a.lerp(b, k as f64 / 16.0))));
        }
        // Gleichwertig zu `hex_at(..) == hex`: Kein Nachbar liegt näher.
        let center = grid.center(hex);
        let neighbors = grid.neighbors(hex);
        let inside = |x: i32, y: i32| {
            let dir = grid.from_local(hex, cell_center(x, y));
            let own = dir.dot(center);
            neighbors.iter().all(|&n| {
                let other = dir.dot(grid.center(n));
                other < own || (other == own && hex < n)
            })
        };

        let mut rows = polygon(&outline, i32::MIN, i32::MAX);
        // Der Vieleckrand liegt höchstens Bruchteile einer Zelle daneben: Enden exakt nachziehen.
        for (row, (lo, hi)) in (rows.y0..).zip(&mut rows.spans) {
            while inside(*lo - 1, row) {
                *lo -= 1;
            }
            while lo < hi && !inside(*lo, row) {
                *lo += 1;
            }
            while inside(*hi, row) {
                *hi += 1;
            }
            while lo < hi && !inside(*hi - 1, row) {
                *hi -= 1;
            }
        }
        // Eine fast waagerechte Kante kann sich noch knapp über die nächste Zeile wölben.
        let extra = |y: i32, top: bool| {
            let n = outline.len();
            let better = |a: f64, b: f64| if top { a > b } else { a < b };
            let peak = (0..n)
                .reduce(|a, b| {
                    if better(outline[b].y, outline[a].y) {
                        b
                    } else {
                        a
                    }
                })
                .unwrap_or(0);
            let (a, b) = (outline[(peak + n - 1) % n].x, outline[(peak + 1) % n].x);
            let range = (a.min(b) / CELL_M).floor() as i32..(a.max(b) / CELL_M).ceil() as i32;
            let first = range.clone().find(|&x| inside(x, y))?;
            let last = range.rev().find(|&x| inside(x, y))?;
            Some((first, last + 1))
        };
        if let Some(span) = extra(rows.end(), true) {
            rows.spans.push(span);
        }
        if let Some(span) = extra(rows.y0 - 1, false) {
            rows.spans.insert(0, span);
            rows.y0 -= 1;
        }
        rows
    }

    /// Schneidet auf ein Feld zu. `None`, wenn nichts übrig bleibt.
    pub fn clip(mut self, hex: &Rows) -> Option<Self> {
        let mut any = false;
        for (row, span) in (self.y0..).zip(&mut self.spans) {
            let (a, b) = hex.span(row);
            *span = (span.0.max(a), span.1.min(b));
            if span.0 >= span.1 {
                *span = (0, 0);
            } else {
                any = true;
            }
        }
        any.then_some(self)
    }
}

/// Rastert ein konvexes Vieleck in Zeilen [min_y, max_y). Eine Zelle zählt, wenn ihr Mittelpunkt
/// darin liegt. Vielecke mit gemeinsamer Kante (gleiche Endpunkte) teilen sich keine Zelle.
pub(super) fn polygon(points: &[DVec2], min_y: i32, max_y: i32) -> Rows {
    // Ab hier in Zellen, Mittelpunkte auf ganzen Zahlen.
    let cell = |p: DVec2| p / CELL_M - DVec2::splat(0.5);
    let row = |y: f64| (y.ceil() as i32).clamp(min_y, max_y);
    let (low, high) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            let y = cell(*p).y;
            (lo.min(y), hi.max(y))
        });
    let (y0, y1) = (row(low), row(high));
    if y0 >= y1 {
        return Rows::default();
    }
    let mut bounds = vec![(f64::INFINITY, f64::NEG_INFINITY); (y1 - y0) as usize];
    for (i, &p) in points.iter().enumerate() {
        let (mut a, mut b) = (cell(p), cell(points[(i + 1) % points.len()]));
        if a.y > b.y {
            std::mem::swap(&mut a, &mut b);
        }
        let slope = (b.x - a.x) / (b.y - a.y);
        for y in row(a.y)..row(b.y) {
            let x = a.x + (y as f64 - a.y) * slope;
            let bound = &mut bounds[(y - y0) as usize];
            *bound = (bound.0.min(x), bound.1.max(x));
        }
    }
    Rows {
        y0,
        spans: bounds
            .iter()
            .map(|&(a, b)| {
                if a < b {
                    (a.ceil() as i32, b.ceil() as i32)
                } else {
                    (0, 0)
                }
            })
            .collect(),
    }
}

/// Gesetztes Bit im Ausschnitt [x0, x0 + size)², das dessen Mitte am nächsten liegt.
pub(super) fn nearest_bit(bits: &PatchBits, x0: i32, y0: i32, size: i32) -> Option<(i32, i32)> {
    let window = span_mask(x0, x0 + size);
    let (cx, cy) = (x0 + size / 2, y0 + size / 2);
    let mut best = None;
    for y in y0..y0 + size {
        let row = bits[y as usize] & window;
        let left = row & span_mask(0, cx + 1);
        let right = row & !span_mask(0, cx + 1);
        for x in [
            (left != 0).then(|| 63 - left.leading_zeros() as i32),
            (right != 0).then(|| right.trailing_zeros() as i32),
        ]
        .into_iter()
        .flatten()
        {
            let distance = (x - cx).pow(2) + (y - cy).pow(2);
            if best.is_none_or(|(d, _, _)| distance < d) {
                best = Some((distance, x, y));
            }
        }
    }
    best.map(|(_, x, y)| (x, y))
}

/// Kompakte Form: jede Zeile gegen die vorige verrechnet, dann Lauflängen im Wechsel ab 0.
/// Gerade Ränder und leere Zeilen kosten so fast nichts. Zerklüftete Kacheln bleiben roh.
pub(super) fn pack(bits: &PatchBits) -> Vec<u8> {
    let mut out = vec![1];
    let mut push = |mut n: u32| {
        while n >= 128 {
            out.push(n as u8 | 128);
            n >>= 7;
        }
        out.push(n as u8);
    };
    let (mut previous, mut value, mut length) = (0, 0, 0);
    for &row in bits {
        let diff = row ^ previous;
        previous = row;
        let mut x = 0;
        while x < 64 {
            let rest = if value == 0 { diff >> x } else { !(diff >> x) };
            let run = rest.trailing_zeros().min(64 - x);
            length += run;
            x += run;
            if x < 64 {
                push(length);
                length = 0;
                value ^= 1;
            }
        }
    }
    // Der letzte Lauf ergibt sich aus der Kachelgröße.
    if out.len() > 8 * PATCH_CELLS {
        out = vec![0];
        out.extend(bits.iter().flat_map(|row| row.to_le_bytes()));
    }
    out
}

pub(super) fn unpack(data: &[u8]) -> Option<PatchBits> {
    let (&kind, data) = data.split_first()?;
    let mut bits = EMPTY;
    match kind {
        0 if data.len() == 8 * PATCH_CELLS => {
            for (row, bytes) in bits.iter_mut().zip(data.chunks_exact(8)) {
                *row = u64::from_le_bytes(bytes.try_into().ok()?);
            }
        }
        1 => {
            let total = PATCH_CELLS * PATCH_CELLS;
            let mut data = data.iter();
            let (mut at, mut value) = (0, false);
            while at < total {
                let mut run = 0;
                if data.len() == 0 {
                    run = total - at;
                } else {
                    for shift in [0, 7] {
                        let byte = *data.next()? as usize;
                        run |= (byte & 127) << shift;
                        if byte < 128 {
                            break;
                        }
                        if shift == 7 {
                            return None;
                        }
                    }
                }
                if at + run > total {
                    return None;
                }
                if value {
                    for i in at..at + run {
                        bits[i / 64] |= 1 << (i % 64);
                    }
                }
                at += run;
                value = !value;
            }
            if data.len() != 0 {
                return None;
            }
            for y in 1..PATCH_CELLS {
                bits[y] ^= bits[y - 1];
            }
        }
        _ => return None,
    }
    Some(bits)
}

/// Eine Trefferform als konvexe Teilstücke auf der Kugel. Benachbarte Stücke teilen Eckpunkte.
pub(super) struct Outline {
    /// Von hier aus wird eine begrenzte Fläche verteilt.
    pub origin: DVec3,
    pub points: Vec<DVec3>,
    pub pieces: Vec<Vec<usize>>,
}

/// Größte Kantenlänge der Teilstücke. Hält die Krümmung in der Projektion unter 1 mm.
const PIECE_M: f64 = 8.0;

impl Outline {
    /// Kreis mit genau der Fläche π·radius², auch auf der Kugel.
    pub fn disc(center: DVec3, radius_m: f64, planet_m: f64) -> Option<Self> {
        let center = unit(center)?;
        if !(radius_m.is_finite() && radius_m > 0.0) {
            return None;
        }
        // Einheitskreis durch wiederholtes Halbieren, ohne Winkelfunktionen.
        let mut circle = vec![DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
        let wanted = (25.0 * radius_m.sqrt()).clamp(16.0, 1024.0) as usize;
        while circle.len() < wanted {
            circle = (0..circle.len())
                .flat_map(|i| {
                    let (a, b) = (circle[i], circle[(i + 1) % circle.len()]);
                    [a, (a + b).normalize()]
                })
                .collect();
        }
        let n = circle.len();
        let area = 0.5 * n as f64 * circle[0].perp_dot(circle[1]);
        let r = (radius_m * (std::f64::consts::PI / area).sqrt() / planet_m).min(1.0);
        let (up, side) = (1.0 - r * r / 2.0, r * (1.0 - r * r / 4.0).sqrt());
        let x = center.any_orthonormal_vector();
        let y = center.cross(x);
        Some(Self {
            origin: center,
            points: circle
                .iter()
                .map(|p| center * up + (x * p.x + y * p.y) * side)
                .collect(),
            pieces: vec![(0..n).collect()],
        })
    }

    /// Bahn entlang des Großkreises, am Anfang `start_m` und am Ende `end_m` breit.
    pub fn band(from: DVec3, to: DVec3, start_m: f64, end_m: f64, planet_m: f64) -> Option<Self> {
        let (from, to) = (unit(from)?, unit(to)?);
        let width = start_m.max(end_m);
        if !(width.is_finite() && width > 0.0 && start_m >= 0.0 && end_m >= 0.0) {
            return None;
        }
        // Gegenüberliegende Punkte haben keine eindeutige Verbindung.
        let length = (to - from).length() * planet_m;
        if length < 1e-6 || from.dot(to) < -0.9 {
            return None;
        }
        let side = from.cross(to - from).normalize();
        let step = PIECE_M.min(planet_m / 10.0);
        let width = width.min(planet_m);
        let along = (length / step).ceil() as usize;
        let across = (width / step).ceil() as usize;
        let mut points = Vec::with_capacity((along + 1) * (across + 1));
        for i in 0..=along {
            let t = i as f64 / along as f64;
            let middle = if i == along {
                to
            } else {
                from.lerp(to, t).normalize()
            };
            let half = (start_m + (end_m - start_m) * t).min(width) / 2.0 / planet_m;
            for k in 0..=across {
                // Sinus des Seitenabstands: So ist die Fläche genau Länge mal Breite.
                let z = half * (2.0 * k as f64 / across as f64 - 1.0);
                points.push(middle * (1.0 - z * z).sqrt() + side * z);
            }
        }
        let row = across + 1;
        let pieces = (0..along)
            .flat_map(|i| (0..across).map(move |k| i * row + k))
            .map(|p| vec![p, p + 1, p + row + 1, p + row])
            .collect();
        Some(Self {
            origin: from,
            points,
            pieces,
        })
    }

    /// Felder, die die Form berühren kann. Selten zu viele, nie zu wenige.
    pub fn hexes(&self, grid: &PlanetGrid) -> Vec<HexId> {
        let touches = |hex: HexId| {
            grid.neighbors(hex).iter().all(|&n| {
                let axis = grid.center(n) - grid.center(hex);
                self.points.iter().any(|p| p.dot(axis) <= 1e-9)
            })
        };
        let mut found = vec![grid.hex_at(self.origin)];
        let mut next = 0;
        while next < found.len() {
            for &n in grid.neighbors(found[next]) {
                if !found.contains(&n) && touches(n) {
                    found.push(n);
                }
            }
            next += 1;
        }
        found
    }

    /// Teilstücke im System eines Feldes, auf dessen Zellen `cells` zugeschnitten.
    pub fn raster(&self, grid: &PlanetGrid, hex: HexId, cells: &Rows) -> Vec<Rows> {
        let center = grid.center(hex);
        let local: Vec<DVec2> = self.points.iter().map(|&p| grid.to_local(hex, p)).collect();
        let mut corners = Vec::new();
        self.pieces
            .iter()
            .filter(|piece| {
                self.pieces.len() == 1 || piece.iter().all(|&i| self.points[i].dot(center) > 0.0)
            })
            .filter_map(|piece| {
                corners.clear();
                corners.extend(piece.iter().map(|&i| local[i]));
                polygon(&corners, cells.y0, cells.end()).clip(cells)
            })
            .collect()
    }
}

fn unit(dir: DVec3) -> Option<DVec3> {
    let length = dir.length();
    (length.is_finite() && length > 1e-9).then(|| dir / length)
}
