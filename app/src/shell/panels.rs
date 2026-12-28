use super::*;
use crate::editor_state::UnityBundleMode;
use crate::i18n::locale::Language;
use badpiggies_editor_core::domain::types::LevelObject;
mod add_object;
pub(super) mod fields;
mod inspector;
mod logs;
mod preferences;
mod unity;

fn heading(state: Model, p: Palette, icon: Icon, name: String, close: String) -> View {
    let mut row = view()
        .min_h(px(60.))
        .flex_shrink_0()
        .px(px(14.))
        .flex_row()
        .items_center()
        .gap(px(9.))
        .child(glyph(icon, p.accent, 21.))
        .child(title(name, p.ink, 17.).flex_1().truncate());
    if window().width.0 <= 900. {
        row = row.child(icon_button(
            p,
            Lucide::X,
            close,
            38.,
            false,
            true,
            move || state.update(|s| s.mobile_panel = None),
        ));
    }
    row
}

pub(super) fn tree(state: Model, p: Palette, t: &'static I18n) -> View {
    let search = signal(String::new());
    let mut header = heading(
        state,
        p,
        Lucide::ListTree,
        t.get("panel_object_list"),
        t.get("aria_close_object_list"),
    );
    let add = icon_button(
        p,
        Lucide::Plus,
        t.get("menu_add_object"),
        38.,
        true,
        true,
        move || state.update(|s| s.open_add_object(None)),
    )
    .test_id("add-object");
    if window().width.0 <= 900. {
        header = header.child(dynamic(move || {
            icon_button(
                p,
                Lucide::Trash,
                t.get("menu_delete"),
                38.,
                false,
                state.with(EditorState::has_selection),
                move || state.update(EditorState::request_delete_selected),
            )
        }));
    }
    let field = view()
        .mx(px(10.))
        .mb(px(10.))
        .h(px(42.))
        .flex_shrink_0()
        .px(px(12.))
        .flex_row()
        .gap(px(8.))
        .items_center()
        .bg(rgb(p.control))
        .rounded(px(21.))
        .focus_within(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
        .child(glyph(Lucide::Search, p.muted, 18.))
        .child(
            nsh_base::input()
                .test_id("tree-search")
                .flex_1()
                .min_w(px(0.))
                .placeholder(t.get("tree_search_placeholder"))
                .label(t.get("tree_search_placeholder"))
                .h_full()
                .text_size(px(14.))
                .text_color(rgb(p.ink))
                .value(move || search.get())
                .on_change(move |value: &str| search.set(value.into())),
        )
        .child(dynamic(move || {
            (!search.with(String::is_empty)).then(|| {
                icon_button(
                    p,
                    Lucide::X,
                    t.get("tree_clear_search"),
                    30.,
                    false,
                    true,
                    move || search.set(String::new()),
                )
            })
        }));
    p.side_panel()
        .test_id("objects-pane")
        .child(header.child(add))
        .child(field)
        .child(tree_input::tree(state, p, t, search))
}

pub(super) fn properties(state: Model, p: Palette, t: &'static I18n) -> View {
    let selection = computed(move || {
        state.with(|s| {
            let tab = s.active();
            let object = tab.selected.first().and_then(|&i| {
                tab.level
                    .as_ref()?
                    .objects
                    .get(i)
                    .map(|o| (i, o.as_prefab().is_some()))
            });
            (s.active_tab, object)
        })
    });
    p.side_panel()
        .test_id("properties-pane")
        .overflow_hidden()
        .child(heading(
            state,
            p,
            Lucide::SlidersHorizontal,
            t.get("panel_properties"),
            t.get("aria_close_properties"),
        ))
        .child(scroll().flex_1().p(px(14.)).child(dynamic(move || {
            let Some((index, is_prefab)) = selection.get().1 else {
                return view()
                    .items_center()
                    .gap(px(14.))
                    .py(px(32.))
                    .px(px(14.))
                    .child(
                        view()
                            .w(px(56.))
                            .h(px(56.))
                            .rounded(px(20.))
                            .items_center()
                            .justify_center()
                            .bg(rgb(p.tertiary))
                            .child(glyph(Lucide::MousePointer2, p.on_tertiary, 26.)),
                    )
                    .child(label(t.get("panel_select_hint"), p.muted, 14.).text_center());
            };
            inspector::form(state, index, is_prefab, p, t)
        })))
}

fn dismiss(state: Model) {
    state.update(|s| {
        match s.modal {
            Some(Modal::Logs) => {
                s.modal = Some(Modal::Settings);
                return;
            }
            Some(Modal::Unity3d) => s.unity_bundle = None,
            Some(Modal::DeleteConfirm) => s.cancel_delete(),
            Some(Modal::CloseConfirm) => s.pending_close = None,
            Some(Modal::LevelWarnings) => s.pending_preview_state = None,
            _ => {}
        }
        s.modal = None;
    });
}

pub(super) fn modal(state: Model, language: Memo<Language>) -> impl IntoElement {
    let kind = computed(move || state.with(|s| s.modal));
    let owner = use_context::<Owner>().expect("workspace task owner");
    effect(move || {
        if kind.get() != Some(Modal::CloseConfirm) {
            return;
        }
        let Some((index, name)) = state.with_untracked(|s| {
            let i = s.pending_close?;
            Some((i, s.tabs.get(i)?.title()))
        }) else {
            return;
        };
        let t = state.with_untracked(EditorState::t);
        let answer = nsh_base::alert_dialog()
            .title(t.get("close_unsaved_title"))
            .description(t.format("close_unsaved_description", &[("name", name)]))
            .cancel("cancel", t.get("btn_cancel"))
            .destructive("discard", t.get("close_discard"))
            .show();
        owner.run(|| {
            drop(spawn(async move {
                let result = answer.await;
                state.update(|s| {
                    if s.modal != Some(Modal::CloseConfirm) || s.pending_close != Some(index) {
                        return;
                    }
                    if result
                        .as_ref()
                        .is_ok_and(|r| r.action.as_deref() == Some("discard"))
                    {
                        s.confirm_close_tab();
                    } else {
                        s.pending_close = None;
                        s.modal = None;
                        if let Err(e) = result {
                            s.active_mut().status = e.to_string();
                        }
                    }
                });
            }))
        });
    });
    let open = computed(move || kind.get().is_some_and(|m| m != Modal::CloseConfirm));
    let compact = computed(move || window().width.0 <= 600.);
    dynamic(move || {
        if !open.get() {
            return None;
        }
        let name = move || {
            SharedString::from(
                kind.get()
                    .map(|m| language.get().i18n().get(heading_key(m)))
                    .unwrap_or_default(),
            )
        };
        let content = dynamic(move || {
            let m = kind.get().filter(|m| *m != Modal::CloseConfirm)?;
            let p = Palette::new(dark());
            let t = language.get().i18n();
            let mut body = view().gap(px(10.));
            match m {
                Modal::Settings => body = preferences::settings(state, p, t),
                Modal::Shortcuts => body = preferences::shortcuts(p, t),
                Modal::Logs => body = logs::panel(state, p, t, owner),
                Modal::CloseConfirm => unreachable!(),
                Modal::DeleteConfirm => {
                    let mut names = view().gap(px(3.));
                    for name in state.with_untracked(|s| {
                        s.pending_delete
                            .iter()
                            .filter_map(|i| {
                                Some(
                                    s.active()
                                        .level
                                        .as_ref()?
                                        .objects
                                        .get(*i)?
                                        .name()
                                        .to_owned(),
                                )
                            })
                            .collect::<Vec<_>>()
                    }) {
                        names = names.child(title(name, p.ink, 14.).py(px(4.)));
                    }
                    body = body
                        .child(label(t.get("delete_objects_description"), p.muted, 15.))
                        .child(scroll().max_h(px(140.)).child(names))
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(6.))
                                .child(pill(p, t.get("btn_cancel"), move || dismiss(state)))
                                .child(command(
                                    Lucide::Trash,
                                    t.get("menu_delete"),
                                    (p.error, p.on_error),
                                    40.,
                                    move || state.update(EditorState::confirm_delete),
                                )),
                        );
                }
                Modal::LevelWarnings => {
                    for w in state.with_untracked(EditorState::current_level_warnings) {
                        body = body.child(label(t.get(w.message_key()), p.ink, 13.));
                    }
                    body = body.child(pill(p, t.get("btn_i_understand_the_risks"), move || {
                        state.update(EditorState::confirm_level_warnings)
                    }));
                }
                Modal::AddObject => body = add_object::form(state, p, t),
                Modal::Unity3d => body = unity::entries(state, p, t, owner),
            }
            Some(panel(state, p, t, m, t.get(heading_key(m)), body))
        });
        let scrim = move || Palette::new(dark()).scrim();
        Some(if compact.get() {
            nsh_base::sheet()
                .side(Placement::Bottom)
                .default_open(true)
                .accessibility_label(name)
                .backdrop_style(move |s| s.bg(scrim))
                .on_open_change(move |event: &nsh_base::SheetEvent| {
                    if matches!(event, nsh_base::SheetEvent::OpenChange(false, _)) {
                        dismiss(state);
                    }
                })
                .child(content)
                .into_element()
        } else {
            nsh_base::dialog()
                .animation(if reduce_motion() {
                    ModalAnimation::None
                } else {
                    ModalAnimation::Fade
                })
                .label(name)
                .on_cancel(move || dismiss(state))
                .child(
                    view()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(
                            view()
                                .absolute()
                                .inset_0()
                                .bg(scrim)
                                .on_press(move || dismiss(state)),
                        )
                        .child(content),
                )
                .into_element()
        })
    })
}

