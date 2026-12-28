use std::collections::BTreeSet;

use badpiggies_editor_core::io::crypto::SaveFileType;
use badpiggies_editor_core::io::save::parser::detect_type_from_xml;
use badpiggies_editor_core::worker_protocol::{LevelFormat, WorkerRequest, WorkerResponse};
use nsh_core::prelude::*;

use crate::editor_state::{
    EditorState, Modal, UnityAssetSource, UnityBundleDocument, UnityBundleMode,
};
use crate::platform::processing;

pub(super) fn open_drop(state: Signal<EditorState>, event: &FileDropEvent) {
    let event = event.clone();
    drop(spawn(async move {
        for f in event.files {
            import_auto(state, f.name, f.data.bytes().to_vec()).await;
        }
        #[cfg(not(target_arch = "wasm32"))]
        for uri in event.uris {
            let Some(path) = url::Url::parse(&uri)
                .ok()
                .and_then(|url| url.to_file_path().ok())
            else {
                continue;
            };
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let (tx, rx) = futures_channel::oneshot::channel();
            rayon::spawn(move || {
                let _ = tx.send(std::fs::read(path));
            });
            match rx.await {
                Ok(Ok(bytes)) => import_auto(state, name, bytes).await,
                Ok(Err(e)) => state.update(|s| s.active_mut().status = format!("{name}: {e}")),
                Err(e) => state.update(|s| s.active_mut().status = e.to_string()),
            }
        }
    }));
}

pub(super) fn update_save_xml(state: Signal<EditorState>, xml: String) {
    let mut target = None;
    state.update(|s| target = s.begin_save_xml_update(xml.clone()));
    let Some((revision, file_type)) = target else {
        return;
    };
    drop(spawn(async move {
        let result = match processing::perform(WorkerRequest::ParseSave {
            file_type,
            bytes: xml.as_bytes().to_vec(),
        })
        .await
        {
            Ok(WorkerResponse::Save { data }) => Ok(data),
            Ok(_) => Err(state.with(|s| s.t().get("status_unexpected_worker_response"))),
            Err(e) => Err(e),
        };
        state.update(|s| s.finish_save_xml_update(revision, result));
    }));
}

pub async fn import_level(state: Signal<EditorState>, name: String, bytes: Vec<u8>) {
    state.update(|s| {
        s.active_mut().status = s.t().format("status_loading", &[("name", name.clone())])
    });
    let format = LevelFormat::from_path(&name).unwrap_or(LevelFormat::Bytes);
    let request = WorkerRequest::ParseLevel { bytes, format };
    match processing::perform(request).await {
        Ok(WorkerResponse::Level { level }) => state.update(|s| s.load_level(name, level)),
        Ok(_) => {
            state.update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response"))
        }
        Err(error) => state.update(|s| s.active_mut().status = error),
    }
}

pub async fn import_save(state: Signal<EditorState>, name: String, bytes: Vec<u8>) {
    state.update(|s| {
        s.active_mut().status = s.t().format("status_loading", &[("name", name.clone())])
    });
    let Some(file_type) = SaveFileType::detect(&name) else {
        state.update(|s| s.active_mut().status = s.t().get("status_unsupported_save_name"));
        return;
    };
    let request = WorkerRequest::DecryptSave { file_type, bytes };
    match processing::perform(request).await {
        Ok(WorkerResponse::Bytes { bytes }) => match String::from_utf8(bytes) {
            Ok(xml) => load_parsed_save(state, name, xml, file_type).await,
            Err(error) => state.update(|s| s.active_mut().status = error.to_string()),
        },
        Ok(_) => {
            state.update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response"))
        }
        Err(error) => state.update(|s| s.active_mut().status = error),
    }
}

