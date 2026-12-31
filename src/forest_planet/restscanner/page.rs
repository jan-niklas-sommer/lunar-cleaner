//! One model for the Lunex layout, hit testing, keyboard actions and
//! bilingual display. It contains no render resource or writable world.
use super::{
    areas::Scope,
    chart::{self, View},
    survey::{List, Order, Source, Target, ToolRate},
};
use crate::{global_decor_stream::DecorId, global_map_adapter::GlobalMapFrame, locale::Language};
use bevy::prelude::{Rect, Resource, Vec2};

pub(crate) const SIZE: Vec2 = Vec2::new(1160., 660.);
pub(crate) const MAP: Vec2 = Vec2::new(300., 317.);
pub(crate) const DIAMETER: f32 = 366.;
pub const ROWS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Toggle,
    Area,
    Order,
    Radius,
    Zoom,
    Route,
    Pick(usize),
    Prev,
    Next,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub(crate) id: usize,
    pub(crate) title: String,
    pub(crate) right: String,
    pub(crate) note: String,
    pub(crate) pin: Option<Vec2>,
}
#[derive(Clone, Debug, PartialEq, Resource, Default)]
pub struct Page {
    pub map: bool,
    pub scope: Scope,
    pub shortcut: bool,
    pub open: bool,
    pub lang: Language,
    pub hover: Option<Action>,
    pub chart: bool,
    pub detail: bool,
    pub near: bool,
    pub order: Order,
    pub route: bool,
    pub route_count: usize,
    /// A valid current collision read actually allowed the route probe.
    pub route_checked: bool,
    pub selected: usize,
    pub count: usize,
    pub ready: bool,
    pub limited: bool,
    pub objects_ready: bool,
    pub radius: String,
    pub progress: String,
    pub context: String,
    pub footer: String,
    pub can_zoom: bool,
    pub can_route: bool,
    pub lines: Vec<Line>,
}

pub fn distance(lang: Language, m: f64) -> String {
    if m > 0. && m < 0.01 {
        return lang.text("< 1 cm", "< 1 cm").into();
    }
    if m >= 1000. {
        return format!("{} km", lang.plain_decimal(m / 1000., 2));
    }
    if m < 1. {
        format!("{} cm", lang.plain_decimal(m * 100., 0))
    } else {
        format!("{} m", lang.plain_decimal(m, 1))
    }
}

pub fn area(lang: Language, m: f64) -> String {
    if m == 0. {
        return "0 m²".into();
    }
    if m < 0.00000001 {
        return format!("< {} mm²", lang.plain_decimal(0.01, 2));
    }
    let (n, d, u) = if m >= 1e6 {
        (m / 1e6, 2, "km²")
    } else if m < 0.0001 {
        (m * 1e6, 2, "mm²")
    } else if m < 0.1 {
        (m * 1e4, 1, "cm²")
    } else if m < 10. {
        (m, 2, "m²")
    } else {
        (m, 1, "m²")
    };
    format!("{} {u}", lang.plain_decimal(n, d))
}

