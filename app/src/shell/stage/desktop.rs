use super::*;
use badpiggies_editor_renderer::{
    ContraptionPreviewPayload, NativeRendererHandle, NativeViewport, RendererEvent, ScenePayload,
    ViewPayload,
};
use nsh_core::{MouseButton, PointerType, TouchEvent, TouchPhase};
use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) use mac::register;
mod portable;

const PRIMARY: i16 = 0;
const MIDDLE: i16 = 1;
const SECONDARY: i16 = 2;

#[derive(Clone, Copy)]
struct PanKey(nsh_core::element::LinkedSignal<bool>);

// Keys bubble through the workspace while a tree row or tool still has focus.
// Text fields keep the keys they consume for editing.
pub(in crate::shell) fn with_pan_key(root: View) -> View {
    let held = nsh_core::element::linked_signal(|| {
        // A window can lose focus without receiving key-up.
        nsh_core::element::lifecycle();
        false
    });
    provide_context(PanKey(held));
    root.on_key_down(move |e: &KeyEvent| {
        if (e.code.as_ref() == "Space" || e.key.as_ref() == " ")
            && !e.modifiers.ctrl
            && !e.modifiers.cmd
        {
            held.set(true);
        }
    })
    .on_key_up(move |e: &KeyEvent| {
        if e.code.as_ref() == "Space" || e.key.as_ref() == " " {
            held.set(false);
        }
    })
}

enum Input {
    Command(String),
    Pointer(
        &'static str,
        Point<Points>,
        i16,
        i16,
        nsh_core::keymap::Modifiers,
    ),
    Wheel(f32, f32),
    Key(String, nsh_core::keymap::Modifiers),
    Pinch(f32, f32, f32),
}
#[derive(Default)]
struct Updates {
    preview: Option<ContraptionPreviewPayload>,
    scene: Option<ScenePayload>,
    view: Option<ViewPayload>,
    input: Vec<Input>,
    events: Vec<RendererEvent>,
    cursor: Cursor,
}

impl Updates {
    fn present(&mut self, frame: badpiggies_editor_renderer::NativeFrame) -> bool {
        let cursor = Cursor::parse(frame.cursor).unwrap_or_default();
        let notify = frame.needs_repaint || !frame.events.is_empty() || cursor != self.cursor;
        self.cursor = cursor;
        self.events.extend(frame.events);
        notify
    }
}
type Shared = Arc<Mutex<Updates>>;
static VIEWS: LazyLock<Mutex<HashMap<u64, Shared>>> = LazyLock::new(Mutex::default);