pub async fn import_save_xml(state: Signal<EditorState>, name: String, bytes: Vec<u8>) {
    let xml = match String::from_utf8(bytes) {
        Ok(xml) => xml,
        Err(error) => {
            state.update(|s| s.active_mut().status = error.to_string());
            return;
        }
    };
    let Some(file_type) = SaveFileType::detect(&name).or_else(|| detect_type_from_xml(&xml)) else {
        state.update(|s| s.active_mut().status = s.t().get("status_unsupported_save_xml"));
        return;
    };
    load_parsed_save(state, name, xml, file_type).await;
}

pub(super) fn import_reference(state: Signal<EditorState>, name: String, bytes: &[u8]) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use nsh_core::image::header;

    state.update(|s| {
        if !s.active().is_level() || s.active().is_workspace_placeholder() {
            s.active_mut().status = s.t().get("reference_no_level");
            return;
        }
        if bytes.len() <= 20 * 1024 * 1024
            && let Some(mime @ ("image/png" | "image/jpeg" | "image/webp")) = header::sniff(bytes)
            && let Some((w, h)) = header::read_size(bytes)
            && (1..=40_000_000).contains(&(u64::from(w) * u64::from(h)))
        {
            let src = format!("data:{mime};base64,{}", STANDARD.encode(bytes));
            s.add_reference(name, src.into(), [w, h], s.viewport);
        } else {
            s.active_mut().status = s.t().get("reference_invalid");
        }
    });
}

pub async fn import_auto(state: Signal<EditorState>, name: String, bytes: Vec<u8>) {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.rsplit('.').next(),
        Some("png" | "jpg" | "jpeg" | "webp")
    ) {
        import_reference(state, name, &bytes);
    } else if lower.ends_with(".unity3d") {
        open_unity_bundle(state, name, bytes, UnityBundleMode::ExtractLevels).await;
    } else if lower.ends_with(".assets") {
        open_unity_assets_file(state, name, bytes, UnityBundleMode::ExtractLevels).await;
    } else if lower.ends_with(".bytes")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
        || lower.ends_with(".toml")
    {
        import_level(state, name, bytes).await;
    } else if bytes
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(b'<')
    {
        import_save_xml(state, name, bytes).await;
    } else {
        import_save(state, name, bytes).await;
    }
}

pub async fn open_unity_bundle(
    state: Signal<EditorState>,
    name: String,
    bytes: Vec<u8>,
    mode: UnityBundleMode,
) {
    state.update(|s| {
        s.active_mut().status = s.t().format("status_reading", &[("name", name.clone())])
    });
    let request = WorkerRequest::ListUnityTextAssets {
        bundle_name: name.clone(),
        bytes: bytes.clone(),
    };
    match processing::perform(request).await {
        Ok(WorkerResponse::UnityEntries { entries }) if entries.is_empty() => {
            state.update(|s| s.active_mut().status = s.t().get("status_no_level_text_assets"));
        }
        Ok(WorkerResponse::UnityEntries { entries }) => {
            let selected = if mode == UnityBundleMode::ReplaceLevel {
                BTreeSet::from([0])
            } else {
                BTreeSet::new()
            };
            state.update(|editor| {
                editor.unity_bundle = Some(UnityBundleDocument {
                    name,
                    bytes,
                    entries,
                    selected,
                    mode,
                    source: UnityAssetSource::Bundle,
                });
                editor.modal = Some(Modal::Unity3d);
                editor.menu_open = None;
            });
        }
        Ok(_) => {
            state.update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response"))
        }
        Err(error) => state.update(|s| s.active_mut().status = error),
    }
}

