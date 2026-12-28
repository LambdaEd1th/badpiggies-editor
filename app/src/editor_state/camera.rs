use super::*;
use badpiggies_editor_core::unity_runtime::components::camera_preview::{
    CameraControlPoint, CameraPreview,
};

pub(crate) enum CameraEdit {
    Add(CameraControlPoint),
    Set(usize, CameraControlPoint),
    Move(usize, usize),
    Delete(usize),
    Duration(f32),
    Easing(i32),
}

impl EditorState {
    pub(crate) fn request_camera(&mut self, action: CameraAction) {
        self.camera_action = action;
        self.camera_command = self.camera_command.wrapping_add(1);
    }

    pub(crate) fn camera_route(&self) -> Option<CameraPreview> {
        CameraPreview::from_level(self.active().level.as_ref()?)
    }

    pub(crate) fn can_export_camera(&self) -> bool {
        // CameraPreview.Start only pads the spline endpoints with at least three keys.
        !self
            .camera_route()
            .is_some_and(|r| matches!(r.control_points.len(), 1 | 2))
    }

    pub(crate) fn record_camera(&mut self, height: f32, replace: Option<usize>) {
        let camera = &self.camera;
        if camera.tour_seconds.is_some() || camera.zoom <= 0. || height <= 0. {
            return;
        }
        let point = CameraControlPoint {
            position: [camera.x, camera.y],
            zoom: height * 0.5 / camera.zoom,
        };
        self.edit_camera(match replace {
            Some(index) => CameraEdit::Set(index, point),
            None => CameraEdit::Add(point),
        });
    }

    pub(crate) fn update_route_node(&mut self, index: usize, position: Vec2) {
        if let Some(mut point) = self
            .camera_route()
            .and_then(|r| r.control_points.get(index).copied())
        {
            if point.center() == position {
                self.active_mut().keyframe = index;
                return;
            }
            point.position = [position.x, position.y];
            self.edit_camera(CameraEdit::Set(index, point));
        }
    }

    pub(crate) fn edit_camera(&mut self, edit: CameraEdit) {
        let Some(level) = self.active().level.as_ref() else {
            return;
        };
        let Some(prefab) = level.objects.iter().find_map(|obj| match obj {
            LevelObject::Prefab(p) if p.name == "CameraSystem" && p.terrain_data.is_none() => {
                Some(p)
            }
            _ => None,
        }) else {
            self.active_mut().status = self.t().get("camera_missing");
            return;
        };
        let mut nodes = prefab
            .override_data
            .as_ref()
            .map(|od| parse_override_text(&od.raw_text))
            .unwrap_or_default();
        let root = ensure_game_object_node(&mut nodes, "CameraSystem");
        // Match the same owner as the reader. New previews belong on GameCamera, never HUDCamera.
        let on_root = root.component("CameraPreview").is_some()
            && root
                .child("GameObject", "GameCamera")
                .and_then(|n| n.component("CameraPreview"))
                .is_none();
        let owner = if on_root {
            root
        } else {
            ensure_child_node(root, "GameObject", "GameCamera")
        };
        let preview = ensure_component_node(owner, "CameraPreview");
        let selected = self.active().keyframe;
        let Some((index, count)) = edit_preview(preview, edit, selected) else {
            return;
        };
        if count == 0 {
            owner.children.retain(|n| {
                !(n.node_type == "Component" && n.name.rsplit('.').next() == Some("CameraPreview"))
            });
        }
        if prefab
            .override_data
            .as_ref()
            .is_some_and(|od| od.raw_text == serialize_override_tree(&nodes))
        {
            self.active_mut().keyframe = index;
            return;
        }
        self.mutate_level(|level| {
            if let Some(prefab) = find_prefab_mut(level, "CameraSystem") {
                write_override_nodes(prefab, &nodes);
            }
        });
        self.active_mut().keyframe = index;
        self.active_mut().status.clear();
    }
}

fn edit_preview(
    preview: &mut OverrideNode,
    edit: CameraEdit,
    selected: usize,
) -> Option<(usize, usize)> {
    let points = ensure_child_node(preview, "Array", "m_controlPoints");
    let mut frames = std::mem::take(&mut points.children);
    frames.retain(|n| n.node_type == "Element");
    frames.sort_by_key(|n| n.name.parse::<usize>().unwrap_or(usize::MAX));
    let selected = match edit {
        CameraEdit::Add(point) => {
            let mut element = OverrideNode {
                node_type: "Element".into(),
                name: String::new(),
                value: None,
                children: Vec::new(),
            };
            set_point(&mut element, point)?;
            frames.push(element);
            frames.len() - 1
        }
        CameraEdit::Set(i, point) => {
            set_point(frames.get_mut(i)?, point)?;
            i
        }
        CameraEdit::Move(from, to) if from < frames.len() && to < frames.len() => {
            let element = frames.remove(from);
            frames.insert(to, element);
            to
        }
        CameraEdit::Delete(i) if i < frames.len() => {
            frames.remove(i);
            i.min(frames.len().saturating_sub(1))
        }
        CameraEdit::Duration(seconds) if seconds.is_finite() && seconds > 0. => selected,
        CameraEdit::Easing(0..=3) => selected,
        _ => return None,
    };
    // Unity expects ArraySize before contiguous zero-based Element records.
    let count = frames.len();
    ensure_child_node(points, "ArraySize", "size").value = Some(count.to_string());
    for (i, mut element) in frames.into_iter().enumerate() {
        element.name = i.to_string();
        points.children.push(element);
    }
    if let CameraEdit::Duration(seconds) = edit {
        set_float_child(preview, "m_animationTime", seconds);
    } else if preview
        .child("Float", "m_animationTime")
        .and_then(OverrideNode::value_as_f32)
        .is_none_or(|v| !v.is_finite() || v <= 0.)
    {
        set_float_child(preview, "m_animationTime", 4.);
    }
    if let CameraEdit::Easing(easing) = edit {
        ensure_child_node(preview, "Enum", "m_easing").value = Some(easing.to_string());
    }
    Some((selected, count))
}

