//! One transient bearing. The true cell/site is projected with the existing
//! camera after propagation. It is never a through-wall hit confirmation.
use super::{
    book::{self, Art, rect},
    chart,
};
use crate::{
    GlobalCamera, Pilot, cozy_menu::FieldbookCamera, locale::Language, restscanner::survey::Target,
    transport::BodyPose,
};
use bevy::{math::DVec3, prelude::*, window::PrimaryWindow};

// Purely visual envelope, with a still alternative. No gameplay timing,
// cooldown, input lock, or change in access to a tool.
const DISPLAY: f32 = 4.;
const WIDTH: f32 = 348.;
pub fn finished(elapsed: f32) -> bool {
    elapsed >= DISPLAY
}

#[derive(Resource, Default, PartialEq)]
pub struct Echo {
    pub active: bool,
    site: Option<DVec3>,
    contact: bool,
    bearing: Vec2,
    title: String,
    text: String,
    phase: f32,
    quiet: bool,
    remote: bool,
    map: String,
}

impl Echo {
    pub(super) fn marked(&self) -> bool {
        self.active && self.site.is_some()
    }

    pub(super) fn ground_contact(&self) -> Option<DVec3> {
        self.site.filter(|_| self.active && self.contact)
    }
    pub(super) fn approach(&mut self, advice: crate::restscanner::sight::Advice, l: Language) {
        use crate::restscanner::sight::Advice;
        self.contact = matches!(advice, Advice::Contact { .. });
        match advice {
            Advice::Bearing | Advice::Contact { rim: false, .. } => {}
            Advice::Searching => self.text = l.text("Prüfe Ansatz …", "Checking angle …").into(),
            Advice::Nearer => self.text = l.text("Näher herangehen", "Move closer").into(),
            Advice::CheckAngle => self.text = l.text("Winkel wechseln", "Change angle").into(),
            Advice::Contact { rim: true, .. } => {
                self.text = l.text("Am Rand ansetzen", "Aim at the rim").into()
            }
        }
    }

    /// A cell acknowledgement carries no sector, village or reward claim.
    /// Remove the guide immediately instead of jumping to an unrelated hit.
    pub(super) fn cell_cleared(&mut self, l: Language) {
        self.site = None;
        self.bearing = Vec2::ZERO;
        self.title = l.text("Zielzelle frei", "Target cell clear").into();
        self.text = l.text("Peilung beendet", "Bearing ended").into();
    }

    pub fn new(
        target: Option<(Target, DVec3)>,
        pose: BodyPose,
        l: Language,
        elapsed: f32,
        quiet: bool,
        settled: bool,
        limited: bool,
        objects_ready: bool,
        order: crate::restscanner::survey::Order,
        local: bool,
        map: Option<String>,
    ) -> Self {
        let hint = l.text("Karte", "Map");
        let map = map
            .filter(|s| s.chars().count() <= 3)
            .map_or_else(|| hint.to_string(), |s| format!("{s} {hint}"));
        let mut echo = Self {
            active: true,
            remote: !local,
            map,
            phase: (elapsed / DISPLAY).clamp(0., 1.),
            quiet,
            ..default()
        };
        if let Some((t, p)) = target {
            let v = p - DVec3::from_array(pose.camera_origin);
            echo.site = Some(p);
            echo.bearing = Vec2::new(
                v.dot(DVec3::from_array(pose.camera_right)) as f32,
                -v.dot(DVec3::from_array(pose.camera_up)) as f32,
            );
            if !local {
                let up = DVec3::from_array(pose.foot_body).normalize();
                let forward = DVec3::from_array(pose.heading);
                let tangent = Vec2::new(
                    t.dir.dot(forward.cross(up)) as f32,
                    -t.dir.dot(forward) as f32,
                );
                if tangent.length_squared() < 1e-20 {
                    echo.site = None;
                }
                echo.bearing = tangent;
            }
            echo.title = format!(
                "{}   ·   {}",
                book::title(t, l),
                book::distance(l, t.distance_m)
            );
            echo.text = if !local {
                l.text("Nur Peilung", "Bearing only").into()
            } else {
                match t.source {
                    crate::restscanner::survey::Source::Soil(p) => format!(
                        "{}   ·   {}",
                        book::area(l, p.area_m2),
                        l.text("Boden", "Ground")
                    ),
                    crate::restscanner::survey::Source::Coating(_) => l
                        .text("Belag · Winkel prüfen", "Coating · Check angle")
                        .into(),
                }
            };
        } else {
            echo.title = l.text("Frostspuren", "Frost traces").into();
            echo.text = if limited {
                l.text("Bereich verkleinern", "Narrow search area")
            } else if order == crate::restscanner::survey::Order::Objects {
                if objects_ready {
                    l.text("Kein bestätigter Kontakt", "No verified contact")
                } else {
                    l.text("Objektprüfung offen", "Object checks pending")
                }
            } else if !settled {
                l.text("Suche läuft …", "Scanning …")
            } else if local && !objects_ready {
                l.text("Kein Bodenfund · Objekte offen", "No ground match · Objects pending")
            } else {
                l.text("Kein bestätigter Fund", "No verified match")
            }
            .into();
        }
        echo
    }
}