pub(super) fn surface(state: Model) -> View {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let changes = Shared::default();
    VIEWS.lock().unwrap().insert(id, changes.clone());
    cleanup(move || {
        VIEWS.lock().unwrap().remove(&id);
    });
    let tick = signal(0u64);
    let size = signal([0f32; 2]);
    let popup = signal(None::<Popup>);
    if state.with_untracked(|s| s.active().save.is_some()) {
        let shared = changes.clone();
        let parts = computed(move || {
            state.with(
                |s| match s.active().save.as_ref().and_then(|d| d.data.as_ref()) {
                    Some(badpiggies_editor_core::io::save::parser::SaveData::Contraption(
                        parts,
                    )) => parts.clone(),
                    _ => Vec::new(),
                },
            )
        });
        effect(move || {
            shared.lock().unwrap().preview = Some(ContraptionPreviewPayload {
                parts: parts.get(),
                dark_mode: dark(),
            });
            tick.update(|n| *n += 1);
        });
    } else {
        let identity = computed(move || state.with(EditorState::canvas_scene_identity));
        let shared = changes.clone();
        effect(move || {
            identity.get();
            shared.lock().unwrap().scene =
                Some(state.with_untracked(|s| s.canvas_scene().into_renderer_payload()));
            tick.update(|n| *n += 1);
        });
        let shared = changes.clone();
        let options = computed(move || state.with(EditorState::canvas_view));
        effect(move || {
            shared.lock().unwrap().view = Some(options.get().into_renderer_payload());
            tick.update(|n| *n += 1);
        });
    }
    let send = move |input| {
        if let Some(q) = VIEWS.lock().unwrap().get(&id) {
            q.lock().unwrap().input.push(input);
        }
        tick.update(|n| *n += 1);
    };
    let PanKey(space) = use_context::<PanKey>().expect("workspace pan key");
    let last_mouse = signal(None::<Point<Points>>);
    let primary = signal(None::<(u32, i16)>);
    let auxiliary = signal(None::<i16>);
    let end_auxiliary = move |kind: &'static str, e: &MouseEvent| {
        if let Some(button) = auxiliary.get_untracked() {
            auxiliary.set(None);
            send(Input::Pointer(kind, e.position, button, 0, e.modifiers));
        }
    };
    let readout = use_context::<Signal<Option<(f32, f32)>>>().expect("workspace pointer state");
    cleanup(move || {
        readout.try_set(None);
    });
    let error = signal(None::<String>);
    let cursor = signal(Cursor::Default);
    let frame_changes = changes.clone();
    let on_frame = move |again: bool| {
        let (events, next_cursor) = {
            let mut q = frame_changes.lock().unwrap();
            (std::mem::take(&mut q.events), q.cursor)
        };
        if cursor.get_untracked() != next_cursor {
            cursor.set(next_cursor);
        }
        for event in events {
            match event {
                RendererEvent::PointerWorld { x, y } => readout.set(x.zip(y)),
                RendererEvent::Ready => {}
                RendererEvent::ContextMenu {
                    screen_x,
                    screen_y,
                    indices,
                    has_node,
                    can_delete_node,
                    can_flip,
                    has_clipboard,
                } => popup.set(Some(Popup {
                    x: screen_x,
                    y: screen_y,
                    node: has_node,
                    delete_node: can_delete_node,
                    flip: can_flip,
                    paste: has_clipboard,
                    selection: !indices.is_empty(),
                })),
                other => state.update(|s| apply(other, s)),
            }
        }
        if again {
            drop(request_animation_frame(move |_| tick.update(|n| *n += 1)));
        }
    };
    #[cfg(target_os = "macos")]
    let host = if std::env::var_os("BP_EDITOR_OFFSCREEN_VIEWPORT").is_none() {
        mac::host(id, tick, size, error, on_frame)
    } else {
        portable::host(changes, tick, size, error, on_frame)
    };
    #[cfg(not(target_os = "macos"))]
    let host = portable::host(changes, tick, size, error, on_frame);
    view()
        .absolute()
        .inset_0()
        .on_layout(move |b: &Bounds<Points>| size.set([b.size.width.0, b.size.height.0]))
        .child(host)
        .child(
            view()
                .test_id("level-canvas-host")
                .cursor(move || cursor.get())
                .absolute()
                .inset_0()
                .focusable(true)
                .on_key_down(move |e: &KeyEvent| {
                    send(Input::Key(e.key.to_string(), e.modifiers));
                })
                .on_press_down(move |e: &PressEvent| {
                    if let Some((_, button)) = primary.get_untracked() {
                        send(Input::Pointer(
                            "down",
                            e.position,
                            button,
                            e.clicks as i16,
                            e.modifiers,
                        ));
                    }
                })
                .on_context_menu(move |e: &ContextMenuEvent| {
                    // A mouse context request arrives on right-down; let the
                    // renderer distinguish menu clicks from drags at release.
                    send(Input::Pointer(
                        "down",
                        e.position,
                        SECONDARY,
                        1,
                        e.modifiers,
                    ));
                    if e.pointer_type == Some(PointerType::Mouse) {
                        auxiliary.set(Some(SECONDARY));
                    } else {
                        send(Input::Pointer("up", e.position, SECONDARY, 1, e.modifiers));
                    }
                })
                // PressDown carries the click count, but NSH ends the press as
                // soon as it becomes a drag. Touch tracks the mouse until lift.
                .on_touch(move |e: &TouchEvent| {
                    let active = primary.get_untracked();
                    let Some(point) = e
                        .points
                        .iter()
                        .find(|point| point.changed && active.is_none_or(|(id, _)| point.id == id))
                    else {
                        return;
                    };
                    let kind = match e.phase {
                        TouchPhase::Start => {
                            let button = if space.get_untracked() {
                                MIDDLE
                            } else {
                                PRIMARY
                            };
                            primary.set(Some((point.id, button)));
                            return;
                        }
                        TouchPhase::Move => "move",
                        TouchPhase::End => "up",
                        TouchPhase::Cancel => "cancel",
                    };
                    let Some((_, button)) = active else { return };
                    if e.phase != TouchPhase::Move {
                        primary.set(None);
                    }
                    last_mouse.set(Some(point.location));
                    send(Input::Pointer(kind, point.location, button, 0, e.modifiers))
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    if primary.get_untracked().is_some() {
                        return;
                    }
                    // NSH reports middle-down only on the first held move.
                    if e.pressed_button == Some(MouseButton::Middle)
                        && auxiliary.get_untracked().is_none()
                    {
                        let start = last_mouse.get_untracked().unwrap_or(e.position);
                        auxiliary.set(Some(MIDDLE));
                        send(Input::Pointer("down", start, MIDDLE, 1, e.modifiers));
                    } else if e.pressed_button.is_none() {
                        end_auxiliary("cancel", e);
                    }
                    last_mouse.set(Some(e.position));
                    send(Input::Pointer("move", e.position, PRIMARY, 0, e.modifiers))
                })
                .on_mouse_up(move |e: &MouseEvent| {
                    if matches!(
                        (e.button, auxiliary.get_untracked()),
                        (Some(MouseButton::Middle), Some(MIDDLE))
                            | (Some(MouseButton::Right), Some(SECONDARY))
                    ) {
                        end_auxiliary("up", e);
                    }
                })
                .on_mouse_leave(move |e: &MouseEvent| {
                    end_auxiliary("cancel", e);
                    last_mouse.set(None);
                    if primary.get_untracked().is_none() {
                        send(Input::Pointer("leave", e.position, PRIMARY, 0, e.modifiers))
                    }
                })
                .on_wheel(move |e: &WheelEvent| {
                    let delta = e.delta.points(px(16.));
                    // Shell reports scroll direction, like DOM deltaX/Y; the renderer uses camera motion.
                    send(Input::Wheel(-delta.x.0, -delta.y.0));
                })
                .on_pinch(move |e: &PinchEvent| {
                    send(Input::Pinch(1. + e.delta.0, e.position.x.0, e.position.y.0))
                }),
        )
        .child(dynamic(move || {
            error.get().map(|e| label(e, Palette::new(dark()).ink, 13.))
        }))
        .child(context_popup(popup, size, state, move |name| {
            send(Input::Command(name.into()))
        }))
}

