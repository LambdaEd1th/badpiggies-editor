use super::*;
use badpiggies_editor_core::domain::types::LevelData;
use nsh_base::{TreeEntry, TreeItem};
use std::collections::BTreeSet;

struct ObjectDrag(usize);

type Folded = Signal<BTreeSet<usize>>;

fn nodes(level: &LevelData, query: &str, t: &I18n) -> (Vec<TreeItem>, Vec<usize>) {
    let query = query.trim();
    let matches = (!query.is_empty()).then(|| {
        crate::editor_state::tree::object_tree_search_matches(
            level,
            query,
            &t.get("tree_group"),
            &t.get("add_data_type_terrain"),
            &t.get("tree_prefab"),
        )
    });
    let mut seen = BTreeSet::new();
    let mut folders = Vec::new();
    let mut roots = Vec::new();
    // Build children in postorder without recursing through the arena.
    let mut stack: Vec<_> = level.roots.iter().rev().map(|&i| (i, None)).collect();
    while let Some((i, first_child)) = stack.pop() {
        let Some(object) = level.objects.get(i) else {
            continue;
        };
        if let Some(first) = first_child {
            let children = roots.split_off(first);
            roots.push(
                TreeItem::new(i.to_string(), object.name().to_owned())
                    .children(children)
                    .expandable(true),
            );
            continue;
        }
        if !seen.insert(i) || matches.as_ref().is_some_and(|m| !m.contains(&i)) {
            continue;
        }
        if let Some(folder) = object.as_parent() {
            folders.push(i);
            stack.push((i, Some(roots.len())));
            stack.extend(folder.children.iter().rev().map(|&child| (child, None)));
        } else {
            roots.push(TreeItem::new(i.to_string(), object.name().to_owned()));
        }
    }
    (roots, folders)
}

fn menu(
    state: Model,
    p: Palette,
    t: &'static I18n,
    folded: Folded,
    target: Option<usize>,
    trigger: View,
) -> impl IntoElement {
    let mut menu = nsh_base::context_menu()
        .trigger(trigger)
        .margin(px(8.))
        .offset(px(4.))
        .popup_style(move |s| s.bg(rgb(p.surface)).p(px(6.)).rounded(px(18.)).w(px(232.)));
    let actions: &[(&str, Icon)] = if target.is_some() {
        &[
            ("menu_copy", Lucide::Copy),
            ("menu_cut", Lucide::Scissors),
            ("menu_duplicate", Lucide::CopyPlus),
            ("menu_delete", Lucide::Trash),
        ]
    } else {
        &[
            ("menu_add_object", Lucide::Plus),
            ("menu_paste", Lucide::ClipboardPaste),
            ("menu_expand_all", Lucide::ListTree),
            ("menu_collapse_all", Lucide::FoldVertical),
            ("menu_clear_selection", Lucide::X),
        ]
    };
    for &(key, icon) in actions {
        let enabled = move || {
            state.with(|s| match key {
                "menu_paste" => s.clipboard.is_some(),
                "menu_clear_selection" => s.has_selection(),
                _ => true,
            })
        };
        let color = if key == "menu_delete" { p.error } else { p.ink };
        let name = t.get(key);
        menu = menu.child(
            nsh_base::menu_item()
                .accessibility_label(name.clone())
                .disabled(move || !enabled())
                .opacity(move || if enabled() { 1. } else { 0.38_f32 })
                .flex_row()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .h(px(42.))
                .rounded(px(12.))
                .focus(move |s| s.bg(rgb(p.control)))
                .hover(move |s| s.bg(rgb(p.control)))
                .child(glyph(icon, color, 18.))
                .child(label(name, color, 14.).flex_1().truncate())
                .on_select(move || match key {
                    "menu_expand_all" => folded.set(BTreeSet::new()),
                    "menu_collapse_all" => folded.set(state.with_untracked(|s| {
                        s.active()
                            .level
                            .as_ref()
                            .map(|l| {
                                l.objects
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(i, o)| o.as_parent().map(|_| i))
                                    .collect()
                            })
                            .unwrap_or_default()
                    })),
                    _ => state.update(|s| {
                        if let Some(i) = target
                            && !s.active().selected.contains(&i)
                        {
                            s.set_selection([i]);
                        }
                        match key {
                            "menu_copy" => s.copy_selected(),
                            "menu_cut" => s.cut_selected(),
                            "menu_duplicate" => s.duplicate_selected(),
                            "menu_delete" => s.request_delete_selected(),
                            "menu_paste" => {
                                s.clear_selection();
                                s.paste();
                            }
                            "menu_clear_selection" => s.clear_selection(),
                            "menu_add_object" => s.open_add_object(None),
                            _ => {}
                        }
                    }),
                }),
        );
    }
    menu
}

