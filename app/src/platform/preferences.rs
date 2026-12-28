use crate::editor_state::ThemePreference;
use crate::i18n::locale::Language;
use nsh_core::storage::Storage;

const THEME: &str = "theme";
const LANGUAGE: &str = "language";
const PANELS: [&str; 2] = ["objects.width", "properties.width"];

pub fn panel_width(index: usize) -> Option<f32> {
    Storage::get_item(PANELS[index])?
        .parse::<u16>()
        .ok()
        .map(f32::from)
}

pub fn set_panel_width(index: usize, width: f32) {
    if let Err(e) = Storage::set_item(PANELS[index], width.round().to_string()) {
        log::warn!("Could not save panel width: {e}");
    }
}

pub fn read_theme_preference() -> ThemePreference {
    Storage::get_item(THEME)
        .map(|value| ThemePreference::from_code(&value))
        .unwrap_or(ThemePreference::System)
}

pub fn save_theme_preference(theme: ThemePreference) -> Result<(), String> {
    Storage::set_item(THEME, theme.code()).map_err(|error| error.to_string())
}

pub fn read_language_preference() -> Option<Language> {
    let tag = Storage::get_item(LANGUAGE)?;
    Language::all()
        .iter()
        .copied()
        .find(|lang| lang.locale().as_str() == tag)
}

pub fn save_language_preference(language: Language) -> Result<(), String> {
    Storage::set_item(LANGUAGE, language.locale().as_str()).map_err(|error| error.to_string())
}
