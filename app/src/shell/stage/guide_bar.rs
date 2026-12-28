use super::*;
use crate::editor_state::camera::CameraEdit;
use badpiggies_editor_core::renderer_protocol::CameraAction;
use badpiggies_editor_core::unity_runtime::components::camera_preview::CameraControlPoint;
use panels::fields;

#[derive(Clone, Copy)]
struct Bar {
    state: Model,
    p: Palette,
    t: &'static I18n,
    expanded: Signal<bool>,
    narrow: bool,
}

pub(super) fn bar(state: Model, language: Memo<Language>) -> impl IntoElement {
    let panel = computed(move || {
        state.with(|s| {
            (s.show_references || s.show_preview_route)
                .then_some((s.show_references, s.viewport[0] < 540.))
        })
    });
    dynamic(move || {
        let (references, narrow) = panel.get()?;
        let bar = Bar {
            state,
            p: Palette::new(dark()),
            t: language.get().i18n(),
            expanded: signal(false),
            narrow,
        };
        Some(if references {
            bar.references()
        } else {
            bar.keyframes()
        })
    })
}

impl Bar {
    fn button(
        self,
        icon: Icon,
        key: &str,
        active: bool,
        enabled: bool,
        run: impl Fn() + 'static,
    ) -> nsh_base::ButtonElement {
        icon_button(
            self.p,
            icon,
            self.t.get(key),
            if self.narrow { 32. } else { 38. },
            active,
            enabled,
            run,
        )
    }

    fn header(self) -> View {
        view().flex_row().items_center().gap(px(2.)).min_w(px(0.))
    }

    fn wrap(self, header: View, details: Option<View>, references: bool) -> View {
        let Self {
            state, expanded, p, ..
        } = self;
        let row = header
            .child(
                self.button(
                    Lucide::SlidersHorizontal,
                    "guide_properties",
                    expanded.get(),
                    details.is_some(),
                    move || expanded.update(|v| *v = !*v),
                )
                .test_id("guide-properties"),
            )
            .child(
                self.button(Lucide::X, "common_close", false, true, move || {
                    state.update(|s| {
                        if references {
                            s.toggle_reference_panel()
                        } else {
                            s.toggle_camera_panel()
                        }
                    });
                })
                .test_id("guide-close"),
            );
        let mut panel = p
            .panel(16.)
            .px(px(6.))
            .py(px(4.))
            .mb(px(6.))
            .flex_shrink_0()
            .test_id(if references {
                "reference-bar"
            } else {
                "keyframe-bar"
            })
            .child(row);
        if expanded.get()
            && let Some(details) = details
        {
            panel = panel.child(
                scroll()
                    .max_h(px((window().height.0 * 0.31).clamp(68., 220.)))
                    .child(details.p(px(5.)).gap(px(6.))),
            );
        }
        panel
    }

    fn fields(self) -> View {
        view()
            .grid()
            .grid_cols(if self.narrow { 2 } else { 4 })
            .gap(px(6.))
    }

    fn number(
        self,
        name: String,
        get: impl Fn() -> f32 + 'static,
        set: impl Fn(f32) + 'static,
    ) -> View {
        view()
            .flex_row()
            .items_center()
            .gap(px(5.))
            .min_w(px(0.))
            .child(label(name.clone(), self.p.muted, 12.).truncate())
            .child(fields::number(self.p, name, 0.1, get, set))
    }

