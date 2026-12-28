use super::*;
use badpiggies_editor_core::domain::types::Vec2;

#[derive(Clone, PartialEq)]
pub(super) struct Popup {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) node: bool,
    pub(super) delete_node: bool,
    pub(super) flip: bool,
    pub(super) paste: bool,
    pub(super) selection: bool,
}

pub(super) fn context_action(
    s: &mut EditorState,
    action: &str,
    indices: Vec<usize>,
    x: Option<f32>,
    y: Option<f32>,
) {
    if !indices.is_empty() {
        s.set_selection(indices.clone());
    }
    match action {
        "copy" => s.copy_selected(),
        "cut" => s.cut_selected(),
        "paste" => s.paste(),
        "duplicate" => s.duplicate_selected(),
        "delete" => s.request_delete_selected(),
        "flip_horizontal" => s.flip_objects(&indices, true),
        "flip_vertical" => s.flip_objects(&indices, false),
        "add" => s.open_add_object(x.zip(y).map(|(x, y)| Vec2 { x, y })),
        _ => {}
    }
}

pub(super) fn context_popup(
    popup: Signal<Option<Popup>>,
    size: Signal<[f32; 2]>,
    state: Model,
    command: impl Fn(&str) + Copy + 'static,
) -> impl IntoElement {
    dynamic(move || {
        let m = popup.get()?;
        let [w, h] = size.get();
        let p = Palette::new(dark());
        let t = state.with_untracked(EditorState::t);
        let mut list = nsh_base::menu()
            .trigger(view().w(px(1.)).h(px(1.)))
            .default_open(true)
            .margin(px(8.))
            .on_cancel(move || popup.set(None))
            .popup_style(move |s| {
                s.bg(rgb(p.surface))
                    .w(px(260.))
                    .p(px(6.))
                    .rounded(px(18.))
                    .shadow_lg()
            });
        for (id, key, enabled) in [
            ("copy", "menu_copy", m.selection),
            ("cut", "menu_cut", m.selection),
            ("paste", "menu_paste", m.paste),
            ("add", "menu_add_object", true),
            ("duplicate", "menu_duplicate", m.selection),
            ("delete", "menu_delete", m.selection),
            ("flip_horizontal", "menu_flip_horizontal", m.flip),
            ("flip_vertical", "menu_flip_vertical", m.flip),
            ("toggle_node_texture", "context_toggle_node_texture", m.node),
            ("delete_node", "context_delete_node", m.delete_node),
            ("fit", "menu_fit_view", true),
        ] {
            if !m.node && matches!(id, "delete_node" | "toggle_node_texture") {
                continue;
            }
            let icon = match id {
                "copy" => Lucide::Copy,
                "cut" => Lucide::Scissors,
                "paste" => Lucide::ClipboardPaste,
                "add" => Lucide::Plus,
                "duplicate" => Lucide::CopyPlus,
                "delete" | "delete_node" => Lucide::Trash,
                "flip_horizontal" => Lucide::SquareCenterlineDashedHorizontal,
                "flip_vertical" => Lucide::SquareCenterlineDashedVertical,
                "toggle_node_texture" => Lucide::Paintbrush,
                _ => Lucide::Scan,
            };
            let color = if matches!(id, "delete" | "delete_node") {
                p.error
            } else {
                p.ink
            };
            let name = t.get(key);
            list = list.child(
                nsh_base::menu_item()
                    .accessibility_label(name.clone())
                    .disabled(!enabled)
                    .min_h(px(40.))
                    .px(px(12.))
                    .flex_row()
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(12.))
                    .opacity(if enabled { 1. } else { 0.38 })
                    .focus(move |s| s.bg(rgb(p.control)))
                    .hover(move |s| s.bg(rgb(p.control)))
                    .child(glyph(icon, color, 18.))
                    .child(label(name, color, 14.).flex_1())
                    .on_select(move || {
                        popup.set(None);
                        command(&format!("context:{id}"));
                    }),
            );
        }
        Some(
            view()
                .absolute()
                .left(px(m.x.clamp(0., w)))
                .top(px(m.y.clamp(0., h)))
                .child(list),
        )
    })
}
