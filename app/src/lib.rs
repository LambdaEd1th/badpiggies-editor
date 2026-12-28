#[cfg(not(target_arch = "wasm32"))]
mod cli;
mod dialog_content;
pub mod editor_state;
pub mod i18n;
pub mod platform {
    #[cfg(target_arch = "wasm32")]
    pub mod download;
    pub mod logs;
    pub mod preferences;
    pub mod processing;
    pub mod runtime_assets;
}
#[cfg(target_arch = "wasm32")]
mod app_view {
    pub const APP_ASSETS: &str = "./assets";
}
mod shell;

use nsh_core::prelude::*;

#[native_module("badpiggies/editor")]
fn native(registry: &mut Registry) {
    // NSH's generated desktop main registers the module before opening the UI.
    // The descriptor and development hosts also register it with their own flags.
    #[cfg(not(target_arch = "wasm32"))]
    if cli::requested()
        && let Some(code) = cli::dispatch()
    {
        std::process::exit(code.into());
    }
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    shell::init_theme();
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nsh_core::{
            desktop::QuitMode,
            element::desktop::{set_quit_mode, window},
        };
        set_quit_mode(QuitMode::LastWindowClosed);
        window()
            .id("main")
            .title("Bad Piggies Editor")
            .restore_bounds(true)
            .content(shell::startup::start)
    }
    #[cfg(target_arch = "wasm32")]
    {
        shell::startup::start()
    }
}

#[native_components(macos)]
fn register_components(components: &nsh_platform_macos::Components) {
    shell::stage::register(components);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    use nsh_platform_linux as host;
    #[cfg(target_os = "macos")]
    use nsh_platform_macos as host;
    #[cfg(target_os = "windows")]
    use nsh_platform_windows as host;
    use std::process::Termination;
    const APP_ID: &str = "io.github.lambdaed1th.badpiggies-editor";
    if let Some(code) = cli::dispatch() {
        return code.into();
    }
    platform::logs::install(APP_ID);
    #[cfg(target_os = "macos")]
    host::set_components(__nsh_native_components_macos);
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../nsh.json")).expect("valid NSH manifest");
    let root = host::Root::of::<App>()
        .app_id(APP_ID)
        .main_window_json(&manifest["window"].to_string())
        .capabilities_json(&manifest["capabilities"].to_string());
    host::run_app(
        host::AppSource::Rust(root),
        host::AppOptions {
            title: "Bad Piggies Editor".into(),
            app_id: APP_ID.into(),
            ..Default::default()
        },
    )
    .report()
}
