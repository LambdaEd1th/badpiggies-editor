use super::*;
use crate::editor_state::UnityBundleMode;
use badpiggies_editor_core::worker_protocol::LevelFormat;
#[derive(Clone, Copy, PartialEq)]
enum ImportKind {
    Auto,
    Level,
    LevelText,
    Reference,
    Save,
    SaveXml,
    UnityExtract,
    UnityAssetsExtract,
    UnityReplace,
    UnityAssetsReplace,
}

impl ImportKind {
    const fn filter_key(self) -> &'static str {
        match self {
            Self::Auto => "document_types",
            Self::Level => "filter_level_files",
            Self::LevelText => "filter_level_text_files",
            Self::Reference => "menu_import_reference",
            Self::Save => "filter_save_files",
            Self::SaveXml => "filter_save_xml",
            Self::UnityExtract | Self::UnityReplace => "filter_unity3d_files",
            Self::UnityAssetsExtract | Self::UnityAssetsReplace => "filter_unity_assets_files",
        }
    }

    const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Auto => &[
                "bytes",
                "yaml",
                "yml",
                "toml",
                "dat",
                "contraption",
                "xml",
                "unity3d",
                "assets",
            ],
            Self::Level => &["bytes"],
            Self::LevelText => &["yaml", "yml", "toml"],
            Self::Reference => &["png", "jpg", "jpeg", "webp"],
            Self::Save => &["dat", "contraption", "xml"],
            Self::SaveXml => &["xml"],
            Self::UnityExtract | Self::UnityReplace => &["unity3d"],
            Self::UnityAssetsExtract | Self::UnityAssetsReplace => &["assets"],
        }
    }
}

async fn import_picked_file(state: Model, kind: ImportKind, name: String, bytes: Vec<u8>) {
    let reading =
        state.with_untracked(|s| s.t().format("status_reading", &[("name", name.clone())]));
    state.update(|s| s.active_mut().status = reading);
    state.update(|s| s.menu_open = None);
    match kind {
        ImportKind::Auto => files::import_auto(state, name, bytes).await,
        ImportKind::Reference => files::import_reference(state, name, &bytes),
        ImportKind::Level | ImportKind::LevelText => files::import_level(state, name, bytes).await,
        ImportKind::Save => files::import_save(state, name, bytes).await,
        ImportKind::SaveXml => files::import_save_xml(state, name, bytes).await,
        ImportKind::UnityExtract => {
            files::open_unity_bundle(state, name, bytes, UnityBundleMode::ExtractLevels).await
        }
        ImportKind::UnityAssetsExtract => {
            files::open_unity_assets_file(state, name, bytes, UnityBundleMode::ExtractLevels).await
        }
        ImportKind::UnityReplace => {
            files::open_unity_bundle(state, name, bytes, UnityBundleMode::ReplaceLevel).await
        }
        ImportKind::UnityAssetsReplace => {
            files::open_unity_assets_file(state, name, bytes, UnityBundleMode::ReplaceLevel).await
        }
    }
}

pub(super) fn open_file(state: Model) {
    open_import_dialog(state, ImportKind::Auto);
}

pub(super) fn open_reference(state: Model) {
    open_import_dialog(state, ImportKind::Reference);
}

async fn pick_document(
    #[cfg(target_arch = "wasm32")] state: Model,
    filter: nsh_core::file_dialog::FileFilter,
) -> Result<Option<(String, Vec<u8>)>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nsh_core::file_dialog::FileDialog;
        let Some(path) = FileDialog::new().filter(filter).open_file().await? else {
            return Ok(None);
        };
        blocking(move || {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            std::fs::read(&path)
                .map(|bytes| Some((name, bytes)))
                .map_err(|e| format!("{}: {e}", path.display()))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        use nsh_core::{
            element::pick_files,
            picker::{FilePickRequest, PickedStatus},
        };
        let Some(file) = pick_files(FilePickRequest::default().filter(filter))
            .await
            .into_iter()
            .next()
        else {
            return Ok(None);
        };
        if file.status != PickedStatus::Read {
            return Err(
                state.with_untracked(|s| s.t().format("picker_limit", &[("name", file.name)]))
            );
        }
        Ok(Some((file.name, file.data.bytes().to_vec())))
    }
}

