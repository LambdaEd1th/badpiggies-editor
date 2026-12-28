use super::*;
use crate::editor_state::{TerrainDrawModeState as Draw, TerrainPresetState as Preset};
use badpiggies_editor_core::domain::level_warning::LevelWarningSeverity;

fn tool_button(
    p: Palette,
    icon: Icon,
    name: String,
    active: bool,
    run: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    icon_button(p, icon, name, 42., active, true, run)
}

fn segment(
    p: Palette,
    title: String,
    active: bool,
    run: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    action(title.clone(), run)
        .selected(active)
        .min_h(px(36.))
        .min_w(px(38.))
        .rounded(px(if active { 18. } else { 10. }))
        .bg(rgb(if active { p.tertiary } else { p.control }))
        .hover(|s| s.opacity(0.88))
        .px(px(5.))
        .py(px(5.))
        .child(label(title, if active { p.on_tertiary } else { p.ink }, 13.).text_center())
}

pub(super) fn editing(state: Model, p: Palette, t: &'static I18n) -> impl IntoElement {
    let mode = computed(move || {
        state.with(|s| {
            (s.show_tools && s.camera.tour_seconds.is_none()).then_some((
                s.cursor_mode,
                s.show_references,
                s.show_preview_route,
                s.viewport[0] < 362.,
            ))
        })
    });
    dynamic(move || {
        let (current, images, route, compact) = mode.get()?;
        let draw = current == CursorModeState::DrawTerrain;
        let size = if compact && !draw { 34. } else { 42. };
        let mut row = nsh_base::toolbar()
            .accessibility_label(t.get("tool_aria_editor"))
            .gap(px(3.))
            .items_center();
        for (mode, key, shortcut, icon) in [
            (
                CursorModeState::Select,
                "tool_select",
                "V",
                Lucide::MousePointer2,
            ),
            (
                CursorModeState::BoxSelect,
                "tool_box_select",
                "M",
                Lucide::SquareDashed,
            ),
            (
                CursorModeState::DrawTerrain,
                "tool_draw_terrain",
                "P",
                Lucide::PenTool,
            ),
            (CursorModeState::Pan, "tool_pan", "H", Lucide::Hand),
        ] {
            row = row.child(icon_button(
                p,
                icon,
                format!("{} ({shortcut})", t.get(key)),
                size,
                mode == current,
                true,
                move || state.update(|s| s.cursor_mode = mode),
            ));
        }
        let mobile = window().width.0 <= 900.;
        let offset = if mobile { 8. } else { 12. };
        row = row.child(icon_button(
            p,
            Lucide::Scan,
            t.get("menu_fit_view"),
            size,
            false,
            true,
            move || state.update(EditorState::fit_view),
        ));
        if !draw {
            row = row
                .child(
                    icon_button(
                        p,
                        Lucide::Images,
                        t.get("reference_images"),
                        size,
                        images,
                        true,
                        move || state.update(EditorState::toggle_reference_panel),
                    )
                    .test_id("toggle-references"),
                )
                .child(
                    icon_button(
                        p,
                        Lucide::Route,
                        t.get("camera_keyframes"),
                        size,
                        route,
                        true,
                        move || state.update(EditorState::toggle_camera_panel),
                    )
                    .test_id("toggle-keyframes"),
                );
        }
        let mut panel = p
            .floating(if draw { 24. } else { 28. })
            .absolute()
            .test_id("stage-tools")
            .left(px(offset))
            .top(px(offset))
            .p(px(7.))
            .items_center()
            .child(row);
        if draw {
            panel = panel.w(px(268.)).child(
                scroll()
                    .w_full()
                    .max_h(px((window().height.0 - 304.).max(64.)))
                    .child(terrain_options(state, p, t).p(px(8.))),
            );
        }
        Some(panel)
    })
}

