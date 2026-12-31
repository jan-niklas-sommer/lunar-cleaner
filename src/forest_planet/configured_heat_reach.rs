//! Structural upper bounds for the reviewed fictional hand-tool catalogue.
//! Never a heat grant: real pulses retain their exact balance profile/reach.
//! Shared purely between actual contact and V9/V10/V13 shape validation.
pub const DIRECT_REACH_M:f32=60.;
pub const MAX_CONFIGURED_REACH_M:f32=100.;
pub fn configured_reach_cap(tool_id:&str)->Option<f32>{
    match tool_id{
        "lavawerfer"=>Some(40.),
        "plasmapistole"|"plasmagewehr"=>Some(60.),
        "plasmawerfer"=>Some(MAX_CONFIGURED_REACH_M),
        _=>None,
    }
}