fn open_import_dialog(state: Model, kind: ImportKind) {
    if matches!(
        kind,
        ImportKind::UnityReplace | ImportKind::UnityAssetsReplace
    ) && !files::camera_ready(state)
    {
        return;
    }
    let revision = state.with_untracked(|s| s.active().revision);
    let filter = nsh_core::file_dialog::FileFilter::new(
        state.with_untracked(|s| s.t().get(kind.filter_key())),
        kind.extensions().iter().copied(),
    );
    drop(spawn(async move {
        match pick_document(
            #[cfg(target_arch = "wasm32")]
            state,
            filter,
        )
        .await
        {
            Ok(Some(_))
                if kind == ImportKind::Reference
                    && state.with_untracked(|s| s.active().revision != revision) => {}
            Ok(Some((name, bytes))) => import_picked_file(state, kind, name, bytes).await,
            Ok(None) => {}
            Err(e) => state.update(|s| s.active_mut().status = e),
        }
    }));
}

#[derive(Clone, Copy)]
struct Command {
    key: &'static str,
    icon: Icon,
    enabled: bool,
    checked: Option<bool>,
    run: fn(Model),
}

impl Command {
    fn shortcut(self) -> Option<&'static str> {
        match self.key {
            "open_file" => Some("mod+o"),
            "menu_new_level" => Some("mod+n"),
            "menu_undo" => Some("mod+z"),
            "menu_redo" => Some("mod+shift+z"),
            "menu_select_all" => Some("mod+a"),
            "save_edit_deselect_all" => Some("escape"),
            "menu_copy" => Some("mod+c"),
            "menu_cut" => Some("mod+x"),
            "menu_paste" => Some("mod+v"),
            "menu_duplicate" => Some("mod+d"),
            "menu_delete" => Some("delete"),
            "menu_fit_view" => Some("f"),
            _ => None,
        }
    }

    fn invoke(self, state: Model, owner: Owner) {
        if self.enabled {
            owner.run(|| {
                state.update(|s| s.menu_open = None);
                (self.run)(state);
            });
        }
    }
}

