use badpiggies_editor_core::data::runtime_assets::install_runtime_assets;

pub const REQUIRED_RUNTIME_ASSETS: &[&str] = &[
    "data/Bad-Piggies-2.3.6-Unity-Windows.unitypackage",
    "ui/app-icon.png",
    "locales/zh-CN.toml",
    "locales/en.toml",
    "locales/es-ES.toml",
    "locales/fr-FR.toml",
    "locales/ru-RU.toml",
    "shader/e2d__curve.wgsl",
    "shader/_custom__unlit_color_geometry__terrain_fill.wgsl",
    "shader/unlit__transparent_cutout__sprite.wgsl",
    "shader/_custom__unlit_colortransparent_geometry__sprite.wgsl",
    "shader/_custom__unlit_monochrome.wgsl",
    "shader/_custom__unlit_color_geometry.wgsl",
    "shader/_custom__unlit_colortransparent_geometry.wgsl",
    "shader/_custom__unlit_alpha8bit_color.wgsl",
    "shader/unlit__transparent.wgsl",
    "shader/unlit__transparent_cutout.wgsl",
    "shader/depth_mask__unlit_transparent_cg__runtime.wgsl",
    "shader/depth_mask__maskoverlay__runtime.wgsl",
    "shader/depth_mask__maskoverlaynv__runtime.wgsl",
];

#[cfg(not(target_arch = "wasm32"))]
const RUNTIME_ASSETS_DIR_ENV: &str = "BP_EDITOR_RUNTIME_ASSETS_DIR";
#[cfg(not(target_arch = "wasm32"))]
const EXTERNAL_UNITYPACKAGE_PATH_ENV: &str = "BP_EDITOR_EXTERNAL_UNITYPACKAGE_PATH";

#[cfg(not(target_arch = "wasm32"))]
fn runtime_asset_candidates() -> Vec<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Some(configured) = std::env::var_os(RUNTIME_ASSETS_DIR_ENV) {
        candidates.push(std::path::PathBuf::from(configured));
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        // NSH keeps the paths from nsh.json relative to its own assets root.
        #[cfg(target_os = "macos")]
        let resources = directory.parent().unwrap_or(directory).join("Resources");
        #[cfg(not(target_os = "macos"))]
        let resources = directory;
        candidates.push(resources.join("nsh/assets/assets"));
        candidates.push(directory.join("assets"));
    }
    candidates.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("app/assets"));
        candidates.push(cwd.join("assets"));
    }
    candidates.dedup();
    candidates
}

#[cfg(not(target_arch = "wasm32"))]
fn package_override(relative: &str) -> Option<std::path::PathBuf> {
    (relative == "data/Bad-Piggies-2.3.6-Unity-Windows.unitypackage")
        .then(|| std::env::var_os(EXTERNAL_UNITYPACKAGE_PATH_ENV).map(std::path::PathBuf::from))
        .flatten()
}