    fn references(self) -> View {
        let Self { state, p, t, .. } = self;
        let owner = use_context::<Owner>().expect("workspace task owner");
        let current = computed(move || {
            state.with(|s| {
                let g = &s.active().guides;
                let (index, im) = g
                    .images
                    .iter()
                    .enumerate()
                    .find(|(_, im)| Some(im.id) == g.selected)?;
                Some((im.id, index, g.images.len(), im.visible, im.locked))
            })
        });
        view().child(dynamic(move || {
            let mut header = self.header().child(
                self.button(
                    Lucide::ImagePlus,
                    "menu_import_reference",
                    true,
                    true,
                    move || owner.run(|| menus::open_reference(state)),
                )
                .test_id("reference-add"),
            );
            let Some((id, i, n, visible, locked)) = current.get() else {
                return self.wrap(
                    header.child(
                        title(t.get("menu_import_reference"), p.ink, 14.)
                            .flex_1()
                            .truncate(),
                    ),
                    None,
                    true,
                );
            };
            let name = state.with_untracked(|s| {
                s.active()
                    .guides
                    .get(id)
                    .map(|im| im.name.clone())
                    .unwrap_or_default()
            });
            let choose = move |index: usize| {
                state.update(|s| {
                    let g = &mut s.active_mut().guides;
                    g.selected = g.images.get(index).map(|im| im.id);
                })
            };
            header = header
                .child(self.button(
                    Lucide::ChevronLeft,
                    "text_previous",
                    false,
                    i > 0,
                    move || choose(i.saturating_sub(1)),
                ))
                .child(
                    title(format!("{}/{}  {name}", i + 1, n), p.ink, 13.)
                        .flex_1()
                        .truncate(),
                )
                .child(self.button(
                    Lucide::ChevronRight,
                    "text_next",
                    false,
                    i + 1 < n,
                    move || choose(i + 1),
                ))
                .child(
                    self.button(
                        if visible { Lucide::Eye } else { Lucide::EyeOff },
                        if visible {
                            "reference_hide"
                        } else {
                            "reference_show"
                        },
                        visible,
                        true,
                        move || {
                            state.update(|s| {
                                s.active_mut().guides.edit(id, |im| im.visible = !visible)
                            })
                        },
                    )
                    .test_id("reference-visible"),
                )
                .child(
                    self.button(
                        if locked {
                            Lucide::Lock
                        } else {
                            Lucide::LockOpen
                        },
                        if locked {
                            "reference_unlock"
                        } else {
                            "reference_lock"
                        },
                        locked,
                        true,
                        move || {
                            state.update(|s| {
                                s.active_mut().guides.edit(id, |im| im.locked = !locked)
                            })
                        },
                    )
                    .test_id("reference-lock"),
                );
            let mut details = view();
            if !locked {
                let mut fields = self.fields();
                for (axis, name) in [
                    "X".into(),
                    "Y".into(),
                    t.get("guide_width"),
                    t.get("guide_height"),
                ]
                .into_iter()
                .enumerate()
                {
                    fields = fields.child(self.number(
                        name,
                        move || {
                            state.with(|s| {
                                s.active().guides.get(id).map_or(0., |im| {
                                    let r = im.rect;
                                    [r.center.x, r.center.y, r.width, r.height][axis]
                                })
                            })
                        },
                        move |v| {
                            state.update(|s| {
                                s.active_mut().guides.edit(id, |im| {
                                    let mut r = im.rect;
                                    match axis {
                                        0 => r.center.x = v,
                                        1 => r.center.y = v,
                                        2 => r.width = v,
                                        _ => r.height = v,
                                    }
                                    if r.valid() {
                                        im.rect = r;
                                    }
                                })
                            })
                        },
                    ));
                }
                details = details.child(fields);
            }
            let actions = self
                .header()
                .child(fields::opacity(
                    p,
                    t.get("reference_opacity"),
                    move || state.with(|s| s.active().guides.get(id).map_or(0., |im| im.opacity)),
                    move |v| state.update(|s| s.active_mut().guides.edit(id, |im| im.opacity = v)),
                ))
                .child(
                    self.button(
                        Lucide::SendToBack,
                        "reference_back",
                        false,
                        i > 0,
                        move || state.update(|s| s.active_mut().guides.reorder(id, -1)),
                    )
                    .test_id("reference-back"),
                )
                .child(
                    self.button(
                        Lucide::BringToFront,
                        "reference_forward",
                        false,
                        i + 1 < n,
                        move || state.update(|s| s.active_mut().guides.reorder(id, 1)),
                    )
                    .test_id("reference-forward"),
                )
                .child(
                    self.button(Lucide::Trash, "menu_delete", false, !locked, move || {
                        state.update(|s| s.active_mut().guides.remove(id))
                    })
                    .test_id("reference-delete"),
                );
            self.wrap(header, Some(details.child(actions)), true)
        }))
    }

