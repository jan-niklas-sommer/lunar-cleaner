//! Typed import of an independent release-cooked, content-pinned Station.
//! Never accepts save/peer bytes. Preserve original physics/authority types.
use super::*;
use serde::{Deserialize,Serialize};
#[derive(Serialize,Deserialize)]
struct Station{
    site:u32,road:u64,left:[bool;2],basis:[[f64;3];5],ranges:[[f64;2];4],
    access:Vec<[f64;3]>,excluded:Vec<u64>,certificate:Vec<u8>,
}
impl NormalHomebasePlan{
    pub(crate) fn cook_selected_station(&self)->Result<Vec<u8>,String>{
        if self.construction_probe_only || self.recipe!=NormalPlotRecipe::StableAccess{return Err("not a final curated station".into());}
        let f=self.base.frame;let y=self.yard;
        let s=Station{site:self.base.village.0,road:self.road.0,left:[y.workshop==NormalWorkshopSide::Left,y.hangar==NormalHangarSide::Left],
            basis:[f.origin,f.right,f.up,f.back,self.start].map(|p|p.to_array()),
            ranges:[y.workshop_ground_y,y.hangar_ground_y,y.workshop_grade_y,y.hangar_grade_y],
            access:self.access.iter().map(|p|p.to_array()).collect(),excluded:self.reserved_vegetation.iter().map(|v|v.0).collect(),
            certificate:self.frozen_selection_bytes()};
        postcard::to_stdvec(&s).map_err(|e|e.to_string())
    }
    pub(crate) fn import_selected_station(bytes:&[u8],layout:&mut ForestLayout,t:&ForestTerrain,start:DVec3)->Result<Self,String>{
        if bytes.is_empty() || bytes.len()>1024*1024 || !is_curated_homebase_world(t) || !layout.matches_terrain(t) ||
            !layout.normal_homebase_exclusions().is_empty(){return Err("invalid curated station import context".into());}
        let (s,end)=postcard::take_from_bytes::<Station>(bytes).map_err(|e|e.to_string())?;
        let [origin,right,up,back,spawn]=s.basis.map(DVec3::from_array);
        let unit=|p:DVec3|p.is_finite()&&(p.length_squared()-1.).abs()<1e-8;
        if !end.is_empty() || spawn!=start || !origin.is_finite() || ![right,up,back,spawn].into_iter().all(unit)
            || right.cross(up).dot(back)<1.-1e-8 || up.dot(origin.normalize())<0.98 || s.access.is_empty()
            || s.access.len()>4096 || s.excluded.len()>1024 || !s.access.iter().all(|p|p.iter().all(|v|v.is_finite()))
            || s.ranges.iter().any(|r|!r[0].is_finite()||!r[1].is_finite()||r[0]>r[1]) || s.excluded.windows(2).any(|p|p[0]>=p[1]){
            return Err("invalid cooked station frame, reservation or route".into());
        }
        let [w,h,wg,hg]=s.ranges;
        let base=GlobalHomebase{village:VillageId(s.site),seed:t.seed(),profile:(t.radius_m().to_bits(),t.settings()),frame:BuildingFrame{origin,right,up,back}};
        let yard=NormalStationYard{workshop:if s.left[0]{NormalWorkshopSide::Left}else{NormalWorkshopSide::Right},
            hangar:if s.left[1]{NormalHangarSide::Left}else{NormalHangarSide::Right},workshop_ground_y:w,hangar_ground_y:h,workshop_grade_y:wg,hangar_grade_y:hg};
        let plan=Self{base,yard,road:RoadId(s.road),start,layout:layout.settings(),access:s.access.into_iter().map(DVec3::from_array).collect(),
            reserved_vegetation:s.excluded.into_iter().map(VegetationId).collect(),construction_probe_only:false,recipe:NormalPlotRecipe::StableAccess};
        if plan.frozen_selection_bytes()!=s.certificate || layout.road_by_id(plan.road).is_none() ||
            !layout.villages().iter().any(|v|v.is_homebase&&v.id==plan.base.village){
            return Err("cooked station certificate or road/site mismatch".into());
        }
        // Verify exact physical source slots before applying a construction reservation.
        let mut cells=std::collections::BTreeMap::new();
        for id in &plan.reserved_vegetation{
            let cell=NodeId((id.0>>16) as u32);
            let actual=cells.entry(cell).or_insert_with(||layout.vegetation_for_cell(t,cell).into_iter().map(|r|r.id).collect::<BTreeSet<_>>());
            if !actual.contains(id){return Err("station reserved an absent original slot".into());}
        }
        if !plan.reserved_vegetation.is_empty(){layout.set_normal_homebase_exclusions(plan.reserved_vegetation.clone())?;}
        if !plan.matches_spawn(t,layout,start){
            layout.discard_unpublished_normal_homebase_exclusions();return Err("cooked station mismatched spawn".into());
        }
        Ok(plan)
    }
}