fn terrain_options(state: Model, p: Palette, t: &'static I18n) -> View {
    let draw = computed(move || state.with(|s| s.terrain_draw_mode));
    let preset = computed(move || state.with(|s| s.terrain_preset));
    let texture = computed(move || state.with(|s| s.terrain_texture_index));
    let section = |key| {
        view()
            .gap(px(5.))
            .pt(px(7.))
            .border_t_1()
            .border_color(p.subtle_border())
            .child(title(t.get(key), p.accent, 13.))
    };
    view()
        .gap(px(8.))
        .child(section("tool_terrain_draw_mode").child(dynamic(move || {
            let current = draw.get();
            let mut row = view().grid().grid_cols(2).gap(px(5.));
            for (mode, key) in [
                (Draw::Curve, "tool_terrain_draw_mode_curve"),
                (Draw::CircularArc, "tool_terrain_draw_mode_arc"),
                (Draw::Horizontal, "tool_terrain_draw_mode_horizontal"),
                (Draw::Vertical, "tool_terrain_draw_mode_vertical"),
            ] {
                row = row.child(segment(p, t.get(key), current == mode, move || {
                    state.update(|s| {
                        s.terrain_draw_mode = if s.terrain_draw_mode == mode {
                            Draw::Free
                        } else {
                            mode
                        };
                        if s.terrain_draw_mode != Draw::Free {
                            s.terrain_preset = None;
                        }
                    })
                }));
            }
            row
        })))
        .child(section("tool_terrain_presets").child(dynamic(move || {
            let current = preset.get();
            let mut row = nsh_base::toolbar()
                .gap(px(4.))
                .accessibility_label(t.get("tool_terrain_presets"));
            for (value, key, icon) in [
                (Preset::Circle, "circle", Lucide::Ellipse),
                (Preset::PerfectCircle, "perfect_circle", Lucide::Circle),
                (Preset::Rectangle, "rectangle", Lucide::RectangleHorizontal),
                (Preset::Square, "square", Lucide::Square),
                (
                    Preset::EquilateralTriangle,
                    "equilateral_triangle",
                    Lucide::Triangle,
                ),
            ] {
                row = row.child(tool_button(
                    p,
                    icon,
                    t.get(&format!("tool_terrain_preset_{key}")),
                    current == Some(value),
                    move || {
                        state.update(|s| {
                            s.terrain_preset = (s.terrain_preset != Some(value)).then_some(value);
                            s.terrain_draw_mode = Draw::Free;
                        })
                    },
                ));
            }
            row
        })))
        .child(
            view()
                .flex_row()
                .min_h(px(32.))
                .justify_between()
                .items_center()
                .child(label(t.get("tool_terrain_curve_segments"), p.muted, 13.))
                .child(
                    nsh_base::number_input()
                        .accessibility_label(t.get("tool_terrain_curve_segments"))
                        .min(3.)
                        .max(128.)
                        .step(1.)
                        .controls_right(true)
                        .flex_row()
                        .w(px(80.))
                        .h(px(36.))
                        .rounded(px(10.))
                        .bg(rgb(p.control))
                        .border_1()
                        .border_color(p.subtle_border())
                        .input_style(move |s| {
                            s.flex_1()
                                .min_w(px(0.))
                                .h_full()
                                .px(px(7.))
                                .text_color(rgb(p.ink))
                                .text_size(px(13.))
                        })
                        .value(move || state.with(|s| Some(s.terrain_curve_segments as f64)))
                        .on_change(move |v: &Option<f64>| {
                            if let Some(n) = v.filter(|n| n.is_finite()) {
                                state.update(|s| {
                                    s.terrain_curve_segments = n.round().clamp(3., 128.) as usize
                                });
                            }
                        }),
                ),
        )
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .child(label(t.get("tool_terrain_draw_splat"), p.muted, 13.))
                .min_h(px(32.))
                .child(dynamic(move || {
                    view().flex_row().gap(px(4.)).children((0..2).map(move |n| {
                        segment(p, n.to_string(), texture.get() == n, move || {
                            state.update(|s| s.terrain_texture_index = n)
                        })
                    }))
                })),
        )
        .child(
            nsh_base::checkbox()
                .checked(move || state.with(|s| s.terrain_has_collider))
                .accessibility_label(t.get("prop_collider"))
                .on_change(move |value: &bool| state.update(|s| s.terrain_has_collider = *value))
                .flex_row()
                .items_center()
                .h(px(40.))
                .gap(px(12.))
                .child(dynamic(move || {
                    check_mark(p, state.with(|s| s.terrain_has_collider))
                }))
                .child(label(t.get("prop_collider"), p.ink, 14.)),
        )
}

pub(super) fn preview(state: Model, p: Palette, t: &'static I18n) -> impl IntoElement {
    let mode = computed(move || {
        state.with(|s| {
            (s.show_preview_controls && s.camera.tour_seconds.is_none())
                .then_some((s.preview_state, s.night_vision))
        })
    });
    dynamic(move || {
        let (current, night) = mode.get()?;
        let offset = if window().width.0 <= 900. { 8. } else { 12. };
        let mut bar = nsh_base::toolbar()
            .accessibility_label(t.get("menu_preview_controls"))
            .items_center()
            .gap(px(3.));
        for (mode, key, icon) in [
            (PreviewState::Build, "tool_preview_build", Lucide::Hammer),
            (PreviewState::Play, "tool_preview_play", Lucide::Play),
            (PreviewState::Pause, "tool_preview_pause", Lucide::Pause),
        ] {
            bar = bar.child(tool_button(
                p,
                icon,
                t.get(key),
                mode == current,
                move || state.update(|s| s.request_preview_state(mode)),
            ));
        }
        bar = bar
            .child(view().w(px(1.)).h(px(24.)).mx(px(3.)).bg(rgb(p.border)))
            .child(tool_button(
                p,
                Lucide::Moon,
                t.get("tool_preview_night_vision"),
                night,
                move || state.update(|s| s.night_vision = !s.night_vision),
            ));
        Some(
            p.floating(28.)
                .absolute()
                .right(px(offset))
                .bottom(px(offset))
                .p(px(6.))
                .child(bar),
        )
    })
}

pub(super) fn warnings(state: Model, p: Palette, t: &'static I18n) -> impl IntoElement {
    let identity = computed(move || state.with(EditorState::canvas_scene_identity));
    dynamic(move || {
        identity.get();
        let warnings = state.with_untracked(EditorState::current_level_warnings);
        if warnings.is_empty() {
            return None;
        }
        let high = warnings
            .iter()
            .any(|w| w.severity() == LevelWarningSeverity::High);
        Some(
            action(t.get("level_warning_review"), move || {
                state.update(|s| {
                    s.pending_preview_state = None;
                    s.modal = Some(Modal::LevelWarnings);
                })
            })
            .absolute()
            .bottom(px(14.))
            .left(px(10.))
            .h(px(42.))
            .px(px(12.))
            .rounded(px(21.))
            .flex_row()
            .gap(px(6.))
            .bg(rgb(p.surface))
            .child(glyph(
                Lucide::TriangleAlert,
                if high { p.error } else { p.warning },
                19.,
            ))
            .child(title(warnings.len().to_string(), p.ink, 14.))
            .child(view().absolute().inset_0().tooltip(p.tooltip(t.format(
                "level_warning_count",
                &[("count", warnings.len().to_string())],
            )))),
        )
    })
}
