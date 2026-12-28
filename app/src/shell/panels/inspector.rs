use super::*;
mod terrain;
use crate::editor_state::properties::*;
use badpiggies_editor_core::{
    data::goal_animation::{GoalAnimationState, parse_goal_animation_state},
    domain::{
        level::refs::{get_prefab_override, has_prefab_catalog, level_key_from_filename},
        prefab_override::{OverrideNode, parse_override_text},
        terrain_gen::{extract_curve_nodes, is_closed_loop},
        types::{DataType, PrefabInstance, TerrainData, Vec3},
    },
};

fn object(s: &EditorState, i: usize) -> Option<&LevelObject> {
    s.active().level.as_ref()?.objects.get(i)
}

fn prefab(s: &EditorState, i: usize) -> Option<&PrefabInstance> {
    object(s, i)?.as_prefab()
}

fn terrain_value<R: Default>(state: Model, i: usize, get: impl FnOnce(&TerrainData) -> R) -> R {
    state.with(|s| {
        prefab(s, i)
            .and_then(|o| o.terrain_data.as_deref())
            .map(get)
            .unwrap_or_default()
    })
}

pub(super) fn form(state: Model, i: usize, is_prefab: bool, p: Palette, t: &'static I18n) -> View {
    let mut content = view().gap(px(11.)).child(fields::text_field(
        p,
        t.get("prop_name"),
        move || {
            state.with(|s| {
                object(s, i)
                    .map(|o| o.name().to_owned())
                    .unwrap_or_default()
            })
        },
        move |v| {
            state.update(|s| {
                s.mutate_level(|l| match l.objects.get_mut(i) {
                    Some(LevelObject::Parent(o)) => o.name = v.into(),
                    Some(LevelObject::Prefab(o)) => o.name = v.into(),
                    None => {}
                })
            })
        },
    ));
    if is_prefab {
        let title = t.get("prop_prefab_index");
        content = content.child(fields::row(
            p,
            title.clone(),
            fields::number(
                p,
                title,
                1.,
                move || state.with(|s| prefab(s, i).map_or(0., |o| o.prefab_index as f32)),
                move |v| {
                    if v.fract() == 0. && (i16::MIN as f32..=i16::MAX as f32).contains(&v) {
                        state.update(|s| {
                            s.mutate_level(|l| {
                                if let Some(LevelObject::Prefab(o)) = l.objects.get_mut(i) {
                                    o.prefab_index = v as i16;
                                }
                            })
                        });
                    }
                },
            ),
        ));
        content = content.child(dynamic(move || {
            state.with(|s| {
                let instance = prefab(s, i)?;
                let key = level_key_from_filename(&s.active().file_name);
                match get_prefab_override(&key, instance.prefab_index) {
                    Some(name) if name != instance.name => Some(label(
                        t.format("prop_resolved_prefab", &[("name", name.into())]),
                        p.muted,
                        13.,
                    )),
                    None if has_prefab_catalog(&key) => {
                        Some(label(t.get("prop_invalid_prefab_index"), p.error, 13.))
                    }
                    _ => None,
                }
            })
        }));
    }
    for key in ["prop_position", "prop_rotation", "prop_scale"] {
        if !is_prefab && key != "prop_position" {
            continue;
        }
        content = content.child(fields::vector(
            p,
            t.get(key),
            move |axis| {
                state.with(|s| {
                    let Some(o) = object(s, i) else { return 0. };
                    let Vec3 { x, y, z } = match key {
                        "prop_position" => o.position(),
                        "prop_rotation" => o.as_prefab().map(|o| o.rotation).unwrap_or_default(),
                        _ => o.as_prefab().map(|o| o.scale).unwrap_or_default(),
                    };
                    [x, y, z][axis]
                })
            },
            move |axis, v| {
                state.update(|s| {
                    s.mutate_level(|l| {
                        let vector = match l.objects.get_mut(i) {
                            Some(LevelObject::Parent(o)) if key == "prop_position" => {
                                &mut o.position
                            }
                            Some(LevelObject::Prefab(o)) => match key {
                                "prop_position" => &mut o.position,
                                "prop_rotation" => &mut o.rotation,
                                _ => &mut o.scale,
                            },
                            _ => return,
                        };
                        match axis {
                            0 => vector.x = v,
                            1 => vector.y = v,
                            _ => vector.z = v,
                        }
                    })
                })
            },
        ));
    }
    if is_prefab {
        content = content.child(fields::select(
            p,
            t,
            t.get("prop_data_type"),
            &[
                ("none", "add_data_type_none"),
                ("terrain", "add_data_type_terrain"),
                ("overrides", "add_data_type_prefab_overrides"),
            ],
            move || {
                state.with(|s| match prefab(s, i).map(|o| o.data_type) {
                    Some(DataType::Terrain) => "terrain",
                    Some(DataType::PrefabOverrides) => "overrides",
                    _ => "none",
                })
            },
            move |v| state.update(|s| s.update_data_type(i, v)),
        ));
    }
    content.child(details(state, i, p, t))
}

