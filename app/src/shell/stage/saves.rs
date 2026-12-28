use super::*;
use crate::editor_state::{SaveDocument, SaveViewMode};
use badpiggies_editor_core::io::save::parser::SaveData;
mod bar;
mod table;
mod xml;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Progress,
    Achievements,
    Contraption,
}

impl Kind {
    fn of(data: &SaveData) -> Self {
        match data {
            SaveData::Progress(_) => Self::Progress,
            SaveData::Achievements(_) => Self::Achievements,
            SaveData::Contraption(_) => Self::Contraption,
        }
    }
    fn columns(self) -> &'static [&'static str] {
        match self {
            Self::Progress => &["save_col_type", "save_col_key", "save_col_value"],
            Self::Achievements => &[
                "ID",
                "save_col_progress",
                "save_col_completed",
                "save_col_synced",
            ],
            Self::Contraption => &[
                "X",
                "Y",
                "save_col_part_type",
                "save_col_custom_idx",
                "save_col_rot",
                "save_col_flipped",
            ],
        }
    }
    fn is_flag(self, col: usize) -> bool {
        matches!(
            (self, col),
            (Self::Achievements, 2 | 3) | (Self::Contraption, 5)
        )
    }
}

fn cell(data: &SaveData, i: usize, col: usize) -> Option<String> {
    match data {
        SaveData::Progress(rows) => {
            let r = rows.get(i)?;
            Some([&r.value_type, &r.key, &r.value].get(col)?.to_string())
        }
        SaveData::Achievements(rows) => {
            let r = rows.get(i)?;
            Some(match col {
                0 => r.id.clone(),
                1 => r.progress.to_string(),
                2 => r.completed.to_string(),
                3 => r.synced.to_string(),
                _ => return None,
            })
        }
        SaveData::Contraption(rows) => {
            let r = rows.get(i)?;
            if col == 5 {
                Some(r.flipped.to_string())
            } else {
                Some(
                    [r.x, r.y, r.part_type, r.custom_part_index, r.rot]
                        .get(col)?
                        .to_string(),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests;

fn write_cell(data: &mut SaveData, i: usize, col: usize, value: &str) {
    match data {
        SaveData::Progress(rows) => {
            if let Some(r) = rows.get_mut(i) {
                match col {
                    0 => r.value_type = value.into(),
                    1 => r.key = value.into(),
                    2 => r.value = value.into(),
                    _ => {}
                }
            }
        }
        SaveData::Achievements(rows) => {
            if let Some(r) = rows.get_mut(i) {
                match col {
                    0 => r.id = value.into(),
                    1 => {
                        if let Ok(n) = value.parse::<f64>()
                            && n.is_finite()
                        {
                            r.progress = n
                        }
                    }
                    2 => r.completed = value == "true",
                    3 => r.synced = value == "true",
                    _ => {}
                }
            }
        }
        SaveData::Contraption(rows) => {
            if let Some(r) = rows.get_mut(i) {
                if col == 5 {
                    r.flipped = value == "true";
                } else if let Ok(n) = value.parse() {
                    match col {
                        0 => r.x = n,
                        1 => r.y = n,
                        2 => r.part_type = n,
                        3 => r.custom_part_index = n,
                        4 => r.rot = n,
                        _ => {}
                    }
                }
            }
        }
    }
}

fn column_title(key: &str, t: &'static I18n) -> String {
    if key.starts_with("save_") {
        t.get(key)
    } else {
        key.into()
    }
}

pub(super) fn editor(state: Model, p: Palette, t: &'static I18n) -> impl IntoElement {
    let owner = use_context::<Owner>().expect("workspace owner");
    let document_view =
        computed(move || state.with(|s| s.active().save.as_ref().map(|d| (s.active_tab, d.view))));
    let search_open = signal(false);
    effect(move || {
        document_view.get();
        search_open.set(false);
    });
    let table_kind = computed(move || {
        state.with(|s| {
            let doc = s.active().save.as_ref()?;
            Some((doc.data.as_ref().map(Kind::of), doc.parse_error.is_some()))
        })
    });
    let mobile = window().width.0 <= 900.;
    view()
        .flex_1()
        .min_h(px(0.))
        .p(px(if mobile { 9. } else { 14. }))
        .gap(px(10.))
        .child(bar::heading(state, p, t, owner, mobile, search_open))
        .child(bar::toolbar(state, p, t, mobile))
        .child(dynamic(move || {
            state.with(|s| {
                s.active().save.as_ref()?.parse_error.as_ref().map(|e| {
                    label(
                        t.format("save_xml_parse_error", &[("error", e.clone())]),
                        p.error,
                        13.,
                    )
                    .max_h(px(68.))
                    .truncate()
                    .tooltip(p.tooltip(e.clone()))
                })
            })
        }))
        .child(dynamic(move || {
            let (_, current) = document_view.get()?;
            let grid = move || {
                dynamic(move || match table_kind.get()? {
                    (Some(kind), _) => Some(table::grid(state, p, t, kind).into_element()),
                    (None, true) => Some(label(t.get("save_fix_xml"), p.muted, 13.).into_element()),
                    (None, false) => Some(
                        nsh_base::progress()
                            .indeterminate(true)
                            .w_full()
                            .into_element(),
                    ),
                })
            };
            let body = view().relative().flex_1().min_h(px(0.)).min_w(px(0.));
            Some(match current {
                SaveViewMode::Xml => body.child(xml::editor(state, p, t, owner, search_open)),
                SaveViewMode::Table => body.child(grid()),
                SaveViewMode::Split => {
                    let panel = || {
                        nsh_base::resizable_panel().min_size(px(if mobile { 148. } else { 284. }))
                    };
                    body.child(
                        split::group(!mobile)
                            .handle_accessibility_label(t.get("resize_panels"))
                            .child(panel().child(xml::editor(state, p, t, owner, search_open)))
                            .child(panel().child(grid())),
                    )
                }
                #[cfg(not(target_arch = "wasm32"))]
                SaveViewMode::Preview => body.child(desktop::surface(state)),
                #[cfg(target_arch = "wasm32")]
                SaveViewMode::Preview => body.child(web::surface(state, true)),
            })
        }))
}
