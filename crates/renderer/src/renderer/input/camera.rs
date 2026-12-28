//! Camera pan / zoom + bounds-rect drag.

use crate::domain::types::Vec2;
use crate::gpu2d::{PointerButton, Response};

use super::super::{
    BoundsDragResult, BoundsDragState, BoundsEditTarget, BoundsHandle, BoundsHandleHit, Camera,
    LevelRenderer, RouteNodeDragResult, RouteNodeDragState, RouteNodeTarget,
};

fn apply_touch_transform(
    camera: &mut Camera,
    touch: crate::gpu2d::TouchTransform,
    canvas_center: crate::gpu2d::Vec2,
) {
    let previous_center = touch.center - touch.translation_delta;
    let anchor = camera.screen_to_world(previous_center, canvas_center);
    camera.zoom = (camera.zoom * touch.zoom_delta).clamp(2.0, 500.0);
    let moved_anchor = camera.screen_to_world(touch.center, canvas_center);
    camera.center.x -= moved_anchor.x - anchor.x;
    camera.center.y -= moved_anchor.y - anchor.y;
}

impl LevelRenderer {
    pub(in crate::renderer) fn cancel_bounds_interactions(&mut self) {
        if let Some(drag) = self.bounds_dragging.take() {
            self.set_bounds_for_target(drag.target, drag.original_limits);
        }
        if let Some(drag) = self.route_node_dragging.take() {
            match drag.target {
                RouteNodeTarget::InitialView
                | RouteNodeTarget::CameraLimits
                | RouteNodeTarget::ConstructionView => {
                    if let Some(target) = Self::route_node_bounds_target(drag.target)
                        && let Some(bounds) = drag.original_bounds
                    {
                        self.set_bounds_for_target(target, bounds);
                    }
                }
                RouteNodeTarget::CustomPreview(index) => {
                    self.set_custom_route_point(index, drag.original_pos);
                }
            }
        }
    }

    /// A frame can receive both the last movement and the release.
    pub(super) fn handle_pan(&mut self, response: &Response, allow_primary: bool) -> bool {
        self.panning = response.dragged_by(PointerButton::Middle)
            || response.dragged_by(PointerButton::Secondary)
            || (allow_primary && response.dragged_by(PointerButton::Primary));
        let finished = response.drag_completed_by(PointerButton::Middle)
            || response.drag_completed_by(PointerButton::Secondary)
            || (allow_primary && response.drag_completed_by(PointerButton::Primary));
        if self.panning || finished {
            let delta = response.drag_delta();
            self.camera.center.x -= delta.x / self.camera.zoom;
            self.camera.center.y += delta.y / self.camera.zoom;
        }
        self.panning || finished
    }

