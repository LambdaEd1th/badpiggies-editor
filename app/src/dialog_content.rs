pub(crate) const AUTHOR_NAME: &str = "LambdaEd1th";
pub(crate) const AUTHOR_URL: &str = "https://space.bilibili.com/8217621";
pub(crate) const GITHUB_URL: &str = "https://github.com/LambdaEd1th/badpiggies-editor";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShortcutSpec {
    pub(crate) label_key: &'static str,
    pub(crate) keys: &'static [&'static str],
}

pub(crate) const EDITING_SHORTCUTS: &[ShortcutSpec] = &[
    ShortcutSpec {
        label_key: "shortcuts_undo_action",
        keys: &["⌘", "Z"],
    },
    ShortcutSpec {
        label_key: "shortcuts_redo_action",
        keys: &["⌘", "⇧", "Z"],
    },
    ShortcutSpec {
        label_key: "menu_select_all",
        keys: &["⌘", "A"],
    },
    ShortcutSpec {
        label_key: "shortcuts_copy_action",
        keys: &["⌘", "C"],
    },
    ShortcutSpec {
        label_key: "shortcuts_cut_action",
        keys: &["⌘", "X"],
    },
    ShortcutSpec {
        label_key: "shortcuts_paste_action",
        keys: &["⌘", "V"],
    },
    ShortcutSpec {
        label_key: "shortcuts_duplicate_action",
        keys: &["⌘", "D"],
    },
    ShortcutSpec {
        label_key: "shortcuts_delete_action",
        keys: &["Delete"],
    },
    ShortcutSpec {
        label_key: "save_edit_deselect_all",
        keys: &["Esc"],
    },
];

pub(crate) const TOOL_SHORTCUTS: &[ShortcutSpec] = &[
    ShortcutSpec {
        label_key: "tool_select",
        keys: &["V"],
    },
    ShortcutSpec {
        label_key: "tool_box_select",
        keys: &["M"],
    },
    ShortcutSpec {
        label_key: "tool_draw_terrain",
        keys: &["P"],
    },
    ShortcutSpec {
        label_key: "tool_pan",
        keys: &["H"],
    },
];

pub(crate) const VIEW_SHORTCUTS: &[ShortcutSpec] = &[ShortcutSpec {
    label_key: "menu_fit_view",
    keys: &["F"],
}];
