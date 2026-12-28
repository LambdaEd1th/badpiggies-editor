use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraAction {
    #[default]
    Fit,
    Focus(usize),
    Preview,
    Stop,
}

/// Ready-to-draw labels supplied by the editor in scene and view updates.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportLabels {
    pub ground: String,
    pub camera_limits: String,
    pub build_view_bounds: String,
    pub goal_area_view: String,
}