fn plant_label(kind: Option<crate::layout::VegetationKind>, l: Language) -> &'static str {
    use crate::layout::VegetationKind::*;
    match kind {
        Some(Conifer) => l.text("Nadelbaum", "Conifer"),
        Some(Broadleaf) => l.text("Laubbaum", "Broadleaf tree"),
        Some(Birch) => l.text("Birke", "Birch"),
        Some(Deadwood) => l.text("Totholz", "Deadwood"),
        Some(ShorePlant) => l.text("Uferpflanze", "Shore plant"),
        Some(AridRock) => l.text("Fels", "Rock"),
        Some(_) => l.text("Pflanze", "Plant"),
        None => l.text("Baum oder Pflanze", "Tree or plant"),
    }
}
pub fn title(t: Target, l: Language) -> &'static str {
    match t.source {
        Source::Soil(p) if p.exact.is_some() => l.text("Zielzelle", "Target cell"),
        Source::Soil(p) if p.detail => l.text("Frostrest", "Frost patch"),
        Source::Soil(p) if p.worked => l.text("Schneerand", "Snow edge"),
        Source::Soil(_) => l.text("Schneefeld", "Snowfield"),
        Source::Coating(o) => match o.site.id {
            DecorId::Building(_) => l.text("Gebäude", "Building"),
            DecorId::Vegetation(_) => plant_label(o.vegetation, l),
            _ => l.text("Objekt", "Object"),
        },
    }
}
pub fn effort(l: Language, t: Target, rate: Option<ToolRate>) -> String {
    let Source::Soil(p) = t.source else {
        return l.text("Ansatz prüfen", "Check angle").into();
    };
    let Some(s) = rate.and_then(|r| r.effort_s(p.area_m2)) else {
        return l.text("Zeit offen", "Time unknown").into();
    };
    if s < 0.1 {
        return format!("< {} s", l.plain_decimal(0.1, 1));
    }
    if s < 60. {
        return format!("~{} s", l.plain_decimal(s, 1));
    }
    if s < 3600. {
        format!("~{} min", l.plain_decimal(s / 60., 1))
    } else {
        format!("~{} h", l.plain_decimal(s / 3600., 1))
    }
}
fn coating(coverage: f32, l: Language) -> String {
    if coverage == 1. {
        return l.text("Voller Belag", "Full coating").into();
    }
    let unit = l.text("Belag", "coating");
    if coverage < 0.01 {
        return format!("<1 % {unit}");
    }
    format!("{} % {unit}", (coverage * 100.).floor() as u32)
}
fn item(t: Target, rate: Option<ToolRate>, l: Language) -> String {
    match t.source {
        Source::Soil(p) => format!("{}   ·   {}", area(l, p.area_m2), effort(l, t, rate)),
        Source::Coating(o) => {
            format!(
                "{}   ·   {}",
                coating(o.coverage, l),
                l.text("Winkel prüfen", "Check angle")
            )
        }
    }
}

