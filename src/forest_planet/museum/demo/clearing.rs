//! Hand-set composition for the review lens only. Ordinary play retains
//! exactly its own E244 scenery. Each base model, mask, frame and regional
//! selection predates the lens. The tuples are art transforms on a unit
//! turntable in the Ground frame (stem, X, Z, scale, Y rotation).
use crate::museum::{Family, Site};
type Detail = (&'static str, f32, f32, f32, f32);

pub(super) fn details(site: &Site) -> [Detail; 13] {
    use Family::*;
    let mut scene = [
        ("rocks-deadwood/twig_pebble_group", -1.29, 0.54, 0.89, 0.65),
        ("groundcover/models/dry_tuft", -1.42, 0.36, 1.33, -1.7),
        ("groundcover/models/dry_tuft", 1.03, -0.62, 1.28, 1.3),
        (
            "rocks-deadwood/mossy_glacial_boulder",
            1.38,
            -0.81,
            0.64,
            0.25,
        ),
        ("shrub-flower/berry_bush", 1.63, 0.88, 1.29, 0.57),
        ("shrub-flower/fern", -1.47, -0.57, 0.97, 1.6),
        ("conifers/creeping_mountain_pine", -2.15, 1.59, 0.87, -0.9),
        ("fungi/fungus_cluster", 1.4, -0.09, 0.63, 0.3),
        ("rocks-deadwood/fallen_log", 0.10, 2.1, 0.87, 0.34),
        ("conifers/pine_sapling", -0.91, 2.52, 0.6, -0.4),
        ("conifers/pine_a", 1.72, 3.8, 0.9, -1.3),
        ("conifers/pine_b", -2.5, 4.2, 0.95, 0.96),
        ("shrub-flower/bush_a", 3.2, 1.28, 2.05, 0.8),
    ];
    match (site.id.family, site.id.slot) {
        (Fossil, 0) => return scene,
        (Fossil, _) | (GiantCreature, _) => {
            scene[0] = ("groundcover/models/coastal_reed", -1.27, 0.23, 1.31, 0.26);
            scene[2] = (
                "groundcover/models/marsh_plant_low_a",
                1.14,
                -0.37,
                1.41,
                2.2,
            );
            scene[4] = ("fungi/fungus_luminous_group", 1.33, 1.21, 1.11, 0.63);
            scene[6] = ("trees/frost_willow_a", -2.04, 1.32, 1.1, 1.77);
            scene[7] = ("groundcover/models/coastal_reed", 1.32, 0.32, 1.19, 1.87);
            scene[8] = ("shrub-flower/fern", 0.48, 1.69, 1.17, 0.53);
            scene[9] = ("trees/frost_willow_b", -0.52, 2.86, 0.9, 0.43);
            scene[10] = ("trees/birch_b", 1.36, 3.74, 0.97, 2.7);
        }
        (Dinosaur, _) | (Wreck, _) => {
            scene[2] = ("groundcover/models/grass_a", 1.15, -0.40, 0.89, 0.53);
            scene[3] = ("rocks-deadwood/root_stump", 1.63, -0.95, 0.89, 1.6);
            scene[4] = ("conifers/creeping_mountain_pine", 1.9, 0.92, 0.88, 2.67);
            scene[5] = ("groundcover/models/dry_tuft", -1.4, -0.30, 1.46, 0.9);
            scene[6] = ("rocks-deadwood/stone_cluster", -2.09, 1.25, 0.94, 1.9);
            scene[7] = ("groundcover/models/dry_tuft", 1.08, 0.07, 1.1, 0.46);
            scene[8] = (
                "rocks-deadwood/mossy_glacial_boulder",
                -0.20,
                1.65,
                0.95,
                0.62,
            );
            scene[9] = ("trees/dead_tree", -0.82, 2.34, 0.79, 0.29);
            scene[10] = ("conifers/pine_sparse", 2.01, 3.67, 1.1, -0.2);
        }
        (Treasure, _) => {
            scene[3] = ("shrub-flower/bush_flowering", 1.50, -0.72, 0.91, -0.8);
            scene[4] = ("rocks-deadwood/root_stump", 1.75, 0.84, 0.96, 2.2);
            scene[6] = ("trees/mountain_birch", -2.63, 1.4, 1.26, -1.38);
            scene[7] = ("shrub-flower/plant_flowering", 1.17, 0.1, 0.63, 1.15);
            scene[9] = ("shrub-flower/berry_bush", -0.71, 1.59, 1.45, 0.68);
            scene[10] = ("trees/birch_a", 1.74, 3.28, 1., 2.8);
        }
        (ResearchStation, _) | (AlienTechnology, _) => {
            scene[0] = ("fungi/fungus_coral_cluster", -1.39, 0.61, 0.73, 2.71);
            scene[2] = (
                "groundcover/models/alpine_cushion_a",
                1.05,
                -0.48,
                1.57,
                0.73,
            );
            scene[4] = ("rocks-deadwood/basalt_cluster", 1.84, 0.88, 0.95, 0.1);
            scene[5] = ("shrub-flower/berry_bush", -1.43, -0.52, 0.89, 1.43);
            scene[7] = ("fungi/fungus_luminous_group", 1.47, 0.11, 0.92, -0.32);
            scene[8] = ("conifers/creeping_mountain_pine", 0.46, 1.89, 0.81, 1.7);
            scene[9] = ("rocks-deadwood/basalt_spire", -0.66, 2.45, 0.9, 2.63);
            scene[11] = ("trees/mountain_birch", -2.24, 3.53, 1.31, -0.8);
        }
    }
    // A repeat visit retains the same survey. Keep foreground heights small
    // and don't shift the collectible, its bed or any true E244 anchor.
    if site.id.slot % 2 == 1 || site.id.family == Wreck {
        for (_, x, _, _, angle) in &mut scene {
            *x = -*x;
            *angle = -*angle;
        }
    }
    if site.id.slot >= 2 {
        scene[7] = ("shrub-flower/berry_bush", 1.29, 0.22, 0.75, 0.72);
        scene[9] = ("conifers/pine_sapling", 0.17, 2.75, 0.86, 0.29);
        scene[8] = ("rocks-deadwood/root_stump", -0.74, 1.86, 0.94, 0.69);
    }
    scene
}