#[cfg(not(target_arch = "wasm32"))]
fn has_required_assets(root: &std::path::Path) -> bool {
    REQUIRED_RUNTIME_ASSETS.iter().all(|relative| {
        package_override(relative)
            .map_or_else(|| root.join(relative).is_file(), |path| path.is_file())
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn runtime_assets_root() -> Result<std::path::PathBuf, String> {
    let candidates = runtime_asset_candidates();
    candidates
        .iter()
        .find(|candidate| candidate.is_dir() && has_required_assets(candidate))
        .cloned()
        .ok_or_else(|| {
            format!(
                "runtime assets directory not found; tried:\n{}",
                candidates
                    .iter()
                    .map(|path| format!("  - {}", path.display()))
                    .collect::<Vec<_>>()
                    .join("\n")
            )
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn runtime_asset_path(root: &std::path::Path, relative: &str) -> std::path::PathBuf {
    package_override(relative).unwrap_or_else(|| root.join(relative))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn preload_required_runtime_assets() -> Result<(), String> {
    let root = runtime_assets_root()?;

    let assets = REQUIRED_RUNTIME_ASSETS
        .iter()
        .map(|relative| {
            let path = runtime_asset_path(&root, relative);
            std::fs::read(&path)
                .map(|bytes| ((*relative).to_string(), bytes))
                .map_err(|error| format!("failed to read {}: {error}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::i18n::locale::install(&assets)?;
    install_runtime_assets(assets);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
async fn fetch_runtime_asset(window: &web_sys::Window, url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    // A connection can be reset during either fetch or body transfer. Retry a
    // transport failure once; a missing deployment asset is not transient.
    let mut attempt = 0;
    loop {
        attempt += 1;
        let result = match JsFuture::from(window.fetch_with_str(url)).await {
            Ok(response) => {
                let response: web_sys::Response =
                    response.dyn_into().map_err(|_| "invalid fetch response")?;
                if !response.ok() {
                    return Err(format!(
                        "HTTP {} {}",
                        response.status(),
                        response.status_text()
                    ));
                }
                JsFuture::from(
                    response
                        .array_buffer()
                        .map_err(|_| "invalid response body")?,
                )
                .await
            }
            Err(e) => Err(e),
        };
        match result {
            Ok(buffer) => return Ok(js_sys::Uint8Array::new(&buffer).to_vec()),
            Err(_) if attempt == 1 => continue,
            Err(e) => {
                return Err(e
                    .dyn_ref::<js_sys::Error>()
                    .map(|e| String::from(e.message()))
                    .unwrap_or_else(|| "network request failed".into()));
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub async fn preload_required_runtime_assets_with_progress<F>(
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(usize, usize, &str),
{
    use futures_util::{StreamExt, stream};
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or_else(|| "browser window is unavailable".to_string())?;
    let asset_root = crate::app_view::APP_ASSETS.to_string();
    let asset_root = asset_root.trim_end_matches('/');
    let host = &window;
    let mut requests = stream::iter(REQUIRED_RUNTIME_ASSETS.iter().copied())
        .map(|relative| async move {
            let bytes = fetch_runtime_asset(host, &format!("{asset_root}/{relative}")).await;
            (relative, bytes)
        })
        .buffer_unordered(4);
    let total = REQUIRED_RUNTIME_ASSETS.len();
    let mut assets = Vec::with_capacity(total);
    let mut failures = Vec::new();
    let mut pending_locales = REQUIRED_RUNTIME_ASSETS
        .iter()
        .filter(|name| name.starts_with("locales/"))
        .count();
    on_progress(0, total, "");
    while let Some((relative, result)) = requests.next().await {
        match result {
            Ok(bytes) => {
                assets.push((relative.to_string(), bytes));
                if relative.starts_with("locales/") {
                    pending_locales -= 1;
                    if pending_locales == 0 {
                        crate::i18n::locale::install(&assets)?;
                    }
                }
                on_progress(assets.len(), total, relative);
            }
            Err(error) => failures.push(format!("{relative}: {error}")),
        }
    }

    if !failures.is_empty() {
        return Err(format!(
            "runtime asset preload failed:\n{}",
            failures.join("\n")
        ));
    }
    let document = window.document().ok_or("browser document is unavailable")?;
    let head = document.head().ok_or("document head is unavailable")?;
    for name in [
        "canvas_touch_navigation.js",
        "editor_canvas.js",
        "contraption_preview.js",
    ] {
        let script: web_sys::HtmlScriptElement = document
            .create_element("script")
            .map_err(|e| format!("{e:?}"))?
            .unchecked_into();
        let loaded = js_sys::Promise::new(&mut |resolve, reject| {
            script.set_onload(Some(&resolve));
            script.set_onerror(Some(&reject));
        });
        script.set_src(&format!(
            "{asset_root}/{name}?v={}",
            env!("CARGO_PKG_VERSION")
        ));
        head.append_child(&script).map_err(|e| format!("{e:?}"))?;
        let result = JsFuture::from(loaded).await;
        script.set_onload(None);
        script.set_onerror(None);
        result.map_err(|_| format!("failed to load {asset_root}/{name}"))?;
    }
    install_runtime_assets(assets);
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::REQUIRED_RUNTIME_ASSETS;

    #[test]
    fn manifest_asset_directory_is_complete() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let missing = REQUIRED_RUNTIME_ASSETS
            .iter()
            .filter(|relative| !root.join(relative).is_file())
            .collect::<Vec<_>>();
        assert!(missing.is_empty(), "missing runtime assets: {missing:?}");
    }
}
