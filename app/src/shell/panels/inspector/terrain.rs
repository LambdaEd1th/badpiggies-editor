use super::*;

fn fill_controls(state: Model, i: usize, p: Palette, t: &'static I18n) -> View {
    let color = move || {
        terrain_value(state, i, |d| {
            let [r, g, b, _] = d.fill_color.to_rgba8();
            u32::from_be_bytes([0, r, g, b])
        })
    };
    let h = fields::height();
    let title = t.get("prop_fill_color");
    let swatch = p
        .panel(14.)
        .w(px(42.))
        .h(px(h))
        .border_color(p.subtle_border())
        .bg(rgb(p.control))
        .role(AccessibilityRole::Button)
        .label(title.clone())
        .items_center()
        .justify_center()
        .child(
            view()
                .w(px(28.))
                .h(px(28.))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(p.border))
                .bg(move || rgb(color())),
        );
    let picker = nsh_base::color_picker()
        .value(move || Some(Hsla::from(rgb(color()))))
        .on_change(move |e: &nsh_base::ColorPickerEvent| {
            if let nsh_base::ColorPickerEvent::Change(_, formatted) = e
                && let Some(hex) = formatted.get(..7)
            {
                state.update(|s| update_terrain_color(s, i, hex));
            }
        })
        .gap(px(8.))
        .child(
            nsh_base::color_area()
                .accessibility_label(title.clone())
                .w(px(202.))
                .h(px(126.))
                .thumb_style(|s| {
                    s.size(px(14.))
                        .rounded(px(7.))
                        .border_2()
                        .border_color(rgb(0xffffff))
                }),
        )
        .child(
            nsh_base::color_slider()
                .color_space(nsh_base::ColorSpace::Hsb)
                .channel(nsh_base::ColorChannel::Hue)
                .accessibility_label(t.get("prop_fill_hue"))
                .h(px(20.))
                .justify_center()
                .track_style(|s| s.h(px(12.)))
                .thumb_style(|s| {
                    s.size(px(14.))
                        .rounded(px(7.))
                        .border_2()
                        .border_color(rgb(0xffffff))
                }),
        )
        .child(
            nsh_base::color_field()
                .accessibility_label(title.clone())
                .h(px(40.))
                .px(px(8.))
                .rounded(px(8.))
                .bg(rgb(p.control))
                .text_color(rgb(p.ink)),
        );
    let opacity = fields::opacity(
        p,
        t.get("prop_fill_opacity"),
        move || terrain_value(state, i, |d| d.fill_color.a),
        move |v| state.update(|s| update_terrain_alpha(s, i, v)),
    );
    fields::row(
        p,
        title,
        view()
            .flex_row()
            .gap(px(6.))
            .items_center()
            .child(
                nsh_base::popover()
                    .trigger(swatch)
                    .margin(px(8.))
                    .offset(px(4.))
                    .popup_style(move |s| {
                        s.bg(rgb(p.surface)).rounded(px(20.)).shadow_lg().p(px(16.))
                    })
                    .child(picker),
            )
            .child(opacity),
    )
}

pub(super) fn section(state: Model, i: usize, curves: usize, p: Palette, t: &'static I18n) -> View {
    let mut panel = view()
        .gap(px(9.))
        .mt(px(3.))
        .pt(px(14.))
        .border_t_1()
        .border_color(p.subtle_border())
        .child(title(t.get("prop_terrain"), p.ink, 16.).mb(px(2.)))
        .child(dynamic(move || {
            let counts = terrain_value(state, i, |d| {
                (d.fill_mesh.vertices.len(), d.curve_mesh.vertices.len())
            });
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(10.))
                .child(label(
                    t.format("prop_fill_vertices", &[("count", counts.0.to_string())]),
                    p.muted,
                    13.,
                ))
                .child(label(
                    t.format("prop_curve_vertices", &[("count", counts.1.to_string())]),
                    p.muted,
                    13.,
                ))
        }))
        .child(fields::switch(
            p,
            t.get("prop_collider"),
            move || terrain_value(state, i, |d| d.has_collider),
            move |v| state.update(|s| update_terrain_bool(s, i, "collider", v)),
        ))
        .child(fields::switch(
            p,
            t.get("prop_terrain_closed"),
            move || terrain_value(state, i, |d| is_closed_loop(&extract_curve_nodes(d))),
            move |v| state.update(|s| update_terrain_closed(s, i, v)),
        ))
        .child(fill_controls(state, i, p, t));
    let revision = computed(move || state.with(|s| s.active().revision));
    let bounds = computed(move || {
        revision.get();
        state.with_untracked(|s| s.terrain_box(i))
    });
    for (key, horizontal) in [("guide_width", true), ("guide_height", false)] {
        let name = t.get(key);
        panel = panel.child(fields::row(
            p,
            name.clone(),
            fields::number(
                p,
                name,
                0.5,
                move || {
                    bounds
                        .get()
                        .map_or(0., |r| if horizontal { r.width } else { r.height })
                },
                move |value| {
                    if let Some(mut r) = bounds.get_untracked() {
                        if horizontal {
                            r.width = value;
                        } else {
                            r.height = value;
                        }
                        state.update(|s| s.resize_terrain(i, r));
                    }
                },
            ),
        ));
    }
    for (key, id) in [
        ("prop_fill_tex_index", "texture"),
        ("prop_fill_offset_x", "offset_x"),
        ("prop_fill_offset_y", "offset_y"),
    ] {
        let title = t.get(key);
        panel = panel.child(fields::row(
            p,
            title.clone(),
            fields::number(
                p,
                title,
                if id == "texture" { 1. } else { 0.01 },
                move || {
                    terrain_value(state, i, |d| match id {
                        "texture" => d.fill_texture_index as f32,
                        "offset_x" => d.fill_texture_tile_offset_x,
                        _ => d.fill_texture_tile_offset_y,
                    })
                },
                move |n| state.update(|s| update_terrain_number(s, i, id, n)),
            ),
        ));
    }
    for j in 0..curves {
        let mut group = view()
            .border_t_1()
            .border_color(p.subtle_border())
            .py(px(12.))
            .gap(px(10.))
            .child(
                label(
                    t.format("prop_curve_tex", &[("idx", j.to_string())]),
                    p.muted,
                    13.,
                )
                .font_weight(FontWeight(700)),
            );
        for (key, id) in [
            ("prop_strip_width", "width"),
            ("prop_fade_threshold", "fade"),
        ] {
            let title = t.get(key);
            group = group.child(fields::row(
                p,
                title.clone(),
                fields::number(
                    p,
                    title,
                    0.01,
                    move || {
                        terrain_value(state, i, |d| {
                            d.curve_textures.get(j).map_or(0., |v| {
                                if id == "width" {
                                    v.size.y
                                } else {
                                    v.fade_threshold
                                }
                            })
                        })
                    },
                    move |n| state.update(|s| update_curve_texture(s, i, j, id, n)),
                ),
            ));
        }
        panel = panel.child(group);
    }
    panel
}
