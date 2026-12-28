use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use badpiggies_editor_core::renderer_protocol::ViewportLabels;
use nsh_core::{i18n::Translations, platform::Locale};

static CATALOG: OnceLock<Translations> = OnceLock::new();

pub(crate) fn install(assets: &[(String, Vec<u8>)]) -> Result<(), String> {
    let mut languages = HashMap::new();
    for (path, bytes) in assets {
        let Some(tag) = path
            .strip_prefix("locales/")
            .and_then(|p| p.strip_suffix(".toml"))
        else {
            continue;
        };
        if Locale::parse(tag).is_none_or(|locale| locale.as_str() != tag) {
            return Err(format!("{path}: invalid locale tag"));
        }
        let messages: HashMap<String, String> =
            toml::from_slice(bytes).map_err(|e| format!("{path}: {e}"))?;
        if messages
            .get("locale_native_name")
            .is_none_or(|s| s.is_empty())
        {
            return Err(format!("{path}: missing locale_native_name"));
        }
        languages.insert(tag.to_owned(), messages);
    }
    if !languages.contains_key("en") {
        return Err("missing English fallback: locales/en.toml".into());
    }
    CATALOG.get_or_init(move || Translations::from_map(languages));
    Ok(())
}

pub(crate) fn try_translations() -> Option<&'static Translations> {
    CATALOG.get()
}

pub(crate) fn translations() -> &'static Translations {
    try_translations().expect("translations must be installed during asset preload")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Language(usize);

/// A locale-bound view of the NSH catalog, also usable outside a UI surface.
pub struct I18n {
    locale: Locale,
    display_name: String,
    pub(crate) viewport: ViewportLabels,
}

impl I18n {
    pub fn get(&self, key: &str) -> String {
        self.format(key, &[])
    }

    pub fn format(&self, key: &str, values: &[(&str, String)]) -> String {
        translations().translate(self.locale.as_str(), key, values)
    }

    pub fn fmt_status_loaded(&self, obj_count: usize, root_count: usize) -> String {
        self.format(
            "status_loaded",
            &[
                ("obj_count", obj_count.to_string()),
                ("root_count", root_count.to_string()),
            ],
        )
    }
}

static LOCALES: LazyLock<Vec<I18n>> = LazyLock::new(|| {
    let catalog = translations();
    catalog
        .locales()
        .iter()
        .map(|tag| {
            let get = |key| catalog.translate(tag, key, &[]);
            I18n {
                locale: Locale::parse(tag).expect("validated at preload"),
                display_name: get("locale_native_name"),
                viewport: ViewportLabels {
                    ground: get("menu_physics_ground"),
                    camera_limits: get("prop_camera_limits"),
                    build_view_bounds: get("prop_build_view_bounds"),
                    goal_area_view: get("prop_goal_area_view"),
                },
            }
        })
        .collect()
});