#[derive(Resource)]
struct Signs {
    ring: Handle<Image>,
    arrow: Handle<Image>,
}
#[derive(Component)]
struct Layer;
#[derive(Component, PartialEq, Eq, Clone, Copy)]
enum Part {
    Ring,
    Arrow,
    Banner,
    Icon,
    Title,
    Note,
}

/// Painted broken compass arcs; draw once into a retained antialiased sprite.
fn ink(arrow: bool) -> Image {
    let side = 192;
    let mut px = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - Vec2::splat(96.);
            let r = p.length();
            let a = p.to_angle();
            let mut d = 1000.;
            let mut gold = false;
            if arrow {
                let b = p.y.abs();
                d = ((p.x - 41. + 1.06 * b).abs() - 18.).max(b - 52.);
                gold = true;
            } else {
                let ar = (a * 2.).sin().abs();
                let dot = (a * 16.).cos();
                let r = r + 0.68 * (a * 6.).sin() + 0.26 * (a * 11.).cos();
                if ar > 0.21 {
                    d = (r - 56.).abs() - 2.6;
                }
                if (a * 4.).cos() > 0.85 {
                    let mark = (r - 58.).abs() - 6.;
                    let width = (a * 4.).sin().abs() * 14. - 2.7;
                    let e = mark.max(width);
                    if e < d {
                        d = e;
                        gold = true;
                    }
                }
                if dot > 0.84 {
                    d = d.min(((r - 78.).abs() - 1.6).max((0.93 - dot) * 27.));
                }
            }
            if !arrow && r < 7. {
                d = r - 3.;
                gold = true;
            }
            if d > 5. {
                continue;
            }
            let col = if d > 0.6 {
                [19, 62, 69]
            } else if gold {
                [255, 190, 103]
            } else {
                [209, 255, 225]
            };
            let i = (y * side + x) * 4;
            px[i..i + 3].copy_from_slice(&col);
            px[i + 3] = (255. * (4.2 - d).clamp(0., 1.) * if d > 0.6 { 0.89 } else { 1. }) as u8;
        }
    }
    chart::texture(side, px)
}

pub fn install(app: &mut App) {
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let signs = Signs {
        ring: images.add(ink(false)),
        arrow: images.add(ink(true)),
    };
    app.insert_resource(signs)
        .init_resource::<Echo>()
        .add_systems(
            PostUpdate,
            paint
                .after(super::update)
                .after(TransformSystems::Propagate)
                .before(bevy::ui::UiSystems::Layout),
        );
}

fn spawn(c: &mut Commands, camera: Entity, a: &Art, signs: &Signs) {
    let parent = c
        .spawn((
            Layer,
            GlobalZIndex(75),
            UiTargetCamera(camera),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
        ))
        .id();
    for (part, tex) in [
        (Part::Ring, &signs.ring),
        (Part::Arrow, &signs.arrow),
        (Part::Banner, &a.slip),
        (Part::Icon, &a.lens),
    ] {
        c.spawn((
            ChildOf(parent),
            part,
            Pickable::IGNORE,
            ImageNode::new(tex.clone()).with_mode(if part == Part::Banner {
                crate::cozy_menu::brand::Plaque::Long.mode()
            } else {
                NodeImageMode::Stretch
            }),
            Node {
                display: Display::None,
                ..default()
            },
        ));
    }
    for (part, size) in [(Part::Title, 18.), (Part::Note, 15.)] {
        c.spawn((
            ChildOf(parent),
            part,
            Pickable::IGNORE,
            Text::new(""),
            TextLayout::no_wrap(),
            a.font(size, part == Part::Title),
            TextColor::default(),
            Node {
                display: Display::None,
                ..default()
            },
        ));
    }
}

