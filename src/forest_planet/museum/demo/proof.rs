//! Explicit local offscreen mode. Hands the keyboard assist ordinary input
//! time; never writes the surface, catalogue, wallet, selected ID or release.
use super::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use std::time::Instant;

pub(super) const DT: f64 = 1. / 25.;
pub(super) const LIFT_SECONDS: f32 = 0.88;

pub(super) struct Options {
    pub directory: Option<PathBuf>,
    pub site: Option<usize>,
    pub size: UVec2,
    pub slow: bool,
    pub fresh: bool,
    pub normal_homebase: bool,
    clip: bool,
    tour: bool,
}

impl Options {
    pub fn read() -> Result<Self, String> {
        let mut args = std::env::args_os().skip(1);
        let mut options = Self {
            directory: None,
            site: None,
            size: UVec2::new(1280, 720),
            slow: false,
            fresh: false,
            normal_homebase: false,
            clip: false,
            tour: false,
        };
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--proof") | Some("--clip") if options.directory.is_none() => {
                    let path = PathBuf::from(args.next().ok_or("missing capture folder")?);
                    if !path.is_absolute() || path.try_exists().map_err(|e|e.to_string())? {
                        return Err("use a new absolute output folder for --proof or --clip".into());
                    }
                    options.directory = Some(path);
                    options.clip = arg == "--clip";
                }
                Some("--tour") => options.tour = true,
                Some("--wide") => options.size = UVec2::new(1720,720),
                Some("--site") => options.site = Some(args.next().and_then(|v|v.to_str()?.parse().ok())
                    .ok_or("missing --site number")?),
                Some("--reduced-motion") => options.slow = true,
                Some("--fresh") => options.fresh = true,
                Some("--normal-homebase") => options.normal_homebase = true,
                _ => return Err("forest_planet_museum [--fresh] [--site N] [--normal-homebase] [--reduced-motion] [--proof NEW_DIR [--tour] | --clip NEW_DIR] [--wide]".into()),
            }
        }
        if options.tour && (options.directory.is_none() || options.clip || options.site.is_some()) {
            return Err("--tour requires --proof without --site or --clip".into());
        }
        if let Some(path) = &options.directory {
            std::fs::create_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(options)
    }
}

#[derive(Resource)]
pub(super) struct Capture {
    pub options: Options,
    pub target: Option<Handle<Image>>,
    pub waiting: bool,
    stepped: bool,
    started: Instant,
    warmup: usize,
    frame: u32,
    unknown: bool,
    partial: bool,
    late: bool,
    lifted: bool,
    pause: u32,
    entry_frames: u32,
    study_frames: u32,
    end: bool,
    report: Vec<String>,
}

impl Capture {
    pub fn new(options: Options) -> Self {
        Self { options, target: None, waiting: false, stepped: false, started: Instant::now(), warmup: 0,
            frame: 0, unknown: false, partial: false, late: false, lifted: false, pause: 0,
            entry_frames: 0, study_frames: 0, end: false, report: vec!["site\tfamily\tslot\tvillage_node\tframe\tfree_fraction\trecovered\tarea_m2\tview\timage".into()] }
    }
    pub fn enabled(&self) -> bool {
        self.options.directory.is_some()
    }
    pub fn heating(&self) -> bool {
        self.enabled()
            && self.warmup >= 24
            && self.frame >= if self.options.clip { 82 } else { 6 }
            && self.pause == 0
            && !self.end
    }
    pub fn advance(
        &mut self,
        case: &MuseumCase,
        visit: &Visit,
        page: &mut Journal,
        gallery: &mut Vitrine,
    ) {
        // Screenshot callbacks may be applied between interact and capture.
        // Consume one simulator step per file, never the same step twice.
        self.stepped = true;
        if self.end || self.warmup < 24 {
            return;
        }
        let inspecting = if self.options.clip {
            (22..=61).contains(&self.frame)
        } else {
            (1..=4).contains(&self.frame)
        };
        if inspecting {
            page.family = case.catalog.sites()[visit.index].id.family;
            page.show(case, None);
        } else if visit.recent.is_some() && visit.lift.is_none() {
            self.entry_frames += 1;
            let clip = self.options.clip;
            if !page.open && self.entry_frames > if clip { 19 } else { 1 } {
                page.show(case, visit.recent);
            }
            if self.entry_frames == if clip { 86 } else { 9 } {
                page.navigate(case, PageAction::Study);
            }
            if self.study_frames > 0
                || page
                    .study_id(case)
                    .is_some_and(|id| gallery.image(id).is_some())
            {
                self.study_frames += 1;
                if clip && (8..=63).contains(&self.study_frames) {
                    let t = (self.study_frames - 8) as f32 / 55.;
                    gallery.rotate(0.1 * (std::f32::consts::PI * t).sin());
                }
                if clip && self.study_frames == 72 {
                    page.navigate(case, PageAction::Study);
                }
            }
        } else {
            page.open = false;
        }
    }
}

