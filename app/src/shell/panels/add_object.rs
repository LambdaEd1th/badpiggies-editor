use super::*;
use badpiggies_editor_core::domain::level::refs::is_known_prefab_name;
use badpiggies_editor_core::domain::types::DataType;

pub(super) fn form(state: Model, p: Palette, t: &'static I18n) -> View {
    let options = state.with_untracked(EditorState::add_object_prefab_options);
    let empty = options.is_empty();
    let names = std::rc::Rc::new(
        options
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>(),
    );
    let choices = names
        .iter()
        .map(|(i, n)| nsh_base::SelectItem::new(i.to_string(), format!("#{i}  {n}")))
        .collect::<Vec<_>>();
    let index = move || state.with(|s| s.add_object.prefab_index);
    let mut form = view()
        .gap(px(14.))
        .child(fields::text_field(
            p,
            t.get("add_name"),
            move || state.with(|s| s.add_object.name.clone()),
            move |v| state.update(|s| s.set_add_object_name(v.into())),
        ))
        .child(
            fields::dropdown(t.get("add_search"))
                .searchable(true)
                .search_placeholder(t.get("add_search_hint"))
                .search_accessibility_label(t.get("add_search"))
                .search_test_id("prefab-search")
                .search_style(move |s| {
                    s.bg(rgb(p.control))
                        .h(px(44.))
                        .px(px(14.))
                        .text_size(px(15.))
                        .text_color(rgb(p.ink))
                })
                .empty(label(t.get("add_search_no_matches"), p.muted, 14.).p(px(14.)))
                .items(choices)
                .disabled(empty)
                .value(move || {
                    nsh_base::SelectValue::from(index().map(|i| SharedString::from(i.to_string())))
                })
                .popup_style(move |s| {
                    s.bg(rgb(p.surface))
                        .rounded(px(18.))
                        .max_h(px(320.))
                        .p(px(8.))
                })
                .item_style(move |s| {
                    s.p(px(10.))
                        .rounded(px(12.))
                        .text_color(rgb(p.ink))
                        .text_size(px(14.))
                })
                .trigger(
                    view()
                        .rounded(px(14.))
                        .bg(rgb(p.control))
                        .h(px(48.))
                        .px(px(14.))
                        .flex_row()
                        .items_center()
                        .gap(px(10.))
                        .child(glyph(Lucide::Search, p.muted, 18.))
                        .child(dynamic(move || {
                            label(
                                index()
                                    .and_then(|i| names.get(&i).map(|n| format!("#{i}  {n}")))
                                    .unwrap_or_else(|| t.get("add_prefab_select_placeholder")),
                                p.ink,
                                14.,
                            )
                            .flex_1()
                            .truncate()
                        }))
                        .child(glyph(Lucide::ChevronDown, p.muted, 18.)),
                )
                .on_change(move |v: &Option<SharedString>| {
                    if let Some(i) = v.as_ref().and_then(|v| v.parse().ok()) {
                        state.update(|s| s.select_add_object_prefab(i));
                    }
                }),
        )
        .child(dynamic(move || {
            state.with(|s| {
                if empty {
                    Some(label(t.get("add_prefab_catalog_missing"), p.muted, 13.))
                } else if s.add_object.data_type != DataType::Terrain
                    && s.add_object.prefab_index.is_none()
                {
                    if is_known_prefab_name(s.add_object.name.trim()) {
                        Some(label(t.get("status_add_prefab_invalid"), p.error, 13.))
                    } else {
                        Some(label(t.get("add_prefab_required"), p.muted, 13.))
                    }
                } else {
                    None
                }
            })
        }))
        .child(fields::select(
            p,
            t,
            t.get("add_data_type"),
            &[
                ("none", "add_data_type_none"),
                ("terrain", "add_data_type_terrain"),
                ("overrides", "add_data_type_prefab_overrides"),
            ],
            move || {
                state.with(|s| match s.add_object.data_type {
                    DataType::Terrain => "terrain",
                    DataType::PrefabOverrides => "overrides",
                    _ => "none",
                })
            },
            move |value| {
                state.update(|s| {
                    s.set_add_object_data_type(match value {
                        "terrain" => DataType::Terrain,
                        "overrides" => DataType::PrefabOverrides,
                        _ => DataType::None,
                    })
                })
            },
        ));
    for (field, key) in [
        (0, "prop_position"),
        (1, "prop_rotation"),
        (2, "prop_scale"),
    ] {
        form = form.child(fields::vector(
            p,
            t.get(key),
            move |axis| {
                state.with(|s| {
                    let v = match field {
                        0 => s.add_object.position,
                        1 => s.add_object.rotation,
                        _ => s.add_object.scale,
                    };
                    [v.x, v.y, v.z][axis]
                })
            },
            move |axis, value| {
                state.update(|s| {
                    let v = match field {
                        0 => &mut s.add_object.position,
                        1 => &mut s.add_object.rotation,
                        _ => &mut s.add_object.scale,
                    };
                    match axis {
                        0 => v.x = value,
                        1 => v.y = value,
                        _ => v.z = value,
                    }
                })
            },
        ));
    }
    let terrain = computed(move || state.with(|s| s.add_object.data_type == DataType::Terrain));
    let enabled = computed(move || state.with(EditorState::can_add_prefab));
    form.child(dynamic(move || {
        terrain.get().then(|| {
            fields::switch(
                p,
                t.get("prop_collider"),
                move || state.with(|s| s.add_object.terrain_has_collider),
                move |v| state.update(|s| s.set_add_object_terrain_has_collider(v)),
            )
        })
    }))
    .child(
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(8.))
            .justify_end()
            .child(command(
                Lucide::FolderPlus,
                t.get("btn_add_group"),
                (p.control, p.ink),
                42.,
                move || state.update(EditorState::add_parent),
            ))
            .child(command(
                Lucide::Mountain,
                t.get("btn_add_terrain"),
                (p.secondary, p.on_secondary),
                42.,
                move || state.update(EditorState::add_terrain),
            ))
            .child(
                command(
                    Lucide::Box,
                    t.get("btn_add_prefab"),
                    (p.accent, p.on_accent),
                    42.,
                    move || state.update(EditorState::add_prefab),
                )
                .disabled(move || !enabled.get())
                .opacity(move || if enabled.get() { 1. } else { 0.38_f32 }),
            ),
    )
}