    fn keyframes(self) -> View {
        let Self { state, p, t, .. } = self;
        // Parsing the Unity override tree only depends on the document, not on camera movement.
        let revision = computed(move || state.with(|s| s.active().revision));
        let route = computed(move || {
            revision.get();
            let r = state
                .with_untracked(EditorState::camera_route)
                .unwrap_or_default();
            (r.duration(), r.easing, r.control_points)
        });
        let current = computed(move || {
            state.with(|s| {
                let n = route.with(|r| r.2.len());
                (
                    s.active().keyframe.min(n.saturating_sub(1)),
                    n,
                    s.camera.tour_seconds.is_some(),
                )
            })
        });
        view().child(dynamic(move || {
            let (i, n, playing) = current.get();
            let choose = move |index| state.update(|s| s.active_mut().keyframe = index);
            let count = move || {
                if n == 0 {
                    return t.get("camera_keyframes");
                }
                let duration = route.with(|r| r.0);
                if playing {
                    let now = state
                        .with(|s| s.camera.tour_seconds.unwrap_or_default())
                        .min(duration);
                    if self.narrow {
                        return format!("{now:.1} s");
                    }
                    return format!("{now:.1} / {duration:.1} s");
                }
                if self.narrow {
                    return format!("{}/{n}", i + 1);
                }
                let time = duration * i as f32 / n.saturating_sub(1).max(1) as f32;
                format!("{}/{n}   {time:.1} s", i + 1)
            };
            let header = self
                .header()
                .child(
                    self.button(
                        Lucide::DiamondPlus,
                        "camera_record",
                        true,
                        !playing,
                        move || state.update(|s| s.record_camera(s.viewport[1], None)),
                    )
                    .test_id("keyframe-add"),
                )
                .child(
                    self.button(
                        Lucide::ChevronLeft,
                        "text_previous",
                        false,
                        !playing && i > 0,
                        move || choose(i.saturating_sub(1)),
                    )
                    .test_id("keyframe-previous"),
                )
                .child(dynamic(move || {
                    title(count(), p.ink, 13.).flex_1().text_center().truncate()
                }))
                .child(
                    self.button(
                        Lucide::ChevronRight,
                        "text_next",
                        false,
                        !playing && i + 1 < n,
                        move || choose(i + 1),
                    )
                    .test_id("keyframe-next"),
                )
                .child(
                    self.button(
                        Lucide::Focus,
                        "camera_focus",
                        false,
                        !playing && n > 0,
                        move || state.update(|s| s.request_camera(CameraAction::Focus(i))),
                    )
                    .test_id("keyframe-focus"),
                )
                .child(
                    self.button(
                        if playing {
                            Lucide::Square
                        } else {
                            Lucide::Play
                        },
                        if playing {
                            "camera_stop"
                        } else if n < 3 {
                            "camera_minimum"
                        } else {
                            "camera_preview"
                        },
                        playing,
                        n >= 3,
                        move || {
                            state.update(|s| {
                                s.request_camera(if playing {
                                    CameraAction::Stop
                                } else {
                                    CameraAction::Preview
                                })
                            })
                        },
                    )
                    .test_id("keyframe-play"),
                );
            let details = (n > 0 && !playing).then(|| self.camera_settings(route, i, n));
            self.wrap(header, details, false)
        }))
    }

    fn camera_settings(
        self,
        route: Memo<(f32, i32, Vec<CameraControlPoint>)>,
        i: usize,
        n: usize,
    ) -> View {
        let Self { state, p, t, .. } = self;
        let mut fields = self.fields();
        for (axis, name) in [
            "X".into(),
            "Y".into(),
            t.get("hud_zoom"),
            t.get("camera_duration"),
        ]
        .into_iter()
        .enumerate()
        {
            fields = fields.child(self.number(
                name,
                move || {
                    route.with(|r| {
                        let point = r.2.get(i).copied().unwrap_or_default();
                        [point.position[0], point.position[1], point.zoom, r.0][axis]
                    })
                },
                move |v| {
                    state.update(|s| {
                        if axis == 3 {
                            s.edit_camera(CameraEdit::Duration(v));
                        } else if let Some(mut point) =
                            route.with_untracked(|r| r.2.get(i).copied())
                        {
                            if axis == 2 {
                                point.zoom = v;
                            } else {
                                point.position[axis] = v;
                            }
                            s.edit_camera(CameraEdit::Set(i, point));
                        }
                    })
                },
            ));
        }
        let ease = fields::select(
            p,
            t,
            t.get("camera_easing"),
            &[
                ("0", "ease_linear"),
                ("1", "ease_in"),
                ("2", "ease_out"),
                ("3", "ease_in_out"),
            ],
            move || {
                route.with(|r| match r.1 {
                    1 => "1",
                    2 => "2",
                    3 => "3",
                    _ => "0",
                })
            },
            move |v| {
                if let Ok(value) = v.parse() {
                    state.update(|s| s.edit_camera(CameraEdit::Easing(value)))
                }
            },
        );
        let actions = self
            .header()
            .justify_end()
            .child(
                self.button(
                    Lucide::ArrowLeft,
                    "camera_earlier",
                    false,
                    i > 0,
                    move || {
                        state.update(|s| s.edit_camera(CameraEdit::Move(i, i.saturating_sub(1))))
                    },
                )
                .test_id("keyframe-earlier"),
            )
            .child(
                self.button(
                    Lucide::ArrowRight,
                    "camera_later",
                    false,
                    i + 1 < n,
                    move || state.update(|s| s.edit_camera(CameraEdit::Move(i, i + 1))),
                )
                .test_id("keyframe-later"),
            )
            .child(
                self.button(Lucide::Replace, "camera_replace", false, true, move || {
                    state.update(|s| s.record_camera(s.viewport[1], Some(i)))
                })
                .test_id("keyframe-replace"),
            )
            .child(
                self.button(Lucide::Trash, "menu_delete", false, true, move || {
                    state.update(|s| s.edit_camera(CameraEdit::Delete(i)))
                })
                .test_id("keyframe-delete"),
            );
        let settings = if self.narrow {
            view().child(ease).child(actions)
        } else {
            self.header()
                .child(view().flex_1().child(ease))
                .child(actions)
        };
        view().child(fields).child(settings)
    }
}
