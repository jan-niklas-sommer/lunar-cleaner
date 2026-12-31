//! V2-only original village detail collision catalogue. One native WorldSupport
//! owner, never a scene or separate persisted simulation. All millimetre bounds
//! are outward-rounded transformed connected components of actual base LOD0
//! indexed triangles (welded at 10um). Snow/deposits are not structural solids.
use super::{BuildingFrame,arch_swept_capsule,BODY_RADIUS,VehicleContactBox,VehicleContactRead,VehicleContactStatus,vehicle_contact};
use crate::{layout::VillageId,preview_world_placements::{PlacementId,VillageDecorKind,VillageLayoutV2},terrain::{ForestTerrain,WaterKind}};
use bevy::math::DVec3;
use std::collections::BTreeSet;

#[derive(Clone,Copy,Debug,PartialEq)]
struct Solid{lo:[i16;3],hi:[i16;3],floor:bool}
impl Solid{
    fn bounds(self)->(DVec3,DVec3){
        (DVec3::from_array(self.lo.map(f64::from))*0.001,DVec3::from_array(self.hi.map(f64::from))*0.001)
    }
}
const BRUNNEN:&[Solid]=&[
    Solid{lo:[-898, -501, -901],hi:[898, 802, 886],floor:false},
    Solid{lo:[480, -251, 147],hi:[975, 52, 693],floor:false},
    Solid{lo:[152, -251, 490],hi:[688, 52, 965],floor:false},
    Solid{lo:[150, -251, -969],hi:[690, 52, -486],floor:false},
    Solid{lo:[478, -251, -694],hi:[977, 52, -146],floor:false},
    Solid{lo:[336, 58, -852],hi:[852, 362, -336],floor:false},
    Solid{lo:[600, 58, -485],hi:[1023, 362, 50],floor:false},
    Solid{lo:[-972, 369, 148],hi:[-483, 672, 692],floor:false},
    Solid{lo:[147, 369, -975],hi:[693, 672, -480],floor:false},
    Solid{lo:[677, -251, -248],hi:[1003, 52, 248],floor:false},
    Solid{lo:[-972, -251, 149],hi:[-483, 52, 691],floor:false},
    Solid{lo:[-248, -251, -1019],hi:[248, 52, -661],floor:false},
    Solid{lo:[590, 58, -53],hi:[1033, 362, 488],floor:false},
    Solid{lo:[-484, 58, 604],hi:[49, 362, 1019],floor:false},
    Solid{lo:[-487, 58, -1031],hi:[52, 362, -592],floor:false},
    Solid{lo:[675, 369, -248],hi:[1005, 672, 248],floor:false},
    Solid{lo:[482, 369, 148],hi:[973, 672, 692],floor:false},
    Solid{lo:[148, 369, 483],hi:[692, 672, 972],floor:false},
    Solid{lo:[-690, 369, 485],hi:[-150, 672, 969],floor:false},
    Solid{lo:[-1019, 369, -248],hi:[-661, 672, 248],floor:false},
    Solid{lo:[-967, 369, -689],hi:[-488, 672, -151],floor:false},
    Solid{lo:[-248, 369, -1015],hi:[248, 672, -665],floor:false},
    Solid{lo:[-248, -251, 666],hi:[248, 52, 1014],floor:false},
    Solid{lo:[-49, 58, 602],hi:[484, 362, 1020],floor:false},
    Solid{lo:[-842, 58, 345],hi:[-345, 362, 842],floor:false},
    Solid{lo:[-855, 58, -855],hi:[-333, 362, -333],floor:false},
    Solid{lo:[-248, 369, 669],hi:[248, 672, 1011],floor:false},
    Solid{lo:[479, 369, -694],hi:[976, 672, -146],floor:false},
    Solid{lo:[-1061, 739, -1061],hi:[1061, 881, 1061],floor:false},
    Solid{lo:[-692, -251, 482],hi:[-148, 52, 973],floor:false},
    Solid{lo:[-1020, -251, -248],hi:[-660, 52, 248],floor:false},
    Solid{lo:[-977, -251, -694],hi:[-478, 52, -146],floor:false},
    Solid{lo:[-688, -251, -965],hi:[-152, 52, -489],floor:false},
    Solid{lo:[345, 58, 345],hi:[843, 362, 843],floor:false},
    Solid{lo:[-1023, 58, -50],hi:[-600, 362, 485],floor:false},
    Solid{lo:[-1029, 58, -486],hi:[-594, 362, 52],floor:false},
    Solid{lo:[-53, 58, -1033],hi:[488, 362, -590],floor:false},
    Solid{lo:[-692, 369, -973],hi:[-148, 672, -482],floor:false},
    Solid{lo:[-625, 299, -641],hi:[625, 362, 641],floor:false},
    Solid{lo:[-941, 799, -81],hi:[-778, 2361, 81],floor:false},
    Solid{lo:[778, 799, -81],hi:[941, 2361, 81],floor:false},
    Solid{lo:[-1151, 2298, -92],hi:[1151, 2452, 92],floor:false},
    Solid{lo:[-1291, 2563, -439],hi:[1291, 2887, -36],floor:false},
    Solid{lo:[-1291, 2563, 36],hi:[1291, 2887, 439],floor:false},
    Solid{lo:[-821, 1928, -47],hi:[-379, 2362, 47],floor:false},
    Solid{lo:[379, 1928, -47],hi:[821, 2362, 47],floor:false},
    Solid{lo:[-1041, 1547, -77],hi:[1041, 1693, 77],floor:false},
    Solid{lo:[-1291, 2193, -929],hi:[1291, 2589, -430],floor:false},
    Solid{lo:[-1291, 2193, 430],hi:[1291, 2589, 929],floor:false},
    Solid{lo:[828, 2278, -802],hi:[891, 2882, 802],floor:false},
    Solid{lo:[-891, 2278, -802],hi:[-828, 2882, 802],floor:false},
    Solid{lo:[-161, 1503, -117],hi:[161, 1737, 117],floor:false},
    Solid{lo:[1028, 1314, -24],hi:[1322, 1646, 27],floor:false},
    Solid{lo:[1271, 1288, -49],hi:[1369, 1391, 49],floor:false},
    Solid{lo:[-1322, 2149, -1097],hi:[1322, 2351, -963],floor:false},
    Solid{lo:[-1322, 2149, 963],hi:[1322, 2351, 1097],floor:false},
    Solid{lo:[-1322, 2227, -1018],hi:[1322, 3061, 22],floor:false},
    Solid{lo:[-1322, 2227, -22],hi:[1322, 3061, 1018],floor:false},
    Solid{lo:[803, 2408, -1130],hi:[1309, 2881, -467],floor:false},
    Solid{lo:[274, 2421, -1118],hi:[781, 2895, -467],floor:false},
    Solid{lo:[-254, 2418, -1124],hi:[254, 2896, -467],floor:false},
    Solid{lo:[-781, 2407, -1129],hi:[-274, 2879, -467],floor:false},
    Solid{lo:[-1309, 2413, -1131],hi:[-803, 2896, -467],floor:false},
    Solid{lo:[539, 2766, -659],hi:[1046, 3171, -105],floor:false},
    Solid{lo:[11, 2758, -676],hi:[517, 3179, -105],floor:false},
    Solid{lo:[-1046, 2771, -652],hi:[-539, 3174, -105],floor:false},
    Solid{lo:[-1309, 2770, -654],hi:[-1066, 3176, -105],floor:false},
    Solid{lo:[-1309, 2421, 467],hi:[-803, 2897, 1119],floor:false},
    Solid{lo:[-781, 2408, 467],hi:[-274, 2874, 1125],floor:false},
    Solid{lo:[-254, 2415, 467],hi:[254, 2898, 1129],floor:false},
    Solid{lo:[274, 2411, 467],hi:[781, 2890, 1130],floor:false},
    Solid{lo:[803, 2412, 467],hi:[1309, 2882, 1125],floor:false},
    Solid{lo:[-1309, 2767, 105],hi:[-1066, 3178, 661],floor:false},
    Solid{lo:[-517, 2774, 105],hi:[-11, 3172, 647],floor:false},
    Solid{lo:[1066, 2777, 105],hi:[1309, 3174, 643],floor:false},
    Solid{lo:[1066, 2774, -643],hi:[1309, 3166, -105],floor:false},
    Solid{lo:[-517, 2774, -650],hi:[-11, 3178, -105],floor:false},
    Solid{lo:[-1046, 2769, 105],hi:[-539, 3160, 647],floor:false},
    Solid{lo:[11, 2781, 105],hi:[517, 3159, 627],floor:false},
    Solid{lo:[539, 2768, 105],hi:[1046, 3179, 661],floor:false},
    Solid{lo:[1268, 2134, -1149],hi:[1431, 3232, 97],floor:false},
    Solid{lo:[-1431, 2134, -1149],hi:[-1268, 3232, 97],floor:false},
    Solid{lo:[1268, 2134, -97],hi:[1431, 3232, 1149],floor:false},
    Solid{lo:[-1431, 2134, -97],hi:[-1268, 3232, 1149],floor:false},
    Solid{lo:[-1431, 3097, -172],hi:[1431, 3423, 172],floor:false},
    Solid{lo:[-14, 1228, -16],hi:[14, 1551, 16],floor:false},
    Solid{lo:[-162, 1007, -14],hi:[162, 1243, 14],floor:false},
    Solid{lo:[-172, 948, -172],hi:[172, 992, 172],floor:false},
    Solid{lo:[-172, 768, -172],hi:[172, 1051, 172],floor:false},
];
// brunnen LOD0 bytes 468252 FNV64 a211215806d6c96a
const BANK:&[Solid]=&[
    Solid{lo:[-691, -121, -202],hi:[-549, 402, 202],floor:false},
    Solid{lo:[-672, 294, 125],hi:[-568, 966, 345],floor:false},
    Solid{lo:[549, -121, -202],hi:[691, 402, 202],floor:false},
    Solid{lo:[568, 294, 125],hi:[672, 966, 345],floor:false},
    Solid{lo:[-781, 394, -244],hi:[781, 467, -96],floor:false},
    Solid{lo:[-781, 394, -74],hi:[781, 467, 74],floor:false},
    Solid{lo:[-781, 394, 96],hi:[781, 467, 244],floor:false},
    Solid{lo:[-781, 563, 198],hi:[781, 717, 276],floor:false},
    Solid{lo:[-781, 763, 238],hi:[781, 917, 316],floor:false},
];
// bank LOD0 bytes 53980 FNV64 a59b4dd6ec3e1289
const WEGWEISER:&[Solid]=&[
    Solid{lo:[-81, -552, -81],hi:[81, 2422, 81],floor:false},
    Solid{lo:[9, -92, -35],hi:[272, 131, 188],floor:false},
    Solid{lo:[-55, -92, -252],hi:[208, 131, -29],floor:false},
    Solid{lo:[-208, -92, 29],hi:[55, 131, 252],floor:false},
    Solid{lo:[-272, -92, -188],hi:[-9, 131, 35],floor:false},
    Solid{lo:[-272, 1928, -152],hi:[828, 2192, 15],floor:false},
    Solid{lo:[-191, 1979, -152],hi:[701, 2142, -25],floor:false},
    Solid{lo:[-702, 1599, -156],hi:[188, 1761, -11],floor:false},
    Solid{lo:[-166, 1239, -183],hi:[700, 1401, 99],floor:false},
    Solid{lo:[-828, 1548, -157],hi:[270, 1811, 31],floor:false},
    Solid{lo:[-248, 1189, -194],hi:[819, 1452, 157],floor:false},
    Solid{lo:[-172, 2399, -172],hi:[172, 2621, 172],floor:false},
];
// wegweiser LOD0 bytes 56400 FNV64 558bef814a9b2d8d
const HOCHBEET:&[Solid]=&[
    Solid{lo:[-862, 28, -476],hi:[862, 232, -404],floor:false},
    Solid{lo:[-862, 28, 404],hi:[862, 232, 476],floor:false},
    Solid{lo:[-862, 249, -476],hi:[862, 451, -404],floor:false},
    Solid{lo:[-862, 249, 404],hi:[862, 451, 476],floor:false},
    Solid{lo:[-896, 28, -411],hi:[-823, 232, 411],floor:false},
    Solid{lo:[823, 28, -411],hi:[896, 232, 411],floor:false},
    Solid{lo:[-896, 249, -411],hi:[-823, 451, 411],floor:false},
    Solid{lo:[823, 249, -411],hi:[896, 451, 411],floor:false},
    Solid{lo:[-891, -302, -471],hi:[-789, 542, -369],floor:false},
    Solid{lo:[-891, -302, 369],hi:[-789, 542, 471],floor:false},
    Solid{lo:[789, -302, -471],hi:[891, 542, -369],floor:false},
    Solid{lo:[789, -302, 369],hi:[891, 542, 471],floor:false},
    Solid{lo:[-831, -52, -411],hi:[831, 402, 411],floor:true},
    Solid{lo:[-742, 369, -324],hi:[-458, 631, -44],floor:false},
    Solid{lo:[-742, 369, 56],hi:[-458, 631, 336],floor:false},
    Solid{lo:[-342, 369, -324],hi:[-58, 631, -44],floor:false},
    Solid{lo:[-342, 369, 56],hi:[-58, 631, 336],floor:false},
    Solid{lo:[233, 298, -64],hi:[479, 582, 182],floor:false},
    Solid{lo:[482, 319, -5],hi:[691, 561, 205],floor:false},
    Solid{lo:[560, 335, -159],hi:[742, 545, 23],floor:false},
    Solid{lo:[233, 314, -332],hi:[451, 566, -114],floor:false},
    Solid{lo:[87, 299, 17],hi:[330, 581, 261],floor:false},
    Solid{lo:[-577, 388, -226],hi:[-384, 531, -33],floor:false},
    Solid{lo:[-708, 388, -147],hi:[-515, 531, 46],floor:false},
    Solid{lo:[-823, 388, -246],hi:[-630, 531, -52],floor:false},
    Solid{lo:[-760, 388, -390],hi:[-567, 531, -197],floor:false},
    Solid{lo:[-614, 388, -377],hi:[-421, 531, -184],floor:false},
    Solid{lo:[-577, 388, 154],hi:[-384, 531, 347],floor:false},
    Solid{lo:[-708, 388, 233],hi:[-515, 531, 426],floor:false},
    Solid{lo:[-823, 388, 134],hi:[-630, 531, 328],floor:false},
    Solid{lo:[-760, 388, -10],hi:[-567, 531, 183],floor:false},
    Solid{lo:[-614, 388, 3],hi:[-421, 531, 196],floor:false},
    Solid{lo:[-177, 388, -226],hi:[16, 531, -33],floor:false},
    Solid{lo:[-308, 388, -147],hi:[-115, 531, 46],floor:false},
    Solid{lo:[-423, 388, -246],hi:[-230, 531, -52],floor:false},
    Solid{lo:[-360, 388, -390],hi:[-167, 531, -197],floor:false},
    Solid{lo:[-214, 388, -377],hi:[-21, 531, -184],floor:false},
    Solid{lo:[-177, 388, 154],hi:[16, 531, 347],floor:false},
    Solid{lo:[-308, 388, 233],hi:[-115, 531, 426],floor:false},
    Solid{lo:[-423, 388, 134],hi:[-230, 531, 328],floor:false},
    Solid{lo:[-360, 388, -10],hi:[-167, 531, 183],floor:false},
    Solid{lo:[-214, 388, 3],hi:[-21, 531, 196],floor:false},
    Solid{lo:[398, 307, -111],hi:[629, 573, 120],floor:false},
    Solid{lo:[361, 299, -261],hi:[605, 581, -17],floor:false},
    Solid{lo:[165, 311, -194],hi:[388, 569, 30],floor:false},
    Solid{lo:[298, 329, 127],hi:[491, 551, 320],floor:false},
    Solid{lo:[618, 330, -80],hi:[809, 550, 111],floor:false},
    Solid{lo:[522, 332, -335],hi:[708, 548, -149],floor:false},
    Solid{lo:[311, 540, 13],hi:[402, 633, 101],floor:false},
    Solid{lo:[606, 502, -114],hi:[696, 595, -26],floor:false},
    Solid{lo:[437, 539, -186],hi:[528, 632, -97],floor:false},
    Solid{lo:[570, 504, -289],hi:[660, 597, -200],floor:false},
    Solid{lo:[231, 527, -128],hi:[322, 620, -40],floor:false},
    Solid{lo:[668, 507, -31],hi:[759, 600, 57],floor:false},
    Solid{lo:[296, 523, -269],hi:[387, 616, -181],floor:false},
];
// hochbeet LOD0 bytes 214020 FNV64 983254a0b496f33f
const LATERNENMAST:&[Solid]=&[
    Solid{lo:[58, -111, -121],hi:[282, 191, 121],floor:false},
    Solid{lo:[-263, -111, -28],hi:[-12, 191, 228],floor:false},
    Solid{lo:[-79, -111, -286],hi:[184, 191, -37],floor:false},
    Solid{lo:[-79, -111, 37],hi:[184, 191, 286],floor:false},
    Solid{lo:[-263, -111, -228],hi:[-12, 191, 28],floor:false},
    Solid{lo:[-77, -552, -77],hi:[77, 2751, 77],floor:false},
    Solid{lo:[-1, 2469, -52],hi:[722, 2571, 52],floor:false},
    Solid{lo:[32, 2062, -41],hi:[458, 2488, 41],floor:false},
    Solid{lo:[-100, 2699, -102],hi:[100, 2902, 95],floor:false},
    Solid{lo:[437, 2247, -172],hi:[763, 2497, 172],floor:false},
    Solid{lo:[469, 1950, -138],hi:[731, 2038, 138],floor:false},
    Solid{lo:[683, 2026, 81],hi:[703, 2259, 105],floor:false},
    Solid{lo:[497, 2026, 81],hi:[517, 2259, 105],floor:false},
    Solid{lo:[497, 2026, -105],hi:[517, 2259, -81],floor:false},
    Solid{lo:[683, 2026, -105],hi:[703, 2259, -81],floor:false},
    Solid{lo:[477, 2026, -129],hi:[723, 2259, 129],floor:false},
];
// laternenmast LOD0 bytes 73912 FNV64 d0feae0bd865536f
const HOLZLAGER:&[Solid]=&[
    Solid{lo:[-1181, -402, -402],hi:[-1058, 1421, -279],floor:false},
    Solid{lo:[-1181, -402, 279],hi:[-1058, 1622, 402],floor:false},
    Solid{lo:[1058, -402, -402],hi:[1181, 1421, -279],floor:false},
    Solid{lo:[1058, -402, 279],hi:[1181, 1622, 402],floor:false},
    Solid{lo:[-3, 150, -295],hi:[194, 350, 328],floor:false},
    Solid{lo:[195, 150, -303],hi:[392, 350, 320],floor:false},
    Solid{lo:[-300, 324, -332],hi:[-103, 524, 291],floor:false},
    Solid{lo:[96, 324, -315],hi:[293, 524, 308],floor:false},
    Solid{lo:[295, 324, -341],hi:[491, 524, 282],floor:false},
    Solid{lo:[492, 324, -329],hi:[689, 524, 294],floor:false},
    Solid{lo:[690, 324, -284],hi:[887, 524, 339],floor:false},
    Solid{lo:[-794, 498, -323],hi:[-598, 698, 300],floor:false},
    Solid{lo:[-399, 498, -304],hi:[-202, 698, 319],floor:false},
    Solid{lo:[394, 498, -317],hi:[590, 698, 306],floor:false},
    Solid{lo:[-102, 672, -300],hi:[95, 872, 323],floor:false},
    Solid{lo:[492, 672, -283],hi:[689, 872, 340],floor:false},
    Solid{lo:[-992, 846, -291],hi:[-796, 1046, 332],floor:false},
    Solid{lo:[-201, 846, -339],hi:[-4, 1046, 284],floor:false},
    Solid{lo:[-3, 846, -304],hi:[194, 1046, 319],floor:false},
    Solid{lo:[195, 846, -334],hi:[392, 1046, 289],floor:false},
    Solid{lo:[-894, 1020, -295],hi:[-697, 1220, 328],floor:false},
    Solid{lo:[-497, 1020, -290],hi:[-301, 1220, 333],floor:false},
    Solid{lo:[-300, 1020, -316],hi:[-103, 1220, 307],floor:false},
    Solid{lo:[96, 1020, -305],hi:[293, 1220, 318],floor:false},
    Solid{lo:[-992, 1194, -331],hi:[-796, 1394, 292],floor:false},
    Solid{lo:[-399, 1194, -332],hi:[-202, 1394, 291],floor:false},
    Solid{lo:[-1171, 1318, -557],hi:[-1069, 1722, 587],floor:false},
    Solid{lo:[1069, 1318, -557],hi:[1171, 1722, 587],floor:false},
    Solid{lo:[-1102, 58, -291],hi:[1102, 161, -188],floor:false},
    Solid{lo:[-1102, 58, 188],hi:[1102, 161, 291],floor:false},
    Solid{lo:[-992, 150, -304],hi:[-796, 350, 319],floor:false},
    Solid{lo:[-794, 150, -320],hi:[-598, 350, 303],floor:false},
    Solid{lo:[-597, 150, -285],hi:[-400, 350, 338],floor:false},
    Solid{lo:[-399, 150, -302],hi:[-202, 350, 321],floor:false},
    Solid{lo:[790, 150, -309],hi:[986, 350, 314],floor:false},
    Solid{lo:[-894, 324, -327],hi:[-697, 524, 296],floor:false},
    Solid{lo:[-102, 324, -333],hi:[95, 524, 290],floor:false},
    Solid{lo:[-597, 498, -309],hi:[-400, 698, 314],floor:false},
    Solid{lo:[-201, 498, -285],hi:[-4, 698, 338],floor:false},
    Solid{lo:[790, 498, -323],hi:[986, 698, 300],floor:false},
    Solid{lo:[-894, 672, -306],hi:[-697, 872, 317],floor:false},
    Solid{lo:[96, 672, -313],hi:[293, 872, 310],floor:false},
    Solid{lo:[-597, 846, -320],hi:[-400, 1046, 303],floor:false},
    Solid{lo:[-102, 1020, -329],hi:[95, 1220, 294],floor:false},
    Solid{lo:[295, 1020, -321],hi:[491, 1220, 302],floor:false},
    Solid{lo:[-794, 1194, -304],hi:[-598, 1394, 319],floor:false},
    Solid{lo:[-201, 1194, -337],hi:[-4, 1394, 286],floor:false},
    Solid{lo:[195, 1194, -340],hi:[392, 1394, 283],floor:false},
    Solid{lo:[790, 1194, -333],hi:[986, 1394, 290],floor:false},
    Solid{lo:[-1362, 1413, -614],hi:[1362, 1803, 590],floor:false},
    Solid{lo:[-963, 180, -313],hi:[-824, 320, -281],floor:false},
    Solid{lo:[-958, 180, 296],hi:[-819, 320, 328],floor:false},
    Solid{lo:[-765, 180, -329],hi:[-626, 320, -297],floor:false},
    Solid{lo:[-760, 180, 280],hi:[-622, 320, 312],floor:false},
    Solid{lo:[-566, 180, -294],hi:[-428, 320, -262],floor:false},
    Solid{lo:[-562, 180, 315],hi:[-424, 320, 347],floor:false},
    Solid{lo:[-369, 180, -311],hi:[-230, 320, -279],floor:false},
    Solid{lo:[-364, 180, 298],hi:[-225, 320, 330],floor:false},
    Solid{lo:[-170, 180, -349],hi:[-32, 320, -317],floor:false},
    Solid{lo:[-166, 180, 260],hi:[-27, 320, 292],floor:false},
    Solid{lo:[27, 180, -304],hi:[166, 320, -272],floor:false},
    Solid{lo:[32, 180, 305],hi:[170, 320, 337],floor:false},
    Solid{lo:[225, 180, -312],hi:[364, 320, -280],floor:false},
    Solid{lo:[230, 180, 297],hi:[369, 320, 329],floor:false},
    Solid{lo:[424, 180, -344],hi:[562, 320, -312],floor:false},
    Solid{lo:[428, 180, 265],hi:[566, 320, 297],floor:false},
    Solid{lo:[622, 180, -298],hi:[760, 320, -266],floor:false},
    Solid{lo:[626, 180, 311],hi:[765, 320, 343],floor:false},
    Solid{lo:[819, 180, -318],hi:[958, 320, -286],floor:false},
    Solid{lo:[824, 180, 291],hi:[963, 320, 323],floor:false},
    Solid{lo:[-863, 354, -336],hi:[-725, 494, -304],floor:false},
    Solid{lo:[-859, 354, 273],hi:[-721, 494, 305],floor:false},
    Solid{lo:[-665, 354, -337],hi:[-527, 494, -305],floor:false},
    Solid{lo:[-661, 354, 272],hi:[-522, 494, 304],floor:false},
    Solid{lo:[-467, 354, -340],hi:[-329, 494, -308],floor:false},
    Solid{lo:[-463, 354, 269],hi:[-325, 494, 301],floor:false},
    Solid{lo:[-270, 354, -341],hi:[-131, 494, -309],floor:false},
    Solid{lo:[-265, 354, 268],hi:[-127, 494, 300],floor:false},
    Solid{lo:[-72, 354, -342],hi:[67, 494, -310],floor:false},
    Solid{lo:[-67, 354, 267],hi:[72, 494, 299],floor:false},
    Solid{lo:[127, 354, -324],hi:[265, 494, -292],floor:false},
    Solid{lo:[131, 354, 285],hi:[270, 494, 317],floor:false},
    Solid{lo:[325, 354, -350],hi:[463, 494, -318],floor:false},
    Solid{lo:[329, 354, 259],hi:[467, 494, 291],floor:false},
    Solid{lo:[522, 354, -338],hi:[661, 494, -306],floor:false},
    Solid{lo:[527, 354, 271],hi:[665, 494, 303],floor:false},
    Solid{lo:[721, 354, -293],hi:[859, 494, -261],floor:false},
    Solid{lo:[725, 354, 316],hi:[863, 494, 348],floor:false},
    Solid{lo:[-963, 528, -298],hi:[-824, 668, -266],floor:false},
    Solid{lo:[-958, 528, 311],hi:[-819, 668, 343],floor:false},
    Solid{lo:[-765, 528, -332],hi:[-626, 668, -300],floor:false},
    Solid{lo:[-760, 528, 277],hi:[-622, 668, 309],floor:false},
    Solid{lo:[-566, 528, -318],hi:[-428, 668, -286],floor:false},
    Solid{lo:[-562, 528, 291],hi:[-424, 668, 323],floor:false},
    Solid{lo:[-369, 528, -313],hi:[-230, 668, -281],floor:false},
    Solid{lo:[-364, 528, 296],hi:[-225, 668, 328],floor:false},
    Solid{lo:[-170, 528, -294],hi:[-32, 668, -262],floor:false},
    Solid{lo:[-166, 528, 315],hi:[-27, 668, 347],floor:false},
    Solid{lo:[27, 528, -339],hi:[166, 668, -307],floor:false},
    Solid{lo:[32, 528, 270],hi:[170, 668, 302],floor:false},
    Solid{lo:[225, 528, -333],hi:[364, 668, -301],floor:false},
    Solid{lo:[230, 528, 276],hi:[369, 668, 308],floor:false},
    Solid{lo:[424, 528, -326],hi:[562, 668, -294],floor:false},
    Solid{lo:[428, 528, 283],hi:[566, 668, 315],floor:false},
    Solid{lo:[622, 528, -335],hi:[760, 668, -303],floor:false},
    Solid{lo:[626, 528, 274],hi:[765, 668, 306],floor:false},
    Solid{lo:[819, 528, -332],hi:[958, 668, -300],floor:false},
    Solid{lo:[824, 528, 277],hi:[963, 668, 309],floor:false},
    Solid{lo:[-863, 702, -315],hi:[-725, 842, -283],floor:false},
    Solid{lo:[-859, 702, 294],hi:[-721, 842, 326],floor:false},
    Solid{lo:[-665, 702, -310],hi:[-527, 842, -278],floor:false},
    Solid{lo:[-661, 702, 299],hi:[-522, 842, 331],floor:false},
    Solid{lo:[-467, 702, -347],hi:[-329, 842, -315],floor:false},
    Solid{lo:[-463, 702, 262],hi:[-325, 842, 294],floor:false},
    Solid{lo:[-270, 702, -301],hi:[-131, 842, -269],floor:false},
    Solid{lo:[-265, 702, 308],hi:[-127, 842, 340],floor:false},
    Solid{lo:[-72, 702, -309],hi:[67, 842, -277],floor:false},
    Solid{lo:[-67, 702, 300],hi:[72, 842, 332],floor:false},
    Solid{lo:[127, 702, -322],hi:[265, 842, -290],floor:false},
    Solid{lo:[131, 702, 287],hi:[270, 842, 319],floor:false},
    Solid{lo:[325, 702, -340],hi:[463, 842, -308],floor:false},
    Solid{lo:[329, 702, 269],hi:[467, 842, 301],floor:false},
    Solid{lo:[522, 702, -292],hi:[661, 842, -260],floor:false},
    Solid{lo:[527, 702, 317],hi:[665, 842, 349],floor:false},
    Solid{lo:[721, 702, -294],hi:[859, 842, -262],floor:false},
    Solid{lo:[725, 702, 315],hi:[863, 842, 347],floor:false},
    Solid{lo:[-963, 876, -300],hi:[-824, 1016, -268],floor:false},
    Solid{lo:[-958, 876, 309],hi:[-819, 1016, 341],floor:false},
    Solid{lo:[-765, 876, -318],hi:[-626, 1016, -286],floor:false},
    Solid{lo:[-760, 876, 291],hi:[-622, 1016, 323],floor:false},
    Solid{lo:[-566, 876, -329],hi:[-428, 1016, -297],floor:false},
    Solid{lo:[-562, 876, 280],hi:[-424, 1016, 312],floor:false},
    Solid{lo:[-369, 876, -300],hi:[-230, 1016, -268],floor:false},
    Solid{lo:[-364, 876, 309],hi:[-225, 1016, 341],floor:false},
    Solid{lo:[-170, 876, -348],hi:[-32, 1016, -316],floor:false},
    Solid{lo:[-166, 876, 261],hi:[-27, 1016, 293],floor:false},
    Solid{lo:[27, 876, -313],hi:[166, 1016, -281],floor:false},
    Solid{lo:[32, 876, 296],hi:[170, 1016, 328],floor:false},
    Solid{lo:[225, 876, -343],hi:[364, 1016, -311],floor:false},
    Solid{lo:[230, 876, 266],hi:[369, 1016, 298],floor:false},
    Solid{lo:[424, 876, -295],hi:[562, 1016, -263],floor:false},
    Solid{lo:[428, 876, 314],hi:[566, 1016, 346],floor:false},
    Solid{lo:[622, 876, -330],hi:[760, 1016, -298],floor:false},
    Solid{lo:[626, 876, 279],hi:[765, 1016, 311],floor:false},
    Solid{lo:[819, 876, -297],hi:[958, 1016, -265],floor:false},
    Solid{lo:[824, 876, 312],hi:[963, 1016, 344],floor:false},
    Solid{lo:[-863, 1050, -304],hi:[-725, 1190, -272],floor:false},
    Solid{lo:[-859, 1050, 305],hi:[-721, 1190, 337],floor:false},
    Solid{lo:[-665, 1050, -315],hi:[-527, 1190, -283],floor:false},
    Solid{lo:[-661, 1050, 294],hi:[-522, 1190, 326],floor:false},
    Solid{lo:[-467, 1050, -299],hi:[-329, 1190, -267],floor:false},
    Solid{lo:[-463, 1050, 310],hi:[-325, 1190, 342],floor:false},
    Solid{lo:[-270, 1050, -325],hi:[-131, 1190, -293],floor:false},
    Solid{lo:[-265, 1050, 284],hi:[-127, 1190, 316],floor:false},
    Solid{lo:[-72, 1050, -338],hi:[67, 1190, -306],floor:false},
    Solid{lo:[-67, 1050, 271],hi:[72, 1190, 303],floor:false},
    Solid{lo:[127, 1050, -314],hi:[265, 1190, -282],floor:false},
    Solid{lo:[131, 1050, 295],hi:[270, 1190, 327],floor:false},
    Solid{lo:[325, 1050, -330],hi:[463, 1190, -298],floor:false},
    Solid{lo:[329, 1050, 279],hi:[467, 1190, 311],floor:false},
    Solid{lo:[522, 1050, -318],hi:[661, 1190, -286],floor:false},
    Solid{lo:[527, 1050, 291],hi:[665, 1190, 323],floor:false},
    Solid{lo:[721, 1050, -309],hi:[859, 1190, -277],floor:false},
    Solid{lo:[725, 1050, 300],hi:[863, 1190, 332],floor:false},
    Solid{lo:[-963, 1224, -340],hi:[-824, 1364, -308],floor:false},
    Solid{lo:[-958, 1224, 269],hi:[-819, 1364, 301],floor:false},
    Solid{lo:[-765, 1224, -313],hi:[-626, 1364, -281],floor:false},
    Solid{lo:[-760, 1224, 296],hi:[-622, 1364, 328],floor:false},
    Solid{lo:[-566, 1224, -309],hi:[-428, 1364, -277],floor:false},
    Solid{lo:[-562, 1224, 300],hi:[-424, 1364, 332],floor:false},
    Solid{lo:[-369, 1224, -341],hi:[-230, 1364, -309],floor:false},
    Solid{lo:[-364, 1224, 268],hi:[-225, 1364, 300],floor:false},
    Solid{lo:[-170, 1224, -346],hi:[-32, 1364, -314],floor:false},
    Solid{lo:[-166, 1224, 263],hi:[-27, 1364, 295],floor:false},
    Solid{lo:[27, 1224, -318],hi:[166, 1364, -286],floor:false},
    Solid{lo:[32, 1224, 291],hi:[170, 1364, 323],floor:false},
    Solid{lo:[225, 1224, -349],hi:[364, 1364, -317],floor:false},
    Solid{lo:[230, 1224, 260],hi:[369, 1364, 292],floor:false},
    Solid{lo:[424, 1224, -315],hi:[562, 1364, -283],floor:false},
    Solid{lo:[428, 1224, 294],hi:[566, 1364, 326],floor:false},
    Solid{lo:[622, 1224, -323],hi:[760, 1364, -291],floor:false},
    Solid{lo:[626, 1224, 286],hi:[765, 1364, 318],floor:false},
    Solid{lo:[819, 1224, -342],hi:[958, 1364, -310],floor:false},
    Solid{lo:[824, 1224, 267],hi:[963, 1364, 299],floor:false},
    Solid{lo:[-201, 150, -340],hi:[-4, 350, 283],floor:false},
    Solid{lo:[394, 150, -335],hi:[590, 350, 288],floor:false},
    Solid{lo:[591, 150, -289],hi:[788, 350, 334],floor:false},
    Solid{lo:[-696, 324, -328],hi:[-499, 524, 295],floor:false},
    Solid{lo:[-497, 324, -331],hi:[-301, 524, 292],floor:false},
    Solid{lo:[-992, 498, -289],hi:[-796, 698, 334],floor:false},
    Solid{lo:[-3, 498, -330],hi:[194, 698, 293],floor:false},
    Solid{lo:[195, 498, -324],hi:[392, 698, 299],floor:false},
    Solid{lo:[591, 498, -326],hi:[788, 698, 297],floor:false},
    Solid{lo:[-696, 672, -301],hi:[-499, 872, 322],floor:false},
    Solid{lo:[-497, 672, -338],hi:[-301, 872, 285],floor:false},
    Solid{lo:[-300, 672, -292],hi:[-103, 872, 331],floor:false},
    Solid{lo:[295, 672, -331],hi:[491, 872, 292],floor:false},
    Solid{lo:[690, 672, -285],hi:[887, 872, 338],floor:false},
    Solid{lo:[-794, 846, -309],hi:[-598, 1046, 314],floor:false},
    Solid{lo:[-399, 846, -291],hi:[-202, 1046, 332],floor:false},
    Solid{lo:[394, 846, -286],hi:[590, 1046, 337],floor:false},
    Solid{lo:[591, 846, -321],hi:[788, 1046, 302],floor:false},
    Solid{lo:[790, 846, -288],hi:[986, 1046, 335],floor:false},
    Solid{lo:[-696, 1020, -306],hi:[-499, 1220, 317],floor:false},
    Solid{lo:[492, 1020, -309],hi:[689, 1220, 314],floor:false},
    Solid{lo:[690, 1020, -300],hi:[887, 1220, 323],floor:false},
    Solid{lo:[-597, 1194, -300],hi:[-400, 1394, 323],floor:false},
    Solid{lo:[-3, 1194, -309],hi:[194, 1394, 314],floor:false},
    Solid{lo:[394, 1194, -306],hi:[590, 1394, 317],floor:false},
    Solid{lo:[591, 1194, -314],hi:[788, 1394, 309],floor:false},
    Solid{lo:[-1350, 1522, -654],hi:[-827, 1741, 110],floor:false},
    Solid{lo:[-806, 1520, -666],hi:[-283, 1754, 110],floor:false},
    Solid{lo:[-261, 1521, -662],hi:[261, 1741, 110],floor:false},
    Solid{lo:[283, 1523, -651],hi:[806, 1745, 110],floor:false},
    Solid{lo:[827, 1526, -636],hi:[1350, 1751, 110],floor:false},
    Solid{lo:[-1077, 1689, -72],hi:[-554, 1906, 573],floor:false},
    Solid{lo:[-534, 1694, -47],hi:[-11, 1892, 573],floor:false},
    Solid{lo:[11, 1688, -75],hi:[534, 1886, 573],floor:false},
    Solid{lo:[554, 1691, -61],hi:[1077, 1898, 573],floor:false},
    Solid{lo:[1099, 1693, -53],hi:[1350, 1902, 573],floor:false},
    Solid{lo:[-1350, 1692, -55],hi:[-1099, 1889, 573],floor:false},
];
// holzlager LOD0 bytes 613516 FNV64 3f0515485fabb6b0
const BRIEFKASTEN:&[Solid]=&[
    Solid{lo:[-56, -501, -56],hi:[56, 1021, 56],floor:false},
    Solid{lo:[-161, 999, -251],hi:[161, 1061, 251],floor:true},
    Solid{lo:[-152, 1053, -261],hi:[152, 1364, 261],floor:false},
    Solid{lo:[-102, 1183, -274],hi:[102, 1227, -253],floor:false},
    Solid{lo:[-22, 1107, -297],hi:[22, 1153, -255],floor:false},
    Solid{lo:[148, 1158, 86],hi:[187, 1422, 114],floor:false},
    Solid{lo:[163, 1329, 99],hi:[182, 1442, 261],floor:false},
];
// briefkasten LOD0 bytes 34736 FNV64 65b94b90608e7d27
const ZAUN:&[Solid]=&[
    Solid{lo:[-1077, -552, -31],hi:[-924, 1082, 121],floor:false},
    Solid{lo:[-1085, 1033, -41],hi:[-915, 1207, 126],floor:false},
    Solid{lo:[-1001, 249, 18],hi:[1001, 351, 81],floor:false},
    Solid{lo:[-1001, 669, 18],hi:[1001, 771, 81],floor:false},
    Solid{lo:[-872, 49, -37],hi:[-708, 933, 14],floor:false},
    Solid{lo:[-609, 49, -37],hi:[-447, 960, 14],floor:false},
    Solid{lo:[-347, 49, -37],hi:[-185, 945, 14],floor:false},
    Solid{lo:[-85, 49, -37],hi:[77, 966, 14],floor:false},
    Solid{lo:[177, 49, -37],hi:[339, 968, 14],floor:false},
    Solid{lo:[438, 49, -37],hi:[602, 917, 14],floor:false},
    Solid{lo:[701, 49, -37],hi:[863, 913, 14],floor:false},
];
// zaun LOD0 bytes 44756 FNV64 74129da9a95ee725
const ZAUN_PFOSTEN:&[Solid]=&[
    Solid{lo:[-77, -552, -31],hi:[77, 1082, 121],floor:false},
    Solid{lo:[-85, 1033, -41],hi:[85, 1207, 126],floor:false},
];
// zaun_pfosten LOD0 bytes 13676 FNV64 2161d74322b2326f

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum VillageDetailModel{Well,Bench,Sign,Planter,Lantern,Woodpile,Mailbox,Fence,Post}
impl VillageDetailModel{
    fn specification(self)->(&'static str,usize,u64,&'static [Solid]){
      match self{
        Self::Well=>("villages/details/brunnen",468252,0xa211215806d6c96a,BRUNNEN),
        Self::Bench=>("villages/details/bank",53980,0xa59b4dd6ec3e1289,BANK),
        Self::Sign=>("villages/details/wegweiser",56400,0x558bef814a9b2d8d,WEGWEISER),
        Self::Planter=>("villages/details/hochbeet",214020,0x983254a0b496f33f,HOCHBEET),
        Self::Lantern=>("villages/details/laternenmast",73912,0xd0feae0bd865536f,LATERNENMAST),
        Self::Woodpile=>("villages/details/holzlager",613516,0x3f0515485fabb6b0,HOLZLAGER),
        Self::Mailbox=>("villages/details/briefkasten",34736,0x65b94b90608e7d27,BRIEFKASTEN),
        Self::Fence=>("villages/details/zaun",44756,0x74129da9a95ee725,ZAUN),
        Self::Post=>("villages/details/zaun_pfosten",13676,0x2161d74322b2326f,ZAUN_PFOSTEN),
      }
    }
    pub(crate) fn from_stem(stem:&str)->Option<Self>{
      [Self::Well,Self::Bench,Self::Sign,Self::Planter,Self::Lantern,Self::Woodpile,Self::Mailbox,Self::Fence,Self::Post].into_iter().find(|m|m.specification().0==stem)
    }
}
/// Construct once from the publisher's actual original staged LOD0 bytes.
/// Immutable static contacts are shared across render LODs; the render owner
/// must separately verify its chosen visual/frost source before publication.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct VerifiedVillageDetailSource{model:VillageDetailModel}
impl VerifiedVillageDetailSource{
    pub(crate) fn verify(model:VillageDetailModel,bytes:&[u8])->Result<Self,String>{
      let (name,len,witness,_)=model.specification();
      if bytes.len()!=len||bytes.iter().fold(0xcbf29ce484222325_u64,|h,b|(h^u64::from(*b)).wrapping_mul(0x100000001b3))!=witness{
        return Err(format!("missing or changed original detail collider source {name}"));
      }
      Ok(Self{model})
    }
}
/// Exact published part frame: native owner uses the very same body pose for
/// paired visual roots. Fence's right endpoint is +1m X from parent.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct VillageDetailInput{
    pub id:PlacementId,pub frame:BuildingFrame,pub source:VerifiedVillageDetailSource,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct SupportedVillageDetail{
    pub id:PlacementId,pub frame:BuildingFrame,model:VillageDetailModel,
    lo:DVec3,hi:DVec3,
}
impl SupportedVillageDetail{
    fn new(input:VillageDetailInput)->Self{
      let model=input.source.model;
      let (lo,hi)=model.specification().3.iter().map(|s|s.bounds()).fold((DVec3::splat(f64::INFINITY),DVec3::splat(f64::NEG_INFINITY)),|(lo,hi),(a,b)|(lo.min(a),hi.max(b)));
      Self{id:input.id,frame:input.frame,model,lo,hi}
    }
    pub(crate) fn blocks_foot(&self,from:DVec3,to:DVec3,height:f64,max_step:f64)->bool{
      if !from.is_finite()||!to.is_finite()||!height.is_finite()||height<=0.||!max_step.is_finite()||max_step<0.{return true;}
      let a=self.frame.to_local(from);let b=self.frame.to_local(to);
      let pad=BODY_RADIUS+height*from.normalize_or_zero().cross(self.frame.up).length().max(to.normalize_or_zero().cross(self.frame.up).length())+0.01;
      if a.x.min(b.x)>self.hi.x+pad||a.x.max(b.x)<self.lo.x-pad||
         a.z.min(b.z)>self.hi.z+pad||a.z.max(b.z)<self.lo.z-pad||
         a.y.min(b.y)>=self.hi.y||a.y.max(b.y)+height<self.lo.y{return false;}
      self.model.specification().3.iter().any(|s|{
        let(lo,hi)=s.bounds();
        // Only a genuinely checked flat top can use normal step tolerance.
        let step=if s.floor{max_step.min(0.23)}else{0.};
        let aa=a+DVec3::Y*step;let bb=b+DVec3::Y*step;
        arch_swept_capsule(aa,bb,lo,hi,pad,(height-step).max(0.001))
      })
    }
    pub(crate) fn vehicle_box(&self,query:VehicleContactBox,remaining:usize)->VehicleContactRead{
      use VehicleContactStatus as S;
      let Some(local)=query.model(self.frame)else{return VehicleContactRead::new(S::Invalid);};
      let e=local.axes[0].abs()*local.half.x+local.axes[1].abs()*local.half.y+local.axes[2].abs()*local.half.z;
      if (local.center-e-self.hi).max_element()>0.||(self.lo-local.center-e).max_element()>0.{return VehicleContactRead::new(S::Clear);}
      let mut read=VehicleContactRead::new(S::Clear);
      for s in self.model.specification().3{
        let(lo,hi)=s.bounds();
        read.add(vehicle_contact::wedge_box(local,lo,hi,[lo.y;2],[hi.y;2],remaining.saturating_sub(read.interval_tests)));
        if read.status!=S::Clear{break;}
      }
      read
    }
    pub(crate) fn floor_below(&self,dir:DVec3,cap:f64)->Option<f64>{
      // Broad horizontal plane projection once; per component actual
      // top support only where original horizontal triangles covered samples.
      let (_,p)=self.frame.ray_plane(dir,self.lo.y)?;
      if p.x<self.lo.x-0.1||p.x>self.hi.x+0.1||p.y<self.lo.z-0.1||p.y>self.hi.z+0.1{return None;}
      self.model.specification().3.iter().filter(|s|s.floor).filter_map(|s|{
        let(lo,hi)=s.bounds();let(rad,p)=self.frame.ray_plane(dir,hi.y)?;
        // Stay inside the audited inset of the real top, not its chamfer.
        let x=(hi.x-lo.x)*0.1;let z=(hi.z-lo.z)*0.1;
        (rad<=cap&&p.x>=lo.x+x&&p.x<=hi.x-x&&p.y>=lo.z+z&&p.y<=hi.z-z).then_some(rad)
      }).max_by(f64::total_cmp)
    }
}
fn expected(slot:u8,kind:VillageDecorKind)->Option<VillageDetailModel>{
    use VillageDetailModel as M;
    match(slot,kind){
      (0,VillageDecorKind::Well)=>Some(M::Well),(1|2,VillageDecorKind::Bench)=>Some(M::Bench),
      (3,VillageDecorKind::Sign)=>Some(M::Sign),(4,VillageDecorKind::Planter)=>Some(M::Planter),
      (5,VillageDecorKind::Lantern)=>Some(M::Lantern),(6,VillageDecorKind::Woodpile)=>Some(M::Woodpile),
      (7,VillageDecorKind::Mailbox)=>Some(M::Mailbox),(8,VillageDecorKind::Fence)=>Some(M::Fence),_=>None,
    }
}
/// Validate the entire bounded resident transaction before insertion. Empty
/// accepted set is allowed; absent individual source means caller omits both
/// visual and collision; malformed partial fence never gets one solid child.
pub(crate) fn prepare_details(terrain:&ForestTerrain,village:&VillageLayoutV2,inputs:&[VillageDetailInput])->Result<Vec<SupportedVillageDetail>,String>{
    let id=village.buildings.village;
    if terrain.selected_planet_recipe().is_none_or(|r|r.version()!=2)||village.version!=2||
        village.buildings.seed!=terrain.seed()||inputs.len()>10{return Err("foreign or oversized V2 detail support".into());}
    let mut ids=BTreeSet::new();let mut result=Vec::with_capacity(inputs.len());
    for input in inputs{
      if input.id.seed!=terrain.seed()||input.id.village!=id||!ids.insert(input.id)||!(128..=137).contains(&input.id.slot){
        return Err("duplicate or foreign V2 detail part".into());
      }
      let slot=input.id.slot-128;
      let anchor=village.decor_anchors.iter().find(|a|a.slot==slot.min(8)).ok_or("missing exact V2 detail anchor")?;
      let parent=if slot==9{inputs.iter().find(|p|p.id.slot==136).ok_or("missing compound fence parent")?}else{input};
      let actual=if slot==9{VillageDetailModel::Post}else{expected(slot,anchor.kind).ok_or("unsupported detail role")?};
      let f=input.frame;let pf=parent.frame;
      let ground=terrain.ground_position(anchor.direction).ok_or("missing detail earth")?;
      let delta=pf.origin-ground;let lift=delta.dot(anchor.direction);
      let heading=-anchor.heading;let right=anchor.direction.cross(heading);
      if parent.source.model!=expected(slot.min(8),anchor.kind).ok_or("unsupported detail parent")?||
         actual!=input.source.model||terrain.sample(anchor.direction).is_none_or(|s|s.water!=WaterKind::Dry)||
         ground.distance(anchor.ground_position)>1e-6||!f.origin.is_finite()||!lift.is_finite()||!(-1e-6..=0.180001).contains(&lift)||
         (delta-anchor.direction*lift).length()>1e-6||
         f.up.distance(anchor.direction)>1e-8||f.back.distance(heading)>1e-8||f.right.distance(right)>1e-8||
         !f.up.is_finite()||!f.back.is_finite()||!f.right.is_finite()||
         f.origin.distance(pf.origin+if slot==9{pf.right}else{DVec3::ZERO})>1e-6{
        return Err("detail source, frame or compound anchor mismatch".into());
      }
      result.push(SupportedVillageDetail::new(*input));
    }
    if ids.iter().any(|p|p.slot==136)!=ids.iter().any(|p|p.slot==137){return Err("partial compound fence".into());}
    result.sort_by_key(|p|p.id);Ok(result)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn authored_fence_keeps_actual_open_air_below_rail(){
      let frame=BuildingFrame{origin:DVec3::Y*2000.,up:DVec3::Y,right:DVec3::X,back:DVec3::Z};
      let p=SupportedVillageDetail::new(VillageDetailInput{id:PlacementId{seed:1,village:VillageId(0),slot:136},frame,source:VerifiedVillageDetailSource{model:VillageDetailModel::Fence}});
      let a=frame.to_body(DVec3::new(0.,0.,-1.));let b=frame.to_body(DVec3::new(0.,0.,1.));
      assert!(p.blocks_foot(a,b,1.74,0.));
      assert!(!p.blocks_foot(a+2.*DVec3::Y,b+2.*DVec3::Y,1.74,0.));
      assert!(!p.blocks_foot(a+4.*DVec3::X,b+4.*DVec3::X,1.74,0.));
    }
    #[test]fn source_identity_and_sparse_component_bounds(){
      assert!(VerifiedVillageDetailSource::verify(VillageDetailModel::Bench,&[]).is_err());
      for model in [VillageDetailModel::Well,VillageDetailModel::Bench,VillageDetailModel::Sign,VillageDetailModel::Planter,VillageDetailModel::Lantern,VillageDetailModel::Woodpile,VillageDetailModel::Mailbox,VillageDetailModel::Fence,VillageDetailModel::Post]{
        let(_,_,_,parts)=model.specification();assert!(parts.len()>1&&parts.len()<=221);
        assert!(parts.iter().all(|p|(0..3).all(|i|p.lo[i]<p.hi[i])));
      }
    }
}