pub fn progress(frame: &GlobalMapFrame, l: Language) -> String {
    // Do not infer completion from an empty local search or an intermediate
    // "restored" village milestone. Only the canonical integer remainder.
    if let Some(v) = frame.story.nearby.and_then(|p| {
        frame
            .villages
            .iter()
            .find(|v| v.anchor.id.0 == p.progress.id)
    }) {
        format!(
            "{} {}   ·   {} {}",
            l.text("Dorf", "Village"),
            v.anchor.id.0,
            area(l, v.remaining.as_m2()),
            l.text("übrig", "left")
        )
    } else {
        format!(
            "{}   ·   {} {}",
            l.text("Waldplanet", "Forest planet"),
            area(l, frame.remaining.as_m2()),
            l.text("übrig", "left")
        )
    }
}
impl Page {
    pub fn fill(
        &mut self,
        rows: &[Target],
        list: &List,
        rate: Option<ToolRate>,
        view: Option<View>,
    ) {
        let l = self.lang;
        let offset = self.selected / ROWS * ROWS;
        self.count = rows.len();
        self.ready = list.settled;
        self.limited = list.limited;
        self.can_zoom = rows
            .get(self.selected)
            .is_some_and(|t| matches!(t.source, Source::Soil(_)));
        self.can_route = self.scope == Scope::Here
            && !self.detail
            && list.settled
            && list
                .rows
                .iter()
                .any(|t| matches!(t.source, Source::Soil(_)));
        let sectors = if list.sectors == 1 {
            l.text("Sektor", "sector")
        } else {
            l.text("Sektoren", "sectors")
        };
        self.context = if list.limited {
            l.text(
                "Suche begrenzt · Bereich verkleinern",
                "Search limited · Narrow the area",
            )
            .into()
        } else if !list.settled {
            l.text("Untersuche den Boden …", "Checking the ground …")
                .into()
        } else if self.scope != Scope::Here {
            format!(
                "{} {}   ·   {}",
                list.sectors,
                sectors,
                l.text("Fernansicht", "Remote view")
            )
        } else if self.route {
            if !self.route_checked {
                l.text("Wegprüfung ausstehend", "Route not checked").into()
            } else if self.route_count == 0 {
                l.text(
                    "Kein bestätigter Wegabschnitt",
                    "No confirmed path section",
                )
                .into()
            } else {
                format!(
                    "{} {}   ·   {}",
                    self.route_count,
                    if self.route_count == 1 {
                        l.text("Station", "stop")
                    } else {
                        l.text("Stationen", "stops")
                    },
                    l.text("Weg unsicher", "Tentative path")
                )
            }
        } else if !self.objects_ready {
            format!("{} {}   ·   {}", list.sectors, sectors,
                l.text("Objekte offen", "Object checks pending"))
        } else {
            format!(
                "{} {}   ·   {} {}",
                list.sectors,
                sectors,
                list.objects,
                if list.objects == 1 {
                    l.text("Kontakt", "contact")
                } else {
                    l.text("Kontakte", "contacts")
                }
            )
        };
        self.lines = rows
            .iter()
            .enumerate()
            .skip(offset)
            .take(ROWS)
            .map(|(i, &t)| Line {
                id: i,
                title: title(t, l).into(),
                right: distance(l, t.distance_m),
                note: item(t, rate, l),
                pin: view
                    .filter(|v| v.detail.is_none() && v.contains(t.dir))
                    .map(|v| {
                        MAP + (v.point(t.dir) / chart::SIDE as f32 - Vec2::splat(0.5)) * DIAMETER
                    }),
            })
            .collect();
    }
    /// Empty local results are not a certification of the whole object's frost.
    pub(crate) fn empty_label(&self) -> &'static str {
        let l = self.lang;
        if self.limited {
            l.text("Suche unvollständig", "Search incomplete")
        } else if !self.ready {
            l.text("Suche läuft …", "Looking for traces …")
        } else if self.order == Order::Objects {
            if self.objects_ready {
                l.text("Kein bestätigter Objektkontakt", "No verified object contact")
            } else {
                l.text("Objektprüfung ausstehend", "Awaiting object checks")
            }
        } else if self.scope != Scope::Here {
            l.text("Kein Bodenfund im Suchfenster", "No ground match in range")
        } else if !self.objects_ready {
            l.text("Kein Bodenfund · Objekte offen", "No ground match · Objects pending")
        } else {
            l.text("Kein bestätigter Fund im Fenster", "No verified match in range")
        }
    }
    pub fn lens_pixel(&self, size: Vec2, cursor: Vec2) -> Option<Vec2> {
        if !self.map
            || !self.open
            || !self.detail
            || !self.chart
            || !size.is_finite()
            || !cursor.is_finite()
        {
            return None;
        }
        let (origin, zoom) = fit(size);
        if zoom <= 0. {
            return None;
        }
        let paper = (cursor - origin) / zoom;
        Some(((paper - MAP) / DIAMETER + Vec2::splat(0.5)) * chart::SIDE as f32)
    }
    pub fn hit(&self, size: Vec2, cursor: Vec2) -> Option<Action> {
        if !self.map || !cursor.is_finite() || !size.is_finite() {
            return None;
        }
        if !self.open {
            return tab(size).contains(cursor).then_some(Action::Toggle);
        }
        let (origin, z) = fit(size);
        if z <= 0. {
            return None;
        }
        let p = (cursor - origin) / z;
        for (n, item) in self.lines.iter().enumerate() {
            if row(n).contains(p) {
                return Some(Action::Pick(item.id));
            }
        }
        let pins = self.pins();
        for (id, _, at) in pins {
            if at.distance_squared(p) <= 16. * 16. {
                return Some(Action::Pick(id));
            }
        }
        buttons()
            .into_iter()
            .find(|(a, r)| self.enabled(*a) && r.contains(p))
            .map(|(a, _)| a)
    }
    pub(crate) fn enabled(&self, a: Action) -> bool {
        match a {
            Action::Prev | Action::Next => self.count > 1,
            Action::Zoom => self.can_zoom,
            Action::Route => self.can_route || self.route,
            _ => true,
        }
    }
    pub(crate) fn pins(&self) -> Vec<(usize, Vec2, Vec2)> {
        // Spread only the numbered paper labels. Leader lines still end on
        // actual points; no displacement of the position used by gameplay.
        let mut result = Vec::new();
        for line in &self.lines {
            let Some(point) = line.pin else { continue };
            let mut placed = None;
            'p: for radius in [0., 29., 43., 62., 83.] {
                for k in 0..16 {
                    let a = k as f32 * std::f32::consts::TAU / 16.;
                    let pos = point + Vec2::new(a.sin(), -a.cos()) * radius;
                    if pos.distance(MAP) > DIAMETER / 2. - 10. || pos.distance(MAP) < 25. {
                        continue;
                    }
                    if result
                        .iter()
                        .any(|(_, _, other): &(usize, Vec2, Vec2)| other.distance(pos) < 32.)
                    {
                        continue;
                    }
                    placed = Some(pos);
                    break 'p;
                }
            }
            if let Some(pos) = placed {
                result.push((line.id, point, pos));
            }
        }
        result
    }
}

