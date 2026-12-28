mod files;
mod icons;
mod material;
mod menus;
mod override_syntax;
mod panels;
mod split;
pub(crate) mod stage;
pub(super) mod startup;
mod tabs;
mod tree_input;

use crate::editor_state::{EditorState, MobilePanel, Modal, ThemePreference};
use crate::i18n::locale::{I18n, Language};
use icons::glyph;
use nsh_core::EllipsizeMode;
use nsh_core::prelude::*;
use nsh_icon_lucide::{Icon, Lucide};

type Model = Signal<EditorState>;

use material::*;

pub(super) fn init_theme() {
    Palette::install();
    set_color_scheme(appearance(
        crate::platform::preferences::read_theme_preference(),
    ));
}

fn appearance(preference: ThemePreference) -> Appearance {
    match preference {
        ThemePreference::Light => Appearance::Light,
        ThemePreference::Dark => Appearance::Dark,
        ThemePreference::System => Appearance::System,
    }
}

fn preferred_language() -> Language {
    crate::platform::preferences::read_language_preference()
        .unwrap_or_else(|| Language::from_preferred(untracked(locale_settings).languages.iter()))
}

pub(super) fn workspace() -> impl IntoElement {
    override_syntax::register();
    provide_context(Owner::current());
    let pointer = signal(None::<(f32, f32)>);
    provide_context(pointer);
    let root = view();
    #[cfg(not(target_arch = "wasm32"))]
    let root = stage::with_pan_key(root);
    let mut initial = EditorState::new(preferred_language());
    initial.theme = crate::platform::preferences::read_theme_preference();
    let state = signal_with(initial, SignalEquals::Never);
    let preference = computed(move || state.with(|s| s.theme));
    effect(move || set_color_scheme(appearance(preference.get())));
    let language = computed(move || state.with(|s| s.language));
    effect(move || {
        let locale = language.get().locale();
        set_locale(Some(locale));
        // NSH lays out the surface; screen readers also use the host page's language.
        #[cfg(target_arch = "wasm32")]
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = root.set_attribute("lang", locale.as_str());
        }
    });
    menus::shortcuts(state);
    let mobile = computed(move || window().width.0 <= 900.);
    let empty = computed(move || state.with(|s| s.active().is_workspace_placeholder()));
    let drawers = computed(move || {
        state.with(|s| {
            if s.active().is_workspace_placeholder() || !s.active().is_level() {
                [false; 2]
            } else {
                [s.show_tree, s.show_properties]
            }
        })
    });
    let active_sheet = computed(move || {
        state.with(|s| {
            (s.active().is_level() && !s.active().is_workspace_placeholder())
                .then_some(s.mobile_panel)
                .flatten()
        })
    });
    let side = move |index: usize| {
        let visible = move || !mobile.get() && drawers.get()[index];
        split::sidebar(
            index,
            visible,
            dynamic(move || {
                visible().then(|| {
                    let t = language.get().i18n();
                    let p = Palette::new(dark());
                    if index == 0 {
                        panels::tree(state, p, t)
                    } else {
                        panels::properties(state, p, t)
                    }
                    .size_full()
                })
            }),
        )
    };
    let document = view()
        .web_element(nsh_core::WebElement::Main)
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .child(dynamic(move || {
            (!empty.get()).then(|| tabs::strip(state, Palette::new(dark()), language.get().i18n()))
        }))
        .child(stage::stage(state, language));
    let sheet = dynamic(move || {
        if !mobile.get() {
            return None;
        }
        let side = active_sheet.get()?;
        let p = Palette::new(dark());
        let t = language.get().i18n();
        let width = window().width.0;
        let (placement, name, content) = match side {
            MobilePanel::Objects => (
                Placement::Left,
                "panel_object_list",
                panels::tree(state, p, t).w(px((width * 0.84).min(340.))),
            ),
            MobilePanel::Properties => (
                Placement::Right,
                "panel_properties",
                panels::properties(state, p, t).w(px((width * 0.88).min(380.))),
            ),
        };
        Some(
            nsh_base::sheet()
                .default_open(true)
                .side(placement)
                .accessibility_label(t.get(name))
                .backdrop_style(move |s| s.bg(p.scrim()))
                .on_open_change(move |e: &nsh_base::SheetEvent| {
                    if matches!(e, nsh_base::SheetEvent::OpenChange(false, _)) {
                        state.update(|s| s.mobile_panel = None);
                    }
                })
                .child(content.h_full()),
        )
    });
    let owner = Owner::current();
    // Keep the renderer mounted while its siblings resize, change theme or open a sheet.
    root.size_full()
        .test_id("editor-workspace")
        .relative()
        .bg(move || {
            let p = Palette::new(dark());
            rgb(if empty.get() { p.stage } else { p.bg })
        })
        .on_file_drop(move |event: &FileDropEvent| owner.run(|| files::open_drop(state, event)))
        .child(dynamic(move || {
            toolbar(
                state,
                Palette::new(dark()),
                language.get().i18n(),
                mobile.get(),
            )
        }))
        .child(
            view()
                .relative()
                .flex_row()
                .flex_1()
                .min_h(px(0.))
                .px(move || Length::from(px(if mobile.get() { 6. } else { 10. })))
                .child(
                    split::group(true)
                        .handle_accessibility_label(move || {
                            Some(SharedString::from(
                                language.get().i18n().get("resize_panels"),
                            ))
                        })
                        .child(side(0))
                        .child(
                            nsh_base::resizable_panel()
                                .min_size(px(300.))
                                .child(document),
                        )
                        .child(side(1)),
                )
                .child(sheet),
        )
        .child(dynamic(move || {
            let p = Palette::new(dark());
            if empty.get() {
                dynamic(move || {
                    state.with(|s| {
                        (!s.active().status.is_empty()).then(|| {
                            label(s.status_text(), p.muted, 13.)
                                .px(px(16.))
                                .pb(px(12.))
                                .text_center()
                        })
                    })
                })
                .into_element()
            } else {
                status_line(state, p, pointer, mobile.get()).into_element()
            }
        }))
        .child(dynamic(move || {
            menus::more(
                state,
                Palette::new(dark()),
                language.get().i18n(),
                mobile.get(),
            )
        }))
        .child(panels::modal(state, language))
}