pub(super) fn details(state: Model, i: usize, p: Palette, t: &'static I18n) -> impl IntoElement {
    let shape = computed(move || {
        state.with(|s| {
            prefab(s, i).map(|o| {
                (
                    o.name.to_ascii_lowercase().starts_with("goalarea"),
                    o.terrain_data.as_ref().map(|d| d.curve_textures.len()),
                    o.override_data.is_some(),
                )
            })
        })
    });
    dynamic(move || {
        let mut section = view().gap(px(8.));
        let Some((goal, curves, overrides)) = shape.get() else {
            return section.child(dynamic(move || {
                state.with(|s| {
                    object(s, i)?.as_parent().map(|o| {
                        label(
                            t.format(
                                "prop_group_children",
                                &[("count", o.children.len().to_string())],
                            ),
                            p.muted,
                            12.,
                        )
                    })
                })
            }));
        };
        if goal {
            section = section.child(fields::select(
                p,
                t,
                t.get("prop_goal_animation"),
                &[
                    ("idle", "prop_goal_animation_idle"),
                    ("vanishing", "prop_goal_animation_vanishing"),
                ],
                move || {
                    state.with(|s| {
                        if parse_goal_animation_state(
                            prefab(s, i)
                                .and_then(|o| o.override_data.as_ref())
                                .map(|d| d.raw_text.as_str()),
                        ) == GoalAnimationState::Vanishing
                        {
                            "vanishing"
                        } else {
                            "idle"
                        }
                    })
                },
                move |v| state.update(|s| update_goal_animation(s, i, v)),
            ));
        }
        if let Some(count) = curves {
            section = section.child(terrain::section(state, i, count, p, t));
        }
        if overrides {
            section = section.child(override_section(state, i, p, t));
        }
        section
    })
}

fn node_at<'a>(nodes: &'a [OverrideNode], path: &[usize]) -> Option<&'a OverrideNode> {
    let (first, rest) = path.split_first()?;
    let mut node = nodes.get(*first)?;
    for index in rest {
        node = node.children.get(*index)?;
    }
    Some(node)
}

fn override_section(state: Model, i: usize, p: Palette, t: &'static I18n) -> View {
    let raw = computed(move || {
        state.with(|s| {
            prefab(s, i)
                .and_then(|o| o.override_data.as_ref())
                .map(|d| d.raw_text.clone())
                .unwrap_or_default()
        })
    });
    let nodes = computed(move || raw.with(|text| parse_override_text(text)));
    let roots = computed(move || nodes.with(Vec::len));
    let open = signal(vec![SharedString::from("tree")]);
    let item = move |key: &'static str, name: String, icon: Icon, content: View| {
        nsh_base::accordion_item()
            .value(key)
            .child(
                nsh_base::accordion_header().child(
                    nsh_base::accordion_trigger()
                        .accessibility_label(name.clone())
                        .min_h(px(44.))
                        .px(px(8.))
                        .rounded(px(12.))
                        .flex_row()
                        .gap(px(8.))
                        .items_center()
                        .hover(|s| s.bg(rgb(p.control)))
                        .child(glyph(icon, p.accent, 18.))
                        .child(title(name.clone(), p.ink, 14.).flex_1())
                        .child(dynamic(move || {
                            let expanded = open.with(|keys| keys.iter().any(|v| v == key));
                            glyph(
                                if expanded {
                                    Lucide::ChevronUp
                                } else {
                                    Lucide::ChevronDown
                                },
                                p.muted,
                                18.,
                            )
                        })),
                ),
            )
            .child(
                nsh_base::accordion_panel()
                    .accessibility_label(name)
                    .reveal(true)
                    .child(content.pb(px(10.))),
            )
    };
    let tree = view()
        .gap(px(8.))
        .child(dynamic(move || {
            let mut list = view().gap(px(6.));
            for j in 0..roots.get() {
                list = list.child(override_row(state, i, nodes, vec![j], p, t));
            }
            list
        }))
        .child(command(
            Lucide::Plus,
            t.get("override_add_root"),
            (p.active, p.on_active),
            40.,
            move || state.update(|s| add_override_root(s, i)),
        ));
    let source = view().rounded(px(12.)).overflow_hidden().child(
        nsh_base::editor()
            .language(crate::shell::override_syntax::LANGUAGE.name())
            .soft_wrap(true)
            .h(px(208.))
            .accessibility_label(t.get("override_raw_text"))
            .bg(rgb(p.stage))
            .text_color(rgb(p.ink))
            .font_size(px(14.))
            .line_height(px(21.))
            .auto_close(false)
            .value(move || SharedString::from(raw.get()))
            .on_change(move |v: &SharedString| {
                if !raw.with_untracked(|old| old == v.as_str()) {
                    state.update(|s| update_override_raw(s, i, v.to_string()));
                }
            }),
    );
    view()
        .mt(px(8.))
        .pt(px(14.))
        .border_t_1()
        .border_color(p.subtle_border())
        .gap(px(8.))
        .child(title(t.get("override_title"), p.ink, 16.))
        .child(
            nsh_base::accordion()
                .multiple(true)
                .value(move || open.get())
                .on_change(move |next: &Vec<SharedString>| open.set(next.clone()))
                .child(item(
                    "tree",
                    t.get("override_visual_tree"),
                    Lucide::ListTree,
                    tree,
                ))
                .child(item(
                    "raw",
                    t.get("override_raw_text"),
                    Lucide::Code,
                    source,
                )),
        )
}

