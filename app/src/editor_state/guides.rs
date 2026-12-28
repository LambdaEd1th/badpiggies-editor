use super::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct WorldBox {
    pub center: Vec2,
    pub width: f32,
    pub height: f32,
}

impl WorldBox {
    pub fn valid(self) -> bool {
        self.center.x.is_finite()
            && self.center.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.
            && self.height > 0.
    }

    /// World Y points up. The corner opposite the drag stays fixed.
    pub fn dragged(self, delta: Vec2, corner: Option<(f32, f32)>, uniform: bool) -> Self {
        let Some((x, y)) = corner else {
            return Self {
                center: Vec2 {
                    x: self.center.x + delta.x,
                    y: self.center.y + delta.y,
                },
                ..self
            };
        };
        let mut width = (self.width + x * delta.x).max(0.01);
        let mut height = (self.height + y * delta.y).max(0.01);
        if uniform {
            // Project onto the original diagonal, rather than snapping to one axis.
            let ratio = (self.width * width + self.height * height)
                / (self.width * self.width + self.height * self.height);
            width = self.width * ratio;
            height = self.height * ratio;
        }
        Self {
            center: Vec2 {
                x: self.center.x + x * (width - self.width) * 0.5,
                y: self.center.y + y * (height - self.height) * 0.5,
            },
            width,
            height,
        }
    }

    fn terrain(data: &TerrainData) -> Option<Self> {
        // Outer strip vertices are the editable curve. Open terrain also has a
        // filled base that may extend well beyond the curve.
        let mut points = data
            .curve_mesh
            .vertices
            .iter()
            .step_by(2)
            .chain(&data.fill_mesh.vertices);
        let mut min = *points.next()?;
        let mut max = min;
        for point in points {
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
        }
        let rect = Self {
            center: Vec2 {
                x: (min.x + max.x) * 0.5,
                y: (min.y + max.y) * 0.5,
            },
            width: max.x - min.x,
            height: max.y - min.y,
        };
        rect.valid().then_some(rect)
    }
}

#[derive(Clone)]
pub(crate) struct ReferenceImage {
    pub id: u64,
    pub name: String,
    pub source: Arc<str>,
    pub rect: WorldBox,
    pub opacity: f32,
    pub visible: bool,
    pub locked: bool,
}

/// Editor-only layers, deliberately outside the level, its history and the worker payload.
#[derive(Clone, Default)]
pub(crate) struct Guides {
    pub images: Vec<ReferenceImage>,
    pub selected: Option<u64>,
}

impl Guides {
    pub fn get(&self, id: u64) -> Option<&ReferenceImage> {
        self.images.iter().find(|image| image.id == id)
    }

    pub fn edit(&mut self, id: u64, change: impl FnOnce(&mut ReferenceImage)) {
        if let Some(image) = self.images.iter_mut().find(|image| image.id == id) {
            change(image);
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.images.retain(|image| image.id != id);
        if self.selected == Some(id) {
            self.selected = self.images.last().map(|image| image.id);
        }
    }

    pub fn reorder(&mut self, id: u64, offset: isize) {
        if let Some(index) = self.images.iter().position(|image| image.id == id)
            && let Some(to) = index.checked_add_signed(offset)
            && to < self.images.len()
        {
            self.images.swap(index, to);
        }
    }
}

impl EditorState {
    pub(crate) fn toggle_camera_panel(&mut self) {
        self.show_preview_route = !self.show_preview_route;
        if self.show_preview_route {
            self.show_references = false;
            self.cursor_mode = CursorModeState::Select;
        }
    }

    pub(crate) fn toggle_reference_panel(&mut self) {
        self.show_references = !self.show_references;
        if self.show_references {
            self.show_preview_route = false;
            self.cursor_mode = CursorModeState::Select;
        }
    }

    pub(crate) fn add_reference(
        &mut self,
        name: String,
        source: Arc<str>,
        pixels: [u32; 2],
        viewport: [f32; 2],
    ) {
        if !self.active().is_level() || self.active().is_workspace_placeholder() {
            return;
        }
        let [w, h] = pixels.map(|n| n as f32);
        let scale = (viewport[0] / w).min(viewport[1] / h) * 0.7 / self.camera.zoom;
        let rect = WorldBox {
            center: Vec2 {
                x: self.camera.x,
                y: self.camera.y,
            },
            width: w * scale,
            height: h * scale,
        };
        if !rect.valid() {
            return;
        }
        let id = Tab::next_revision();
        let tab = self.active_mut();
        tab.guides.images.push(ReferenceImage {
            id,
            name,
            source,
            rect,
            opacity: 0.55,
            visible: true,
            locked: false,
        });
        tab.guides.selected = Some(id);
        tab.status.clear();
        if !self.show_references {
            self.toggle_reference_panel();
        }
    }

    pub(crate) fn terrain_box(&self, index: usize) -> Option<WorldBox> {
        let prefab = self
            .active()
            .level
            .as_ref()?
            .objects
            .get(index)?
            .as_prefab()?;
        let mut rect = WorldBox::terrain(prefab.terrain_data.as_deref()?)?;
        rect.center.x += prefab.position.x;
        rect.center.y += prefab.position.y;
        Some(rect)
    }