fn status_line(
    state: Model,
    p: Palette,
    pointer: Signal<Option<(f32, f32)>>,
    mobile: bool,
) -> View {
    let mut bar = view()
        .web_element(nsh_core::WebElement::Footer)
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .px(px(16.))
        .gap(px(16.))
        .h(px(if mobile { 34. } else { 30. }))
        .child(dynamic(move || {
            label(state.with(EditorState::status_text), p.muted, 12.)
                .flex_1()
                .truncate()
        }))
        .child(dynamic(move || {
            if state.with(|s| s.active().is_level()) {
                pointer
                    .get()
                    .map(|(x, y)| title(format!("X {x:.2}    Y {y:.2}"), p.muted, 12.))
            } else {
                None
            }
        }));
    bar = bar.child(dynamic(move || {
        state.with(|s| s.camera_label(mobile)).map(|text| {
            title(text, p.on_active, 12.)
                .rounded(px(8.))
                .bg(rgb(p.active))
                .px(px(8.))
                .py(px(3.))
                .max_w(px(if mobile { 72. } else { 300. }))
                .truncate()
        })
    }));
    if !mobile {
        bar = bar.child(dynamic(move || {
            state.with(|s| {
                s.active()
                    .status_bar_file_label()
                    .map(|value| label(value, p.muted, 12.).max_w(px(320.)).truncate())
            })
        }));
    }
    bar
}

fn toggle_panel(s: &mut EditorState, panel: MobilePanel, mobile: bool) {
    if mobile {
        s.mobile_panel = (s.mobile_panel != Some(panel)).then_some(panel);
    } else {
        match panel {
            MobilePanel::Objects => s.show_tree = !s.show_tree,
            MobilePanel::Properties => s.show_properties = !s.show_properties,
        }
    }
}