fn commands(s: &EditorState, menu: &str) -> Vec<Command> {
    let save = s.active().save.is_some();
    let empty = s.active().is_workspace_placeholder();
    let level = s.active().is_level() && !empty;
    let selected = s.has_selection();
    let mut list = Vec::new();
    let mut add = |key, icon, enabled, run| {
        list.push(Command {
            key,
            icon,
            enabled,
            checked: None,
            run,
        });
    };
    match menu {
        "file" => {
            add("open_file", Lucide::FolderOpen, true, open_file);
            add("menu_new_level", Lucide::FilePlus, true, |m| {
                m.update(EditorState::new_tab)
            });
            add("menu_open_level", Lucide::Layers, true, |m| {
                open_import_dialog(m, ImportKind::Level)
            });
            add("menu_import_text", Lucide::FileText, true, |m| {
                open_import_dialog(m, ImportKind::LevelText)
            });
            if level {
                add(
                    "menu_import_reference",
                    Lucide::ImagePlus,
                    true,
                    open_reference,
                );
            }
            add("menu_open_save", Lucide::Save, true, |m| {
                open_import_dialog(m, ImportKind::Save)
            });
            add("menu_import_xml", Lucide::FileCode, true, |m| {
                open_import_dialog(m, ImportKind::SaveXml)
            });
            add("menu_export_from_unity3d", Lucide::PackageOpen, true, |m| {
                open_import_dialog(m, ImportKind::UnityExtract)
            });
            add(
                "menu_export_from_unity_assets",
                Lucide::ArchiveRestore,
                true,
                |m| open_import_dialog(m, ImportKind::UnityAssetsExtract),
            );
            if save {
                add(
                    "menu_export_save",
                    Lucide::Download,
                    true,
                    files::export_save,
                );
                add(
                    "menu_export_xml",
                    Lucide::FileDown,
                    true,
                    files::export_save_xml,
                );
            }
            if level {
                add("menu_export_level", Lucide::Download, true, |m| {
                    files::export_level(m, LevelFormat::Bytes)
                });
                add("menu_export_yaml", Lucide::FileOutput, true, |m| {
                    files::export_level(m, LevelFormat::Yaml)
                });
                add("menu_export_toml", Lucide::FileOutput, true, |m| {
                    files::export_level(m, LevelFormat::Toml)
                });
                add("menu_import_to_unity3d", Lucide::Package, true, |m| {
                    open_import_dialog(m, ImportKind::UnityReplace)
                });
                add("menu_import_to_unity_assets", Lucide::Archive, true, |m| {
                    open_import_dialog(m, ImportKind::UnityAssetsReplace)
                });
            }
        }
        "edit" if !empty => {
            add("menu_undo", Lucide::Undo2, s.can_undo(), |m| {
                m.update(EditorState::undo)
            });
            add("menu_redo", Lucide::Redo2, s.can_redo(), |m| {
                m.update(EditorState::redo)
            });
            add("menu_select_all", Lucide::ListChecks, true, |m| {
                m.update(EditorState::select_all)
            });
            add("save_edit_deselect_all", Lucide::ListX, selected, |m| {
                m.update(EditorState::clear_selection)
            });
            if level {
                add("menu_copy", Lucide::Copy, selected, |m| {
                    m.update(EditorState::copy_selected)
                });
                add("menu_cut", Lucide::Scissors, selected, |m| {
                    m.update(EditorState::cut_selected)
                });
                add(
                    "menu_paste",
                    Lucide::ClipboardPaste,
                    s.clipboard.is_some(),
                    |m| m.update(EditorState::paste),
                );
                add(
                    "menu_flip_horizontal",
                    Lucide::SquareCenterlineDashedHorizontal,
                    selected,
                    |m| m.update(|s| s.flip_selected(true)),
                );
                add(
                    "menu_flip_vertical",
                    Lucide::SquareCenterlineDashedVertical,
                    selected,
                    |m| m.update(|s| s.flip_selected(false)),
                );
                add("menu_add_object", Lucide::Plus, true, |m| {
                    m.update(|s| s.open_add_object(None))
                });
            }
            add("menu_duplicate", Lucide::CopyPlus, selected, |m| {
                m.update(EditorState::duplicate_selected)
            });
            add("menu_delete", Lucide::Trash, selected, |m| {
                m.update(EditorState::request_delete_selected)
            });
        }
        "view" if level => {
            add("menu_fit_view", Lucide::Scan, true, |m| {
                m.update(EditorState::fit_view)
            });
            macro_rules! toggle {
                ($key:literal, $icon:ident, $field:ident) => {
                    list.push(Command {
                        key: $key,
                        icon: Lucide::$icon,
                        enabled: true,
                        checked: Some(s.$field),
                        run: |m| m.update(|s| s.$field = !s.$field),
                    });
                };
            }
            if window().width.0 > 900. {
                toggle!("menu_object_list", PanelLeft, show_tree);
                toggle!("menu_properties", PanelRight, show_properties);
            }
            toggle!("menu_tools", PenTool, show_tools);
            toggle!("menu_preview_controls", Play, show_preview_controls);
            toggle!("menu_grid", Grid3x3, show_grid);
            toggle!("menu_background", Image, show_background);
            toggle!("menu_construction_grid", Grid2x2, show_construction_grid);
            toggle!("menu_dark_overlay", Moon, show_dark_overlay);
            toggle!("menu_physics_ground", Mountain, show_ground);
            toggle!("menu_terrain_tris", Triangle, show_terrain_triangles);
            list.push(Command {
                key: "menu_preview_route",
                icon: Lucide::Route,
                enabled: true,
                checked: Some(s.show_preview_route),
                run: |m| m.update(EditorState::toggle_camera_panel),
            });
            list.push(Command {
                key: "reference_images",
                icon: Lucide::Images,
                enabled: true,
                checked: Some(s.show_references),
                run: |m| m.update(EditorState::toggle_reference_panel),
            });
        }
        "settings" => {
            add("settings_title", Lucide::Settings, true, |m| {
                m.update(|s| s.modal = Some(Modal::Settings))
            });
            add("win_shortcuts", Lucide::Keyboard, true, |m| {
                m.update(|s| s.modal = Some(Modal::Shortcuts))
            });
            add("settings_logs_open", Lucide::ScrollText, true, |m| {
                m.update(|s| s.modal = Some(Modal::Logs))
            });
        }
        _ => {}
    }
    list
}

