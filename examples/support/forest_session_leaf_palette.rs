//! E255 static regional leaf/petal pigment and cheap genuine diffuse PBR
//! transmission over original approved pending imports. No new texture,
//! material shader, renderer, source-GLB mutation, clock or thaw state.
//! The existing frost presentation still determines what is actually exposed.
use super::*;
use bevy::{
    asset::AssetId,
    gltf::{GltfMaterialName,GltfMeshName},
    material::OpaqueRendererMethod,
    render::render_resource::Face,
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner},
};
use global_decor_render::{DecorBaseSlot,DecorBodyPose,DecorIdentity,DecorRequestedLod,DecorScene,approved_species};
use global_decor_stream::{DecorId,DecorLod};
use std::collections::{BTreeMap,BTreeSet};

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum Region {Gold,Jade,Neutral}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd)]
enum Role {Needle,Leaf,Petal,Dry,Thick,Ground}
#[derive(Clone,Copy)]
struct Rule {
    stem:&'static str,mesh:&'static str,name:&'static str,role:Role,
    rgb:[f32;3],roughness:f32,
    /// Original imported GLTF Mesh/Primitive/Material indices for each LOD.
    /// None means the actual approved source has no such primitive in that LOD.
    lod:[Option<[u8;3]>;3],
}
// Source-checked immutable original GLB header entries for both actual source
// banks: art/vegetation and the exact 39 pinned HD tree sources at 0f0f728d.
// Only untextured, non-emissive, dielectric opaque authored leaf, petal or
// small groundcover pigments. All source label/color/roughness checks below
// must match simultaneously. Bark, branch tips, pollen, berries, fungi,
// stones, metal, snow and all uncertain/shared materials remain original.
const RULES:&[Rule]=&[
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Art / Laub",name:"n_hell",role:Role::Needle,rgb:[0.18782077,0.38132601,0.27889426],roughness:0.78000000,lod:[Some([1,1,2]),Some([1,1,2]),Some([1,1,2])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Art / Laub",name:"n_kern",role:Role::Needle,rgb:[0.06124605,0.15592646,0.11697067],roughness:0.78000000,lod:[Some([1,5,6]),Some([1,4,5]),Some([1,2,3])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Art / Laub",name:"n_mitte",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.78000000,lod:[Some([1,0,1]),Some([1,0,1]),Some([1,0,1])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Art / Laub",name:"n_spitze",role:Role::Needle,rgb:[0.28744084,0.50288646,0.32314321],roughness:0.78000000,lod:[Some([1,2,3]),None,None]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Art / Laub",name:"n_tief",role:Role::Needle,rgb:[0.08437621,0.21223076,0.14995979],roughness:0.78000000,lod:[Some([1,4,5]),Some([1,3,4]),None]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_deep",role:Role::Needle,rgb:[0.09530747,0.23455058,0.16513219],roughness:0.94000000,lod:[Some([0,4,4]),Some([0,5,4]),None]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_light",role:Role::Needle,rgb:[0.17464740,0.36130678,0.26635560],roughness:0.90000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,4,4])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_mid",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.91000000,lod:[Some([0,3,5]),Some([0,3,5]),Some([0,2,3])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_shadow",role:Role::Needle,rgb:[0.07227185,0.18447499,0.13843162],roughness:0.95000000,lod:[Some([0,5,3]),Some([0,4,3]),Some([0,3,2])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_tip",role:Role::Needle,rgb:[0.23839757,0.45078578,0.32314321],roughness:0.88000000,lod:[Some([0,8,7]),Some([0,8,7]),Some([0,6,5])]},
    Rule{stem:"conifers/creeping_mountain_pine",mesh:"Canopy",name:"needle_warm",role:Role::Needle,rgb:[0.20507874,0.35153260,0.22696587],roughness:0.92000000,lod:[Some([0,7,8]),Some([0,7,8]),Some([0,5,6])]},
    Rule{stem:"conifers/pine_a",mesh:"Art / Laub",name:"n_hell",role:Role::Needle,rgb:[0.18782077,0.38132601,0.27889426],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,4,7]),Some([1,3,5])]},
    Rule{stem:"conifers/pine_a",mesh:"Art / Laub",name:"n_kern",role:Role::Needle,rgb:[0.06124605,0.15592646,0.11697067],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,2])]},
    Rule{stem:"conifers/pine_a",mesh:"Art / Laub",name:"n_mitte",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,2,6]),Some([1,2,4])]},
    Rule{stem:"conifers/pine_a",mesh:"Art / Laub",name:"n_spitze",role:Role::Needle,rgb:[0.28744084,0.50288646,0.32314321],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,5,8]),Some([1,4,6])]},
    Rule{stem:"conifers/pine_a",mesh:"Art / Laub",name:"n_tief",role:Role::Needle,rgb:[0.08437621,0.21223076,0.14995979],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,3])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_deep",role:Role::Needle,rgb:[0.09530747,0.23455058,0.16513219],roughness:0.94000000,lod:[Some([0,8,4]),Some([0,8,4]),Some([0,4,3])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_light",role:Role::Needle,rgb:[0.17464740,0.36130678,0.26635560],roughness:0.90000000,lod:[Some([0,5,6]),Some([0,5,6]),Some([0,5,5])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_mid",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.91000000,lod:[Some([0,3,5]),Some([0,3,5]),Some([0,2,4])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_shadow",role:Role::Needle,rgb:[0.07227185,0.18447499,0.13843162],roughness:0.95000000,lod:[Some([0,4,3]),Some([0,4,3]),Some([0,3,2])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_tip",role:Role::Needle,rgb:[0.23839757,0.45078578,0.32314321],roughness:0.88000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,6])]},
    Rule{stem:"conifers/pine_a",mesh:"Canopy",name:"needle_warm",role:Role::Needle,rgb:[0.20507874,0.35153260,0.22696587],roughness:0.92000000,lod:[Some([0,6,8]),Some([0,6,8]),Some([0,6,7])]},
    Rule{stem:"conifers/pine_b",mesh:"Art / Laub",name:"n_hell",role:Role::Needle,rgb:[0.18782077,0.38132601,0.27889426],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,4,7]),Some([1,3,5])]},
    Rule{stem:"conifers/pine_b",mesh:"Art / Laub",name:"n_kern",role:Role::Needle,rgb:[0.06124605,0.15592646,0.11697067],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,2])]},
    Rule{stem:"conifers/pine_b",mesh:"Art / Laub",name:"n_mitte",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,2,6]),Some([1,2,4])]},
    Rule{stem:"conifers/pine_b",mesh:"Art / Laub",name:"n_spitze",role:Role::Needle,rgb:[0.28744084,0.50288646,0.32314321],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,5,8]),Some([1,4,6])]},
    Rule{stem:"conifers/pine_b",mesh:"Art / Laub",name:"n_tief",role:Role::Needle,rgb:[0.08437621,0.21223076,0.14995979],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,3])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_deep",role:Role::Needle,rgb:[0.09530747,0.23455058,0.16513219],roughness:0.94000000,lod:[Some([0,8,4]),Some([0,8,4]),Some([0,4,3])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_light",role:Role::Needle,rgb:[0.17464740,0.36130678,0.26635560],roughness:0.90000000,lod:[Some([0,5,6]),Some([0,5,6]),Some([0,5,5])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_mid",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.91000000,lod:[Some([0,3,5]),Some([0,3,5]),Some([0,2,4])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_shadow",role:Role::Needle,rgb:[0.07227185,0.18447499,0.13843162],roughness:0.95000000,lod:[Some([0,4,3]),Some([0,4,3]),Some([0,3,2])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_tip",role:Role::Needle,rgb:[0.23839757,0.45078578,0.32314321],roughness:0.88000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,6])]},
    Rule{stem:"conifers/pine_b",mesh:"Canopy",name:"needle_warm",role:Role::Needle,rgb:[0.20507874,0.35153260,0.22696587],roughness:0.92000000,lod:[Some([0,6,8]),Some([0,6,8]),Some([0,6,7])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Art / Laub",name:"n_hell",role:Role::Needle,rgb:[0.18782077,0.38132601,0.27889426],roughness:0.78000000,lod:[Some([1,2,5]),Some([1,4,6]),Some([1,3,4])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Art / Laub",name:"n_kern",role:Role::Needle,rgb:[0.06124605,0.15592646,0.11697067],roughness:0.78000000,lod:[Some([1,0,3]),Some([1,0,3]),Some([1,0,1])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Art / Laub",name:"n_mitte",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.78000000,lod:[Some([1,3,6]),Some([1,2,5]),Some([1,2,3])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Art / Laub",name:"n_spitze",role:Role::Needle,rgb:[0.28744084,0.50288646,0.32314321],roughness:0.78000000,lod:[Some([1,4,7]),Some([1,5,7]),Some([1,4,5])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Art / Laub",name:"n_tief",role:Role::Needle,rgb:[0.08437621,0.21223076,0.14995979],roughness:0.78000000,lod:[Some([1,1,4]),Some([1,1,4]),Some([1,1,2])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_deep",role:Role::Needle,rgb:[0.09530747,0.23455058,0.16513219],roughness:0.94000000,lod:[Some([0,8,4]),Some([0,8,4]),Some([0,4,3])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_light",role:Role::Needle,rgb:[0.17464740,0.36130678,0.26635560],roughness:0.90000000,lod:[Some([0,5,6]),Some([0,5,6]),Some([0,5,5])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_mid",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.91000000,lod:[Some([0,3,5]),Some([0,3,5]),Some([0,2,4])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_shadow",role:Role::Needle,rgb:[0.07227185,0.18447499,0.13843162],roughness:0.95000000,lod:[Some([0,4,3]),Some([0,4,3]),Some([0,3,2])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_tip",role:Role::Needle,rgb:[0.23839757,0.45078578,0.32314321],roughness:0.88000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,6])]},
    Rule{stem:"conifers/pine_sapling",mesh:"Canopy",name:"needle_warm",role:Role::Needle,rgb:[0.20507874,0.35153260,0.22696587],roughness:0.92000000,lod:[Some([0,6,8]),Some([0,6,8]),Some([0,6,7])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Art / Laub",name:"n_hell",role:Role::Needle,rgb:[0.18782077,0.38132601,0.27889426],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,3,6]),Some([1,3,5])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Art / Laub",name:"n_kern",role:Role::Needle,rgb:[0.06124605,0.15592646,0.11697067],roughness:0.78000000,lod:[None,None,Some([1,0,2])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Art / Laub",name:"n_mitte",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,1,5]),Some([1,2,4])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Art / Laub",name:"n_spitze",role:Role::Needle,rgb:[0.28744084,0.50288646,0.32314321],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,4,7]),Some([1,4,6])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Art / Laub",name:"n_tief",role:Role::Needle,rgb:[0.08437621,0.21223076,0.14995979],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,1,3])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_deep",role:Role::Needle,rgb:[0.09530747,0.23455058,0.16513219],roughness:0.94000000,lod:[Some([0,8,4]),Some([0,8,4]),Some([0,4,3])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_light",role:Role::Needle,rgb:[0.17464740,0.36130678,0.26635560],roughness:0.90000000,lod:[Some([0,7,6]),Some([0,7,6]),Some([0,7,5])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_mid",role:Role::Needle,rgb:[0.12477182,0.28314874,0.20507874],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,4])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_shadow",role:Role::Needle,rgb:[0.07227185,0.18447499,0.13843162],roughness:0.95000000,lod:[Some([0,4,3]),Some([0,4,3]),Some([0,3,2])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_tip",role:Role::Needle,rgb:[0.23839757,0.45078578,0.32314321],roughness:0.88000000,lod:[Some([0,6,7]),Some([0,6,7]),Some([0,6,6])]},
    Rule{stem:"conifers/pine_sparse",mesh:"Canopy",name:"needle_warm",role:Role::Needle,rgb:[0.20507874,0.35153260,0.22696587],roughness:0.92000000,lod:[Some([0,3,8]),Some([0,3,8]),Some([0,2,7])]},
    Rule{stem:"groundcover/models/alpine_cushion_a",mesh:"alpine_cushion_a",name:"alpine_leaf",role:Role::Leaf,rgb:[0.19461783,0.32777810,0.16202938],roughness:0.91000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/alpine_cushion_a",mesh:"alpine_cushion_a",name:"alpine_light",role:Role::Leaf,rgb:[0.33716362,0.46207700,0.25415209],roughness:0.90000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"groundcover/models/alpine_cushion_a",mesh:"alpine_cushion_a",name:"alpine_pad",role:Role::Leaf,rgb:[0.28314874,0.41254261,0.22322796],roughness:0.91000000,lod:[Some([0,4,3]),Some([0,4,3]),Some([0,4,3])]},
    Rule{stem:"groundcover/models/alpine_cushion_a",mesh:"alpine_cushion_a",name:"alpine_pad_tip",role:Role::Leaf,rgb:[0.42326767,0.56471151,0.32777810],roughness:0.89000000,lod:[Some([0,3,4]),Some([0,3,4]),Some([0,3,4])]},
    Rule{stem:"groundcover/models/alpine_cushion_a",mesh:"alpine_cushion_a",name:"alpine_shadow",role:Role::Leaf,rgb:[0.10461648,0.21586050,0.13843162],roughness:0.93000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/coastal_reed",mesh:"coastal_reed",name:"reed_green",role:Role::Leaf,rgb:[0.14995979,0.33245154,0.23455058],roughness:0.83000000,lod:[Some([0,3,1]),Some([0,3,1]),Some([0,3,1])]},
    Rule{stem:"groundcover/models/coastal_reed",mesh:"coastal_reed",name:"reed_tips",role:Role::Leaf,rgb:[0.47353150,0.58407842,0.28314874],roughness:0.88000000,lod:[Some([0,4,2]),Some([0,4,2]),Some([0,4,2])]},
    Rule{stem:"groundcover/models/dry_tuft",mesh:"dry_tuft",name:"dry_base",role:Role::Dry,rgb:[0.28744084,0.14702727,0.08865559],roughness:0.91000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/dry_tuft",mesh:"dry_tuft",name:"dry_gold",role:Role::Dry,rgb:[0.49102085,0.32314321,0.16202938],roughness:0.90000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/dry_tuft",mesh:"dry_tuft",name:"dry_pale",role:Role::Dry,rgb:[0.73791041,0.60382734,0.28314874],roughness:0.88000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"groundcover/models/grass_a",mesh:"grass_a",name:"grass_deep",role:Role::Leaf,rgb:[0.08437621,0.18116424,0.14412847],roughness:0.87000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/grass_a",mesh:"grass_a",name:"grass_jade",role:Role::Leaf,rgb:[0.16202938,0.35640014,0.24620133],roughness:0.82000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/grass_a",mesh:"grass_a",name:"grass_tip",role:Role::Leaf,rgb:[0.45078578,0.57758044,0.30498731],roughness:0.88000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"groundcover/models/grass_sparse",mesh:"grass_sparse",name:"sparse_dark",role:Role::Leaf,rgb:[0.12213877,0.26225066,0.17788842],roughness:0.87000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/grass_sparse",mesh:"grass_sparse",name:"sparse_light",role:Role::Leaf,rgb:[0.33716362,0.52099557,0.27889426],roughness:0.82000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/grass_sparse",mesh:"grass_sparse",name:"sparse_tip",role:Role::Leaf,rgb:[0.58407842,0.64447968,0.32314321],roughness:0.87000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"groundcover/models/lichen_mat_a",mesh:"lichen_mat_a",name:"lichen_center",role:Role::Ground,rgb:[0.49102085,0.56471151,0.36130678],roughness:0.96000000,lod:[Some([0,3,2]),Some([0,3,2]),None]},
    Rule{stem:"groundcover/models/lichen_mat_a",mesh:"lichen_mat_a",name:"lichen_edge",role:Role::Ground,rgb:[0.27049779,0.33716362,0.20863687],roughness:0.98000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/lichen_mat_a",mesh:"lichen_mat_a",name:"lichen_gold",role:Role::Ground,rgb:[0.39675523,0.45078578,0.25818285],roughness:0.96000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/lichen_mat_a",mesh:"lichen_mat_a",name:"lichen_mint",role:Role::Ground,rgb:[0.33245154,0.42869050,0.28314874],roughness:0.96000000,lod:[Some([0,2,3]),Some([0,2,3]),None]},
    Rule{stem:"groundcover/models/marsh_plant_low_a",mesh:"marsh_plant_low_a",name:"marsh_leaf",role:Role::Leaf,rgb:[0.18782077,0.38132601,0.32777810],roughness:0.82000000,lod:[Some([0,3,1]),Some([0,3,1]),Some([0,3,1])]},
    Rule{stem:"groundcover/models/marsh_plant_low_a",mesh:"marsh_plant_low_a",name:"marsh_tip",role:Role::Ground,rgb:[0.53327640,0.58407842,0.35153260],roughness:0.86000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"groundcover/models/moss_patch_a",mesh:"moss_patch_a",name:"moss_deep",role:Role::Ground,rgb:[0.09084171,0.20507874,0.15292615],roughness:0.94000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"groundcover/models/moss_patch_a",mesh:"moss_patch_a",name:"moss_green",role:Role::Ground,rgb:[0.19461783,0.40724021,0.22696587],roughness:0.94000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"groundcover/models/moss_patch_a",mesh:"moss_patch_a",name:"moss_soft",role:Role::Ground,rgb:[0.32777810,0.51491767,0.28744084],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),None]},
    Rule{stem:"groundcover/models/moss_patch_a",mesh:"moss_patch_a",name:"moss_tip",role:Role::Ground,rgb:[0.45078578,0.55834039,0.32314321],roughness:0.91000000,lod:[Some([0,3,3]),None,None]},
    Rule{stem:"groundcover/models/succulent_rosette_a",mesh:"succulent_rosette_a",name:"succulent_core",role:Role::Ground,rgb:[0.50288646,0.63759687,0.40724021],roughness:0.77000000,lod:[Some([0,1,3]),Some([0,1,3]),Some([0,1,3])]},
    Rule{stem:"groundcover/models/succulent_rosette_a",mesh:"succulent_rosette_a",name:"succulent_leaf",role:Role::Thick,rgb:[0.29177065,0.46778380,0.35640014],roughness:0.76000000,lod:[Some([0,3,1]),Some([0,3,1]),Some([0,3,1])]},
    Rule{stem:"groundcover/models/succulent_rosette_a",mesh:"succulent_rosette_a",name:"succulent_tip",role:Role::Thick,rgb:[0.58407842,0.44520119,0.29613827],roughness:0.81000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"leaf_dark",role:Role::Leaf,rgb:[0.07227185,0.18782077,0.13563333],roughness:0.86000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"leaf_mid",role:Role::Leaf,rgb:[0.12213877,0.28744084,0.20863687],roughness:0.85000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"leaf_sage",role:Role::Leaf,rgb:[0.23074005,0.42326767,0.29613827],roughness:0.86000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"leaf_tip",role:Role::Leaf,rgb:[0.36625260,0.50888132,0.30498731],roughness:0.87000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"petal_coral",role:Role::Petal,rgb:[0.61720656,0.25015828,0.20507874],roughness:0.88000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"petal_cream",role:Role::Petal,rgb:[0.79129794,0.60382734,0.31398871],roughness:0.84000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"petal_ivory",role:Role::Petal,rgb:[0.76815115,0.70837578,0.56471151],roughness:0.86000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"petal_lilac",role:Role::Petal,rgb:[0.42869050,0.37626212,0.54572446],roughness:0.87000000,lod:[Some([0,8,8]),Some([0,8,8]),Some([0,8,8])]},
    Rule{stem:"shrub-flower/alpine_flower_carpet",mesh:"alpine_flower_carpet",name:"petal_rose",role:Role::Petal,rgb:[0.65837482,0.33245154,0.37626212],roughness:0.85000000,lod:[Some([0,9,9]),Some([0,9,9]),Some([0,9,9])]},
    Rule{stem:"shrub-flower/berry_bush",mesh:"berry_bush",name:"leaf_dark",role:Role::Leaf,rgb:[0.07227185,0.18782077,0.13563333],roughness:0.86000000,lod:[Some([0,4,4]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"shrub-flower/berry_bush",mesh:"berry_bush",name:"leaf_mid",role:Role::Leaf,rgb:[0.12213877,0.28744084,0.20863687],roughness:0.85000000,lod:[Some([0,5,5]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"shrub-flower/berry_bush",mesh:"berry_bush",name:"leaf_sage",role:Role::Leaf,rgb:[0.23074005,0.42326767,0.29613827],roughness:0.86000000,lod:[Some([0,6,6]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"shrub-flower/berry_bush",mesh:"berry_bush",name:"leaf_tip",role:Role::Leaf,rgb:[0.36625260,0.50888132,0.30498731],roughness:0.87000000,lod:[Some([0,7,7]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"shrub-flower/bush_a",mesh:"bush_a",name:"leaf_dark",role:Role::Leaf,rgb:[0.07227185,0.18782077,0.13563333],roughness:0.86000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"shrub-flower/bush_a",mesh:"bush_a",name:"leaf_mid",role:Role::Leaf,rgb:[0.12213877,0.28744084,0.20863687],roughness:0.85000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"shrub-flower/bush_a",mesh:"bush_a",name:"leaf_sage",role:Role::Leaf,rgb:[0.23074005,0.42326767,0.29613827],roughness:0.86000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/bush_a",mesh:"bush_a",name:"leaf_tip",role:Role::Leaf,rgb:[0.36625260,0.50888132,0.30498731],roughness:0.87000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"leaf_dark",role:Role::Leaf,rgb:[0.07227185,0.18782077,0.13563333],roughness:0.86000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"leaf_mid",role:Role::Leaf,rgb:[0.12213877,0.28744084,0.20863687],roughness:0.85000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"leaf_sage",role:Role::Leaf,rgb:[0.23074005,0.42326767,0.29613827],roughness:0.86000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"leaf_tip",role:Role::Leaf,rgb:[0.36625260,0.50888132,0.30498731],roughness:0.87000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"petal_coral",role:Role::Petal,rgb:[0.61720656,0.25015828,0.20507874],roughness:0.88000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"petal_cream",role:Role::Petal,rgb:[0.79129794,0.60382734,0.31398871],roughness:0.84000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"shrub-flower/bush_flowering",mesh:"bush_flowering",name:"petal_rose",role:Role::Petal,rgb:[0.65837482,0.33245154,0.37626212],roughness:0.85000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
    Rule{stem:"shrub-flower/fern",mesh:"fern",name:"fern_dark",role:Role::Leaf,rgb:[0.08437621,0.24228112,0.20155625],roughness:0.87000000,lod:[Some([0,0,0]),Some([0,0,0]),Some([0,0,0])]},
    Rule{stem:"shrub-flower/fern",mesh:"fern",name:"fern_lime",role:Role::Leaf,rgb:[0.24228112,0.41254261,0.28744084],roughness:0.90000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"shrub-flower/fern",mesh:"fern",name:"fern_mid",role:Role::Leaf,rgb:[0.18782077,0.41788507,0.33716362],roughness:0.87000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"leaf_dark",role:Role::Leaf,rgb:[0.07227185,0.18782077,0.13563333],roughness:0.86000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"leaf_mid",role:Role::Leaf,rgb:[0.12213877,0.28744084,0.20863687],roughness:0.85000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"leaf_sage",role:Role::Leaf,rgb:[0.23074005,0.42326767,0.29613827],roughness:0.86000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"leaf_tip",role:Role::Leaf,rgb:[0.36625260,0.50888132,0.30498731],roughness:0.87000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"petal_coral",role:Role::Petal,rgb:[0.61720656,0.25015828,0.20507874],roughness:0.88000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"petal_cream",role:Role::Petal,rgb:[0.79129794,0.60382734,0.31398871],roughness:0.84000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"shrub-flower/plant_flowering",mesh:"plant_flowering",name:"petal_lilac",role:Role::Petal,rgb:[0.42869050,0.37626212,0.54572446],roughness:0.87000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
    Rule{stem:"trees/birch_a",mesh:"Art / Laub",name:"b_blatt",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.78000000,lod:[Some([1,3,6]),Some([1,3,6]),Some([1,3,4])]},
    Rule{stem:"trees/birch_a",mesh:"Art / Laub",name:"b_gold",role:Role::Leaf,rgb:[0.59061884,0.46778380,0.16202938],roughness:0.78000000,lod:[Some([1,4,7]),Some([1,4,7]),Some([1,4,5])]},
    Rule{stem:"trees/birch_a",mesh:"Art / Laub",name:"b_hell",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.78000000,lod:[Some([1,2,5]),Some([1,2,5]),Some([1,2,3])]},
    Rule{stem:"trees/birch_a",mesh:"Art / Laub",name:"b_mitte",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.78000000,lod:[Some([1,1,4]),Some([1,1,4]),Some([1,1,2])]},
    Rule{stem:"trees/birch_a",mesh:"Art / Laub",name:"b_tief",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.78000000,lod:[Some([1,0,3]),Some([1,0,3]),Some([1,0,1])]},
    Rule{stem:"trees/birch_a",mesh:"birch_a",name:"birch_deep",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.91000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"trees/birch_a",mesh:"birch_a",name:"birch_gold",role:Role::Leaf,rgb:[0.52099557,0.44520119,0.17144110],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/birch_a",mesh:"birch_a",name:"birch_leaf",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/birch_a",mesh:"birch_a",name:"birch_light",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/birch_a",mesh:"birch_a",name:"birch_mid",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.91000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
    Rule{stem:"trees/birch_b",mesh:"Art / Laub",name:"b_blatt",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.78000000,lod:[Some([1,3,6]),Some([1,3,6]),Some([1,3,4])]},
    Rule{stem:"trees/birch_b",mesh:"Art / Laub",name:"b_gold",role:Role::Leaf,rgb:[0.59061884,0.46778380,0.16202938],roughness:0.78000000,lod:[Some([1,4,7]),Some([1,4,7]),Some([1,4,5])]},
    Rule{stem:"trees/birch_b",mesh:"Art / Laub",name:"b_hell",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.78000000,lod:[Some([1,2,5]),Some([1,2,5]),Some([1,2,3])]},
    Rule{stem:"trees/birch_b",mesh:"Art / Laub",name:"b_mitte",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.78000000,lod:[Some([1,1,4]),Some([1,1,4]),Some([1,1,2])]},
    Rule{stem:"trees/birch_b",mesh:"Art / Laub",name:"b_tief",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.78000000,lod:[Some([1,0,3]),Some([1,0,3]),Some([1,0,1])]},
    Rule{stem:"trees/birch_b",mesh:"birch_b",name:"birch_deep",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.91000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"trees/birch_b",mesh:"birch_b",name:"birch_gold",role:Role::Leaf,rgb:[0.52099557,0.44520119,0.17144110],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/birch_b",mesh:"birch_b",name:"birch_leaf",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/birch_b",mesh:"birch_b",name:"birch_light",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/birch_b",mesh:"birch_b",name:"birch_mid",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.91000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"Art / Laub",name:"e_blatt",role:Role::Leaf,rgb:[0.22322796,0.35640014,0.20863687],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,3,7]),Some([1,2,3])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"Art / Laub",name:"e_gold",role:Role::Leaf,rgb:[0.55201140,0.39157248,0.13843162],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,4,8]),Some([1,4,5])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"Art / Laub",name:"e_hell",role:Role::Leaf,rgb:[0.38132601,0.46207700,0.22322796],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,2,6]),Some([1,3,4])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"Art / Laub",name:"e_mitte",role:Role::Leaf,rgb:[0.12213877,0.27467731,0.16513219],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,2])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"Art / Laub",name:"e_tief",role:Role::Leaf,rgb:[0.06301002,0.14995979,0.10946171],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,1])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"broadleaf_canopy",name:"oak_deep",role:Role::Leaf,rgb:[0.06301002,0.14995979,0.10946171],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"broadleaf_canopy",name:"oak_gold",role:Role::Leaf,rgb:[0.52099557,0.38132601,0.14412847],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"broadleaf_canopy",name:"oak_leaf",role:Role::Leaf,rgb:[0.22322796,0.35640014,0.20863687],roughness:0.91000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"broadleaf_canopy",name:"oak_light",role:Role::Leaf,rgb:[0.38132601,0.46207700,0.22322796],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/broadleaf_canopy",mesh:"broadleaf_canopy",name:"oak_mid",role:Role::Leaf,rgb:[0.12213877,0.27467731,0.16513219],roughness:0.91000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"trees/frost_willow_a",mesh:"Art / Laub",name:"w_blatt",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,3,7]),Some([1,3,4])]},
    Rule{stem:"trees/frost_willow_a",mesh:"Art / Laub",name:"w_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,4,8]),Some([1,4,5])]},
    Rule{stem:"trees/frost_willow_a",mesh:"Art / Laub",name:"w_hell",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,2,6]),Some([1,2,3])]},
    Rule{stem:"trees/frost_willow_a",mesh:"Art / Laub",name:"w_mitte",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,2])]},
    Rule{stem:"trees/frost_willow_a",mesh:"Art / Laub",name:"w_tief",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,1])]},
    Rule{stem:"trees/frost_willow_a",mesh:"frost_willow_a",name:"willow_deep",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/frost_willow_a",mesh:"frost_willow_a",name:"willow_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/frost_willow_a",mesh:"frost_willow_a",name:"willow_leaf",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.91000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"trees/frost_willow_a",mesh:"frost_willow_a",name:"willow_light",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/frost_willow_a",mesh:"frost_willow_a",name:"willow_mid",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.91000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"trees/frost_willow_b",mesh:"Art / Laub",name:"w_blatt",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,3,7]),Some([1,3,4])]},
    Rule{stem:"trees/frost_willow_b",mesh:"Art / Laub",name:"w_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,4,8]),Some([1,4,5])]},
    Rule{stem:"trees/frost_willow_b",mesh:"Art / Laub",name:"w_hell",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,2,6]),Some([1,2,3])]},
    Rule{stem:"trees/frost_willow_b",mesh:"Art / Laub",name:"w_mitte",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,2])]},
    Rule{stem:"trees/frost_willow_b",mesh:"Art / Laub",name:"w_tief",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,1])]},
    Rule{stem:"trees/frost_willow_b",mesh:"frost_willow_b",name:"willow_deep",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/frost_willow_b",mesh:"frost_willow_b",name:"willow_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/frost_willow_b",mesh:"frost_willow_b",name:"willow_leaf",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.91000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"trees/frost_willow_b",mesh:"frost_willow_b",name:"willow_light",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/frost_willow_b",mesh:"frost_willow_b",name:"willow_mid",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.91000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"trees/frost_willow_c",mesh:"Art / Laub",name:"w_blatt",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.78000000,lod:[Some([1,3,7]),Some([1,3,7]),Some([1,3,4])]},
    Rule{stem:"trees/frost_willow_c",mesh:"Art / Laub",name:"w_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.78000000,lod:[Some([1,4,8]),Some([1,4,8]),Some([1,4,5])]},
    Rule{stem:"trees/frost_willow_c",mesh:"Art / Laub",name:"w_hell",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.78000000,lod:[Some([1,2,6]),Some([1,2,6]),Some([1,2,3])]},
    Rule{stem:"trees/frost_willow_c",mesh:"Art / Laub",name:"w_mitte",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.78000000,lod:[Some([1,1,5]),Some([1,1,5]),Some([1,1,2])]},
    Rule{stem:"trees/frost_willow_c",mesh:"Art / Laub",name:"w_tief",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.78000000,lod:[Some([1,0,4]),Some([1,0,4]),Some([1,0,1])]},
    Rule{stem:"trees/frost_willow_c",mesh:"frost_willow_c",name:"willow_deep",role:Role::Leaf,rgb:[0.16202938,0.32777810,0.30498731],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/frost_willow_c",mesh:"frost_willow_c",name:"willow_gold",role:Role::Leaf,rgb:[0.70837578,0.52711513,0.23074005],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/frost_willow_c",mesh:"frost_willow_c",name:"willow_leaf",role:Role::Leaf,rgb:[0.40724021,0.58407842,0.49693300],roughness:0.91000000,lod:[Some([0,4,4]),Some([0,4,4]),Some([0,4,4])]},
    Rule{stem:"trees/frost_willow_c",mesh:"frost_willow_c",name:"willow_light",role:Role::Leaf,rgb:[0.58407842,0.72305513,0.63075714],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/frost_willow_c",mesh:"frost_willow_c",name:"willow_mid",role:Role::Leaf,rgb:[0.27049779,0.46778380,0.42326767],roughness:0.91000000,lod:[Some([0,6,6]),Some([0,6,6]),Some([0,6,6])]},
    Rule{stem:"trees/mountain_birch",mesh:"Art / Laub",name:"b_blatt",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.78000000,lod:[Some([1,3,6]),Some([1,3,6]),Some([1,3,4])]},
    Rule{stem:"trees/mountain_birch",mesh:"Art / Laub",name:"b_gold",role:Role::Leaf,rgb:[0.59061884,0.46778380,0.16202938],roughness:0.78000000,lod:[Some([1,4,7]),Some([1,4,7]),Some([1,4,5])]},
    Rule{stem:"trees/mountain_birch",mesh:"Art / Laub",name:"b_hell",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.78000000,lod:[Some([1,2,5]),Some([1,2,5]),Some([1,2,3])]},
    Rule{stem:"trees/mountain_birch",mesh:"Art / Laub",name:"b_mitte",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.78000000,lod:[Some([1,1,4]),Some([1,1,4]),Some([1,1,2])]},
    Rule{stem:"trees/mountain_birch",mesh:"Art / Laub",name:"b_tief",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.78000000,lod:[Some([1,0,3]),Some([1,0,3]),Some([1,0,1])]},
    Rule{stem:"trees/mountain_birch",mesh:"mountain_birch",name:"birch_deep",role:Role::Leaf,rgb:[0.07618538,0.15896084,0.13013648],roughness:0.91000000,lod:[Some([0,1,1]),Some([0,1,1]),Some([0,1,1])]},
    Rule{stem:"trees/mountain_birch",mesh:"mountain_birch",name:"birch_gold",role:Role::Leaf,rgb:[0.52099557,0.44520119,0.17144110],roughness:0.91000000,lod:[Some([0,2,2]),Some([0,2,2]),Some([0,2,2])]},
    Rule{stem:"trees/mountain_birch",mesh:"mountain_birch",name:"birch_leaf",role:Role::Leaf,rgb:[0.23839757,0.37123768,0.25015828],roughness:0.91000000,lod:[Some([0,3,3]),Some([0,3,3]),Some([0,3,3])]},
    Rule{stem:"trees/mountain_birch",mesh:"mountain_birch",name:"birch_light",role:Role::Leaf,rgb:[0.36625260,0.47932018,0.29177065],roughness:0.91000000,lod:[Some([0,5,5]),Some([0,5,5]),Some([0,5,5])]},
    Rule{stem:"trees/mountain_birch",mesh:"mountain_birch",name:"birch_mid",role:Role::Leaf,rgb:[0.14126329,0.27467731,0.19461783],roughness:0.91000000,lod:[Some([0,7,7]),Some([0,7,7]),Some([0,7,7])]},
];
// One finite shared cache for original material x regional class, not
// per-instance material allocations. Retain the original handle so the
// source remains stable across reimport and keep at most three variants per
// admitted explicit original primitive. No per-frame map/asset scan.
const MAX_VARIANTS:usize=2048;
const MAX_NODES:usize=512;
const MAX_PRIMITIVES:usize=48;

#[derive(Clone,Copy,Eq,PartialEq,Ord,PartialOrd)]
struct Key {original:AssetId<StandardMaterial>,region:Region,role:Role}
struct Variant {original:Handle<StandardMaterial>,handle:Handle<StandardMaterial>}
#[derive(Resource,Default)]
struct LeafPalette {variants:BTreeMap<Key,Variant>}
struct Candidate {entity:Entity,mesh:AssetId<Mesh>,original:Handle<StandardMaterial>,rule:Rule}
/// Exact owner-created shared material provenance. Stored once at the real
/// pending-source publication; no global variant scan or material lookalike.
#[derive(Component)]
struct LeafVariantProof{key:Key,mesh:AssetId<Mesh>,variant:AssetId<StandardMaterial>,rule:Rule}
/// Fade admission can accept an actual original leaf palette variant only
/// through this exact live mesh/source/cache relation. Unknown overrides,
/// subsequent wetness or arbitrary matching colours get no source proof.
pub(super) fn fade_original_material(world:&World,entity:Entity,mesh:AssetId<Mesh>,material:&Handle<StandardMaterial>,path:&Path)->Option<AssetId<StandardMaterial>>{
    let proof=world.get::<LeafVariantProof>(entity)?;
    if proof.mesh!=mesh||proof.variant!=material.id()
        ||world.get::<Mesh3d>(entity)?.0.id()!=mesh
        ||world.get::<MeshMaterial3d<StandardMaterial>>(entity)?.0.id()!=proof.variant
        ||!world.get::<GltfMeshName>(entity).is_some_and(|n|n.0.as_str()==proof.rule.mesh)
        ||!world.get::<GltfMaterialName>(entity).is_some_and(|n|n.0.as_str()==proof.rule.name)
        ||proof.key.role!=proof.rule.role{return None;}
    let path_name=path.to_str()?.replace('\\',"/");
    let suffix=path_name.strip_prefix("forest/nature/")?.strip_prefix(proof.rule.stem)?;
    let lod=match suffix{"_lod0.glb"=>0,"_lod1.glb"=>1,"_lod2.glb"=>2,_=>return None};
    let [mi,pi,mat]=proof.rule.lod[lod]?;
    let cache=world.get_resource::<LeafPalette>()?.variants.get(&proof.key)?;
    if cache.original.id()!=proof.key.original||cache.handle.id()!=proof.variant
        ||!path_label(world,&world.get::<Mesh3d>(entity)?.0,path,&format!("Mesh{mi}/Primitive{pi}"))
        ||!path_label(world,&cache.original,path,&format!("Material{mat}/std")){return None;}
    let original=original_material(world,&cache.original,proof.rule)?;
    let actual=world.get_resource::<Assets<StandardMaterial>>()?.get(&cache.handle)?;
    let (tint,transmission)=optical(proof.key.region,proof.key.role);
    let src=original.base_color.to_linear();let color=actual.base_color.to_linear();
    let expected=(Vec3::new(src.red,src.green,src.blue)*tint).clamp(Vec3::ZERO,Vec3::ONE);
    let got=Vec3::new(color.red,color.green,color.blue);
    if !got.is_finite()||(got-expected).abs().max_element()>1e-5
        ||color.alpha!=src.alpha||actual.diffuse_transmission.to_bits()!=transmission.to_bits()
        ||actual.perceptual_roughness!=original.perceptual_roughness||actual.metallic!=original.metallic
        ||actual.alpha_mode!=original.alpha_mode||actual.specular_transmission!=0.
        ||actual.unlit!=original.unlit||actual.double_sided!=original.double_sided
        ||actual.cull_mode!=original.cull_mode||actual.opaque_render_method!=original.opaque_render_method
        ||actual.emissive!=original.emissive{return None;}
    let mut untextured=true;bevy::asset::VisitAssetDependencies::visit_dependencies(actual,&mut |_|untextured=false);
    untextured.then_some(cache.original.id())
}

fn hash(mut x:u64)->u64 {
    x=x.wrapping_add(0x9e3779b97f4a7c15);x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);x^(x>>31)
}
fn region(terrain:&terrain::ForestTerrain,pose:DecorBodyPose,id:layout::VegetationId)->Option<Region>{
    let d=pose.origin.try_normalize()?;
    let sample=terrain.sample(d)?;
    // The true anchored vegetation pose must still describe the very same
    // immutable generated terrain location, not the camera or a nearby guess.
    if sample.ground_position().distance(pose.origin)>1e-4||!sample.moisture.is_finite()
        ||!sample.elevation_m.is_finite(){return None;}
    let (lo,hi)=terrain.settings().elevation_bounds_m();
    if !lo.is_finite()||!hi.is_finite()||hi<=lo{return None;}
    let elevation=((sample.elevation_m-lo)/(hi-lo)).clamp(0.,1.);
    let latitude=d.y.abs().clamp(0.,1.);
    // The existing terrain moisture field gives coherent regional bands.
    // Small stable per-ID variation: no camera/LOD/time-dependent pigment.
    let jitter=((hash(terrain.seed()^id.0)>>11) as f64/((1u64<<53) as f64)-0.5)*0.07;
    let dry_gold=(0.60*(1.-sample.moisture.clamp(0.,1.))+0.25*elevation+0.15*latitude+jitter).clamp(0.,1.);
    Some(if dry_gold>0.62 {Region::Gold}else if dry_gold<0.39 {Region::Jade}else{Region::Neutral})
}
fn optical(roll:Region,role:Role)->(Vec3,f32){
    let (scale,transmission)=match role{
        Role::Needle=>(0.62,0.055),Role::Leaf=>(1.0,0.105),Role::Petal=>(0.50,0.085),
        Role::Dry=>(0.70,0.035),Role::Thick=>(0.55,0.040),Role::Ground=>(0.72,0.),
    };
    let tint=match roll{
        Region::Gold=>Vec3::new(1.115,1.016,0.885),
        Region::Jade=>Vec3::new(0.935,1.065,1.045),
        Region::Neutral=>Vec3::ONE,
    };
    (Vec3::ONE.lerp(tint,scale),transmission)
}
fn lod_index(lod:DecorLod)->usize{match lod{DecorLod::Lod0=>0,DecorLod::Lod1=>1,DecorLod::Lod2=>2}}
fn path_label<A:Asset>(world:&World,handle:&Handle<A>,path:&Path,label:&str)->bool{
    world.get_resource::<AssetServer>().and_then(|a|a.get_path(handle.id()))
        .is_some_and(|p|p.source().as_str().is_none()&&p.path()==path&&p.label()==Some(label))
}
fn original_material(world:&World,h:&Handle<StandardMaterial>,rule:Rule)->Option<StandardMaterial>{
    let m=world.get_resource::<Assets<StandardMaterial>>()?.get(h)?;
    let color=m.base_color.to_linear();
    if (Vec3::new(color.red,color.green,color.blue)-Vec3::from_array(rule.rgb)).abs().max_element()>1e-4
        ||!color.red.is_finite()||!color.green.is_finite()||!color.blue.is_finite()||(color.alpha-1.).abs()>1e-5
        ||(m.perceptual_roughness-rule.roughness).abs()>1e-5||!m.perceptual_roughness.is_finite()
        ||m.metallic!=0.||m.alpha_mode!=AlphaMode::Opaque||m.unlit||m.double_sided
        ||m.cull_mode!=Some(Face::Back)||m.diffuse_transmission!=0.||m.specular_transmission!=0.
        ||m.opaque_render_method==OpaqueRendererMethod::Deferred
        ||m.emissive.red!=0.||m.emissive.green!=0.||m.emissive.blue!=0.{return None;}
    let mut untextured=true;
    bevy::asset::VisitAssetDependencies::visit_dependencies(m,&mut |_|untextured=false);
    untextured.then(||m.clone())
}
fn inspect(world:&World,scene:Entity,terrain:&terrain::ForestTerrain)->Option<(Region,Vec<Candidate>)>{
    // Apply only to the actual hidden pending source, before its first
    // normal scene publication. Already-visible/foreign sources never shift.
    if !world.contains_resource::<native_book::NativeBookController>()
        ||world.get::<Visibility>(scene)!=Some(&Visibility::Hidden){return None;}
    let desc=*world.get::<DecorScene>(scene)?;
    let DecorId::Vegetation(id)=desc.id else{return None;};
    if desc.frost{return None;}
    let slot=world.get::<ChildOf>(scene)?.parent();
    let root=world.get::<ChildOf>(slot)?.parent();
    if world.get::<DecorBaseSlot>(slot)?.0!=desc.id||world.get::<DecorIdentity>(root)?.0!=desc.id
        ||world.get::<DecorRequestedLod>(root)?.0!=desc.lod{return None;}
    let p=world.get_resource::<GlobalDecorBridge>()?.decor().presence(desc.id)?;
    if p.root!=root||p.pending_main!=Some(scene){return None;}
    let pose=*world.get::<DecorBodyPose>(root)?;
    let region=region(terrain,pose,id)?;
    let handle=&world.get::<WorldAssetRoot>(scene)?.0;
    let path=handle.path()?;
    if path.source().as_str().is_some()||path.label()!=Some("Scene0")
        ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(handle.id())
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(scene)?){return None;}
    let l=lod_index(desc.lod);
    let name=path.path().to_str()?.replace('\\',"/");
    let suffix=format!("_lod{l}.glb");
    let stem=name.strip_prefix("forest/nature/")?.strip_suffix(suffix.as_str())?;
    if !approved_species().any(|species|species.stem==stem){return None;}
    let mut nodes=vec![scene];let mut visited=BTreeSet::new();let mut result=Vec::new();
    while let Some(e)=nodes.pop(){
        if !visited.insert(e)||visited.len()>MAX_NODES{return None;}
        if let Some(children)=world.get::<Children>(e){
            if nodes.len()+visited.len()+children.len()>MAX_NODES{return None;}
            nodes.extend(children.iter());
        }
        let Some(mesh)=world.get::<Mesh3d>(e)else{continue;};
        let (Some(mesh_name),Some(material_name))=(world.get::<GltfMeshName>(e),world.get::<GltfMaterialName>(e))else{continue;};
        // Source-family + actual original mesh/pigment authored names, and
        // exact same original GLB binding label. Never tint by RGB alone.
        let Some(rule)=RULES.iter().find(|r|r.stem==stem&&r.mesh==mesh_name.0.as_str()
            &&r.name==material_name.0.as_str()).copied()else{continue;};
        let [mi,pi,mat]=rule.lod[l]?;
        if region==Region::Neutral&&rule.role==Role::Ground{continue;}
        let original=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
        if !path_label(world,&mesh.0,path.path(),&format!("Mesh{mi}/Primitive{pi}"))
            ||!path_label(world,original,path.path(),&format!("Material{mat}/std"))
            ||world.get_resource::<Assets<Mesh>>()?.get(&mesh.0).is_none()
            ||!matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::Ignore))
            ||original_material(world,original,rule).is_none()||result.len()>=MAX_PRIMITIVES{return None;}
        result.push(Candidate{entity:e,mesh:mesh.0.id(),original:original.clone(),rule});
    }
    Some((region,result))
}

