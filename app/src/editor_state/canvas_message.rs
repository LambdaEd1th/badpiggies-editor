use badpiggies_editor_core::domain::types::Vec2;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum CanvasMessage {
    Ready,
    Selection {
        indices: Vec<usize>,
    },
    MoveObjects {
        anchor_index: usize,
        dx: f32,
        dy: f32,
    },
    RotateObjects {
        anchor_index: usize,
        degrees: f32,
    },
    ScaleObject {
        index: usize,
        x: f32,
        y: f32,
    },
    TerrainNodeMove {
        object_index: usize,
        node_index: usize,
        x: f32,
        y: f32,
    },
    TerrainNodeEdit {
        action: String,
        object_index: usize,
        node_index: usize,
        x: Option<f32>,
        y: Option<f32>,
    },
    DrawTerrain {
        points: Vec<Vec2>,
        closed: bool,
        texture_index: usize,
        has_collider: bool,
    },
    BoundsChanged {
        target: String,
        bounds: [f32; 4],
    },
    RouteNodeChanged {
        index: usize,
        x: f32,
        y: f32,
    },
    ContextAction {
        action: String,
        indices: Vec<usize>,
        x: Option<f32>,
        y: Option<f32>,
    },
    ContextMenu {
        screen_x: f32,
        screen_y: f32,
        indices: Vec<usize>,
        has_node: bool,
        can_delete_node: bool,
        can_flip: bool,
        has_clipboard: bool,
    },
    Camera {
        tour_seconds: Option<f32>,
        x: f32,
        y: f32,
        zoom: f32,
        theme: Option<String>,
    },
    PointerWorld {
        x: Option<f32>,
        y: Option<f32>,
    },
    Command {
        name: String,
    },
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::CanvasMessage;

    #[test]
    fn pointer_world_events_decode_positions_and_leave_state() {
        let position =
            serde_json::from_str::<CanvasMessage>(r#"{"type":"pointer_world","x":1.25,"y":-2.5}"#)
                .expect("pointer position event");
        assert!(matches!(
            position,
            CanvasMessage::PointerWorld {
                x: Some(1.25),
                y: Some(-2.5)
            }
        ));

        let leave =
            serde_json::from_str::<CanvasMessage>(r#"{"type":"pointer_world","x":null,"y":null}"#)
                .expect("pointer leave event");
        assert!(matches!(
            leave,
            CanvasMessage::PointerWorld { x: None, y: None }
        ));
    }
}
