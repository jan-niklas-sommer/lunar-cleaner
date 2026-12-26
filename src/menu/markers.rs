//! Markierungsanzeige entlang der Planetenoberfläche, auch hinter dem Horizont.
use crate::session::types::{PlayerId, PlayerPose};
use bevy::math::DVec3;
pub fn line(
    id: PlayerId,
    local: PlayerId,
    pose: PlayerPose,
    target: DVec3,
    radius: f64,
    seconds: u8,
) -> String {
    let up = pose.pos.normalize_or(DVec3::Y);
    let target = target.normalize_or(DVec3::Y);
    let meters = up.angle_between(target) * radius;
    let dir = if meters < 1. {
        "hier".to_string()
    } else if let Some(tangent) = (target - up * target.dot(up)).try_normalize() {
        let forward = (pose.look - up * pose.look.dot(up))
            .try_normalize()
            .unwrap_or_else(|| up.any_orthonormal_vector());
        let right = forward.cross(up);
        let deg = tangent.dot(right).atan2(tangent.dot(forward)).to_degrees();
        if deg.abs() < 12. {
            "geradeaus".into()
        } else if deg.abs() > 168. {
            "hinter dir".into()
        } else {
            format!(
                "{:.0}° {}",
                deg.abs(),
                if deg > 0. { "rechts" } else { "links" }
            )
        }
    } else {
        "andere Planetenseite · Karte öffnen".into()
    };
    format!(
        "[{}] {} · {:.0} m · {} · {} s",
        if id == PlayerId::HOST { "H" } else { "G" },
        if id == local {
            "Eigene Marke"
        } else {
            "Partner-Marke"
        },
        meters,
        dir,
        seconds
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gegenueberliegende_planetenseite_ist_bogenlaenge() {
        let pose = PlayerPose {
            pos: DVec3::Y * 1000.,
            look: DVec3::X,
        };
        let text = line(PlayerId::GUEST, PlayerId::HOST, pose, -DVec3::Y, 1000., 20);
        assert!(text.contains("3142 m"));
        assert!(text.contains("[G]") && text.contains("Planetenseite"));
    }
}