/// Prepared from the current real hidden pending native decor import, after
/// the ordinary asset/contact gate but before its original visibility marker.
/// This optional art refinement can never block loading/gameplay.
pub(super) fn prepare_pending(world:&mut World,scene:Entity,terrain:&terrain::ForestTerrain){
    let Some((region,rows))=inspect(world,scene,terrain)else{return;};
    if rows.is_empty(){return;}
    world.init_resource::<LeafPalette>();
    world.resource_scope(|world,mut cache:Mut<LeafPalette>|{
        let key=|row:&Candidate|Key{original:row.original.id(),region,role:row.rule.role};
        let missing: BTreeSet<_>=rows.iter().filter(|r|!cache.variants.contains_key(&key(r))).map(|r|key(r)).collect();
        if cache.variants.len()+missing.len()>MAX_VARIANTS{return;}
        // Preflight every original and any previously shared variant. No
        // partial material publication if an optional source is uncertain.
        let mut prepared=Vec::with_capacity(rows.len());
        for row in &rows {
            let k=key(row);
            let Some(m)=original_material(world,&row.original,row.rule)else{return;};
            if world.get::<Mesh3d>(row.entity).is_none_or(|m|m.0.id()!=row.mesh)
                ||world.get::<MeshMaterial3d<StandardMaterial>>(row.entity).is_none_or(|m|m.0.id()!=row.original.id()){
                return;
            }
            if let Some(v)=cache.variants.get(&k) {
                if v.original.id()!=row.original.id()||world.resource::<Assets<StandardMaterial>>().get(&v.handle).is_none(){return;}
            }
            prepared.push((row,k,m));
        }
        for (row,k,mut m) in prepared {
            if !cache.variants.contains_key(&k){
                let (tint,transmission)=optical(region,row.rule.role);
                let old=m.base_color.to_linear();
                let c=(Vec3::new(old.red,old.green,old.blue)*tint).clamp(Vec3::ZERO,Vec3::ONE);
                m.base_color=Color::linear_rgba(c.x,c.y,c.z,old.alpha);
                // The Bevy native flipped Lambertian lobe is a cheap
                // genuine diffuse approximation. It does NOT request screen
                // specular transmission, transparency, or a new light/pass.
                // Keep original ordinary shadows; no guessed leaf thickness
                // / transmitted-shadow receiver geometry.
                m.diffuse_transmission=transmission;
                let handle=world.resource_mut::<Assets<StandardMaterial>>().add(m);
                cache.variants.insert(k,Variant{original:row.original.clone(),handle});
            }
            let handle=cache.variants.get(&k).expect("prepared leaf variant").handle.clone();
            let proof=LeafVariantProof{key:k,mesh:row.mesh,variant:handle.id(),rule:row.rule};
            world.entity_mut(row.entity).insert((MeshMaterial3d(handle),proof));
        }
    });
}