fn heading_key(m: Modal) -> &'static str {
    match m {
        Modal::Settings => "settings_title",
        Modal::Logs => "settings_logs",
        Modal::Unity3d => "label_unity3d_entries",
        Modal::AddObject => "win_add_object",
        Modal::CloseConfirm => "close_unsaved_title",
        Modal::DeleteConfirm => "win_confirm_delete",
        Modal::LevelWarnings => "win_level_warning",
        Modal::Shortcuts => "win_shortcuts",
    }
}

fn panel(
    state: Model,
    p: Palette,
    t: &'static I18n,
    kind: Modal,
    name: String,
    body: View,
) -> View {
    let size = window();
    let mobile = size.width.0 <= 600.;
    let cap = (size.height.0 - if mobile { 12. } else { 48. }).max(120.);
    let inset = if mobile { 18. } else { 24. };
    let width = match kind {
        Modal::Logs => 840.,
        Modal::Unity3d => 620.,
        Modal::DeleteConfirm | Modal::LevelWarnings => 448.,
        _ => 512.,
    };
    let icon = match kind {
        Modal::Settings => Lucide::Settings,
        Modal::Shortcuts => Lucide::Keyboard,
        Modal::Logs => Lucide::ScrollText,
        Modal::AddObject => Lucide::Plus,
        Modal::Unity3d => Lucide::FolderOpen,
        Modal::DeleteConfirm => Lucide::Trash,
        _ => Lucide::Info,
    };
    let close = icon_button(
        p,
        Lucide::X,
        t.get("common_close"),
        40.,
        false,
        true,
        move || dismiss(state),
    )
    .test_id("close-preferences");
    p.panel(28.)
        .rounded_b(px(if mobile { 0. } else { 28. }))
        .w(px(if mobile {
            size.width.0
        } else {
            size.width.0.min(width)
        }))
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .h(px(78.))
                .items_center()
                .gap(px(12.))
                .px(px(inset))
                .child(
                    view()
                        .w(px(42.))
                        .h(px(42.))
                        .rounded(px(16.))
                        .bg(rgb(p.tertiary))
                        .items_center()
                        .justify_center()
                        .child(glyph(icon, p.on_tertiary, 22.)),
                )
                .child(
                    title(name, p.ink, if mobile { 20. } else { 23. })
                        .flex_1()
                        .truncate(),
                )
                .child(close),
        )
        .child(
            scroll()
                .max_h(px(cap - 78.))
                .child(body.px(px(inset)).pb(px(24.))),
        )
}