    /// Handle zoom (scroll wheel + pinch-to-zoom). Shared across all modes.
    pub(super) fn handle_zoom(
        &mut self,
        ui: &crate::gpu2d::Ui,
        response: &crate::gpu2d::Response,
        canvas_center: crate::gpu2d::Vec2,
    ) {
        let touch_transforms = ui.input(|input| input.touch_transforms().to_vec());
        if !response.hovered() && touch_transforms.is_empty() {
            return;
        }
        let scroll = if response.hovered() {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        if scroll != 0.0 {
            if let Some(pointer) = response.hover_pos() {
                let world_before = self.camera.screen_to_world(pointer, canvas_center);
                let factor = 1.0 + scroll * 0.002;
                self.camera.zoom = (self.camera.zoom * factor).clamp(2.0, 500.0);
                let world_after = self.camera.screen_to_world(pointer, canvas_center);
                self.camera.center.x -= world_after.x - world_before.x;
                self.camera.center.y -= world_after.y - world_before.y;
            } else {
                let factor = 1.0 + scroll * 0.002;
                self.camera.zoom = (self.camera.zoom * factor).clamp(2.0, 500.0);
            }
        }

        for touch in touch_transforms {
            apply_touch_transform(&mut self.camera, touch, canvas_center);
        }
    }

    /// Handle level-bounds drag interaction. Returns `true` if a bounds drag
    /// is active or was just started (caller should skip normal mode handling).
    pub(super) fn handle_bounds_drag(
        &mut self,
        response: &crate::gpu2d::Response,
        canvas_center: crate::gpu2d::Vec2,
    ) -> bool {
        if !self.show_preview_route {
            self.cancel_bounds_interactions();
            self.bounds_hovered_handle = None;
            self.route_node_hovered = None;
            return false;
        }

        let primary = PointerButton::Primary;
        if self.bounds_dragging.is_none() && self.route_node_dragging.is_none() {
            // Hit-test the press even if the pointer has already left the handle.
            let press = response.drag_start_pos(primary);
            let pointer = press.or_else(|| response.hover_pos());
            self.route_node_hovered =
                pointer.and_then(|pos| self.detect_route_node(pos, canvas_center, 12.0));
            self.bounds_hovered_handle = if self.route_node_hovered.is_none() {
                pointer.and_then(|pos| self.detect_visible_bounds_handle(pos, canvas_center, 8.0))
            } else {
                None
            };
            let Some(pointer) = press else {
                return false;
            };
            let world = self.camera.screen_to_world(pointer, canvas_center);
            if let Some(target) = self.route_node_hovered {
                self.route_node_dragging = Some(RouteNodeDragState {
                    target,
                    start_mouse: world,
                    original_pos: self.route_node_position(target).unwrap_or(world),
                    original_bounds: Self::route_node_bounds_target(target)
                        .and_then(|bounds_target| self.bounds_for_target(bounds_target)),
                });
            } else if let Some(hit) = self.bounds_hovered_handle
                && let Some(limits) = self.bounds_for_target(hit.target)
            {
                self.bounds_dragging = Some(BoundsDragState {
                    target: hit.target,
                    handle: hit.handle,
                    start_mouse: world,
                    original_limits: limits,
                });
            } else {
                return false;
            }
        }

        // Apply the last position before committing, including single-frame drags.
        let current = response
            .interact_pointer_pos()
            .map(|pointer| self.camera.screen_to_world(pointer, canvas_center));
        if let Some(drag) = self.bounds_dragging {
            if let Some(current) = current {
                let dx = current.x - drag.start_mouse.x;
                let dy = current.y - drag.start_mouse.y;
                let [x, y, w, h] = drag.original_limits;
                let new_limits = match drag.handle {
                    BoundsHandle::Move => [x + dx, y + dy, w, h],
                    BoundsHandle::Left => {
                        let nw = (w - dx).max(1.0);
                        [x + w - nw, y, nw, h]
                    }
                    BoundsHandle::Right => [x, y, (w + dx).max(1.0), h],
                    BoundsHandle::Top => {
                        let nh = (h + dy).max(1.0);
                        [x, y + (nh - h), w, nh]
                    }
                    BoundsHandle::Bottom => [x, y, w, (h - dy).max(1.0)],
                    _ => Self::compute_corner_drag(drag.handle, drag.original_limits, (dx, dy)),
                };
                self.set_bounds_for_target(drag.target, new_limits);
            }
            if response.drag_stopped_by(primary) {
                let new_bounds = self
                    .bounds_for_target(drag.target)
                    .unwrap_or(drag.original_limits);
                self.bounds_dragging = None;
                self.bounds_drag_result = Some(BoundsDragResult {
                    target: drag.target,
                    new_bounds,
                });
            }
        } else if let Some(drag) = self.route_node_dragging {
            if let Some(current) = current {
                let dx = current.x - drag.start_mouse.x;
                let dy = current.y - drag.start_mouse.y;
                match drag.target {
                    RouteNodeTarget::InitialView
                    | RouteNodeTarget::CameraLimits
                    | RouteNodeTarget::ConstructionView => {
                        if let Some(target) = Self::route_node_bounds_target(drag.target)
                            && let Some([tl_x, tl_y, w, h]) = drag.original_bounds
                        {
                            self.set_bounds_for_target(target, [tl_x + dx, tl_y + dy, w, h]);
                        }
                    }
                    RouteNodeTarget::CustomPreview(index) => {
                        self.set_custom_route_point(
                            index,
                            Vec2 {
                                x: drag.original_pos.x + dx,
                                y: drag.original_pos.y + dy,
                            },
                        );
                    }
                }
            }
            if response.drag_stopped_by(primary) {
                match drag.target {
                    RouteNodeTarget::InitialView
                    | RouteNodeTarget::CameraLimits
                    | RouteNodeTarget::ConstructionView => {
                        if let Some(target) = Self::route_node_bounds_target(drag.target) {
                            let new_bounds = self
                                .bounds_for_target(target)
                                .or(drag.original_bounds)
                                .unwrap_or([0.0, 0.0, 1.0, 1.0]);
                            self.bounds_drag_result = Some(BoundsDragResult { target, new_bounds });
                        }
                    }
                    RouteNodeTarget::CustomPreview(index) => {
                        let new_position = self
                            .route_node_position(drag.target)
                            .unwrap_or(drag.original_pos);
                        self.route_node_drag_result = Some(RouteNodeDragResult {
                            index,
                            new_position,
                        });
                    }
                }
                self.route_node_dragging = None;
            }
        }
        true
    }

    fn bounds_for_target(&self, target: BoundsEditTarget) -> Option<[f32; 4]> {
        match target {
            BoundsEditTarget::InitialView => self.initial_view_bounds,
            BoundsEditTarget::CameraLimits => self.camera_limits,
            BoundsEditTarget::ConstructionView => self.construction_view_bounds,
        }
    }

    fn set_bounds_for_target(&mut self, target: BoundsEditTarget, bounds: [f32; 4]) {
        match target {
            BoundsEditTarget::InitialView => self.initial_view_bounds = Some(bounds),
            BoundsEditTarget::CameraLimits => self.camera_limits = Some(bounds),
            BoundsEditTarget::ConstructionView => self.construction_view_bounds = Some(bounds),
        }
    }

    fn route_node_bounds_target(target: RouteNodeTarget) -> Option<BoundsEditTarget> {
        match target {
            RouteNodeTarget::InitialView => Some(BoundsEditTarget::InitialView),
            RouteNodeTarget::CameraLimits => Some(BoundsEditTarget::CameraLimits),
            RouteNodeTarget::ConstructionView => Some(BoundsEditTarget::ConstructionView),
            RouteNodeTarget::CustomPreview(_) => None,
        }
    }

    fn route_node_position(&self, target: RouteNodeTarget) -> Option<Vec2> {
        match target {
            RouteNodeTarget::InitialView
            | RouteNodeTarget::CameraLimits
            | RouteNodeTarget::ConstructionView => Self::route_node_bounds_target(target)
                .and_then(|bounds_target| self.bounds_for_target(bounds_target))
                .map(Self::bounds_center),
            RouteNodeTarget::CustomPreview(index) => self
                .custom_preview_route
                .as_ref()
                .and_then(|route| route.control_points.get(index).map(|point| point.center())),
        }
    }

    fn set_custom_route_point(&mut self, index: usize, point: Vec2) {
        if let Some(route) = self.custom_preview_route.as_mut()
            && let Some(slot) = route.control_points.get_mut(index)
        {
            slot.position = [point.x, point.y];
        }
    }

    fn bounds_center(bounds: [f32; 4]) -> Vec2 {
        Vec2 {
            x: bounds[0] + (bounds[2] * 0.5),
            y: bounds[1] - (bounds[3] * 0.5),
        }
    }

    // Coincident frames (e.g. zooming in place) must paint and hit-test in
    // the same order. Keep the dragged or selected keyframe on top.
    pub(in crate::renderer) fn keyframe_order(
        &self,
        count: usize,
    ) -> impl DoubleEndedIterator<Item = usize> {
        let active = match self.route_node_dragging.map(|d| d.target) {
            Some(RouteNodeTarget::CustomPreview(i)) => Some(i),
            _ => self.selected_keyframe,
        }
        .filter(|&i| i < count);
        (0..count).filter(move |&i| Some(i) != active).chain(active)
    }

    fn detect_route_node(
        &self,
        pointer: crate::gpu2d::Pos2,
        canvas_center: crate::gpu2d::Vec2,
        threshold: f32,
    ) -> Option<RouteNodeTarget> {
        let threshold_sq = threshold * threshold;
        let mut best = None;
        let mut best_dist_sq = f32::INFINITY;

        if let Some(route) = self.custom_preview_route.as_ref() {
            for index in self.keyframe_order(route.control_points.len()).rev() {
                let point = route.control_points[index];
                let screen = self.camera.world_to_screen(point.center(), canvas_center);
                let dx = pointer.x - screen.x;
                let dy = pointer.y - screen.y;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq <= threshold_sq && dist_sq < best_dist_sq {
                    best = Some(RouteNodeTarget::CustomPreview(index));
                    best_dist_sq = dist_sq;
                }
            }
            return best;
        }

        for target in [
            RouteNodeTarget::InitialView,
            RouteNodeTarget::CameraLimits,
            RouteNodeTarget::ConstructionView,
        ] {
            let Some(point) = self.route_node_position(target) else {
                continue;
            };
            let screen = self.camera.world_to_screen(point, canvas_center);
            let dx = pointer.x - screen.x;
            let dy = pointer.y - screen.y;
            let dist_sq = dx * dx + dy * dy;
            if dist_sq <= threshold_sq && dist_sq < best_dist_sq {
                best = Some(target);
                best_dist_sq = dist_sq;
            }
        }

        best
    }

    fn detect_visible_bounds_handle(
        &self,
        pointer: crate::gpu2d::Pos2,
        canvas_center: crate::gpu2d::Vec2,
        threshold: f32,
    ) -> Option<BoundsHandleHit> {
        for target in [
            BoundsEditTarget::InitialView,
            BoundsEditTarget::CameraLimits,
            BoundsEditTarget::ConstructionView,
        ] {
            let Some([tl_x, tl_y, w, h]) = self.bounds_for_target(target) else {
                continue;
            };
            let p_tl = self
                .camera
                .world_to_screen(Vec2 { x: tl_x, y: tl_y }, canvas_center);
            let p_br = self.camera.world_to_screen(
                Vec2 {
                    x: tl_x + w,
                    y: tl_y - h,
                },
                canvas_center,
            );
            if let Some(handle) = self.detect_bounds_handle(pointer, p_tl, p_br, threshold) {
                return Some(BoundsHandleHit { target, handle });
            }
        }
        None
    }

    /// Detect which bounds handle (if any) the pointer is hovering.
    fn detect_bounds_handle(
        &self,
        pointer: crate::gpu2d::Pos2,
        p_tl: crate::gpu2d::Pos2,
        p_br: crate::gpu2d::Pos2,
        threshold: f32,
    ) -> Option<BoundsHandle> {
        let left = p_tl.x;
        let right = p_br.x;
        let top = p_tl.y;
        let bottom = p_br.y;

        let near_left = (pointer.x - left).abs() < threshold;
        let near_right = (pointer.x - right).abs() < threshold;
        let near_top = (pointer.y - top).abs() < threshold;
        let near_bottom = (pointer.y - bottom).abs() < threshold;

        let in_x = pointer.x >= left - threshold && pointer.x <= right + threshold;
        let in_y = pointer.y >= top - threshold && pointer.y <= bottom + threshold;

        // Corners first (more specific)
        if near_left && near_top {
            return Some(BoundsHandle::TopLeft);
        }
        if near_right && near_top {
            return Some(BoundsHandle::TopRight);
        }
        if near_left && near_bottom {
            return Some(BoundsHandle::BottomLeft);
        }
        if near_right && near_bottom {
            return Some(BoundsHandle::BottomRight);
        }

        // Edges
        if near_left && in_y {
            return Some(BoundsHandle::Left);
        }
        if near_right && in_y {
            return Some(BoundsHandle::Right);
        }
        if near_top && in_x {
            return Some(BoundsHandle::Top);
        }
        if near_bottom && in_x {
            return Some(BoundsHandle::Bottom);
        }

        // Interior → move
        if pointer.x > left + threshold
            && pointer.x < right - threshold
            && pointer.y > top + threshold
            && pointer.y < bottom - threshold
        {
            return Some(BoundsHandle::Move);
        }

        None
    }

    /// Compute new limits for a corner drag handle.
    fn compute_corner_drag(handle: BoundsHandle, bounds: [f32; 4], delta: (f32, f32)) -> [f32; 4] {
        let [tl_x, tl_y, w, h] = bounds;
        let (dx, dy) = delta;
        match handle {
            BoundsHandle::TopLeft => {
                let nw = (w - dx).max(1.0);
                let nh = (h + dy).max(1.0);
                [tl_x + w - nw, tl_y + (nh - h), nw, nh]
            }
            BoundsHandle::TopRight => {
                let nw = (w + dx).max(1.0);
                let nh = (h + dy).max(1.0);
                [tl_x, tl_y + (nh - h), nw, nh]
            }
            BoundsHandle::BottomLeft => {
                let nw = (w - dx).max(1.0);
                let nh = (h - dy).max(1.0);
                [tl_x + w - nw, tl_y, nw, nh]
            }
            BoundsHandle::BottomRight => {
                let nw = (w + dx).max(1.0);
                let nh = (h - dy).max(1.0);
                [tl_x, tl_y, nw, nh]
            }
            _ => [tl_x, tl_y, w, h],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Camera, LevelRenderer, apply_touch_transform};
    use crate::domain::types::Vec2;
    use crate::engine::RawInput;
    use crate::gpu2d::vec2;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.0001,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn pan_distance_is_independent_of_frame_boundaries() {
        for button in [0, 1, 2] {
            for split in [false, true] {
                let mut renderer = LevelRenderer::new_for_test();
                let mut input = RawInput::default();
                input.pointer_event(
                    "down", 80., 100., button, 1, false, false, false, false, "mouse",
                );
                if split {
                    renderer.handle_pan(&input.frame(320, 240, 0.016).1, true);
                }
                input.pointer_event(
                    "move", 180., 75., -1, 0, false, false, false, false, "mouse",
                );
                input.pointer_event(
                    "up", 180., 75., button, 0, false, false, false, false, "mouse",
                );
                assert!(renderer.handle_pan(&input.frame(320, 240, 0.016).1, button == 0));
                assert!(!renderer.handle_pan(&input.frame(320, 240, 0.016).1, true));
                assert_close(renderer.camera.center.x, -2.5);
                assert_close(renderer.camera.center.y, -0.625);
            }
        }
    }

    #[test]
    fn coincident_keyframes_drag_the_visible_selection() {
        let mut renderer = LevelRenderer::new_for_test();
        renderer.show_preview_route = true;
        renderer.selected_keyframe = Some(1);
        renderer.custom_preview_route = Some(crate::unity_runtime::components::CameraPreview {
            control_points: vec![Default::default(); 3],
            ..Default::default()
        });
        let mut input = RawInput::default();
        input.pointer_event(
            "down", 160., 120., 0, 1, false, false, false, false, "mouse",
        );
        input.pointer_event("up", 180., 120., 0, 0, false, false, false, false, "mouse");
        assert!(renderer.handle_bounds_drag(&input.frame(320, 240, 0.016).1, vec2(160., 120.)));
        assert_eq!(renderer.route_node_drag_result.take().unwrap().index, 1);
        let points = &renderer
            .custom_preview_route
            .as_ref()
            .unwrap()
            .control_points;
        assert_eq!(points[0].position, [0., 0.]);
        assert_eq!(points[1].position, [0.5, 0.]);
        assert_eq!(points[2].position, [0., 0.]);
    }

    #[test]
    fn bounds_and_route_use_press_target_and_final_release_in_one_frame() {
        let mut renderer = LevelRenderer::new_for_test();
        renderer.show_preview_route = true;
        renderer.initial_view_bounds = Some([-2., 1., 4., 2.]);
        let mut input = RawInput::default();
        let center = vec2(160., 120.);
        input.pointer_event(
            "down", 240., 120., 0, 1, false, false, false, false, "mouse",
        );
        input.pointer_event("up", 280., 120., 0, 0, false, false, false, false, "mouse");
        assert!(renderer.handle_bounds_drag(&input.frame(320, 240, 0.016).1, center));
        assert_eq!(
            renderer.bounds_drag_result.take().unwrap().new_bounds,
            [-2., 1., 5., 2.]
        );
        assert!(renderer.bounds_dragging.is_none());

        renderer.custom_preview_route = Some(crate::unity_runtime::components::CameraPreview {
            control_points: vec![Default::default()],
            ..Default::default()
        });
        input.pointer_event(
            "down", 160., 120., 0, 1, false, false, false, false, "mouse",
        );
        input.pointer_event("up", 200., 100., 0, 0, false, false, false, false, "mouse");
        assert!(renderer.handle_bounds_drag(&input.frame(320, 240, 0.016).1, center));
        let node = renderer.route_node_drag_result.take().unwrap();
        assert_close(node.new_position.x, 1.);
        assert_close(node.new_position.y, 0.5);
        assert!(renderer.route_node_dragging.is_none());
        assert!(!renderer.handle_bounds_drag(&input.frame(320, 240, 0.016).1, center));
    }

    #[test]
    fn touch_transform_keeps_the_world_anchor_under_the_fingers() {
        let canvas_center = crate::gpu2d::vec2(200.0, 150.0);
        let mut camera = Camera {
            center: Vec2 { x: 3.0, y: -2.0 },
            zoom: 40.0,
        };
        let touch = crate::gpu2d::TouchTransform {
            zoom_delta: 1.75,
            translation_delta: crate::gpu2d::vec2(28.0, -16.0),
            center: crate::gpu2d::pos2(330.0, 82.0),
        };
        let previous_center = touch.center - touch.translation_delta;
        let anchor = camera.screen_to_world(previous_center, canvas_center);

        apply_touch_transform(&mut camera, touch, canvas_center);

        let screen_after = camera.world_to_screen(anchor, canvas_center);
        assert_close(screen_after.x, touch.center.x);
        assert_close(screen_after.y, touch.center.y);
        assert_close(camera.zoom, 70.0);
    }

    #[test]
    fn single_touch_translation_pans_without_changing_zoom() {
        let canvas_center = crate::gpu2d::vec2(160.0, 120.0);
        let mut camera = Camera::default();
        let touch = crate::gpu2d::TouchTransform {
            zoom_delta: 1.0,
            translation_delta: crate::gpu2d::vec2(40.0, 24.0),
            center: crate::gpu2d::pos2(140.0, 100.0),
        };

        apply_touch_transform(&mut camera, touch, canvas_center);

        assert_close(camera.center.x, -1.0);
        assert_close(camera.center.y, 0.6);
        assert_close(camera.zoom, 40.0);
    }
}