pub fn fit(size: Vec2) -> (Vec2, f32) {
    let fit = (size / SIZE).min_element() * 0.965;
    let zoom = if (1.0..1.12).contains(&fit) { 1. } else { fit };
    ((size - SIZE * zoom) * 0.5, zoom)
}
pub(crate) fn tab(size: Vec2) -> Rect {
    Rect::from_center_size(Vec2::new(size.x * 0.5, 24.), Vec2::new(208., 40.))
}
pub(crate) fn row(i: usize) -> Rect {
    let top = 154. + 66. * i as f32;
    Rect::new(632., top, 1068., top + 62.)
}
pub(crate) fn buttons() -> [(Action, Rect); 8] {
    [
        (Action::Area, Rect::new(282., 496., 528., 543.)),
        (Action::Toggle, Rect::new(830., 544., 1071., 598.)),
        (Action::Radius, Rect::new(79., 553., 302., 602.)),
        (Action::Zoom, Rect::new(317., 553., 525., 602.)),
        (Action::Order, Rect::new(622., 48., 932., 103.)),
        (Action::Route, Rect::new(626., 544., 824., 598.)),
        (Action::Prev, Rect::new(953., 48., 1008., 102.)),
        (Action::Next, Rect::new(1011., 48., 1069., 102.)),
    ]
}

