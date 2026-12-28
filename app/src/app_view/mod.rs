pub mod canvas;

use dioxus::prelude::*;

use crate::components::EditorShell;
use crate::editor_state::{CanvasPointerState, EditorState};

const APP_CSS: Asset = asset!(
    "/assets/dioxus.css",
    AssetOptions::css().with_static_head(true)
);

pub(crate) const APP_ASSETS: Asset = asset!("/assets", AssetOptions::folder());

#[allow(non_snake_case)]
pub fn App() -> Element {
    use_context_provider(|| {
        let mut state = EditorState::default();
        state.theme = crate::platform::read_theme_preference();
        Signal::new(state)
    });
    use_context_provider(|| Signal::new(CanvasPointerState::default()));
    use_effect(crate::platform::startup::finish);
    rsx! {
        document::Title { "Bad Piggies Editor" }
        document::Link { rel: "stylesheet", href: APP_CSS }
        EditorShell {}
    }
}
