use super::*;

pub(super) fn heading(
    state: Model,
    p: Palette,
    t: &'static I18n,
    owner: Owner,
    mobile: bool,
    search_open: Signal<bool>,
) -> View {
    let searchable = computed(move || {
        state.with(|s| {
            s.active()
                .save
                .as_ref()
                .is_some_and(|d| matches!(d.view, SaveViewMode::Xml | SaveViewMode::Split))
        })
    });
    let name = t.get("save_export_encrypted");
    let run = move || owner.run(|| files::export_save(state));
    let export = if mobile {
        icon_button(p, Lucide::Download, name, 44., true, true, run)
    } else {
        command(Lucide::Download, name, (p.accent, p.on_accent), 44., run)
    };
    let mut row = view()
        .flex_row()
        .items_center()
        .gap(px(12.))
        .flex_shrink_0();
    if !mobile {
        row = row
            .child(
                view()
                    .w(px(46.))
                    .h(px(46.))
                    .rounded(px(16.))
                    .items_center()
                    .justify_center()
                    .bg(rgb(p.tertiary))
                    .child(glyph(Lucide::FileText, p.on_tertiary, 24.)),
            )
            .child(dynamic(move || {
                title(state.with(|s| s.active().file_name.clone()), p.ink, 20.)
                    .min_w(px(0.))
                    .number_of_lines(1u32)
                    .text_overflow(EllipsizeMode::Middle)
            }));
    }
    row.child(dynamic(move || {
        let count = state.with(|s| s.active().save.as_ref().map_or(0, SaveDocument::len));
        label(
            t.format("save_entry_count", &[("count", count.to_string())]),
            p.muted,
            14.,
        )
        .truncate()
    }))
    .child(view().flex_1())
    .child(dynamic(move || {
        searchable.get().then(|| {
            icon_button(
                p,
                Lucide::FileSearch,
                t.get("text_find_document"),
                44.,
                search_open.get(),
                true,
                move || search_open.update(|open| *open = !*open),
            )
        })
    }))
    .child(export.test_id("export-save"))
}

pub(super) fn toolbar(
    state: Model,
    p: Palette,
    t: &'static I18n,
    mobile: bool,
) -> impl IntoElement {
    let mode = computed(move || state.with(|s| s.active().save.as_ref().map(|d| d.view)));
    let preview = computed(move || {
        state.with(|s| {
            s.active()
                .save
                .as_ref()
                .and_then(|d| d.data.as_ref())
                .is_some_and(|data| Kind::of(data) == Kind::Contraption)
        })
    });
    let tabs = dynamic(move || {
        let mut tabs = nsh_base::tabs()
            .accessibility_label(t.get("menu_view"))
            .flex_row()
            .h(px(44.))
            .gap(px(3.))
            .indicator_style(move |s| {
                s.top(px(0.))
                    .bottom(px(0.))
                    .rounded(px(22.))
                    .bg(rgb(p.active))
            });
        for (v, key, icon) in [
            (SaveViewMode::Table, "save_view_table", Lucide::Table),
            (SaveViewMode::Xml, "save_viewer_raw_xml", Lucide::Code),
            (SaveViewMode::Split, "save_view_split", Lucide::Columns2),
            (SaveViewMode::Preview, "save_view_preview", Lucide::Eye),
        ] {
            if v == SaveViewMode::Preview && !preview.get() {
                continue;
            }
            let name = t.get(key);
            let selected = move || mode.get() == Some(v);
            let mut tab = nsh_base::tab()
                .accessibility_label(name.clone())
                .selected(selected)
                .cursor(Cursor::Pointer)
                .rounded(px(22.))
                .items_center()
                .justify_center()
                .flex_row()
                .gap(px(7.))
                .h_full()
                .px(px(if mobile { 6. } else { 15. }))
                .focus_visible(|s| s.ring(px(2.)).ring_color(rgb(p.accent)))
                .hover(|s| s.bg(p.subtle_border()))
                .on_press(move || {
                    state.update(|s| {
                        if let Some(d) = &mut s.active_mut().save {
                            d.view = v;
                        }
                    })
                })
                .child(dynamic(move || {
                    glyph(icon, if selected() { p.on_active } else { p.muted }, 18.)
                }));
            if !mobile || window().width.0 >= 560. {
                tab = tab.child(dynamic(move || {
                    title(
                        name.clone(),
                        if selected() { p.on_active } else { p.muted },
                        14.,
                    )
                }));
            } else {
                tab = tab.child(view().absolute().inset_0().tooltip(p.tooltip(name)));
            }
            tabs = tabs.child(if mobile { tab.flex_1() } else { tab });
        }
        if mobile { tabs.w_full() } else { tabs }
    });
    let actions = dynamic(move || {
        if !matches!(mode.get(), Some(SaveViewMode::Table | SaveViewMode::Split)) {
            return None;
        }
        let field = view()
            .flex_1()
            .min_w(px(0.))
            .max_w(px(if mobile { 900. } else { 340. }))
            .flex_row()
            .gap(px(9.))
            .items_center()
            .h(px(42.))
            .px(px(14.))
            .rounded(px(21.))
            .bg(rgb(p.control))
            .child(glyph(Lucide::Search, p.muted, 18.))
            .child(
                nsh_base::input()
                    .label(t.get("save_filter_entries"))
                    .placeholder(t.get("save_filter_entries"))
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .text_color(rgb(p.ink))
                    .text_size(px(14.))
                    .value(move || {
                        state.with(|s| {
                            s.active()
                                .save
                                .as_ref()
                                .map(|d| d.filter.clone())
                                .unwrap_or_default()
                        })
                    })
                    .on_change(move |v: &str| {
                        state.update(|s| {
                            if let Some(d) = &mut s.active_mut().save {
                                d.set_filter(v.into());
                            }
                        })
                    }),
            );
        let mut bar = nsh_base::toolbar()
            .flex_1()
            .items_center()
            .gap(px(4.))
            .min_h(px(44.))
            .child(field);
        for (key, icon, run) in [
            (
                "btn_add",
                Lucide::Plus,
                EditorState::add_save_row as fn(&mut EditorState),
            ),
            (
                "menu_duplicate",
                Lucide::CopyPlus,
                EditorState::duplicate_selected_save,
            ),
            (
                "menu_delete",
                Lucide::Trash,
                EditorState::delete_selected_save,
            ),
        ] {
            let enabled = computed(move || {
                state.with(|s| {
                    s.active().save.as_ref().is_some_and(|d| {
                        d.data.is_some() && (key == "btn_add" || !d.selected.is_empty())
                    })
                })
            });
            bar = bar.child(
                icon_button(
                    p,
                    icon,
                    t.get(key),
                    40.,
                    key == "btn_add",
                    true,
                    move || state.update(run),
                )
                .disabled(move || !enabled.get())
                .opacity(move || if enabled.get() { 1. } else { 0.38_f32 }),
            );
        }
        Some(bar)
    });
    let row = view()
        .gap(px(10.))
        .flex_shrink_0()
        .child(tabs)
        .child(actions);
    if mobile {
        row
    } else {
        row.flex_row().items_center()
    }
}
