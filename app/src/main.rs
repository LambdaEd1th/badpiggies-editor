#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
fn main() -> impl std::process::Termination {
    badpiggies_editor_app::run()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod app_actions;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod app_view;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod components;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod dialog_content;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod editor_state;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod i18n;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod platform;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn main() {
    console_error_panic_hook::set_once();
    platform::log_buffer::init_wasm(log::LevelFilter::Debug);
    log::info!(
        "Bad Piggies Editor v{} starting on WebAssembly",
        env!("CARGO_PKG_VERSION")
    );
    wasm_bindgen_futures::spawn_local(async {
        match platform::runtime_assets::preload_required_runtime_assets_with_progress(
            platform::startup::update_assets,
        )
        .await
        {
            Ok(()) => {
                log::info!("Runtime assets loaded");
                platform::startup::set_stage("Starting background workers...", "", Some(100.0));
                match platform::processing::warm_up().await {
                    Ok(()) => {
                        log::info!("Processing Worker pool is ready");
                        platform::startup::set_stage("Starting editor...", "", Some(100.0));
                        dioxus::launch(app_view::App);
                    }
                    Err(error) => {
                        log::error!("Processing Worker startup failed: {error}");
                        platform::startup::fail(&format!(
                            "Processing Worker startup failed: {error}"
                        ));
                    }
                }
            }
            Err(error) => {
                log::error!("Runtime asset preload failed: {error}");
                platform::startup::fail(&error);
            }
        }
    });
}

// The Native Shell Web packager hosts the library component, not this binary.
#[cfg(all(target_arch = "wasm32", not(feature = "web")))]
fn main() {}
