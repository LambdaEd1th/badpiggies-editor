use std::{ops::Range, time::Duration};

use badpiggies_editor_core::domain::prefab_override::parse_override_line;
use nsh_base::editor::{
    EditorHighlighter, EditorLanguage, EditorText, EditorTextEdit, EditorToken, EditorTokens,
    register_highlighter, register_language,
};
use nsh_core::time::Instant;

pub(super) static LANGUAGE: EditorLanguage = EditorLanguage::new("Unity Override")
    .hard_tabs(true)
    .tab_size(2);

pub(super) fn register() {
    register_language(&LANGUAGE);
    register_highlighter(LANGUAGE.name(), || Box::<OverrideHighlighter>::default());
}

fn line_tokens(line: &str) -> impl Iterator<Item = (Range<usize>, EditorToken)> {
    let (kind, name, value) = parse_override_line(line);
    let name_token = match kind {
        "GameObject" | "Component" => EditorToken::Title,
        _ => EditorToken::Attr,
    };
    let value = value.unwrap_or_default();
    let value_token = if kind != "String"
        && (value.eq_ignore_ascii_case("true")
            || value.eq_ignore_ascii_case("false")
            || value.parse::<f64>().is_ok())
    {
        EditorToken::Number
    } else {
        EditorToken::String
    };
    [
        (kind, EditorToken::Built),
        (name, name_token),
        (value, value_token),
    ]
    .into_iter()
    .filter(|(part, _)| !part.is_empty())
    .filter_map(|(part, token)| line.substr_range(part).map(|range| (range.into(), token)))
}

#[derive(Default)]
struct OverrideHighlighter {
    next_line: usize,
    offset: usize,
    finished: bool,
}

impl EditorHighlighter for OverrideHighlighter {
    fn edited(&mut self, edit: &EditorTextEdit) {
        // Lines are independent. Resume at the first changed line's byte boundary.
        if edit.first_line < self.next_line {
            self.next_line = edit.first_line;
            self.offset = edit.start_byte - edit.start.column;
            self.finished = false;
        }
    }

    fn frontier(&self) -> usize {
        self.next_line
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        let start = Instant::now();
        let mut line = String::new();
        while !self.finished && self.next_line <= last_line {
            self.finished = !text.read_line(self.offset, &mut line);
            tokens.line(self.next_line, line_tokens(&line));
            self.next_line += 1;
            self.offset += line.len();
            if start.elapsed() >= budget {
                break;
            }
        }
        self.finished || self.next_line > last_line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(line: &str) -> Vec<(&str, EditorToken)> {
        line_tokens(line)
            .map(|(range, token)| (&line[range], token))
            .collect()
    }

    #[test]
    fn highlights_override_fields_at_their_utf8_offsets() {
        use EditorToken::*;
        assert_eq!(
            parts("\u{feff}GameObject 背景 1\r\n"),
            [("GameObject", Built), ("背景 1", Title)]
        );
        assert_eq!(
            parts("\t\tFloat 宽度 = -1.5e2\n"),
            [("Float", Built), ("宽度", Attr), ("-1.5e2", Number)]
        );
        assert_eq!(
            parts("String 提示 = A = B"),
            [("String", Built), ("提示", Attr), ("A = B", String)]
        );
        assert_eq!(parts("String text = 42")[2], ("42", String));
        assert_eq!(parts("Bool enabled = True")[2], ("True", Number));
    }

    #[test]
    fn highlights_incomplete_lines_during_an_edit() {
        use EditorToken::*;
        assert!(parts("\t\n").is_empty());
        assert_eq!(parts("\tComponent"), [("Component", Built)]);
        assert_eq!(parts("Float x = "), [("Float", Built), ("x", Attr)]);
    }

    #[test]
    fn lookahead_stops_at_eof_and_resumes_on_edit() {
        let mut highlighter = OverrideHighlighter::default();
        let text = EditorText::default();
        let mut tokens = EditorTokens::default();
        assert!(highlighter.highlight(&text, 0, Duration::ZERO, &mut tokens));
        assert!(highlighter.highlight(&text, 100, Duration::ZERO, &mut tokens));
        assert_eq!(tokens.len(), 1);
        highlighter.edited(&EditorTextEdit::lines(0, 1, 1));
        assert!(highlighter.highlight(&text, 100, Duration::ZERO, &mut tokens));
        assert_eq!(tokens.len(), 2);
    }
}