fn apply(event: RendererEvent, s: &mut EditorState) {
    use RendererEvent::*;
    use badpiggies_editor_core::domain::types::Vec2;
    match event {
        Selection { indices } => s.set_selection(indices),
        MoveObjects {
            anchor_index,
            dx,
            dy,
        } => s.move_objects(anchor_index, dx, dy),
        RotateObjects {
            anchor_index,
            degrees,
        } => s.rotate_objects(anchor_index, degrees),
        ScaleObject { index, x, y } => s.scale_object(index, x, y),
        TerrainNodeMove {
            object_index,
            node_index,
            x,
            y,
        } => s.move_terrain_node(object_index, node_index, Vec2 { x, y }),
        TerrainNodeEdit {
            action,
            object_index,
            node_index,
            x,
            y,
        } => s.edit_terrain_node(
            action,
            object_index,
            node_index,
            x.zip(y).map(|(x, y)| Vec2 { x, y }),
        ),
        DrawTerrain {
            points,
            closed,
            texture_index,
            has_collider,
        } => s.draw_terrain(points, closed, texture_index, has_collider),
        BoundsChanged { target, bounds } => s.update_bounds(target, bounds),
        RouteNodeChanged { index, x, y } => s.update_route_node(index, Vec2 { x, y }),
        Camera {
            x,
            y,
            zoom,
            theme,
            tour_seconds,
        } => {
            s.camera = crate::editor_state::CameraState {
                tour_seconds,
                x,
                y,
                zoom,
                theme: theme.map(str::to_owned),
            }
        }
        ContextAction {
            action,
            indices,
            x,
            y,
        } => context_action(s, action, indices, x, y),
        _ => {}
    }
}

fn render(
    renderer: &mut NativeRendererHandle,
    shared: &Shared,
    w: f32,
    h: f32,
    width: u32,
    height: u32,
) -> badpiggies_editor_renderer::NativeFrame {
    renderer.resize_surface(width, height);
    renderer.set_viewport(NativeViewport {
        width: w,
        height: h,
        window_width: w,
        window_height: h,
        ..Default::default()
    });
    let mut q = shared.lock().unwrap();
    if let Some(preview) = q.preview.take() {
        renderer.set_contraption_preview(preview);
    }
    if let Some(scene) = q.scene.take() {
        renderer.set_scene(scene);
    }
    if let Some(view) = q.view.take() {
        renderer.set_view(view);
    }
    for input in q.input.drain(..) {
        match input {
            Input::Command(name) => {
                if let Err(e) = renderer.command(&name) {
                    log::warn!("viewport command: {e}");
                }
            }
            Input::Pointer(kind, pos, button, detail, m) => renderer.pointer_event(
                kind, pos.x.0, pos.y.0, button, detail, m.alt, m.ctrl, m.shift, m.cmd, "mouse",
            ),
            Input::Wheel(x, y) => renderer.wheel(x, y),
            Input::Key(key, m) => renderer.key(&key, m.alt, m.ctrl, m.shift, m.cmd),
            Input::Pinch(delta, x, y) => renderer.touch_transform(delta, 0., 0., x, y),
        }
    }
    drop(q);
    renderer.frame()
}