impl Language {
    pub fn i18n(self) -> &'static I18n {
        &LOCALES[self.0]
    }

    pub fn display_name(self) -> &'static str {
        &self.i18n().display_name
    }

    pub fn locale(self) -> Locale {
        self.i18n().locale
    }

    pub fn all() -> &'static [Language] {
        static ALL: LazyLock<Vec<Language>> =
            LazyLock::new(|| (0..LOCALES.len()).map(Language).collect());
        &ALL
    }

    pub fn from_preferred(tags: impl IntoIterator<Item = Locale>) -> Self {
        let locales = Self::all();
        for tag in tags {
            if let Some(lang) = locales.iter().find(|l| l.locale() == tag).or_else(|| {
                locales
                    .iter()
                    .find(|l| l.locale().language() == tag.language())
            }) {
                return *lang;
            }
        }
        *locales
            .iter()
            .find(|l| l.locale().as_str() == "en")
            .expect("validated at preload")
    }

    pub fn from_system() -> Self {
        Self::from_preferred(sys_locale::get_locales().filter_map(|s| Locale::parse(&s)))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn project_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn locale_dir() -> PathBuf {
        project_root().join("assets/locales")
    }

    fn source_dir() -> PathBuf {
        project_root().join("src")
    }

    fn dictionary(path: &Path) -> std::collections::BTreeMap<String, String> {
        toml::from_slice(&fs::read(path).unwrap())
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    fn locale_keys(path: &Path) -> BTreeSet<String> {
        dictionary(path).into_keys().collect()
    }

    fn locale_files() -> Vec<PathBuf> {
        let mut files: Vec<_> = fs::read_dir(locale_dir())
            .expect("failed to read locale dir")
            .map(|entry| entry.expect("failed to read locale dir entry").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
            .collect();
        files.sort();
        files
    }

    fn collect_source_texts(dir: &Path, texts: &mut Vec<String>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.display()))
            .map(|entry| entry.expect("failed to read source dir entry").path())
            .collect();
        entries.sort();

        for path in entries {
            if path.is_dir() {
                collect_source_texts(&path, texts);
                continue;
            }

            if path.extension().is_some_and(|ext| ext == "rs") {
                texts.push(
                    fs::read_to_string(&path).unwrap_or_else(|error| {
                        panic!("failed to read {}: {error}", path.display())
                    }),
                );
            }
        }
    }

    fn used_locale_keys(keys: &BTreeSet<String>) -> BTreeSet<String> {
        let mut texts = Vec::new();
        for module in ["shell", "editor_state"] {
            collect_source_texts(&source_dir().join(module), &mut texts);
        }

        keys.iter()
            .filter(|key| {
                let needle = format!("\"{key}\"");
                texts.iter().any(|text| text.contains(&needle))
            })
            .cloned()
            .collect()
    }

    fn referenced_literal_locale_keys() -> BTreeSet<String> {
        let mut texts = Vec::new();
        collect_source_texts(&source_dir(), &mut texts);
        let mut referenced = BTreeSet::new();

        for text in texts {
            for marker in [".get(\"", ".format(\""] {
                let mut remaining = text.as_str();
                while let Some(start) = remaining.find(marker) {
                    let value = &remaining[start + marker.len()..];
                    let Some(end) = value.find('"') else {
                        break;
                    };
                    referenced.insert(value[..end].to_string());
                    remaining = &value[end + 1..];
                }
            }
        }

        referenced
    }

    #[test]
    fn locale_key_sets_match_english_baseline() {
        let locale_files = locale_files();
        let english_path = locale_dir().join("en.toml");
        let english_keys = locale_keys(&english_path);

        for path in locale_files {
            let keys = locale_keys(&path);
            assert_eq!(
                keys,
                english_keys,
                "locale key set mismatch for {}",
                path.display()
            );
        }
    }

    #[test]
    fn placeholders_match_english_and_are_substituted_by_nsh() {
        fn names(s: &str) -> BTreeSet<&str> {
            s.split("%{")
                .skip(1)
                .map(|s| s.split_once('}').expect("closed placeholder").0)
                .collect()
        }
        let english = dictionary(&locale_dir().join("en.toml"));
        for path in locale_files() {
            let dict = dictionary(&path);
            let tag = path.file_stem().unwrap().to_str().unwrap();
            let ns = nsh_core::i18n::Translations::from_map(
                [(tag.to_owned(), dict.clone().into_iter().collect())].into(),
            );
            for (key, pattern) in dict {
                let params = names(&pattern);
                assert_eq!(params, names(&english[&key]), "{tag}.{key}");
                let args: Vec<_> = params.iter().map(|name| (*name, "42".into())).collect();
                let rendered = ns.translate(tag, &key, &args);
                assert!(!rendered.contains("%{"), "{tag}.{key}: {rendered}");
                if !args.is_empty() {
                    assert!(rendered.contains("42"), "{tag}.{key}");
                }
            }
        }
    }

    #[test]
    fn regional_language_selection_and_english_fallback() {
        use super::*;
        let assets: Vec<_> = locale_files()
            .iter()
            .map(|path| {
                (
                    format!("locales/{}", path.file_name().unwrap().to_str().unwrap()),
                    fs::read(path).unwrap(),
                )
            })
            .collect();
        install(&assets).unwrap();
        let french = Language::from_preferred([Locale::parse("fr_CA").unwrap()]);
        assert_eq!(french.locale().as_str(), "fr-FR");
        let next = Language::from_preferred([
            Locale::parse("ar-EG").unwrap(),
            Locale::parse("es-MX").unwrap(),
        ]);
        assert_eq!(next.locale().as_str(), "es-ES");
        let english = Language::from_preferred([Locale::parse("ar").unwrap()]);
        assert_eq!(english.locale().as_str(), "en");
        assert_eq!(
            translations().translate("ja-JP", "hud_zoom", &[]),
            english.i18n().get("hud_zoom")
        );
        let zh = Language::from_preferred([Locale::parse("zh-Hans-CN").unwrap()]);
        assert_eq!(zh.i18n().get("hud_zoom"), "缩放");
        assert_eq!(
            zh.i18n().fmt_status_loaded(43, 15),
            "已加载: 43 个对象, 15 个根节点"
        );
    }

    #[test]
    fn literal_ui_locale_references_exist() {
        let english_keys = locale_keys(&locale_dir().join("en.toml"));
        let missing = referenced_literal_locale_keys()
            .difference(&english_keys)
            .cloned()
            .collect::<Vec<_>>();
        assert!(missing.is_empty(), "missing UI locale keys: {missing:?}");
    }

    #[test]
    fn generated_ui_locale_keys_exist() {
        let keys = locale_keys(&locale_dir().join("en.toml"));
        for theme in crate::editor_state::ThemePreference::ALL {
            assert!(keys.contains(&format!("theme_{}", theme.code())));
        }
        for preset in [
            "circle",
            "perfect_circle",
            "rectangle",
            "square",
            "equilateral_triangle",
        ] {
            assert!(keys.contains(&format!("tool_terrain_preset_{preset}")));
        }
    }

    #[test]
    fn editor_uses_core_localized_labels() {
        let english_path = locale_dir().join("en.toml");
        let keys = locale_keys(&english_path);
        let used_keys = used_locale_keys(&keys);
        for required in [
            "menu_file",
            "menu_edit",
            "menu_view",
            "menu_open_level",
            "menu_open_save",
            "menu_export_level",
            "menu_undo",
            "menu_redo",
            "panel_object_list",
            "panel_properties",
            "status_welcome",
        ] {
            assert!(
                used_keys.contains(required),
                "Editor does not reference required locale key: {required}"
            );
        }
    }
}
