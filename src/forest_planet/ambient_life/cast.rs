//! E331-E338 who and what stands at a place. Pure composition from the
//! generated model table; the engine only shows it.
use super::{
    models as m,
    places::{Frame, Place, Role},
    score::{Clip, Score, conversation},
    wildlife::{Mood, Species},
};
use bevy::math::DVec3;

#[derive(Debug, PartialEq)]
pub struct Model {
    /// Asset path up to `_lodN.glb`.
    pub stem: &'static str,
    pub lods: u8,
    pub clips: &'static [Clip],
    pub hull: [f32; 6],
}
impl Model {
    pub fn clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|c| c.name == name)
    }
}
#[derive(Clone, Debug)]
pub struct Held {
    pub node: &'static str,
    pub model: &'static Model,
    /// Clips that use it; empty means always in the hand.
    pub during: Vec<usize>,
    /// Only between these moments of the clip.
    pub window: Option<(f32, f32)>,
}
/// Pieces of the log that is being split.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wood {
    /// Whole log standing on the block.
    Whole,
    /// Half that tumbles to the right (+1) or left (-1) and the height of
    /// the real ground at its resting place.
    Half(f64, f64),
}
#[derive(Clone, Debug)]
pub struct Part {
    pub model: &'static Model,
    pub frame: Frame,
    pub score: Option<Score>,
    pub held: Vec<Held>,
    pub wood: Option<Wood>,
}
impl Part {
    fn prop(model: &'static Model, frame: Frame) -> Self {
        Self { model, frame, score: None, held: Vec::new(), wood: None }
    }
    /// Widest box over all poses, held tools included, that this part takes
    /// here. Animals and birds also move freely: every clip counts.
    pub fn hull(&self) -> [f64; 6] {
        if self.held.is_empty() || self.score.is_none() {
            return self.model.hull.map(f64::from);
        }
        let mut out = [f32::INFINITY, f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for c in self.score.iter().flat_map(Score::clips) {
            let h = self.model.clips[c].hull;
            for i in 0..3 {
                out[i] = out[i].min(h[i]);
                out[i + 3] = out[i + 3].max(h[i + 3]);
            }
        }
        out.map(f64::from)
    }
}

fn indices(model: &Model, names: &[&str]) -> Option<Vec<usize>> {
    names.iter().map(|n| model.clip(n)).collect()
}
/// `pieces`: weight and phrase of (clip name, repeats).
fn score(model: &Model, place: &Place, salt: u16, pieces: &[(u32, &[(&str, u32)])]) -> Option<Score> {
    let rows: Vec<(Vec<(usize, u32)>, u32)> = pieces
        .iter()
        .map(|(w, p)| Some((p.iter().map(|(n, k)| Some((model.clip(n)?, *k))).collect::<Option<_>>()?, *w)))
        .collect::<Option<_>>()?;
    let rows: Vec<(&[(usize, u32)], u32)> = rows.iter().map(|(p, w)| (p.as_slice(), *w)).collect();
    let mut id = place.id;
    id.slot = id.slot.wrapping_mul(16).wrapping_add(salt);
    Score::from_pieces(model.clips, &rows, 9, id, 0.5)
}
fn held(model: &Model, node: &'static str, prop: &'static Model, names: &[&str]) -> Option<Held> {
    Some(Held { node, model: prop, during: indices(model, names)?, window: None })
}

/// `None` = a clip or model of the table does not fit: nobody is shown and
/// the caller reports it.
pub fn cast(place: &Place) -> Option<Vec<Part>> {
    let f = place.frame;
    let person = |n: u64| m::PEOPLE[((place.id.hash(70) + n) % m::PEOPLE.len() as u64) as usize];
    Some(match place.role {
        Role::Woodyard => {
            let who = &m::HOLZHACKER;
            let (at, yaw) = m::ANKER_HACKKLOTZ;
            let axe = held(who, "Griff_R", &m::AXT, &["Hacken", "Ausruhen"])?;
            let mut log = held(who, "Griff_R", &m::HOLZSCHEIT, &["HolzGreifen"])?;
            log.window = Some(m::SCHEIT_HAND_S);
            let body = f.child(at, yaw);
            let mut out = vec![
                Part::prop(&m::HACKKLOTZ, f),
                Part::prop(&m::HOLZLAGER, f.child(DVec3::new(-1.9, 0., 1.35), 0.5)),
                Part {
                    model: who,
                    frame: body,
                    score: Some(score(who, place, 1, &[
                        // One log, one good blow, then a breath.
                        (4, &[("HolzGreifen", 1), ("Hacken", 1), ("Ausruhen", 1)]),
                        (2, &[("HolzGreifen", 1), ("Hacken", 1), ("Umschauen", 1), ("Ausruhen", 1)]),
                        (2, &[("HolzGreifen", 1), ("Hacken", 1)]),
                    ])?),
                    held: vec![axe, log],
                    wood: None,
                },
                // The next log always waits, the last halves always lie there:
                // new ones come to rest exactly on top of them.
                Part::prop(&m::HOLZSCHEIT, body.child(m::SCHEIT[0], 0.)),
                Part::prop(&m::HOLZSCHEIT_HALB, tumble(&body, 1., 0., 1.)),
                Part::prop(&m::HOLZSCHEIT_HALB, tumble(&body, -1., 0., 1.)),
            ];
            for (model, wood) in [(&m::HOLZSCHEIT, Wood::Whole), (&m::HOLZSCHEIT_HALB, Wood::Half(1., 0.)), (&m::HOLZSCHEIT_HALB, Wood::Half(-1., 0.))] {
                out.push(Part { wood: Some(wood), ..Part::prop(model, body.child(m::SCHEIT[1], 0.)) });
            }
            out
        }
        Role::Bench => {
            let mut out = vec![Part::prop(&m::BANK, f)];
            let (a, b) = (person(0), person(1));
            let ids = |w: &Model, n: &[&str]| indices(w, n);
            let mut talk = conversation(a.clips, 2, place.id, &ids(a, &["SitzenReden"])?, &ids(a, &["Sitzen"])?, None)?.into_iter();
            for (who, (at, yaw)) in [a, b].into_iter().zip(m::ANKER_BANK) {
                out.push(Part { model: who, frame: f.child(at, yaw), score: talk.next(), held: Vec::new(), wood: None });
            }
            out
        }
        Role::Talk { heads } => {
            let first = person(0);
            let talk = conversation(first.clips, usize::from(heads), place.id,
                &indices(first, &["Reden"])?, &indices(first, &["Zuhoeren", "Stehen"])?, first.clip("Lachen"))?;
            talk.into_iter().enumerate().map(|(n, s)| {
                // A loose circle, everybody turned towards the middle.
                let turn = std::f64::consts::TAU * (n as f64 / f64::from(heads) + 0.06 * place.id.unit(80 + n as u64));
                let r = if heads == 2 { 0.56 } else { 0.72 };
                let at = DVec3::new(turn.sin() * r, 0., turn.cos() * r);
                // A model looks along -Z: yaw `turn` looks from `at` to the centre.
                Part { model: person(n as u64), frame: f.child(at, turn), score: Some(s), held: Vec::new(), wood: None }
            }).collect()
        }
        Role::Fire => vec![Part::prop(&m::FEUERSTELLE, f)],
        Role::Cook => {
            let who = &m::KOECHIN;
            vec![Part {
                model: who,
                frame: f,
                score: Some(score(who, place, 1, &[
                    (4, &[("Ruehren", 4)]),
                    (2, &[("Abschmecken", 1), ("Ruehren", 2)]),
                    (1, &[("Umschauen", 1), ("Ruehren", 3)]),
                ])?),
                held: vec![held(who, "Griff_R", &m::KOCHLOEFFEL, &["Ruehren", "Abschmecken"])?],
                wood: None,
            }]
        }
        Role::RoofCat { .. } => {
            let who = &m::KATZE;
            vec![Part {
                model: who,
                frame: f,
                score: Some(score(who, place, 1, &[
                    (5, &[("Schlafen", 9)]),
                    (2, &[("Sitzen", 2)]),
                    (1, &[("Sitzen", 1), ("Putzen", 2), ("Sitzen", 1)]),
                ])?),
                held: Vec::new(),
                wood: None,
            }]
        }
        Role::Dog => {
            let who = &m::HUND;
            vec![Part {
                model: who,
                frame: f,
                score: Some(score(who, place, 1, &[
                    (4, &[("Liegen", 3)]),
                    (3, &[("Liegen", 1), ("LiegenKopfHeben", 1), ("Liegen", 2)]),
                    (1, &[("Liegen", 1), ("Aufstehen", 1), ("Stehen", 2), ("Hinlegen", 1), ("Liegen", 2)]),
                ])?),
                held: Vec::new(),
                wood: None,
            }]
        }
        Role::Bird { .. } => {
            let who = &m::VOGEL;
            vec![Part {
                model: who,
                frame: f,
                score: Some(score(who, place, 1, &[
                    (4, &[("Sitzen", 2)]),
                    (3, &[("Singen", 1), ("Sitzen", 1), ("Singen", 2)]),
                    (2, &[("Sitzen", 1), ("Putzen", 1)]),
                ])?),
                held: Vec::new(),
                wood: None,
            }]
        }
        Role::ShoreAngler | Role::BoatAngler => {
            let boat = place.role == Role::BoatAngler;
            let who = if boat { person(2) } else { &m::ANGLERIN };
            let (wait, cast, pull) = if boat {
                ("AngelnSitzen", "AuswerfenSitzen", "EinholenSitzen")
            } else {
                ("Angeln", "Auswerfen", "Einholen")
            };
            let (at, yaw) = if boat { m::ANKER_BOOT } else { (DVec3::ZERO, 0.) };
            let mut out = Vec::new();
            if boat {
                out.push(Part::prop(&m::RUDERBOOT, f));
            }
            out.push(Part {
                model: who,
                frame: f.child(at, yaw),
                score: Some(score(who, place, 1, &[
                    (3, &[(cast, 1), (wait, 5), (pull, 1)]),
                    (2, &[(cast, 1), (wait, 8), (pull, 1)]),
                ])?),
                held: vec![held(who, "Griff_R", &m::ANGELRUTE, &[wait, cast, pull])?],
                wood: None,
            });
            out
        }
        Role::Wild(species) => vec![Part {
            model: animal(species), frame: f, score: Some(calm(species, place)?), held: Vec::new(), wood: None,
        }],
    })
}

/// One half between the block (`k` = 0) and its resting place (`k` = 1).
fn tumble(body: &Frame, side: f64, lift: f64, k: f64) -> Frame {
    let rest = DVec3::new(if side > 0. { 0.40 } else { -0.60 }, 0.012 + lift, if side > 0. { -0.70 } else { -0.66 });
    let from = m::SCHEIT[1];
    let mut at = from.lerp(rest, k);
    at.y = from.y + (rest.y - from.y) * k * k + 0.10 * (1. - k) * k * 4. * 0.5;
    // The split face (-X of the half) ends up on the ground.
    let start = body.child(at, if side > 0. { 0. } else { std::f64::consts::PI });
    let turn = |d: DVec3, a: f64| {
        let axis = start.back;
        d * a.cos() + axis.cross(d) * a.sin() + axis * axis.dot(d) * (1. - a.cos())
    };
    let a = std::f64::consts::FRAC_PI_2 * k;
    Frame { origin: start.origin, right: turn(start.right, a), up: turn(start.up, a), back: start.back }
}
/// Up direction of the ground under four paws, `reach` metres around.
pub fn lean(f: &Frame, reach: f64, ground: impl Fn(DVec3) -> Option<f64>) -> Option<DVec3> {
    let on = |d: DVec3| { let n = (f.origin + d * reach).normalize(); Some(n * ground(n)?) };
    let ahead = on(-f.back)? - on(f.back)?;
    let side = on(f.right)? - on(-f.right)?;
    side.cross(ahead).try_normalize().filter(|n| n.dot(f.origin.normalize()) > 0.8)
}
/// Puts everything that stands on its own onto the real ground. A figure and
/// the furniture it touches keep their exact distance.
pub fn settle(role: Role, parts: &mut [Part], ground: impl Fn(DVec3) -> Option<f64>) {
    if role == Role::Dog {
        for p in parts {
            if let Some(up) = lean(&p.frame, 0.4, &ground) {
                p.frame = Frame::looking(p.frame.origin, up, -p.frame.back).unwrap_or(p.frame);
            }
        }
        return;
    }
    if !matches!(role, Role::Woodyard | Role::Talk { .. }) {
        return;
    }
    let drop = |f: &Frame| ground(f.origin.normalize()).map_or(0., |r| r - f.origin.length());
    let Some(body) = parts.iter().find(|p| p.score.is_some()).map(|p| p.frame) else { return };
    // Height of the figure's own ground plane below a point.
    let level = |p: DVec3| p + body.up * body.up.dot(body.origin - p);
    for p in parts {
        match &mut p.wood {
            Some(Wood::Half(side, lift)) => {
                let rest = tumble(&body, *side, 0., 1.).origin;
                *lift = ground(rest.normalize()).map_or(0., |r| r - level(rest).length());
            }
            Some(Wood::Whole) => {}
            None if role == Role::Woodyard && (p.score.is_some() || std::ptr::eq(p.model, &m::HACKKLOTZ)) => {}
            None if role == Role::Woodyard && !std::ptr::eq(p.model, &m::HOLZLAGER) => {
                let at = p.frame.origin;
                let by = ground(at.normalize()).map_or(0., |r| r - level(at).length());
                p.frame.origin += body.up * by;
            }
            None => p.frame.origin += p.frame.up * drop(&p.frame),
        }
    }
}
const FALL_S: f32 = 0.42;
/// Where a loose piece is right now; `None` = not there.
pub fn loose(figure: &Part, wood: Wood, t: f64) -> Option<Frame> {
    let score = figure.score.as_ref()?;
    let (clip, into, before) = score.beat(t);
    let clips = figure.model.clips;
    let on_block = || figure.frame.child(m::SCHEIT[1], 0.);
    match (clips[clip].name, wood) {
        ("HolzGreifen", Wood::Whole) if into >= m::SCHEIT_HAND_S.1 => Some(on_block()),
        ("Hacken", wood) if clips[before].name == "HolzGreifen" => {
            let after = into - clips[clip].event_s?;
            match wood {
                Wood::Whole => (after < 0.).then(on_block),
                Wood::Half(side, lift) => (0. ..FALL_S).contains(&after).then(|| tumble(&figure.frame, side, lift, f64::from(after / FALL_S))),
            }
        }
        _ => None,
    }
}

pub fn animal(species: Species) -> &'static Model {
    match species {
        Species::Fox => &m::FUCHS,
        Species::Hare => &m::HASE,
        Species::Deer => &m::REH,
    }
}
fn calm(species: Species, place: &Place) -> Option<Score> {
    let who = animal(species);
    match species {
        Species::Fox => score(who, place, 1, &[(2, &[("Stehen", 1)]), (3, &[("Schnuppern", 2)])]),
        Species::Hare => score(who, place, 1, &[(2, &[("Sitzen", 2)]), (3, &[("Fressen", 2)])]),
        Species::Deer => score(who, place, 1, &[(2, &[("Stehen", 1)]), (4, &[("Fressen", 3)])]),
    }
}
/// Clip that belongs to an animal that is no longer calm.
pub fn reaction(species: Species, mood: Mood, speed: f64) -> Option<usize> {
    let who = animal(species);
    let trot = match species {
        Species::Fox => "Traben",
        Species::Hare => "Hoppeln",
        Species::Deer => "Gehen",
    };
    match mood {
        _ if speed > 2.2 => who.clip("Rennen"),
        _ if speed > 0.08 => who.clip(trot),
        Mood::Calm => None,
        _ => who.clip("Aufmerken"),
    }
}