pub async fn open_unity_assets_file(
    state: Signal<EditorState>,
    name: String,
    bytes: Vec<u8>,
    mode: UnityBundleMode,
) {
    state.update(|s| {
        s.active_mut().status = s.t().format("status_reading", &[("name", name.clone())])
    });
    let request = WorkerRequest::ListUnitySerializedFileLevels {
        asset_name: name.clone(),
        bytes: bytes.clone(),
    };
    match processing::perform(request).await {
        Ok(WorkerResponse::UnityEntries { entries }) if entries.is_empty() => {
            state.update(|s| {
                s.active_mut().status = s.t().get("status_no_level_text_assets_in_file")
            });
        }
        Ok(WorkerResponse::UnityEntries { entries }) => {
            let selected = if mode == UnityBundleMode::ReplaceLevel {
                BTreeSet::from([0])
            } else {
                BTreeSet::new()
            };
            state.update(|editor| {
                editor.unity_bundle = Some(UnityBundleDocument {
                    name,
                    bytes,
                    entries,
                    selected,
                    mode,
                    source: UnityAssetSource::SerializedFile,
                });
                editor.modal = Some(Modal::Unity3d);
                editor.menu_open = None;
            });
        }
        Ok(_) => {
            state.update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response"))
        }
        Err(error) => state.update(|s| s.active_mut().status = error),
    }
}

pub fn extract_unity_levels(state: Signal<EditorState>) {
    let mut request = None;
    state.update(|s| request = s.take_unity_extraction());
    let Some(request) = request else { return };
    drop(spawn(async move {
        match processing::perform(request).await {
            Ok(WorkerResponse::ExtractedUnityTextAssets { assets }) => {
                for asset in assets {
                    import_level(state, level_file_name(&asset.display_name), asset.bytes).await;
                }
            }
            Ok(_) => state
                .update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response")),
            Err(error) => state.update(|s| s.active_mut().status = error),
        }
    }));
}

pub(super) fn camera_ready(state: Signal<EditorState>) -> bool {
    if state.with_untracked(EditorState::can_export_camera) {
        return true;
    }
    state.update(|s| {
        if !s.show_preview_route {
            s.toggle_camera_panel();
        }
        s.active_mut().status = s.t().get("camera_minimum");
    });
    false
}

pub fn replace_unity_level(state: Signal<EditorState>) {
    if !camera_ready(state) {
        return;
    }
    drop(spawn(async move {
        let Some((revision, level, source, asset_name, asset_bytes, entry)) =
            state.with_untracked(|editor| {
                let level = editor.active().level.clone()?;
                let bundle = editor.unity_bundle.as_ref()?;
                let entry = bundle
                    .selected
                    .first()
                    .and_then(|i| bundle.entries.get(*i))
                    .cloned()?;
                Some((
                    editor.active().revision,
                    level,
                    bundle.source,
                    bundle.name.clone(),
                    bundle.bytes.clone(),
                    entry,
                ))
            })
        else {
            return;
        };
        let request = WorkerRequest::SerializeLevel {
            level,
            format: LevelFormat::Bytes,
        };
        let level_bytes = match processing::perform(request).await {
            Ok(WorkerResponse::Bytes { bytes }) => bytes,
            Ok(_) => {
                state.update(|s| {
                    s.active_mut().status = s.t().get("status_unexpected_worker_response")
                });
                return;
            }
            Err(error) => {
                state.update(|s| s.active_mut().status = error);
                return;
            }
        };
        let request = match source {
            UnityAssetSource::Bundle => WorkerRequest::ReplaceUnityTextAsset {
                bytes: asset_bytes,
                entry,
                replacement: level_bytes,
            },
            UnityAssetSource::SerializedFile => {
                WorkerRequest::ReplaceUnitySerializedFileTextAsset {
                    bytes: asset_bytes,
                    entry,
                    replacement: level_bytes,
                }
            }
        };
        match processing::perform(request).await {
            Ok(WorkerResponse::Bytes { bytes }) => {
                state.update(|s| s.modal = None);
                state.update(|s| s.unity_bundle = None);
                let extension = match source {
                    UnityAssetSource::Bundle => "unity3d",
                    UnityAssetSource::SerializedFile => "assets",
                };
                export_bytes(state, Some(revision), asset_name, bytes, extension).await;
            }
            Ok(_) => {
                state.update(|s| {
                    s.active_mut().status = s.t().get("status_unexpected_worker_response")
                });
            }
            Err(error) => state.update(|s| s.active_mut().status = error),
        }
    }));
}