#[path = "percent.rs"]
mod frost_percent;
pub use frost_percent::thawed_percent;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thaw::FULL_FROST;

    #[test]
    fn single_contacts_read_as_local_frost_and_never_as_completion() {
        let mut p = Page::default();
        let list = List {
            sectors: 1,
            objects: 1,
            settled: true,
            ..Default::default()
        };
        for l in [Language::De, Language::En] {
            p.lang = l;
            p.route = false;
            p.objects_ready = true;
            p.fill(&[], &list, None, None);
            assert_eq!(
                p.context,
                l.text("1 Sektor   ·   1 Kontakt", "1 sector   ·   1 contact")
            );
            p.route = true;
            p.route_count = 1;
            p.route_checked = true;
            p.fill(&[], &list, None, None);
            assert_eq!(
                p.context,
                l.text(
                    "1 Station   ·   Weg unsicher",
                    "1 stop   ·   Tentative path"
                )
            );
            assert_eq!(coating(1., l), l.text("Voller Belag", "Full coating"));
            assert!(coating(0.99999994, l).starts_with("99 %"));
            assert!(coating(0.01, l).starts_with("1 %"));
            assert!(coating(0.000024422148, l).starts_with("<1 %"));
            assert_eq!(
                plant_label(Some(crate::layout::VegetationKind::Conifer), l),
                l.text("Nadelbaum", "Conifer")
            );
        }
    }

    #[test]
    fn incomplete_object_and_route_reads_never_advertise_clear_or_blocked() {
        let list = List { settled: true, ..Default::default() };
        for l in [Language::De, Language::En] {
            let mut p = Page { lang: l, ..Default::default() };
            p.fill(&[], &list, None, None);
            assert!(p.context.ends_with(l.text("Objekte offen", "Object checks pending")));
            assert_eq!(p.empty_label(), l.text("Kein Bodenfund · Objekte offen", "No ground match · Objects pending"));
            p.order = Order::Objects;
            assert_eq!(p.empty_label(), l.text("Objektprüfung ausstehend", "Awaiting object checks"));
            p.objects_ready = true;
            assert_eq!(p.empty_label(), l.text("Kein bestätigter Objektkontakt", "No verified object contact"));
            p.limited = true;
            assert_eq!(p.empty_label(), l.text("Suche unvollständig", "Search incomplete"));
            p.route = true;
            p.route_checked = false;
            p.fill(&[], &list, None, None);
            assert_eq!(p.context, l.text("Wegprüfung ausstehend", "Route not checked"));
            p.route_checked = true;
            p.fill(&[], &list, None, None);
            assert_eq!(p.context, l.text("Kein bestätigter Wegabschnitt", "No confirmed path section"));
        }
    }

    #[test]
    fn percentages_and_units_do_not_hide_the_last_quantum() {
        assert_eq!(thawed_percent(0), 100);
        assert_eq!(thawed_percent(1), 99);
        for f in 1..=FULL_FROST {
            assert!(thawed_percent(f) < 100);
        }
        for l in [Language::De, Language::En] {
            assert_eq!(area(l, 0.), "0 m²");
            assert!(area(l, 1e-14).starts_with("< "));
            assert!(area(l, 1.07264e-7).ends_with("mm²"));
            assert!(area(l, 0.001).ends_with("cm²"));
            assert_eq!(distance(l, 0.003), "< 1 cm");
            assert!(distance(l, 12345.).ends_with(" km"));
        }
        assert_eq!(area(Language::De, 1.07264e-7), "0,11 mm²");
        assert_eq!(area(Language::En, 1.07264e-7), "0.11 mm²");
    }

    #[test]
    fn mouse_keyboard_and_pin_indices_remain_identical_across_fit_and_scale() {
        let mut p = Page {
            map: true,
            open: true,
            count: 12,
            selected: 8,
            can_zoom: true,
            can_route: true,
            ..Default::default()
        };
        p.lines = (8..12)
            .map(|id| Line {
                id,
                title: "Baum oder Pflanze".into(),
                right: "999,9 m".into(),
                note: "Objektkontakt".into(),
                pin: Some(MAP + Vec2::splat(1.)),
            })
            .collect();
        let pins = p.pins();
        assert_eq!(pins.len(), 4);
        for (i, (id, actual, at)) in pins.iter().enumerate() {
            assert_eq!((*id, *actual), (8 + i, MAP + Vec2::splat(1.)));
            for &(_, _, other) in &pins[..i] {
                assert!(at.distance(other) >= 32.);
            }
        }
        for physical in [
            Vec2::new(1280., 720.),
            Vec2::new(1720., 720.),
            Vec2::new(3440., 1440.),
            Vec2::new(1024., 768.),
        ] {
            for scale in [1., 1.25, 1.5, 2.] {
                let size = physical / scale;
                let (origin, z) = fit(size);
                assert!(origin.min_element() >= 0.);
                let hit = |pos: Vec2| p.hit(size, origin + pos * z);
                for (i, (id, _, at)) in pins.iter().enumerate() {
                    assert_eq!(hit(row(i).center()), Some(Action::Pick(*id)));
                    assert_eq!(hit(*at), Some(Action::Pick(*id)));
                }
                for (a, r) in buttons() {
                    assert_eq!(hit(r.center()), Some(a));
                    assert_eq!(hit(r.min + Vec2::splat(1.)), Some(a));
                    assert_eq!(hit(r.max - Vec2::splat(1.)), Some(a));
                }
                assert_eq!(hit(Vec2::ZERO), None);
                assert_eq!(hit(Vec2::NAN), None);
            }
        }
        p.open = false;
        assert_eq!(p.hit(SIZE, tab(SIZE).center()), Some(Action::Toggle));
        p.map = false;
        assert_eq!(p.hit(SIZE, tab(SIZE).center()), None);
    }

    #[test]
    fn disabled_loupe_and_route_never_respond_to_clicks() {
        let p = Page {
            map: true,
            open: true,
            ..Default::default()
        };
        let size = Vec2::new(1280., 720.);
        let (origin, z) = fit(size);
        for (a, r) in buttons() {
            if matches!(
                a,
                Action::Zoom | Action::Route | Action::Prev | Action::Next
            ) {
                assert_eq!(p.hit(size, origin + r.center() * z), None);
            }
        }
    }
}
