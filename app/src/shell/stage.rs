use super::*;
use crate::editor_state::{CursorModeState, PreviewState};
mod context;
mod guide_bar;
mod guides;
mod saves;
use context::{Popup, context_action, context_popup};
mod tools;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(target_os = "macos")]
pub(crate) use desktop::register;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use desktop::with_pan_key;

pub(super) fn stage(state: Model, language: Memo<Language>) -> impl IntoElement {
    let mode = computed(move || {
        state.with(|s| {
            (
                s.active().is_workspace_placeholder(),
                s.active().save.is_some(),
            )
        })
    });
    dynamic(move || {
        let (empty, save) = mode.get();
        if empty {
            return welcome(state, Palette::new(dark()), language.get().i18n());
        }
        let base = view()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .bg(move || rgb(Palette::new(dark()).stage))
            .rounded(move || Length::from(px(if window().width.0 <= 900. { 18. } else { 22. })));
        if save {
            return base.child(saves::editor(
                state,
                Palette::new(dark()),
                language.get().i18n(),
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        let base = base.child(desktop::surface(state));
        #[cfg(target_arch = "wasm32")]
        let base = base.child(web::surface(state, false));
        let canvas = base
            .on_layout(move |b: &Bounds<Points>| {
                let size = [b.size.width.0, b.size.height.0];
                if state.with_untracked(|s| s.viewport != size) {
                    state.update(|s| s.viewport = size);
                }
            })
            .child(guides::overlay(state))
            .child(dynamic(move || {
                tools::editing(state, Palette::new(dark()), language.get().i18n())
            }))
            .child(dynamic(move || {
                tools::preview(state, Palette::new(dark()), language.get().i18n())
            }))
            .child(dynamic(move || {
                tools::warnings(state, Palette::new(dark()), language.get().i18n())
            }));
        view()
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .child(guide_bar::bar(state, language))
            .child(canvas)
    })
}

fn welcome(state: Model, p: Palette, t: &'static I18n) -> View {
    let bounds = window();
    let narrow = bounds.width.0 < 520.;
    let short = bounds.height.0 < 540.;
    let width = if short {
        144.
    } else if narrow {
        222.
    } else {
        288.
    };
    let open = command(
        Lucide::FolderOpen,
        t.get("open_file"),
        (p.accent, p.on_accent),
        52.,
        move || menus::open_file(state),
    )
    .test_id("open-file");
    let new = command(
        Lucide::Plus,
        t.get("menu_new_level"),
        (p.tertiary, p.on_tertiary),
        52.,
        move || state.update(EditorState::new_tab),
    )
    .test_id("new-level");
    let actions = if narrow && !short {
        view()
            .w(px((bounds.width.0 - 56.).clamp(1., 296.)))
            .child(open.w_full())
            .child(new.w_full())
    } else {
        view()
            .flex_row()
            .items_center()
            .justify_center()
            .flex_wrap()
            .child(open)
            .child(new)
    }
    .gap(px(12.));
    let body = view()
        .items_center()
        .gap(px(10.))
        .child(
            title(
                "Bad Piggies Editor",
                p.ink,
                if narrow || short { 28. } else { 36. },
            )
            .text_center(),
        )
        .child(label(t.get("document_types"), p.muted, 16.).text_center())
        .child(actions.mt(px(if short { 8. } else { 18. })));
    let art = image(icons::workshop())
        .w(px(width))
        .h(px(width * 2. / 3.))
        .flex_shrink_0();
    let layout = if short && bounds.width.0 >= 620. {
        view().flex_row()
    } else {
        view()
    };
    let content = layout
        .items_center()
        .justify_center()
        .gap(px(if short { 12. } else { 24. }))
        .py(px(12.))
        .px(px(18.))
        .child(art)
        .child(body);
    view()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .test_id("empty-workspace")
        .child(
            scroll().max_h_full().w_full().child(
                view()
                    .items_center()
                    .pb(px(if short { 0. } else { 54. }))
                    .child(content),
            ),
        )
}