fn paint(
    mut c: Commands,
    echo: Res<Echo>,
    art: Res<Art>,
    signs: Res<Signs>,
    cameras: Query<(&Camera, &GlobalTransform), With<GlobalCamera>>,
    pilot: Option<Res<Pilot>>,
    ui: Query<Entity, With<FieldbookCamera>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    layers: Query<Entity, With<Layer>>,
    mut parts: Query<(
        &Part,
        &mut Node,
        &mut UiTransform,
        Option<&mut ImageNode>,
        Option<&mut Text>,
        Option<&mut TextColor>,
    )>,
) {
    let view = ui
        .single()
        .ok()
        .zip(windows.single().ok())
        .filter(|_| echo.active);
    let Some((camera, window)) = view else {
        for e in &layers {
            c.entity(e).despawn();
        }
        return;
    };
    if layers.is_empty() {
        spawn(&mut c, camera, &art, &signs);
        return;
    }
    let size = window.size() / scale.0;
    let center = size * 0.5;
    let actual = echo.site.filter(|_| !echo.remote).and_then(|point| {
        let p = pilot.as_ref()?.frame.body_to_local(point).as_vec3();
        let (cam, xform) = cameras.single().ok()?;
        cam.world_to_viewport(xform, p)
            .ok()
            .map(|pos| pos / scale.0)
            .filter(|pos| pos.is_finite())
    });
    let edge = Vec2::new(54., 112.).min(size * 0.25);
    let visible = actual.filter(|p| Rect::from_corners(edge, size - edge).contains(*p));
    let dir = actual
        .map(|p| p - center)
        .unwrap_or(echo.bearing)
        .try_normalize()
        .unwrap_or(Vec2::Y);
    let offscreen = visible.is_none() && echo.site.is_some();
    let at = visible.unwrap_or_else(|| {
        center + dir * ((center - edge) / dir.abs().max(Vec2::splat(0.001))).min_element()
    });
    let pulse = if echo.quiet {
        0.
    } else {
        (1. - (echo.phase * 3.).min(1.)).powi(3)
    };
    let alpha = if echo.quiet {
        1.
    } else {
        (0.55 + echo.phase * 8.).min(1.) * ((1. - echo.phase) * 7.).min(1.)
    };
    let d = if offscreen { 49. } else { 80. + 42. * pulse };
    let x = (center.x - WIDTH * 0.5).max(0.);
    let y = if at.y > size.y - 245. && at.x > center.x - 190. && at.x < center.x + 190. {
        129.
    } else {
        size.y - 180.
    };
    for (part, mut n, mut trans, img, txt, color) in &mut parts {
        let mut rot = 0.;
        let node = match part {
            Part::Ring if visible.is_some() => {
                rot = pulse * 0.53;
                rect(at.x - d / 2., at.y - d / 2., d, d)
            }
            Part::Arrow if offscreen => {
                rot = dir.to_angle();
                rect(at.x - d / 2., at.y - d / 2., d, d)
            }
            Part::Banner => rect(x, y, WIDTH, 70.),
            Part::Icon => rect(x + 15., y + 17., 38., 38.),
            Part::Title => rect(x + 64., y + 12., WIDTH - 86., 25.),
            Part::Note => rect(x + 64., y + 35., WIDTH - 86., 21.),
            _ => Node {
                display: Display::None,
                ..default()
            },
        };
        n.set_if_neq(node);
        trans.set_if_neq(UiTransform::from_rotation(Rot2::radians(rot)));
        if let Some(mut img) = img {
            img.color = Color::WHITE.with_alpha(alpha);
        }
        if let Some(mut color) = color {
            color.0 = if *part == Part::Title {
                Color::srgb_u8(23, 61, 66)
            } else {
                Color::srgb_u8(127, 62, 38)
            }
            .with_alpha(alpha);
        }
        if let Some(mut t) = txt {
            let s = if *part == Part::Title {
                echo.title.clone()
            } else {
                format!("{}   ·   {}", echo.text, echo.map)
            };
            if t.0 != s {
                t.0 = s;
            }
        }
    }
}
