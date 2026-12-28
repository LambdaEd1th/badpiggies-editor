use super::*;
use crate::editor_state::{CameraState, canvas_message::CanvasMessage};
use badpiggies_editor_core::{domain::types::Vec2, io::save::parser::SaveData};
use serde::Serialize;
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use web_sys::HtmlCanvasElement;

#[wasm_bindgen]
extern "C" {
    #[derive(Clone, PartialEq)]
    type Runtime;
    #[wasm_bindgen(catch,js_namespace=window,js_name=mountEditorCanvas)]
    fn mount_level(
        canvas: &HtmlCanvasElement,
        send: &js_sys::Function,
        own_shortcuts: bool,
    ) -> Result<Runtime, JsValue>;
    #[wasm_bindgen(catch,js_namespace=window,js_name=mountContraptionPreview)]
    fn mount_preview(
        canvas: &HtmlCanvasElement,
        send: &js_sys::Function,
    ) -> Result<Runtime, JsValue>;
    #[wasm_bindgen(method)]
    fn render(this: &Runtime, value: &JsValue);
    #[wasm_bindgen(method,js_name=renderView)]
    fn render_view(this: &Runtime, value: &JsValue);
    #[wasm_bindgen(method)]
    fn command(this: &Runtime, name: &str);
    #[wasm_bindgen(method)]
    fn destroy(this: &Runtime);
}

fn change(state: Model, event: CanvasMessage) {
    use CanvasMessage::*;
    state.update(|s| match event {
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
            &action,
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
        BoundsChanged { target, bounds } => s.update_bounds(&target, bounds),
        RouteNodeChanged { index, x, y } => s.update_route_node(index, Vec2 { x, y }),
        Camera {
            x,
            y,
            zoom,
            theme,
            tour_seconds,
        } => {
            s.camera = CameraState {
                x,
                y,
                zoom,
                theme,
                tour_seconds,
            }
        }
        Error { message } => s.active_mut().status = message,
        ContextAction {
            action,
            indices,
            x,
            y,
        } => {
            context_action(s, &action, indices, x, y);
        }
        Command { name } => match name.as_str() {
            "undo" => s.undo(),
            "redo" => s.redo(),
            "copy" => s.copy_selected(),
            "cut" => s.cut_selected(),
            "paste" => s.paste(),
            "duplicate" => s.duplicate_selected(),
            "delete" => s.request_delete_selected(),
            "select_all" => s.select_all(),
            "deselect" => s.clear_selection(),
            "fit" => s.fit_view(),
            "tool_select" => s.cursor_mode = CursorModeState::Select,
            "tool_box_select" => s.cursor_mode = CursorModeState::BoxSelect,
            "tool_draw_terrain" => s.cursor_mode = CursorModeState::DrawTerrain,
            "tool_pan" => s.cursor_mode = CursorModeState::Pan,
            _ => {}
        },
        PointerWorld { .. } | Ready | ContextMenu { .. } => {}
    });
}