fn override_row(
    state: Model,
    i: usize,
    nodes: Memo<Vec<OverrideNode>>,
    path: Vec<usize>,
    p: Palette,
    t: &'static I18n,
) -> View {
    let open = signal(path.len() < 3);
    let path = std::rc::Rc::new(path);
    let address = path.clone();
    let node = computed(move || nodes.with(|ns| node_at(ns, &address).cloned()));
    let header = computed(move || {
        node.with(|n| {
            n.as_ref()
                .map(|v| (v.node_type.clone(), v.value.is_some()))
                .unwrap_or_default()
        })
    });
    let count = computed(move || node.with(|n| n.as_ref().map_or(0, |v| v.children.len())));
    let children = path.clone();
    let add = path.clone();
    view()
        .pl(px(4.))
        .gap(px(3.))
        .child(dynamic(move || {
            let (kind, value) = header.get();
            let name_path = path.clone();
            let delete = path.clone();
            let mut row = view()
                .flex_row()
                .items_center()
                .gap(px(3.))
                .child(
                    action(kind.clone(), move || open.update(|v| *v = !*v)).child(dynamic(
                        move || {
                            glyph(
                                if open.get() {
                                    Lucide::ChevronDown
                                } else {
                                    icons::forward_chevron()
                                },
                                p.muted,
                                12.,
                            )
                        },
                    )),
                )
                .child(label(kind, p.muted, 12.).max_w(px(58.)).truncate())
                .child(
                    nsh_base::input()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(36.))
                        .px(px(6.))
                        .rounded(px(10.))
                        .text_size(px(14.))
                        .bg(rgb(p.control))
                        .text_color(rgb(p.ink))
                        .label(t.get("override_field_name"))
                        .value(move || {
                            node.with(|n| n.as_ref().map(|v| v.name.clone()).unwrap_or_default())
                        })
                        .on_change(move |v: &str| {
                            state.update(|s| {
                                update_override_node(s, i, &name_path, Some(v.into()), None)
                            })
                        }),
                );
            if value {
                let edit = path.clone();
                row = row.child(
                    nsh_base::input()
                        .flex_1()
                        .min_w(px(0.))
                        .h(px(36.))
                        .px(px(6.))
                        .rounded(px(10.))
                        .text_size(px(14.))
                        .bg(rgb(p.control))
                        .text_color(rgb(p.ink))
                        .label(t.get("override_field_value"))
                        .value(move || {
                            node.with(|n| {
                                n.as_ref().and_then(|v| v.value.clone()).unwrap_or_default()
                            })
                        })
                        .on_change(move |v: &str| {
                            state
                                .update(|s| update_override_node(s, i, &edit, None, Some(v.into())))
                        }),
                );
            }
            row.child(icon_button(
                p,
                Lucide::X,
                t.get("override_delete_field"),
                30.,
                false,
                true,
                move || state.update(|s| delete_override_node(s, i, &delete)),
            ))
        }))
        .child(dynamic(move || {
            open.get().then(|| {
                let mut rows = view().gap(px(3.));
                for j in 0..count.get() {
                    let mut next = children.as_ref().clone();
                    next.push(j);
                    rows = rows.child(override_row(state, i, nodes, next, p, t));
                }
                let add = add.clone();
                rows.child(command(
                    Lucide::Plus,
                    t.get("override_add_child"),
                    (p.control, p.ink),
                    36.,
                    move || state.update(|s| add_override_child(s, i, &add)),
                ))
            })
        }))
}
