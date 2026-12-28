use super::*;

pub(super) fn entries(state: Model, p: Palette, t: &'static I18n, owner: Owner) -> View {
    let Some((name, count, extract)) = state.with_untracked(|s| {
        let doc = s.unity_bundle.as_ref()?;
        Some((
            doc.name.clone(),
            doc.entries.len(),
            doc.mode == UnityBundleMode::ExtractLevels,
        ))
    }) else {
        return view();
    };
    let selected =
        computed(move || state.with(|s| s.unity_bundle.as_ref().map_or(0, |d| d.selected.len())));
    let mut column = view()
        .gap(px(12.))
        .child(title(name, p.ink, 16.).truncate());
    if extract {
        let select = move |all| {
            state.update(|s| {
                if let Some(d) = &mut s.unity_bundle {
                    d.selected.clear();
                    if all {
                        d.selected.extend(0..count);
                    }
                }
            })
        };
        column = column.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .child(pill(p, t.get("btn_select_all"), move || select(true)))
                .child(pill(p, t.get("btn_clear_all"), move || select(false)))
                .child(view().flex_1())
                .child(dynamic(move || {
                    title(format!("{} / {count}", selected.get()), p.accent, 14.)
                })),
        );
    }
    let height = (window().height.0 * 0.45)
        .clamp(138., 414.)
        .min(count as f32 * 46.);
    let rows = nsh_core::element::list(count, move |at| {
        dynamic(move || row(state, at.index(), extract, p))
    })
    .estimated_item_size(px(46.))
    .h(px(height))
    .w_full();
    let choices = if extract {
        rows.into_element()
    } else {
        nsh_base::radio_group()
            .accessibility_label(t.get("label_unity3d_entries"))
            .child(rows)
            .into_element()
    };
    let (icon, key) = if extract {
        (Lucide::FolderOpen, "unity_extract_selected")
    } else {
        (Lucide::Download, "unity_replace_export")
    };
    column.child(choices).child(
        view().items_end().child(
            command(icon, t.get(key), (p.accent, p.on_accent), 44., move || {
                owner.run(|| {
                    if extract {
                        files::extract_unity_levels(state)
                    } else {
                        files::replace_unity_level(state)
                    }
                })
            })
            .disabled(move || selected.get() == 0)
            .opacity(move || if selected.get() == 0 { 0.38 } else { 1.0_f32 }),
        ),
    )
}

fn row(state: Model, i: usize, extract: bool, p: Palette) -> AnyElement {
    let name = state.with_untracked(|s| {
        s.unity_bundle
            .as_ref()
            .and_then(|d| d.entries.get(i))
            .map(|e| e.display_name.clone())
            .unwrap_or_default()
    });
    let selected = move || {
        state.with(|s| {
            s.unity_bundle
                .as_ref()
                .is_some_and(|d| d.selected.contains(&i))
        })
    };
    let content = view()
        .w_full()
        .h(px(46.))
        .flex_row()
        .items_center()
        .rounded(px(12.))
        .px(px(12.))
        .gap(px(12.))
        .cursor(Cursor::Pointer)
        .bg(move || if selected() { rgb(p.active) } else { rgba(0) })
        .hover(|s| s.bg(rgb(p.control)))
        .child(dynamic(move || {
            if extract {
                check_mark(p, selected())
            } else {
                let mut dot = view()
                    .w(px(20.))
                    .h(px(20.))
                    .rounded(px(10.))
                    .border_2()
                    .border_color(rgb(if selected() { p.accent } else { p.muted }))
                    .items_center()
                    .justify_center();
                if selected() {
                    dot = dot.child(
                        view()
                            .w(px(10.))
                            .h(px(10.))
                            .rounded(px(5.))
                            .bg(rgb(p.accent)),
                    );
                }
                dot
            }
        }))
        .child(label(name.clone(), p.ink, 14.).flex_1().truncate());
    let update = move |checked: &bool| {
        state.update(|s| {
            let Some(doc) = &mut s.unity_bundle else {
                return;
            };
            if !extract {
                doc.selected.clear();
                doc.selected.insert(i);
            } else if *checked {
                doc.selected.insert(i);
            } else {
                doc.selected.remove(&i);
            }
        })
    };
    if extract {
        nsh_base::checkbox()
            .accessibility_label(name)
            .checked(selected)
            .on_change(update)
            .child(content)
            .into_element()
    } else {
        nsh_base::radio()
            .accessibility_label(name)
            .checked(selected)
            .on_change(update)
            .child(content)
            .into_element()
    }
}