pub(super) fn capture(
    mut cmd: Commands,
    mut proof: ResMut<Capture>,
    mut visit: ResMut<Visit>,
    case: Res<MuseumCase>,
    mut page: ResMut<Journal>,
    session: Res<Session>,
    art: Res<Art>,
    server: Res<AssetServer>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(out) = proof.options.directory.clone() else {
        return;
    };
    if visit.failure.is_some() || proof.frame > 500 || proof.started.elapsed().as_secs() > 240 {
        eprintln!(
            "Museum capture incomplete at frame {}, pending models {}, entry {}, vitrine {}, hazard {:?}",
            proof.frame, visit.awaiting, proof.entry_frames, proof.study_frames, visit.failure
        );
        exit.write(AppExit::error());
        return;
    }
    if proof.waiting || !visit.ready(&art, &server) || !proof.stepped {
        return;
    }
    proof.stepped = false;
    if proof.end {
        let expected = if proof.options.tour {
            visit.index + 1
        } else {
            1
        };
        if !proof.partial
            || case.book.recovered() != expected
            || !page.open
            || page.selected != Some(case.catalog.sites()[visit.index].id)
            || !proof.report.iter().skip(1).all(|row| {
                row.rsplit('\t').next().is_some_and(|p| {
                    out.join(p)
                        .metadata()
                        .is_ok_and(|f| f.is_file() && f.len() > 0)
                })
            })
        {
            error!("Museum capture lacks a physical thaw phase, file, or final entry");
            exit.write(AppExit::error());
            return;
        }
        if proof.options.tour && expected < case.book.total() {
            page.navigate(&case, PageAction::Close);
            visit.index += 1;
            visit.recent = None;
            proof.frame = 0;
            proof.started = Instant::now();
            proof.warmup = 0;
            proof.end = false;
            proof.unknown = false;
            proof.partial = false;
            proof.late = false;
            proof.lifted = false;
            proof.entry_frames = 0;
            proof.study_frames = 0;
            return;
        }
        let log = out.join("steps.tsv");
        if let Err(e) = std::fs::write(&log, proof.report.join("\n")) {
            error!("{}: {e}", log.display());
            exit.write(AppExit::error());
            return;
        }
        println!(
            "{} GPU readbacks, {} unique records, {:.6} m²",
            proof.report.len() - 1,
            case.book.recovered(),
            session.wallet.area()
        );
        exit.write(AppExit::Success);
        return;
    }
    if proof.warmup < 24 {
        proof.warmup += 1;
        return;
    }
    let id = case.catalog.sites()[visit.index].id;
    let fraction = case.book.exposure(id).unwrap().fraction();
    let clip = proof.options.clip;
    let mut tag = None;
    if proof.pause > 0 {
        proof.pause -= 1;
    }
    if proof.frame == 0 {
        tag = Some("01-frozen");
    }
    if !clip && !proof.unknown && page.open && proof.frame == 3 {
        proof.unknown = true;
        tag = Some(if case.book.counts(id.family).0 == 0 {
            "02-silhouette"
        } else {
            "02-register"
        });
    }
    let limit = case.catalog.threshold() * 0.01;
    if !proof.partial && (0.25 * limit..limit).contains(&fraction) {
        proof.partial = true;
        tag = Some("03-in-ice");
        if clip {
            proof.pause = 15;
        }
    }
    if !proof.late && tag.is_none() && (0.70 * limit..limit).contains(&fraction) {
        proof.late = true;
        tag = Some("04-revealed");
        if clip {
            proof.pause = 15;
        }
    }
    if !proof.lifted && visit.lift.is_some_and(|t| t >= 0.36) {
        proof.lifted = true;
        tag = Some("05-lift");
    }
    if page.open && proof.entry_frames == 6 {
        tag = Some("06-museum");
    }
    if page.open && proof.study_frames >= if clip { 115 } else { 7 } {
        proof.end = true;
        tag = Some("07-vitrine");
    }
    let frame = proof.frame;
    proof.frame += 1;
    let name = if clip {
        format!("frame-{frame:04}.png")
    } else if let Some(tag) = tag {
        format!("{tag}.png")
    } else {
        return;
    };
    let name = if proof.options.tour {
        format!("{:02}-{name}", visit.index + 1)
    } else {
        name
    };
    let path = out.join(&name);
    let target = proof.target.clone().expect("offscreen target");
    let view = if page.study_id(&case).is_some() && proof.study_frames >= 3 {
        "vitrine"
    } else if page.open && page.selected.is_some() {
        "plate"
    } else if page.open {
        "silhouette"
    } else if visit.lift.is_some() {
        "lift"
    } else if case.book.contains(id) {
        "bed"
    } else if fraction > 0. {
        "heat"
    } else {
        "frozen"
    };
    let row = format!(
        "{}\t{}\t{}\t{}\t{frame}\t{fraction:.9}\t{}\t{:.9}\t{view}\t{name}",
        visit.index + 1,
        id.family.key(),
        id.slot,
        id.village.0,
        case.book.recovered(),
        session.wallet.area()
    );
    proof.waiting = true;
    cmd.spawn(Screenshot::image(target)).observe(
        move |event: On<ScreenshotCaptured>, mut p: ResMut<Capture>| {
            assert_eq!(event.image.width(), p.options.size.x);
            assert_eq!(event.image.height(), p.options.size.y);
            save_to_disk(path.clone())(event);
            p.report.push(row.clone());
            p.waiting = false;
        },
    );
}