    pub(crate) fn resize_terrain(&mut self, index: usize, target: WorldBox) {
        let Some(rect) = self.terrain_box(index) else {
            return;
        };
        if !target.valid() || rect == target {
            return;
        }
        let sx = target.width / rect.width;
        let sy = target.height / rect.height;
        if !sx.is_finite() || !sy.is_finite() {
            return;
        }
        self.mutate_level(|level| {
            let LevelObject::Prefab(prefab) = &mut level.objects[index] else {
                return;
            };
            let Some(data) = prefab.terrain_data.as_mut() else {
                return;
            };
            let ox = rect.center.x - prefab.position.x;
            let oy = rect.center.y - prefab.position.y;
            let x = |v| (v - ox) * sx + (target.center.x - prefab.position.x);
            let y = |v| (v - oy) * sy + (target.center.y - prefab.position.y);
            // Both meshes are stored explicitly. Affine resizing preserves
            // their authored topology, seam vertices and splat texture.
            for point in data
                .curve_mesh
                .vertices
                .iter_mut()
                .chain(&mut data.fill_mesh.vertices)
            {
                point.x = x(point.x);
                point.y = y(point.y);
            }
            if let Some([left, bottom, right, top]) = data.fill_boundary {
                data.fill_boundary = Some([x(left), y(bottom), x(right), y(top)]);
            }
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::super::tests::editor;
    use super::*;
    use badpiggies_editor_core::domain::parser::{parse_level, serialize_level};

    #[test]
    fn drag_preserves_opposite_corner_and_optional_aspect_ratio() {
        let rect = WorldBox {
            center: Vec2 { x: -2., y: 4. },
            width: 8.,
            height: 4.,
        };
        let delta = Vec2 { x: 2., y: -0.5 };
        for (x, y) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
            for uniform in [false, true] {
                let r = rect.dragged(delta, Some((x, y)), uniform);
                assert!(r.valid());
                assert!((r.center.x - x * r.width / 2. - (rect.center.x - x * 4.)).abs() < 1e-5);
                assert!((r.center.y - y * r.height / 2. - (rect.center.y - y * 2.)).abs() < 1e-5);
                if uniform {
                    assert_eq!(r.width / r.height, 2.);
                }
            }
        }
        let moved = rect.dragged(delta, None, false);
        assert_eq!(moved.center, Vec2 { x: 0., y: 3.5 });
        assert_eq!(moved.width, rect.width);
    }

    #[test]
    fn guides_are_tab_local_and_not_part_of_level_edits_or_exports() {
        let mut s = editor();
        s.new_tab();
        let original = serialize_level(s.active().level.as_ref().unwrap());
        let revision = s.active().revision;
        s.camera.zoom = 20.;
        for name in ["first", "second"] {
            s.add_reference(name.into(), "data:".into(), [200, 100], [800., 600.]);
        }
        let g = &mut s.active_mut().guides;
        let id = g.selected.unwrap();
        g.reorder(id, -1);
        assert_eq!(g.images[0].name, "second");
        assert_eq!(g.images[0].rect.width, 28.);
        g.edit(id, |image| {
            image.visible = false;
            image.locked = true;
        });
        assert!(!s.active().dirty);
        assert!(!s.can_undo());
        assert_eq!(revision, s.active().revision);
        assert_eq!(
            original,
            serialize_level(s.active().level.as_ref().unwrap())
        );
        s.new_tab();
        assert!(s.active().guides.images.is_empty());
        s.activate_tab(0);
        assert!(s.active().guides.get(id).unwrap().locked);
        s.active_mut().guides.remove(id);
        let g = &s.active().guides;
        assert_eq!(g.get(g.selected.unwrap()).unwrap().name, "first");
    }

    #[test]
    fn terrain_resize_keeps_mesh_topology_and_undo_redo() {
        let mut s = editor();
        s.new_tab();
        s.draw_terrain(
            vec![
                Vec2 { x: 4., y: 6. },
                Vec2 { x: 10., y: 8. },
                Vec2 { x: 12., y: 5. },
            ],
            false,
            1,
            true,
        );
        let rect = s.terrain_box(0).unwrap();
        let original = s.active().level.clone().unwrap();
        let target = rect.dragged(Vec2 { x: 4., y: 2. }, Some((1., 1.)), false);
        s.resize_terrain(0, target);
        let actual = s.terrain_box(0).unwrap();
        assert!((actual.width - target.width).abs() < 1e-5);
        assert!((actual.height - target.height).abs() < 1e-5);
        let after = s.active().level.clone().unwrap();
        let parsed = parse_level(serialize_level(&after)).unwrap();
        let terrain = |level: &LevelData| {
            level.objects[0]
                .as_prefab()
                .unwrap()
                .terrain_data
                .clone()
                .unwrap()
        };
        let prev = terrain(&original);
        let next = terrain(&parsed);
        assert_eq!(prev.fill_mesh.indices, next.fill_mesh.indices);
        assert_eq!(prev.curve_mesh.indices, next.curve_mesh.indices);
        assert_eq!(prev.curve_textures, next.curve_textures);
        assert_eq!(prev.has_collider, next.has_collider);
        assert_eq!(terrain(&after).fill_mesh.vertices, next.fill_mesh.vertices);
        assert_eq!(
            terrain(&after).curve_mesh.vertices,
            next.curve_mesh.vertices
        );
        s.undo();
        assert_eq!(s.active().level.as_ref(), Some(&original));
        s.redo();
        assert_eq!(s.active().level.as_ref(), Some(&after));
    }
}
