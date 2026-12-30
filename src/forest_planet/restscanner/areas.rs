//! Other search centres on the same E265 map. Travel distances always start
//! at the actual local body. Only the local sphere permits object or path
//! queries. All remote views are ground observations, never player poses.
use crate::{
    global_map_adapter::{GlobalMapFrame, MapPlayerPose},
    progression::AreaUnits,
    thaw::{FrostCell, FrostSurface, FrostTileState},
};
use bevy::math::DVec3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    Here,
    Pin,
    Village(u32),
    // A witness from the E243 compact cursor. This is deliberately neither a
    // "nearest" claim nor a hidden sweep of the world's remaining tiles.
    Witness(FrostCell),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Centre {
    pub scope: Scope,
    pub point: DVec3,
}

impl Centre {
    pub fn here(player: MapPlayerPose) -> Self {
        Self {
            scope: Scope::Here,
            point: player.direction,
        }
    }
    pub fn local(self) -> bool {
        self.scope == Scope::Here
    }
    /// Transport the player's heading to the chart; for exact antipodes
    /// retain a valid tangent without fabricating a travel bearing.
    pub fn projection(self, player: MapPlayerPose) -> Option<MapPlayerPose> {
        if self.local() {
            return Some(player);
        }
        let from = player.direction;
        let to = self.point.try_normalize()?;
        let tangent = from.cross(to);
        let heading = if let Some(axis) = tangent
            .try_normalize()
            .filter(|_| tangent.length_squared() > 1e-24)
        {
            let cos = from.dot(to).clamp(-1., 1.);
            let sin = tangent.length();
            player.heading * cos
                + axis.cross(player.heading) * sin
                + axis * (axis.dot(player.heading) * (1. - cos))
        } else {
            player.heading
        };
        MapPlayerPose::new(to, heading).ok()
    }

    /// The stable selection survives ordinary sequence changes. A lost
    /// ping, disappeared frost witness or completed village returns to Here.
    pub fn resolve(
        scope: Scope,
        frame: &GlobalMapFrame,
        pin: Option<DVec3>,
        surface: &FrostSurface,
    ) -> Option<Self> {
        let point = match scope {
            Scope::Here => frame.player.direction,
            Scope::Pin => pin?.try_normalize().filter(|p| p.is_finite())?,
            Scope::Village(id) => {
                frame
                    .villages
                    .iter()
                    .find(|v| v.anchor.id.0 == id && v.remaining != AreaUnits::ZERO)?
                    .anchor
                    .direction
            }
            Scope::Witness(cell) => {
                if !surface.is_compact() || surface.frost_cell(cell)? == 0 {
                    return None;
                }
                surface.cell_direction(cell)?
            }
        };
        Some(Self { scope, point })
    }

    /// Advance only on explicit input. No frame-by-frame cursor search or
    /// second progression calculation. Story IDs come from E265 verbatim.
    pub fn next(
        current: Scope,
        frame: &GlobalMapFrame,
        pin: Option<DVec3>,
        surface: &FrostSurface,
    ) -> Result<Self, String> {
        let get = |which| Self::resolve(which, frame, pin, surface);
        if current == Scope::Here
            && let Some(p) = get(Scope::Pin)
        {
            return Ok(p);
        }
        if matches!(current, Scope::Here | Scope::Pin)
            && let Some(goal) = frame.nearest_remaining_village
            && let Some(v) = get(Scope::Village(goal.target.0))
        {
            return Ok(v);
        }
        if !matches!(current, Scope::Witness(_))
            && surface.is_compact()
            && let Some(cell) = witness(surface)?
            && let Some(a) = get(Scope::Witness(cell))
        {
            return Ok(a);
        }
        Ok(Self::here(frame.player))
    }
}

/// At most six indexed E243 clear-run jumps and one 16×16 tile. Cursor
/// order is canonical Morton order, not a path or a distance ordering.
pub fn witness(surface: &FrostSurface) -> Result<Option<FrostCell>, String> {
    let Some(key) = surface.first_compact_uncovered(None)? else {
        return Ok(None);
    };
    let edge = surface.tile_edge();
    let offset = match surface.tile_state(key).ok_or("invalid frost cursor")? {
        Some(FrostTileState::Clear) => return Err("clear tile returned by uncovered cursor".into()),
        Some(FrostTileState::Mixed(bytes)) => bytes
            .iter()
            .position(|v| *v != 0)
            .ok_or("empty mixed tile in E243 cursor")?
            as u32,
        None => (edge / 2) * edge + edge / 2,
    };
    let cell = FrostCell {
        face: key.face,
        x: key.x * edge + offset % edge,
        y: key.y * edge + offset / edge,
    };
    match surface.frost_cell(cell) {
        Some(1..) => Ok(Some(cell)),
        _ => Err("invalid uncovered frost cell".into()),
    }
}
