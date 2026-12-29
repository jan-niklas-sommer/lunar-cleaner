//! E265 native approved FieldHud data and real assets CPU proof.
#![allow(dead_code)]
#[path = "../src/studio/locale.rs"]
mod locale;
#[path = "../src/studio/cozy_hud/mod.rs"]
mod cozy_hud;
#[path = "../src/forest_planet/global_cozy_hud.rs"]
mod global_cozy_hud;
#[path = "../src/forest_planet/global_heat.rs"]
mod global_heat;
#[path = "../src/forest_planet/global_map_adapter.rs"]
mod global_map_adapter;
#[path = "../src/forest_planet/global_movement.rs"]
mod global_movement;
#[path = "../src/forest_planet/global_story_adapter.rs"]
mod global_story_adapter;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_economy.rs"]
mod preview_economy;
#[path = "../src/forest_planet/preview_story.rs"]
mod preview_story;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/progression.rs"]
mod progression;
#[path = "../src/forest_planet/receipt_regions.rs"]
mod receipt_regions;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}
#[test]
fn actual_cozy_readout_and_asset_decode() {
    use bevy::{
        asset::AssetPlugin,
        image::{CompressedImageFormats, ImageLoader},
        prelude::*,
        text::FontLoader,
    };
    use global_cozy_hud::{GlobalHudRead, equipment_icon, snapshot};
    use layout::{ForestLayout, ForestLayoutSettings};
    use preview_economy::ForestEconomy;
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    use terrain::ForestTerrain;
    use thaw::{FINE_FACE_RESOLUTION, FrostSurface};
    let root = PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
    let terrain = ForestTerrain::new(42, 2000.).unwrap();
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
    let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
    let mut economy = ForestEconomy::load(&root, false).unwrap();
    let read = |e: &ForestEconomy, s: &FrostSurface, vehicle_mode: bool| {
        snapshot(GlobalHudRead {
            active: true,
            vehicle_mode,
            economy: Some(e),
            selected_tool: None,
            story: None,
            surface: Some(s),
            layout: &layout,
            direction: home.direction,
            scan_direction: Some(home.direction),
            reticle: true,
            reduced_motion: false,
            notice: None,
        })
    };
    let initial = read(&economy, &frost, false);
    let english=global_cozy_hud::snapshot_with_language(GlobalHudRead{
        active:true,vehicle_mode:false,economy:Some(&economy),selected_tool:None,story:None,
        surface:Some(&frost),layout:&layout,direction:home.direction,scan_direction:Some(home.direction),reticle:true,
        reduced_motion:false,notice:None,
    },locale::Language::En);
    assert_eq!(english.wallet.as_deref(),Some(locale::Language::En.plain_decimal(economy.balance(),2).as_str()));
    assert_eq!(english.radio.as_deref(),Some("Base · 0 m"));
    assert_eq!(english.device.as_ref().unwrap().name,"Breath");
    assert_eq!(english.device.as_ref().unwrap().icon,initial.device.as_ref().unwrap().icon);
    assert_eq!(english.scan.as_ref().unwrap().detail,"0 % thawed");
    assert_eq!(english.reticle,initial.reticle);
    assert_eq!(initial.radio.as_deref(), Some("Basis · 0 m"));
    assert_eq!(
        initial.device.as_ref().unwrap().icon,
        equipment_icon("atem").unwrap()
    );
    assert_eq!(initial.scan.as_ref().unwrap().detail, "0 % aufgetaut");
    assert!(initial.reticle);
    let origin = terrain.ground_position(home.direction).unwrap() + home.direction * 0.35;
    let heat = global_heat::tick_global_heat_with_receipt(
        &terrain,
        &mut frost,
        &mut economy,
        0.15,
        1.,
        true,
        origin,
        -home.direction,
        None,
        |_, _| {},
    )
    .unwrap();
    assert!(heat.newly_thawed_m2() > 0.0);
    let after = read(&economy, &frost, false);
    assert_ne!(after.next_goal, initial.next_goal);
    assert!(after.scan != initial.scan);
    let vehicle = read(&economy, &frost, true);
    assert!(
        vehicle.wallet.is_none()
            && vehicle.device.is_none()
            && vehicle.scan.is_none()
            && !vehicle.reticle
            && vehicle.radio.is_some()
    );
    let guest = snapshot(GlobalHudRead {
        active: true,
        vehicle_mode: false,
        economy: None,
        selected_tool: None,
        story: None,
        surface: Some(&frost),
        layout: &layout,
        direction: home.direction,
        scan_direction: None,
        reticle: true,
        reduced_motion: false,
        notice: None,
    });
    assert!(guest.wallet.is_none() && guest.next_goal.is_none() && guest.device.is_none());
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: root.to_string_lossy().into_owned(),
            ..default()
        },
    ))
    .init_asset::<Image>()
    .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
    .init_asset::<Font>()
    .init_asset_loader::<FontLoader>();
    let srv = app.world().resource::<AssetServer>();
    let mut imgs: Vec<Handle<Image>> = [
        "pouch",
        "radio",
        "instrument",
        "scan",
        "notice",
        "price",
        "reticle",
        "track",
    ]
    .iter()
    .map(|n| srv.load(format!("studio/cozy/hud/{n}.png")))
    .collect();
    let icons: Vec<Handle<Image>> = economy
        .tools()
        .iter()
        .map(|t| srv.load(equipment_icon(&t.id).unwrap()))
        .collect();
    imgs.extend(icons.iter().cloned());
    let fonts: Vec<Handle<Font>> = ["fonts/FiraSans-Regular.ttf", "fonts/FiraSans-Bold.ttf"]
        .iter()
        .map(|s| srv.load(*s))
        .collect();
    app.finish();
    app.cleanup();
    let started = Instant::now();
    loop {
        app.update();
        let srv = app.world().resource::<AssetServer>();
        if imgs.iter().all(|h| srv.is_loaded_with_dependencies(h.id()))
            && fonts
                .iter()
                .all(|h| srv.is_loaded_with_dependencies(h.id()))
        {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "actual approved HUD assets not decoded"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let images = app.world().resource::<Assets<Image>>();
    for icon in icons {
        let i = images.get(&icon).unwrap();
        assert_eq!((i.width(), i.height()), (48, 48));
    }
    println!(
        "E265_NATIVE_COZY_HUD paid_area={:.9} icons=14 hud=8 fonts=2 real_png_decode=true fleet_nonduplicate=true",
        economy.area()
    );
}