pub(super) fn document_menu(
    state: Model,
    s: &EditorState,
    p: Palette,
    t: &'static I18n,
    menu: &'static str,
    trigger: AnyElement,
) -> impl IntoElement {
    let owner = use_context::<Owner>().expect("workspace task owner");
    let mut list = nsh_base::menu()
        .trigger(trigger)
        .offset(px(6.))
        .margin(px(8.))
        .popup_style(move |s| {
            s.w(px(332.))
                .p(px(6.))
                .bg(rgb(p.surface))
                .rounded(px(18.))
                .shadow_lg()
        });
    for cmd in commands(s, menu) {
        let name = t.get(cmd.key);
        if matches!(
            cmd.key,
            "menu_open_level"
                | "menu_export_from_unity3d"
                | "menu_export_level"
                | "menu_export_save"
                | "menu_select_all"
                | "menu_copy"
                | "menu_grid"
        ) {
            list = list.child(view().h(px(1.)).mx(px(8.)).my(px(5.)).bg(p.subtle_border()));
        }
        let color = if cmd.key == "menu_delete" {
            p.error
        } else {
            p.ink
        };
        let mut row = nsh_base::menu_item()
            .accessibility_label(name.clone())
            .disabled(!cmd.enabled)
            .min_h(px(40.))
            .px(px(12.))
            .py(px(5.))
            .flex_row()
            .items_center()
            .gap(px(10.))
            .rounded(px(12.))
            .opacity(if cmd.enabled { 1. } else { 0.38 })
            .focus(move |s| s.bg(rgb(p.control)))
            .hover(move |s| s.bg(rgb(p.control)))
            .child(glyph(cmd.icon, color, 18.))
            .child(label(name, color, 14.).flex_1())
            .on_select(move || cmd.invoke(state, owner));
        if let Some(checked) = cmd.checked {
            row = row.checked(checked);
            if checked {
                row = row.child(glyph(Lucide::Check, p.accent, 18.));
            }
        } else if let Some(keys) = cmd.shortcut() {
            row = row.child(label(key_label(keys), p.muted, 12.));
        }
        list = list.child(row);
    }
    list
}

pub(super) fn shortcuts(state: Model) {
    let owner = use_context::<Owner>().expect("workspace task owner");
    let available = computed(move || {
        state.with(|s| {
            (s.modal.is_none() && s.menu_open.is_none() && s.mobile_panel.is_none()).then_some((
                s.active().is_workspace_placeholder(),
                s.active().save.is_some(),
            ))
        })
    });
    effect(move || {
        let Some((empty, save)) = available.get() else {
            return;
        };
        let options = || KeyOptions {
            when: nsh_core::keymap::When::NotEditing,
            ..Default::default()
        };
        for group in ["file", "edit", "view"] {
            for cmd in state.with_untracked(|s| commands(s, group)) {
                if let Some(keys) = cmd.shortcut() {
                    on_key_with(keys, options(), move |_| {
                        let action = state.with_untracked(|s| {
                            commands(s, group)
                                .into_iter()
                                .find(|item| item.key == cmd.key)
                        });
                        if let Some(action) = action {
                            action.invoke(state, owner);
                        }
                    });
                }
            }
        }
        on_key_with("mod+k", options(), move |_| {
            state.update(|s| s.menu_open = Some("more"))
        });
        if !empty {
            on_key_with("mod+y", options(), move |_| state.update(EditorState::redo));
            on_key_with("backspace", options(), move |_| {
                state.update(EditorState::request_delete_selected)
            });
        }
        if !empty && !save {
            for (key, mode) in [
                ("v", crate::editor_state::CursorModeState::Select),
                ("m", crate::editor_state::CursorModeState::BoxSelect),
                ("p", crate::editor_state::CursorModeState::DrawTerrain),
                ("h", crate::editor_state::CursorModeState::Pan),
            ] {
                on_key_with(key, options(), move |_| {
                    state.update(|s| s.cursor_mode = mode)
                });
            }
        }
    });
}