fn set_point(element: &mut OverrideNode, point: CameraControlPoint) -> Option<()> {
    let [x, y] = point.position;
    if !x.is_finite() || !y.is_finite() || !point.zoom.is_finite() || point.zoom <= 0. {
        return None;
    }
    // In shipped levels "Generic data" is a marker, not the parent of the fields.
    let marker = ensure_child_node(element, "Generic", "data");
    let fields = if marker.children.is_empty() {
        element
    } else {
        marker
    };
    let position = ensure_child_node(fields, "Vector2", "position");
    set_float_child(position, "x", x);
    set_float_child(position, "y", y);
    set_float_child(fields, "zoom", point.zoom);
    if fields.child("Enum", "easing").is_none() {
        ensure_child_node(fields, "Enum", "easing").value = Some("3".into());
    }
    Some(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use badpiggies_editor_core::domain::parser::{parse_level, serialize_level};

    fn fixture() -> EditorState {
        let mut s = super::super::tests::editor();
        let level = parse_level(
            include_bytes!("../../../crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes")
                .to_vec(),
        )
        .unwrap();
        s.load_level("Level_05_data.bytes".into(), level);
        s
    }

    #[test]
    fn edit_authored_keyframes_roundtrips_and_undo_restores_selection() {
        let mut s = fixture();
        let original = s.camera_route().unwrap();
        assert_eq!(original.control_points.len(), 3);
        assert_eq!(original.duration(), 3.);
        let start = s.active().revision;
        let point = original.control_points[1];
        s.update_route_node(1, point.center());
        assert_eq!(s.active().revision, start);
        assert_eq!(s.active().keyframe, 1);
        s.update_route_node(1, Vec2 { x: 2., y: 5. });
        s.edit_camera(CameraEdit::Move(1, 0));
        assert_eq!(s.active().keyframe, 0);
        s.undo();
        assert_eq!(s.active().keyframe, 1);
        assert_eq!(
            s.camera_route().unwrap().control_points[0],
            original.control_points[0]
        );
        s.redo();
        s.edit_camera(CameraEdit::Duration(7.5));
        s.edit_camera(CameraEdit::Easing(2));
        let level = parse_level(serialize_level(s.active().level.as_ref().unwrap())).unwrap();
        let route = CameraPreview::from_level(&level).unwrap();
        assert_eq!(route.duration(), 7.5);
        assert_eq!(route.easing, 2);
        assert_eq!(
            route.control_points,
            [
                CameraControlPoint {
                    position: [2., 5.],
                    ..point
                },
                original.control_points[0],
                original.control_points[2]
            ]
        );
        let raw = &level.objects[0]
            .as_prefab()
            .unwrap()
            .override_data
            .as_ref()
            .unwrap()
            .raw_text;
        assert!(raw.contains("Float orthographic size = 9.430499"));
        assert!(raw.contains("Integer m_FileID = 1844"));
        assert_eq!(raw.matches("Vector2 position").count(), 3);
        assert_eq!(raw.matches("Float zoom").count(), 3);
        assert_eq!(raw.matches("Enum easing = 3").count(), 3);
    }

    #[test]
    fn recording_new_route_requires_three_points_for_game_export() {
        let mut s = fixture();
        for i in (0..3).rev() {
            s.edit_camera(CameraEdit::Delete(i));
        }
        assert!(s.camera_route().is_none());
        assert!(s.can_export_camera());
        for i in 0..3 {
            s.camera.x = i as f32 * 5.;
            s.camera.y = -4.;
            s.camera.zoom = 40.;
            s.record_camera(600., None);
            assert_eq!(s.active().keyframe, i);
            assert_eq!(s.can_export_camera(), i == 2);
        }
        s.camera.zoom = 20.;
        s.record_camera(600., Some(1));
        let roundtrip = parse_level(serialize_level(s.active().level.as_ref().unwrap())).unwrap();
        let route = CameraPreview::from_level(&roundtrip).unwrap();
        assert_eq!(route.control_points.len(), 3);
        let text = &roundtrip.objects[0]
            .as_prefab()
            .unwrap()
            .override_data
            .as_ref()
            .unwrap()
            .raw_text;
        assert_eq!(
            text.matches("Generic data\n\t\t\t\t\tVector2 position")
                .count(),
            3
        );
        assert_eq!(
            route.control_points[0],
            CameraControlPoint {
                position: [0., -4.],
                zoom: 7.5
            }
        );
        assert_eq!(
            route.control_points[1],
            CameraControlPoint {
                position: [10., -4.],
                zoom: 15.
            }
        );
        let revision = s.active().revision;
        s.edit_camera(CameraEdit::Duration(0.));
        s.edit_camera(CameraEdit::Easing(4));
        s.edit_camera(CameraEdit::Set(0, CameraControlPoint::default()));
        s.edit_camera(CameraEdit::Delete(3));
        assert_eq!(s.active().revision, revision);
    }
}