/// Wing work over one round, crossfading from and back to the perch pose.
pub fn wings(model: &Model, f: &super::flight::Flight, calm: super::score::Mix) -> Vec<(usize, f32, f32)> {
    use super::score::ease;
    let clip = |n| model.clip(n).unwrap_or(0);
    let (up, down) = (clip("Abflug"), clip("Landen"));
    let (since, left) = (f.since_s as f32, f.left_s as f32);
    let (long_up, long_down) = (model.clips[up].seconds, model.clips[down].seconds);
    let start = 1. - ease((since - long_up + 0.18) / 0.18);
    let end = 1. - ease((left - long_down) / 0.22);
    let air = (1. - start) * (1. - end);
    let rest = 1. - ease(since / 0.12);
    let mut out: Vec<_> = calm.iter().map(|&(c, t, w)| (c, t, w * rest)).collect();
    out.push((up, since.min(long_up), start * (1. - rest)));
    out.push((down, (long_down - left).max(0.), end));
    for (name, w) in [("Fliegen", 1. - f.glide), ("Gleiten", f.glide)] {
        let c = clip(name);
        out.push((c, since % model.clips[c].seconds, air * w));
    }
    out
}

/// How far the line is out, 0 at the rod tip and 1 lying on the water.
pub fn line_out(model: &Model, mix: super::score::Mix) -> f32 {
    use super::score::ease;
    mix.iter().map(|&(clip, t, w)| {
        let c = &model.clips[clip];
        w * match c.name {
            n if n.starts_with("Angeln") => 1.,
            n if n.starts_with("Auswerfen") => {
                let down = c.event_s.unwrap_or(c.seconds * 0.7);
                ease((t - m::WURF_S) / (down - m::WURF_S).max(0.2))
            }
            n if n.starts_with("Einholen") => 1. - ease((t - m::EINHOLEN_S.0 * 0.6) / (m::EINHOLEN_S.1 - m::EINHOLEN_S.0)),
            _ => 0.,
        }
    }).sum::<f32>().clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::lifecycle::LifeId;
    fn place(role: Role, slot: u16) -> Place {
        Place {
            id: LifeId { seed: 5, place: 8, slot }, role, village: None, thaw: vec![], roof: None, needs_warm_village: false, water_m: None,
            frame: Frame { origin: DVec3::Y * 1000., right: DVec3::X, up: DVec3::Y, back: DVec3::Z },
        }
    }
    const ROLES: &[Role] = &[
        Role::Woodyard, Role::Bench, Role::Talk { heads: 2 }, Role::Talk { heads: 3 }, Role::Fire, Role::Cook,
        Role::RoofCat { spot: 0 }, Role::Dog, Role::Bird { spot: 0 }, Role::ShoreAngler, Role::BoatAngler,
        Role::Wild(Species::Fox), Role::Wild(Species::Hare), Role::Wild(Species::Deer),
    ];
    #[test]
    fn every_role_finds_all_its_models_and_clips() {
        for role in ROLES {
            for slot in 0..12 {
                let parts = cast(&place(*role, slot)).unwrap_or_else(|| panic!("{role:?}"));
                for p in &parts {
                    assert!(p.score.is_some() || p.model.clips.is_empty() || p.wood.is_some(), "{role:?} stands still");
                    let h = p.hull();
                    assert!((0..3).all(|i| h[i] < h[i + 3]), "{role:?} {}", p.model.stem);
                }
            }
        }
        for s in [Species::Fox, Species::Hare, Species::Deer] {
            for (mood, speed) in [(Mood::Alert { left_s: 0. }, 0.), (Mood::Flee { run_m: 0. }, 5.), (Mood::Calm, 1.)] {
                assert!(reaction(s, mood, speed).is_some());
            }
        }
    }
    #[test]
    fn animals_lie_along_the_slope() {
        let mut parts = cast(&place(Role::Dog, 0)).unwrap();
        let radius = parts[0].frame.origin.length();
        settle(Role::Dog, &mut parts, |d| Some(radius + 0.2 * d.x * radius));
        let up = parts[0].frame.up;
        assert!((up.angle_between(parts[0].frame.origin) - 0.2_f64.atan()).abs() < 0.01, "{up}");
        assert!(up.x < 0.);
    }
    #[test]
    fn loose_wood_and_people_rest_on_sloping_ground() {
        for role in [Role::Woodyard, Role::Talk { heads: 3 }] {
            let mut parts = cast(&place(role, 3)).unwrap();
            let radius = parts[0].frame.origin.length();
            let ground = |d: DVec3| Some(radius + 0.12 * d.x * radius);
            settle(role, &mut parts, ground);
            let body = parts.iter().find(|p| p.score.is_some()).unwrap().clone();
            for p in &parts {
                let (at, above) = match p.wood {
                    Some(Wood::Half(side, lift)) => (tumble(&body.frame, side, lift, 1.).origin, 0.012),
                    Some(Wood::Whole) => continue,
                    None if role == Role::Woodyard && p.score.is_some() => continue,
                    None if std::ptr::eq(p.model, &m::HOLZSCHEIT) => (p.frame.origin, m::SCHEIT[0].y),
                    None if std::ptr::eq(p.model, &m::HOLZSCHEIT_HALB) => (p.frame.origin, 0.012),
                    None => (p.frame.origin, 0.),
                };
                let gap = at.length() - ground(at.normalize()).unwrap();
                assert!((gap - above).abs() < 0.004, "{role:?} {} {gap}", p.model.stem);
            }
        }
    }
    #[test]
    fn people_in_a_group_are_different_and_face_each_other() {
        for slot in 0..20 {
            let parts = cast(&place(Role::Talk { heads: 3 }, slot)).unwrap();
            for (i, a) in parts.iter().enumerate() {
                let look = -a.frame.back;
                let to = DVec3::Y * 1000. - a.frame.origin;
                assert!(look.dot(to.normalize()) > 0.99);
                for b in &parts[i + 1..] {
                    assert!(!std::ptr::eq(a.model, b.model) && a.frame.origin.distance(b.frame.origin) > 0.9);
                }
            }
        }
    }
    #[test]
    fn a_log_is_carried_placed_split_and_never_gets_lost() {
        let parts = cast(&place(Role::Woodyard, 3)).unwrap();
        let who = parts.iter().find(|p| p.score.is_some()).unwrap();
        let (grab, chop) = (who.model.clip("HolzGreifen").unwrap(), who.model.clip("Hacken").unwrap());
        let (mut split, mut last) = (0, None);
        for i in 0..40_000 {
            let t = f64::from(i) / 100.;
            let (clip, into, before) = who.score.as_ref().unwrap().beat(t);
            let hand = clip == grab && (m::SCHEIT_HAND_S.0..m::SCHEIT_HAND_S.1).contains(&into);
            let block = loose(who, Wood::Whole, t).is_some();
            let half = [1., -1.].map(|s| loose(who, Wood::Half(s, 0.), t));
            assert!(usize::from(hand) + usize::from(block) + usize::from(half[0].is_some()) <= 1, "{t}");
            assert!(clip != chop || before == grab, "a blow without a log");
            if let (Some(a), Some(b)) = (half[0], last) {
                let _: (Frame, Frame) = (a, b);
                assert!(a.origin.distance(b.origin) < 0.06, "{}", a.origin.distance(b.origin));
            }
            split += usize::from(half[0].is_some() && last.is_none());
            last = half[0];
        }
        assert!(split > 15, "{split}");
        let rest = tumble(&who.frame, 1., 0., 1.);
        assert!((rest.right.dot(DVec3::Y)).abs() > 0.999, "{rest:?}");
    }
}