pub(super) fn more(state: Model, p: Palette, t: &'static I18n, mobile: bool) -> impl IntoElement {
    let open = computed(move || state.with(|s| s.menu_open == Some("more")));
    let owner = use_context::<Owner>().expect("workspace task owner");
    dynamic(move || {
        if !open.get() {
            return None;
        }
        let close = move || state.update(|s| s.menu_open = None);
        let mut items = Vec::new();
        let mut map = std::collections::HashMap::new();
        for (group, key) in [
            ("file", "menu_file"),
            ("edit", "menu_edit"),
            ("view", "menu_view"),
            ("settings", "settings_title"),
        ] {
            for cmd in state.with_untracked(|s| commands(s, group)) {
                let mut item = nsh_base::CommandItem::new(cmd.key, t.get(cmd.key))
                    .disabled(!cmd.enabled)
                    .group(t.get(key))
                    .checked(cmd.checked.unwrap_or(false));
                if let Some(shortcut) = cmd.shortcut() {
                    item = item.shortcut(shortcut);
                }
                map.insert(cmd.key, cmd);
                items.push(item);
            }
        }
        let icons = map.clone();
        let name = t.get("common_commands");
        let palette = nsh_base::command()
            .test_id("command-palette")
            .items(items)
            .accessibility_label(name.clone())
            .placeholder(t.get("commands_search"))
            .search_accessibility_label(t.get("commands_search"))
            .auto_focus(!mobile)
            .flex_1()
            .min_h(px(0.))
            .search_prefix(glyph(Lucide::Search, p.muted, 21.))
            .search_bar_style(move |s| {
                s.flex_row()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .bg(rgb(p.control))
                    .h(px(50.))
                    .rounded(px(25.))
            })
            .search_style(move |s| s.flex_1().text_color(rgb(p.ink)).text_size(px(16.)))
            .list_style(|s| s.flex_1().pt(px(8.)))
            .group_style(move |s| {
                s.px(px(12.))
                    .py(px(12.))
                    .text_size(px(14.))
                    .text_color(rgb(p.accent))
            })
            .item_class("focus:bg-accent")
            .item_style(|s| s.rounded(px(14.)).px(px(12.)))
            .render_item(move |item: &nsh_base::CommandEntry| {
                let cmd = icons[item.id.as_str()];
                let mut row = view()
                    .w_full()
                    .min_h(px(46.))
                    .flex_row()
                    .gap(px(12.))
                    .items_center()
                    .opacity(if item.disabled { 0.38 } else { 1. })
                    .child(glyph(cmd.icon, p.ink, 19.))
                    .child(label(item.label.clone(), p.ink, 15.).flex_1());
                if item.checked {
                    row = row.child(glyph(Lucide::Check, p.accent, 19.));
                }
                if !mobile && let Some(shortcut) = &item.shortcut_label {
                    row = row.child(label(shortcut.clone(), p.muted, 13.));
                }
                row
            })
            .empty(
                label(t.get("commands_empty"), p.muted, 14.)
                    .text_center()
                    .py(px(22.)),
            )
            .on_cancel(close)
            .on_select(move |id: &SharedString| {
                if let Some(cmd) = map.get(id.as_str()) {
                    cmd.invoke(state, owner);
                }
            });
        let bounds = window();
        let body = p
            .panel(28.)
            .p(px(16.))
            .gap(px(10.))
            .w(px(if mobile { bounds.width.0 } else { 600. }))
            .h(px((bounds.height.0 - 56.).clamp(140., 630.)))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .px(px(6.))
                    .child(title(name.clone(), p.ink, 22.).flex_1())
                    .child(icon_button(
                        p,
                        Lucide::X,
                        t.get("aria_close_menu"),
                        40.,
                        false,
                        true,
                        close,
                    )),
            )
            .child(palette);
        Some(if mobile {
            nsh_base::sheet()
                .default_open(true)
                .side(Placement::Bottom)
                .accessibility_label(name)
                .backdrop_style(move |s| s.bg(p.scrim()))
                .on_open_change(move |e: &nsh_base::SheetEvent| {
                    if matches!(e, nsh_base::SheetEvent::OpenChange(false, _)) {
                        close();
                    }
                })
                .child(body.rounded_b(px(0.)))
                .into_element()
        } else {
            nsh_base::dialog()
                .label(name)
                .on_cancel(close)
                .child(
                    view()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .child(view().absolute().inset_0().bg(p.scrim()).on_press(close))
                        .child(body),
                )
                .into_element()
        })
    })
}
