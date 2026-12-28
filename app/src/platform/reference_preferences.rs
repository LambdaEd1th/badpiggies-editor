use crate::editor_state::ThemePreference;

const KEY: &str = "badpiggies-dioxus-reference.theme";

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn read_theme_preference() -> ThemePreference {
    storage()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .map(|s| ThemePreference::from_code(&s))
        .unwrap_or(ThemePreference::System)
}

pub fn save_theme_preference(theme: ThemePreference) -> Result<(), String> {
    storage()
        .ok_or("localStorage unavailable")?
        .set_item(KEY, theme.code())
        .map_err(|e| format!("{e:?}"))
}
