//! Only this exact audited import lookup may project to the original full
//! physical recipe. Both compiled digests and raw, normalized hook text must
//! match. A real recipe edit takes the new full digest instead.
use super::{isolated_source_recipe_digest,Cow,OnceLock};
pub(super) fn physical()->&'static [u8]{
    static BYTES:OnceLock<Cow<'static,[u8]>>=OnceLock::new();
    BYTES.get_or_init(||{
        let full=&include_bytes!("village_layout.rs")[..];let name=b"curated-village-layout-v2";
        if isolated_source_recipe_digest(name,full)!=NEW{return Cow::Borrowed(full);}
        let Ok(raw)=std::str::from_utf8(full) else{return Cow::Borrowed(full);};
        let raw=raw.replace("\r\n","\n");let Some(body)=raw.strip_suffix(TAIL) else{return Cow::Borrowed(full);};
        if body.matches(HOOK).count()!=1{return Cow::Borrowed(full);}
        let restored=body.replacen(HOOK,"",1).into_bytes();
        if isolated_source_recipe_digest(name,&restored)!=OLD{return Cow::Borrowed(full);}Cow::Owned(restored)
    }).as_ref()
}
const NEW:[u8;32]=[129,140,59,48,101,129,61,45,6,33,216,209,71,83,243,209,107,145,0,75,155,83,204,234,8,254,27,28,150,174,115,198];
const OLD:[u8;32]=[47,177,56,175,90,90,85,170,188,226,20,155,254,243,8,213,69,245,168,132,34,68,7,70,74,240,205,8,119,168,148,138];
const HOOK:&str=r#"    if let Some(plan)=COOKED_V2.get().and_then(|get|get(layout,terrain,id)){return Ok(plan);}
"#;
const TAIL:&str=r#"// Dispatch is registered exclusively after verified curated-world admission.
type CookedV2=fn(&ForestLayout,&ForestTerrain,VillageId)->Option<VillageLayoutV2>;
static COOKED_V2:std::sync::OnceLock<CookedV2>=std::sync::OnceLock::new();
impl VillageLayoutV2{
    pub(crate) fn install_cooked(get:CookedV2){let _=COOKED_V2.set(get);}
}
"#;