pub(super) fn surface(state: Model, preview: bool) -> View {
    let runtime = signal(None::<Runtime>);
    let failure = signal(None::<String>);
    let popup = signal(None::<Popup>);
    let size = signal([0f32; 2]);
    let pointer = use_context::<Signal<Option<(f32, f32)>>>().expect("workspace pointer");
    // Browser and worker callbacks run outside the Native Shell engine scope.
    let (send, mut receive) = futures_channel::mpsc::unbounded();
    let listener = std::rc::Rc::new(Closure::<dyn Fn(JsValue)>::new(move |value| {
        let _ = send.unbounded_send(value);
    }));
    drop(spawn(async move {
        use futures_util::StreamExt;
        while let Some(value) = receive.next().await {
            match serde_wasm_bindgen::from_value::<CanvasMessage>(value) {
                Ok(CanvasMessage::Ready) => {}
                Ok(CanvasMessage::PointerWorld { x, y }) => pointer.set(x.zip(y)),
                Ok(CanvasMessage::ContextMenu {
                    screen_x,
                    screen_y,
                    indices,
                    has_node,
                    can_delete_node,
                    can_flip,
                    has_clipboard,
                }) => popup.set(Some(Popup {
                    x: screen_x,
                    y: screen_y,
                    node: has_node,
                    delete_node: can_delete_node,
                    flip: can_flip,
                    paste: has_clipboard,
                    selection: !indices.is_empty(),
                })),
                Ok(CanvasMessage::Error { message }) => {
                    failure.set(Some(message.clone()));
                    state.update(|s| s.active_mut().status = message);
                }
                Ok(other) => change(state, other),
                Err(e) => log::warn!("invalid viewport event: {e}"),
            }
        }
    }));
    let keep_alive = listener.clone();
    // Owner cleanup runs after its signals have been disposed.
    let mounted = std::rc::Rc::new(std::cell::RefCell::new(None::<Runtime>));
    let teardown = mounted.clone();
    cleanup(move || {
        if let Some(r) = teardown.borrow_mut().take() {
            r.destroy();
        }
        pointer.try_set(None);
        drop(keep_alive);
    });
    let send_error = move |e: serde_wasm_bindgen::Error| failure.set(Some(e.to_string()));
    if preview {
        let parts = computed(move || {
            state.with(
                |s| match s.active().save.as_ref().and_then(|d| d.data.as_ref()) {
                    Some(SaveData::Contraption(parts)) => parts.clone(),
                    _ => vec![],
                },
            )
        });
        effect(move || {
            if let Some(r) = runtime.get() {
                let value =
                    serde_json::json!({"parts":parts.get(),"theme":if dark(){"dark"}else{"light"}});
                match value.serialize(&serde_wasm_bindgen::Serializer::json_compatible()) {
                    Ok(v) => r.render(&v),
                    Err(e) => send_error(e),
                }
            }
        });
    } else {
        let identity = computed(move || state.with(EditorState::canvas_scene_identity));
        effect(move || {
            if let Some(r) = runtime.get() {
                identity.get();
                let scene = state.with_untracked(EditorState::canvas_scene);
                match scene.serialize(&serde_wasm_bindgen::Serializer::json_compatible()) {
                    Ok(v) => r.render(&v),
                    Err(e) => send_error(e),
                }
            }
        });
        let options = computed(move || state.with(EditorState::canvas_view));
        effect(move || {
            if let Some(r) = runtime.get() {
                match options
                    .get()
                    .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
                {
                    Ok(v) => r.render_view(&v),
                    Err(e) => send_error(e),
                }
            }
        });
    }
    let mount = move || -> Result<(), JsValue> {
        if runtime.get_untracked().is_some() {
            return Ok(());
        }
        let doc = web_sys::window()
            .and_then(|w| w.document())
            .ok_or("missing document")?;
        let host = doc
            .query_selector("[data-testid='level-canvas-host']")?
            .ok_or("missing viewport host")?;
        let canvas = doc
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        canvas.set_id(if preview {
            "contraption-preview-canvas"
        } else {
            "editor-canvas"
        });
        canvas.set_tab_index(0);
        canvas.set_attribute("style","display:block;position:absolute;inset:0;width:100%;height:100%;touch-action:none;outline:none")?;
        host.append_child(&canvas)?;
        let send = listener.as_ref().as_ref().unchecked_ref();
        let r = if preview {
            mount_preview(&canvas, send)?
        } else {
            mount_level(&canvas, send, false)?
        };
        *mounted.borrow_mut() = Some(r.clone());
        runtime.set(Some(r));
        Ok(())
    };
    // Layout notifications run before the browser host commits its DOM nodes.
    drop(request_animation_frame(move |_| {
        if let Err(e) = mount() {
            failure.set(Some(format!("Canvas: {e:?}")));
        }
    }));
    view()
        .absolute()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .test_id("level-canvas-host")
                .on_layout(move |b: &Bounds<Points>| {
                    size.set([b.size.width.0, b.size.height.0]);
                }),
        )
        .child(dynamic(move || {
            failure
                .get()
                .map(|e| label(e, Palette::new(dark()).ink, 13.))
        }))
        .child(context_popup(popup, size, state, move |name| {
            if let Some(r) = runtime.get_untracked() {
                r.command(name);
            }
        }))
}