fn toolbar(state: Model, p: Palette, t: &'static I18n, mobile: bool) -> impl IntoElement {
    let enabled = computed(move || {
        state.with(|s| {
            (
                s.active().is_workspace_placeholder(),
                s.active().is_level(),
                s.mobile_panel,
                s.can_undo(),
                s.can_redo(),
                s.has_selection(),
                s.clipboard.is_some(),
                s.menu_open,
                [
                    s.show_tree,
                    s.show_properties,
                    s.show_tools,
                    s.show_preview_controls,
                    s.show_grid,
                    s.show_background,
                    s.show_construction_grid,
                    s.show_dark_overlay,
                    s.show_ground,
                    s.show_terrain_triangles,
                    s.show_preview_route,
                    s.show_references,
                ],
            )
        })
    });
    dynamic(move || {
        enabled.get();
        state.with_untracked(|s| {
            let level = s.active().is_level() && !s.active().is_workspace_placeholder();
            let empty = s.active().is_workspace_placeholder();
            let width = window().width.0;
            let size = if mobile { 44. } else { 40. };
            let mut bar = nsh_base::toolbar()
                .accessibility_label(t.get("common_menus"))
                .h(px(if mobile { 56. } else { 64. }))
                .flex_shrink_0()
                .px(px(if mobile { 8. } else { 16. }))
                .gap(px(if mobile { 2. } else { 6. }))
                .items_center();
            let more = icon_button(
                p,
                if mobile {
                    Lucide::Menu
                } else {
                    Lucide::Ellipsis
                },
                t.get("common_more"),
                size,
                s.menu_open == Some("more"),
                true,
                move || state.update(|s| s.menu_open = Some("more")),
            )
            .test_id("open-commands");
            if mobile {
                bar = bar.child(more);
                if !empty {
                    bar = bar.child(dynamic(move || {
                        title(state.with(|s| s.active().title()), p.ink, 15.)
                            .flex_1()
                            .mx(px(4.))
                            .number_of_lines(1u32)
                            .text_overflow(EllipsizeMode::Middle)
                    }));
                } else {
                    bar = bar.child(view().flex_1());
                }
            } else {
                bar = bar.child(
                    image(icons::logo())
                        .w(px(36.))
                        .h(px(36.))
                        .rounded(px(10.))
                        .mr(px(6.)),
                );
                if !empty && width >= 1260. {
                    bar = bar.child(title("Bad Piggies Editor", p.ink, 18.).mr(px(15.)));
                }
                let mut group = nsh_base::toolbar_group()
                    .flex_row()
                    .items_center()
                    .gap(px(2.));
                for (id, key) in [
                    ("file", "menu_file"),
                    ("edit", "menu_edit"),
                    ("view", "menu_view"),
                ] {
                    if (empty && id == "edit") || (!level && id == "view") {
                        continue;
                    }
                    let trigger = view()
                        .h(px(40.))
                        .flex_row()
                        .gap(px(6.))
                        .px(px(13.))
                        .rounded(px(20.))
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Pointer)
                        .hover(|s| s.bg(rgb(p.control)))
                        .active(|s| s.bg(rgb(p.active)))
                        .child(title(t.get(key), p.ink, 14.))
                        .child(glyph(Lucide::ChevronDown, p.muted, 15.));
                    group = group.child(menus::document_menu(
                        state,
                        s,
                        p,
                        t,
                        id,
                        trigger.into_element(),
                    ));
                }
                bar = bar.child(group).child(more);
                if !empty {
                    bar = bar
                        .child(view().w(px(1.)).h(px(24.)).mx(px(6.)).bg(rgb(p.border)))
                        .child(icon_button(
                            p,
                            Lucide::FolderOpen,
                            t.get("open_file"),
                            size,
                            false,
                            true,
                            move || menus::open_file(state),
                        ));
                }
                bar = bar.child(view().flex_1());
            }
            if level {
                let toggle = |icon, key, panel, shown| {
                    icon_button(
                        p,
                        icon,
                        t.get(key),
                        size,
                        if mobile {
                            s.mobile_panel == Some(panel)
                        } else {
                            shown
                        },
                        true,
                        move || state.update(|s| toggle_panel(s, panel, mobile)),
                    )
                };
                if !mobile || width >= 420. {
                    let history = nsh_base::toolbar_group()
                        .flex_row()
                        .gap(px(2.))
                        .child(icon_button(
                            p,
                            Lucide::Undo2,
                            t.get("menu_undo"),
                            size,
                            false,
                            s.can_undo(),
                            move || state.update(EditorState::undo),
                        ))
                        .child(icon_button(
                            p,
                            Lucide::Redo2,
                            t.get("menu_redo"),
                            size,
                            false,
                            s.can_redo(),
                            move || state.update(EditorState::redo),
                        ));
                    bar = bar.child(history);
                }
                if !mobile {
                    bar = bar
                        .child(icon_button(
                            p,
                            Lucide::Trash,
                            t.get("menu_delete"),
                            size,
                            false,
                            s.has_selection(),
                            move || state.update(EditorState::request_delete_selected),
                        ))
                        .child(view().w(px(1.)).h(px(24.)).mx(px(6.)).bg(rgb(p.border)));
                }
                bar = bar
                    .child(toggle(
                        Lucide::ListTree,
                        "panel_object_list",
                        MobilePanel::Objects,
                        s.show_tree,
                    ))
                    .child(toggle(
                        Lucide::PanelRight,
                        "panel_properties",
                        MobilePanel::Properties,
                        s.show_properties,
                    ));
            }
            if !mobile || empty {
                bar = bar.child(icon_button(
                    p,
                    Lucide::Keyboard,
                    t.get("win_shortcuts"),
                    size,
                    false,
                    true,
                    move || state.update(|s| s.modal = Some(Modal::Shortcuts)),
                ));
            }
            bar.child(
                icon_button(
                    p,
                    Lucide::Settings,
                    t.get("settings_title"),
                    size,
                    false,
                    true,
                    move || state.update(|s| s.modal = Some(Modal::Settings)),
                )
                .test_id("open-settings"),
            )
        })
    })
}
