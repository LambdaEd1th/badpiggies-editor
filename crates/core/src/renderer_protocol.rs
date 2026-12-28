use serde::{Deserialize, Serialize};

/// Ready-to-draw labels supplied by the editor in scene and view updates.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportLabels {
    pub ground: String,
    pub camera_limits: String,
    pub build_view_bounds: String,
    pub goal_area_view: String,
}
