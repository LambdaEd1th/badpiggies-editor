use super::*;
use badpiggies_editor_core::io::save::parser::{AchievementEntry, ContraptionPart, ProgressEntry};

#[test]
fn progress_table_edits_address_the_underlying_row_and_column() {
    let entry = ProgressEntry {
        key: "coins".into(),
        value_type: "Int".into(),
        value: "5".into(),
    };
    let mut data = SaveData::Progress(vec![entry.clone(), entry]);
    write_cell(&mut data, 1, 2, "42");
    assert_eq!(cell(&data, 1, 2).as_deref(), Some("42"));
    assert_eq!(cell(&data, 0, 2).as_deref(), Some("5"));
    assert_eq!(cell(&data, 1, 1).as_deref(), Some("coins"));
    assert!(cell(&data, 2, 0).is_none());
}

#[test]
fn typed_cells_preserve_numbers_and_flags_on_invalid_numeric_input() {
    let mut data = SaveData::Achievements(vec![AchievementEntry {
        id: "goal".into(),
        progress: 0.5,
        completed: false,
        synced: false,
    }]);
    write_cell(&mut data, 0, 1, "NaN");
    write_cell(&mut data, 0, 2, "true");
    assert_eq!(cell(&data, 0, 1).as_deref(), Some("0.5"));
    assert_eq!(cell(&data, 0, 2).as_deref(), Some("true"));
    assert_eq!(cell(&data, 0, 3).as_deref(), Some("false"));
    let mut data = SaveData::Contraption(vec![ContraptionPart {
        x: 0,
        y: -1,
        rot: 2,
        custom_part_index: 4,
        part_type: 9,
        flipped: true,
    }]);
    write_cell(&mut data, 0, 1, "-12");
    write_cell(&mut data, 0, 4, "2.5");
    write_cell(&mut data, 0, 5, "false");
    assert_eq!(cell(&data, 0, 1).as_deref(), Some("-12"));
    assert_eq!(cell(&data, 0, 4).as_deref(), Some("2"));
    assert_eq!(cell(&data, 0, 5).as_deref(), Some("false"));
}