fn row(
    state: Model,
    p: Palette,
    t: &'static I18n,
    folded: Folded,
    entry: &TreeEntry,
    search: Signal<String>,
) -> impl IntoElement {
    let index: usize = entry.id.parse().expect("numeric object id");
    let selected = move || state.with(|s| s.active().selected.contains(&index));
    let name = entry.label.clone();
    let folder = entry.folder;
    let terrain = state.with_untracked(|s| {
        s.active()
            .level
            .as_ref()
            .and_then(|l| l.objects.get(index))
            .and_then(|o| o.as_prefab())
            .is_some_and(|o| o.terrain_data.is_some())
    });
    let (icon, color) = if folder {
        (Lucide::Folder, p.accent)
    } else if terrain {
        (Lucide::Mountain, p.on_tertiary)
    } else {
        (Lucide::Box, p.muted)
    };
    let mut content = view()
        .test_id(&format!("tree-row-{index}"))
        .h(px(40.))
        .w_full()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .pl(px(5. + 13. * entry.depth.min(5) as f32))
        .pr(px(10.))
        .rounded(px(15.))
        .cursor(Cursor::Pointer)
        .bg(move || if selected() { rgb(p.active) } else { rgba(0) })
        .hover(|s| s.bg(rgb(p.control)))
        .can_drop(move |value: &DragValue| {
            value
                .downcast_ref::<ObjectDrag>()
                .is_some_and(|v| v.0 != index)
        })
        .on_drop(move |e: &DragEvent| {
            if let Some(ObjectDrag(from)) = e.value.downcast_ref() {
                state.update(|s| s.move_tree_object(*from, index));
            }
        });
    if folder {
        content = content.child(dynamic(move || {
            let closed = folded.with(|f| f.contains(&index)) && search.with(String::is_empty);
            icon_button(
                p,
                if closed {
                    icons::forward_chevron()
                } else {
                    Lucide::ChevronDown
                },
                t.get(if closed {
                    "tree_expand_group"
                } else {
                    "tree_collapse_group"
                }),
                26.,
                false,
                search.with(String::is_empty),
                move || {
                    folded.update(|set| {
                        if !set.remove(&index) {
                            set.insert(index);
                        }
                    })
                },
            )
        }));
    } else {
        content = content.child(view().w(px(10.)).flex_shrink_0());
    }
    let item = view()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .drag_value(DragValue::new(ObjectDrag(index)))
        .drag_preview(
            p.floating(14.)
                .px(px(12.))
                .py(px(8.))
                .child(label(name.clone(), p.ink, 14.)),
        )
        .on_press(move |e: &PressEvent| {
            state.update(|s| {
                s.select_from_tree(
                    index,
                    e.modifiers.cmd || e.modifiers.ctrl,
                    e.modifiers.shift,
                )
            })
        })
        .child(glyph(icon, color, 17.))
        .child(label(name, p.ink, 14.).flex_1().truncate())
        .child(label(index.to_string(), p.muted, 12.));
    menu(state, p, t, folded, Some(index), content.child(item))
}

pub(super) fn tree(
    state: Model,
    p: Palette,
    t: &'static I18n,
    search: Signal<String>,
) -> impl IntoElement {
    let folded = signal(BTreeSet::new());
    let scene = computed(move || state.with(EditorState::canvas_scene_identity));
    let document = computed(move || scene.get().0);
    effect(move || {
        document.get();
        folded.set(BTreeSet::new());
    });
    let tree = computed(move || {
        scene.get();
        let query = search.get();
        state.with_untracked(|s| {
            s.active()
                .level
                .as_ref()
                .map(|level| nodes(level, &query, t))
                .unwrap_or_default()
        })
    });
    let outline = nsh_base::tree()
        .accessibility_label(t.get("panel_object_list"))
        .flex_1()
        .min_h(px(0.))
        .reveal(true)
        .items(move || tree.with(|(items, _)| items.clone()))
        .expanded(move || {
            Some(tree.with(|(_, folders)| {
                let filtering = !search.with(String::is_empty);
                folded.with(|set| {
                    folders
                        .iter()
                        .filter(|id| filtering || !set.contains(*id))
                        .map(|i| SharedString::from(i.to_string()))
                        .collect::<Vec<_>>()
                })
            }))
        })
        .on_expanded_change(move |values: &Vec<SharedString>| {
            if !search.with_untracked(String::is_empty) {
                return;
            }
            let expanded: BTreeSet<usize> = values.iter().filter_map(|v| v.parse().ok()).collect();
            folded.set(tree.with_untracked(|(_, folders)| {
                folders
                    .iter()
                    .copied()
                    .filter(|id| !expanded.contains(id))
                    .collect()
            }));
        })
        .selected(move || {
            nsh_base::SelectValue::from(state.with(|s| {
                s.active()
                    .selected
                    .first()
                    .map(|i| SharedString::from(i.to_string()))
            }))
        })
        .on_selected_change(move |id: &SharedString| {
            if let Ok(i) = id.parse() {
                state.update(|s| s.select_from_tree(i, false, false));
            }
        })
        .list_style(|s| s.px(px(8.)).pb(px(10.)))
        .item_style(|s| s.h(px(42.)).justify_center().rounded(px(15.)))
        .render_item(move |item: &TreeEntry| row(state, p, t, folded, item, search).into_element())
        .empty(
            view()
                .p(px(18.))
                .items_center()
                .gap(px(12.))
                .child(glyph(Lucide::ListTree, p.muted, 28.))
                .child(dynamic(move || {
                    if search.with(String::is_empty) {
                        command(
                            Lucide::Plus,
                            t.get("menu_add_object"),
                            (p.active, p.on_active),
                            40.,
                            move || state.update(|s| s.open_add_object(None)),
                        )
                        .into_element()
                    } else {
                        label(t.get("tree_search_no_matches"), p.muted, 14.)
                            .text_center()
                            .into_element()
                    }
                })),
        );
    menu(
        state,
        p,
        t,
        folded,
        None,
        view()
            .flex_1()
            .min_h(px(0.))
            .on_press(move || state.update(EditorState::clear_selection))
            .child(outline),
    )
}
