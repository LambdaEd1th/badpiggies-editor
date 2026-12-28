use super::*;
use crate::editor_state::guides::WorldBox;
use badpiggies_editor_core::domain::types::Vec2;
use nsh_core::{ResizeMode, TouchEvent, TouchPhase};

#[derive(Clone, Copy)]
enum Target {
    Image(u64),
    Terrain(usize),
}

pub(super) fn overlay(state: Model) -> impl IntoElement {
    // Keep image elements and pointer capture alive across pan, zoom and drag.
    let layers = computed(move || {
        state.with(|s| {
            let mut layers = Vec::new();
            if s.camera.tour_seconds.is_none() {
                let guides = &s.active().guides;
                for layer in guides.images.iter().filter(|layer| layer.visible) {
                    let editable = s.show_references
                        && s.cursor_mode == CursorModeState::Select
                        && guides.selected == Some(layer.id)
                        && !layer.locked;
                    layers.push((layer.id, editable));
                }
            }
            layers
        })
    });
    let terrain = computed(move || {
        state.with(|s| {
            let tab = s.active();
            if s.cursor_mode != CursorModeState::Select
                || s.camera.tour_seconds.is_some()
                || s.show_preview_route
                || tab.selected.len() != 1
                || layers.with(|images| images.iter().any(|(_, editable)| *editable))
            {
                return None;
            }
            Some((tab.revision, *tab.selected.first()?))
        })
    });
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(dynamic(move || {
            let mut stack = view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone);
            for (id, editable) in layers.get() {
                if let Some(src) =
                    state.with_untracked(|s| s.active().guides.get(id).map(|im| im.source.clone()))
                {
                    let rect = computed(move || {
                        state.with(|s| {
                            s.active()
                                .guides
                                .get(id)
                                .map(|im| im.rect)
                                .unwrap_or_default()
                        })
                    });
                    let image = image(SharedString::from(src))
                        .test_id("reference-image")
                        .size_full()
                        .object_fit(ResizeMode::Stretch)
                        .pointer_events(PointerEvents::None)
                        .opacity(move || {
                            state.with(|s| s.active().guides.get(id).map_or(0., |im| im.opacity))
                        })
                        .on_error(move |_: &str| {
                            state.update(|s| {
                                if s.active().guides.get(id).is_some() {
                                    s.active_mut().guides.remove(id);
                                    s.active_mut().status = s.t().get("reference_invalid");
                                }
                            })
                        });
                    stack = stack.child(frame(
                        state,
                        Target::Image(id),
                        rect,
                        editable,
                        view().child(image),
                    ));
                }
            }
            stack
        }))
        .child(dynamic(move || {
            let (_, i) = terrain.get()?;
            let rect = state.with_untracked(|s| s.terrain_box(i))?;
            Some(frame(
                state,
                Target::Terrain(i),
                computed(move || rect),
                true,
                view(),
            ))
        }))
}

fn frame(
    state: Model,
    target: Target,
    rect: Memo<WorldBox>,
    editable: bool,
    content: View,
) -> View {
    let live = signal(None::<WorldBox>);
    let screen = computed(move || {
        let bounds = live.get().unwrap_or_else(|| rect.get());
        state.with(|s| {
            let camera = &s.camera;
            let width = bounds.width * camera.zoom;
            let height = bounds.height * camera.zoom;
            [
                (s.viewport[0] - width) * 0.5 + (bounds.center.x - camera.x) * camera.zoom,
                (s.viewport[1] - height) * 0.5 - (bounds.center.y - camera.y) * camera.zoom,
                width,
                height,
            ]
        })
    });
    let mut layer = content
        .absolute()
        .pointer_events(PointerEvents::BoxNone)
        .left(move || Length::from(px(screen.get()[0])))
        .top(move || Length::from(px(screen.get()[1])))
        .w(move || Length::from(px(screen.get()[2])))
        .h(move || Length::from(px(screen.get()[3])));
    if !editable {
        return layer;
    }
    let color = rgb(0x35dacc);
    let outline = view().absolute().inset_0().border_1().border_color(color);
    let (prefix, offset) = match target {
        Target::Image(_) => {
            layer = layer.child(
                outline
                    .test_id("reference-move")
                    .cursor(Cursor::Move)
                    .on_touch(drag(state, target, rect, live, None)),
            );
            ("reference", 10.)
        }
        Target::Terrain(_) => {
            layer = layer.child(outline.pointer_events(PointerEvents::None));
            // Keep the node at the corner accessible to the canvas.
            ("terrain", 22.)
        }
    };
    for (name, x, y) in [
        ("nw", -1., 1.),
        ("ne", 1., 1.),
        ("sw", -1., -1.),
        ("se", 1., -1.),
    ] {
        let handle = view()
            .absolute()
            .test_id(&format!("{prefix}-handle-{name}"))
            .size(px(20.))
            .items_center()
            .justify_center()
            .cursor(if x == y {
                Cursor::NeswResize
            } else {
                Cursor::NwseResize
            })
            .on_touch(drag(state, target, rect, live, Some((x, y))))
            .child(
                view()
                    .size(px(12.))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(color)
                    .bg(rgb(0xffffff))
                    .pointer_events(PointerEvents::None),
            );
        let handle = if x < 0. {
            handle.left(px(-offset))
        } else {
            handle.right(px(-offset))
        };
        layer = layer.child(if y > 0. {
            handle.top(px(-offset))
        } else {
            handle.bottom(px(-offset))
        });
    }
    layer
}

fn drag(
    state: Model,
    target: Target,
    rect: Memo<WorldBox>,
    live: Signal<Option<WorldBox>>,
    corner: Option<(f32, f32)>,
) -> impl Fn(&TouchEvent) {
    let start = signal(None::<(u32, Point<Points>, WorldBox, f32, bool)>);
    move |e| {
        let active = start.get_untracked();
        let Some(point) = e
            .points
            .iter()
            .find(|p| p.changed && active.is_none_or(|a| a.0 == p.id))
        else {
            return;
        };
        match e.phase {
            TouchPhase::Start => {
                if live.get_untracked().is_none() {
                    let bounds = rect.get_untracked();
                    let zoom = state.with_untracked(|s| s.camera.zoom);
                    start.set(Some((
                        point.id,
                        point.page,
                        bounds,
                        zoom,
                        e.modifiers.shift,
                    )));
                    live.set(Some(bounds));
                }
            }
            TouchPhase::Move | TouchPhase::End => {
                let Some((_, origin, bounds, zoom, shift)) = active else {
                    return;
                };
                let delta = Vec2 {
                    x: (point.page.x.0 - origin.x.0) / zoom,
                    y: (origin.y.0 - point.page.y.0) / zoom,
                };
                let next = bounds.dragged(delta, corner, shift || e.modifiers.shift);
                if e.phase == TouchPhase::Move {
                    if next.valid() {
                        live.set(Some(next));
                    }
                    return;
                }
                live.set(None);
                start.set(None);
                if next.valid() && next != bounds {
                    state.update(|s| match target {
                        Target::Image(id) => s.active_mut().guides.edit(id, |im| im.rect = next),
                        Target::Terrain(i) => s.resize_terrain(i, next),
                    });
                }
            }
            TouchPhase::Cancel => {
                live.set(None);
                start.set(None);
            }
        }
    }
}
