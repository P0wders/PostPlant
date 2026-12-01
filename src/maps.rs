//! Map names and minimap coordinates.

use crate::model::Location;
use serde::{Deserialize, Serialize};

/// Internal map names and the names players know.
const CODENAMES: &[(&str, &str)] = &[
    ("Ascent", "Ascent"),
    ("Bonsai", "Split"),
    ("Triad", "Haven"),
    ("Duality", "Bind"),
    ("Port", "Icebox"),
    ("Foxtrot", "Breeze"),
    ("Canyon", "Fracture"),
    ("Pitt", "Pearl"),
    ("Jam", "Lotus"),
    ("Juliett", "Sunset"),
    ("Infinity", "Abyss"),
    ("Rook", "Corrode"),
    ("Range", "The Range"),
];

/// The display name of a map from its asset path (`/Game/Maps/Bonsai/Bonsai`
/// gives `Split`). Unknown maps keep their internal name; a [`crate::Content`]
/// loaded from Riot's content data knows every map.
pub fn map_name(map_id: &str) -> &str {
    let code = map_id.rsplit('/').next().unwrap_or(map_id);
    let code = code.split('.').next().unwrap_or(code);
    CODENAMES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(code))
        .map(|&(_, name)| name)
        .unwrap_or(code)
}

/// Turns world positions into positions on a map's minimap image.
///
/// The four numbers come with each map in the community content API
/// (`https://valorant-api.com/v1/maps`: `xMultiplier`, `yMultiplier`,
/// `xScalarToAdd`, `yScalarToAdd`). They are not in Riot's own data, so the
/// library does not ship them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinimapTransform {
    pub x_multiplier: f64,
    pub y_multiplier: f64,
    pub x_scalar_to_add: f64,
    pub y_scalar_to_add: f64,
}

impl MinimapTransform {
    /// Position on the minimap from 0 to 1 on each axis, (0, 0) at the top left.
    /// The world's x and y axes are swapped on the image.
    pub fn to_unit(&self, world: Location) -> (f64, f64) {
        (
            world.y * self.x_multiplier + self.x_scalar_to_add,
            world.x * self.y_multiplier + self.y_scalar_to_add,
        )
    }

    /// Position in pixels on a minimap image `size` pixels wide and high.
    pub fn to_pixels(&self, world: Location, size: f64) -> (f64, f64) {
        let (x, y) = self.to_unit(world);
        (x * size, y * size)
    }
}