pub fn export_level(state: Signal<EditorState>, format: LevelFormat) {
    if format == LevelFormat::Bytes && !camera_ready(state) {
        return;
    }
    drop(spawn(async move {
        let Some((revision, level, file_name)) = state.with_untracked(|s| {
            let tab = s.active();
            Some((
                tab.revision,
                tab.level.clone()?,
                format.export_name(&tab.file_name),
            ))
        }) else {
            return;
        };
        let request = WorkerRequest::SerializeLevel { level, format };
        match processing::perform(request).await {
            Ok(WorkerResponse::Bytes { bytes }) => {
                export_bytes(state, Some(revision), file_name, bytes, format.extension()).await;
            }
            Ok(_) => state
                .update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response")),
            Err(error) => state.update(|s| s.active_mut().status = error),
        }
    }));
}

pub fn export_save(state: Signal<EditorState>) {
    drop(spawn(async move {
        let Some((revision, (file_name, extension), file_type, xml)) = state.with_untracked(|s| {
            let tab = s.active();
            let save = tab.save.as_ref()?;
            Some((
                tab.revision,
                save.export_name(&tab.file_name, false),
                save.file_type,
                save.xml.as_bytes().to_vec(),
            ))
        }) else {
            return;
        };
        let request = WorkerRequest::EncryptSave {
            file_type,
            bytes: xml,
        };
        match processing::perform(request).await {
            Ok(WorkerResponse::Bytes { bytes }) => {
                export_bytes(state, Some(revision), file_name, bytes, extension).await;
            }
            Ok(_) => state
                .update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response")),
            Err(error) => state.update(|s| s.active_mut().status = error),
        }
    }));
}

pub fn export_save_xml(state: Signal<EditorState>) {
    drop(spawn(async move {
        let Some((revision, name, xml)) = state.with_untracked(|s| {
            let tab = s.active();
            let save = tab.save.as_ref()?;
            Some((
                tab.revision,
                save.export_name(&tab.file_name, true).0,
                save.xml.as_bytes().to_vec(),
            ))
        }) else {
            return;
        };
        export_bytes(state, Some(revision), name, xml, "xml").await;
    }));
}

pub fn export_logs(state: Signal<EditorState>, visible: String) {
    drop(spawn(async move {
        export_bytes(
            state,
            None,
            "badpiggies-editor.log".into(),
            visible.into_bytes(),
            "log",
        )
        .await;
    }));
}

async fn export_bytes(
    state: Signal<EditorState>,
    revision: Option<u64>,
    name: String,
    bytes: Vec<u8>,
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))] extension: &'static str,
) {
    #[cfg(target_arch = "wasm32")]
    let result = crate::platform::download::download(name, bytes).await;
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let export_filter = state.with_untracked(|s| s.t().get("filter_export"));
        use nsh_core::file_dialog::{FileDialog, FileFilter};
        let dialog = FileDialog::new()
            .file_name(name)
            .filter(FileFilter::new(export_filter, [extension]));
        match dialog.save_file().await {
            Ok(None) => return,
            Err(e) => Err(e),
            Ok(Some(path)) => blocking(move || std::fs::write(path, bytes))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string())),
        }
    };
    state.update(|s| s.finish_export(revision, result));
}

fn level_file_name(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".bytes") {
        name.to_string()
    } else {
        format!("{name}.bytes")
    }
}

async fn load_parsed_save(
    state: Signal<EditorState>,
    name: String,
    xml: String,
    file_type: SaveFileType,
) {
    let request = WorkerRequest::ParseSave {
        file_type,
        bytes: xml.as_bytes().to_vec(),
    };
    match processing::perform(request).await {
        Ok(WorkerResponse::Save { data }) => {
            state.update(|s| s.load_save_parsed(name, xml, file_type, Ok(data)));
        }
        Ok(_) => {
            state.update(|s| s.active_mut().status = s.t().get("status_unexpected_worker_response"))
        }
        Err(error) => state.update(|s| s.load_save_parsed(name, xml, file_type, Err(error))),
    }
}
