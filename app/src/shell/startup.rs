use super::*;
use crate::platform::runtime_assets;

#[derive(Clone, PartialEq)]
enum Phase {
    Assets {
        loaded: usize,
        total: usize,
        name: String,
    },
    #[cfg(target_arch = "wasm32")]
    Workers,
    Failed(String),
    Ready,
}

fn loading() -> Phase {
    Phase::Assets {
        loaded: 0,
        total: runtime_assets::REQUIRED_RUNTIME_ASSETS.len(),
        name: String::new(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn preload(_phase: Signal<Phase>) -> Result<(), String> {
    blocking(runtime_assets::preload_required_runtime_assets)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(target_arch = "wasm32")]
async fn preload(phase: Signal<Phase>) -> Result<(), String> {
    runtime_assets::preload_required_runtime_assets_with_progress(|loaded, total, name| {
        phase.set(Phase::Assets {
            loaded,
            total,
            name: name.into(),
        });
    })
    .await?;
    phase.set(Phase::Workers);
    crate::platform::processing::warm_up().await
}

pub(crate) fn start() -> impl IntoElement {
    #[cfg(target_arch = "wasm32")]
    log::info!("Starting Bad Piggies Editor {}", env!("CARGO_PKG_VERSION"));
    let progress = signal(loading());
    let launch = move || {
        progress.set(loading());
        drop(spawn(async move {
            progress.set(match preload(progress).await {
                Ok(()) => {
                    global::<nsh_core::i18n::Translations>()
                        .set(crate::i18n::locale::translations().clone());
                    Phase::Ready
                }
                Err(error) => Phase::Failed(error),
            });
        }));
    };
    launch();
    #[cfg(not(target_arch = "wasm32"))]
    let owner = Owner::current();
    dynamic(move || {
        let phase = progress.get();
        if phase == Phase::Ready {
            return workspace().into_element();
        }
        let p = Palette::new(dark());
        let locale = crate::i18n::locale::try_translations().map(|_| preferred_language().i18n());
        let (status, detail, percent) = match phase {
            Phase::Assets {
                loaded,
                total,
                name,
            } => (
                locale
                    .map(|t| t.get("startup_assets"))
                    .unwrap_or_else(|| "Loading assets".into()),
                if name.is_empty() {
                    String::new()
                } else {
                    format!("{loaded} / {total}    {name}")
                },
                Some(100. * loaded as f32 / total.max(1) as f32),
            ),
            #[cfg(target_arch = "wasm32")]
            Phase::Workers => (
                locale.map(|t| t.get("startup_workers")).unwrap_or_default(),
                String::new(),
                Some(100.),
            ),
            Phase::Failed(error) => (
                locale
                    .map(|t| t.get("startup_failed"))
                    .unwrap_or_else(|| "Startup failed".into()),
                error,
                None,
            ),
            Phase::Ready => unreachable!(),
        };
        let width = (window().width.0 - 48.).clamp(1., 368.);
        let mut body = view()
            .w(px(width))
            .items_center()
            .gap(px(16.))
            .child(image(icons::logo()).w(px(76.)).h(px(76.)).rounded(px(22.)))
            .child(title("Bad Piggies Editor", p.ink, 24.).text_center());
        if let Some(value) = percent {
            body = body.child(
                nsh_base::progress()
                    .value(value)
                    .indeterminate(cfg!(not(target_arch = "wasm32")))
                    .w_full()
                    .accessibility_label(status.clone())
                    .track_style(move |s| s.bg(rgb(p.control)).w_full().h(px(9.)).rounded(px(5.)))
                    .indicator_style(move |s| s.bg(rgb(p.accent)).h_full().rounded(px(5.))),
            );
        }
        body = body
            .child(
                title(
                    status,
                    if percent.is_some() { p.accent } else { p.error },
                    15.,
                )
                .text_center(),
            )
            .child(
                scroll()
                    .w_full()
                    .max_h(px((window().height.0 * 0.25).min(180.)))
                    .child(label(detail, p.muted, 13.).text_center()),
            );
        if percent.is_none() {
            let retry = locale
                .map(|t| t.get("common_retry"))
                .unwrap_or_else(|| "Retry".into());
            body = body.child(command(
                Lucide::RefreshCw,
                retry,
                (p.accent, p.on_accent),
                44.,
                move || {
                    #[cfg(not(target_arch = "wasm32"))]
                    owner.run(launch);
                    #[cfg(target_arch = "wasm32")]
                    if let Some(window) = web_sys::window() {
                        let _ = window.location().reload();
                    }
                },
            ));
        }
        view()
            .size_full()
            .items_center()
            .justify_center()
            .bg(rgb(p.stage))
            .child(body)
            .into_element()
    })
}
