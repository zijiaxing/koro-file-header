//! Text and path helpers shared by the pure logic and the runtime plugin.

use openidea_plugin::{Position, Range, TextEdit};

/// Length in UTF-16 code units, matching JavaScript's `String.length` and
/// OpenIDEA's column coordinates.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Splits text like JavaScript's `split(/\r\n|\r|\n/)`, keeping a trailing
/// empty line when the text ends with a line break. An empty string yields one
/// empty line.
pub fn split_lines(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                lines.push(text[start..i].to_owned());
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i += 2;
                } else {
                    i += 1;
                }
                start = i;
            }
            b'\n' => {
                lines.push(text[start..i].to_owned());
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    lines.push(text[start..].to_owned());
    lines
}

pub fn line_is_empty_or_whitespace(line: &str) -> bool {
    line.trim().is_empty()
}

/// Number of leading whitespace UTF-16 code units.
pub fn leading_whitespace(line: &str) -> u32 {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| c.len_utf16() as u32)
        .sum()
}

pub fn line_insert_range(line: u32) -> Range {
    Range::new(Position::new(line, 0), Position::new(line, 0))
}

pub fn line_replace_range(line: u32, line_text: &str) -> Range {
    Range::new(
        Position::new(line, 0),
        Position::new(line, utf16_len(line_text) as u32),
    )
}

pub fn cursor_at_line_end(line: u32, line_text: &str) -> Range {
    let pos = Position::new(line, utf16_len(line_text) as u32);
    Range::new(pos, pos)
}

/// Applies non-overlapping edits to text in memory. Mirrors the host's edit
/// application (ranges are UTF-16 positions).
pub fn apply_edits_to_text(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut spans = Vec::with_capacity(edits.len());
    for edit in edits {
        let start = openidea_plugin::text::offset(text, edit.range.start)?;
        let end = openidea_plugin::text::offset(text, edit.range.end)?;
        if start > end {
            return None;
        }
        spans.push((start, end, edit.text.clone()));
    }
    spans.sort_by_key(|(start, _, _)| *start);
    if spans.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return None;
    }
    let mut out = text.to_owned();
    for (start, end, replacement) in spans.into_iter().rev() {
        out.replace_range(start..end, &replacement);
    }
    Some(out)
}

/// File name part of a path, handling both `/` and `\`.
pub fn path_file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn path_segments(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '\\']).filter(|s| !s.is_empty())
}

pub fn path_extension(path: &str) -> &str {
    let name = path_file_name(path);
    name.rsplit('.').next().unwrap_or(name)
}

/// Returns the separator style used by the path (Windows paths use `\`).
pub fn path_style_sep(path: &str) -> char {
    if path.contains('\\') { '\\' } else { '/' }
}

/// Maps a file extension / file name suffix to a language-like id. OpenIDEA's
/// `Project::document` carries no language, and `editor_open` may report
/// `text`, so this is used to recover the language for built-in comment styles.
pub fn infer_language_from_path(path: &str) -> String {
    let name = path_file_name(path).to_ascii_lowercase();
    let ext = name.rsplit('.').next().unwrap_or("");
    match ext {
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "java" => "java",
        "py" | "pyw" => "python",
        "rs" => "rust",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => "cpp",
        "php" => "php",
        "sol" => "solidity",
        "lua" => "lua",
        "vb" | "vbs" => "vb",
        "vue" => "vue",
        "html" | "htm" => "html",
        "md" | "markdown" => "markdown",
        "sh" | "bash" | "zsh" => "shellscript",
        "dart" => "dart",
        "json" => "json",
        _ => "text",
    }
    .to_owned()
}

pub fn effective_language_id(reported: &str, path: &str) -> String {
    let normalized = reported.trim().to_ascii_lowercase();
    if normalized.is_empty()
        || normalized == "text"
        || normalized == "plaintext"
        || normalized == "plain"
    {
        infer_language_from_path(path)
    } else {
        reported.to_owned()
    }
}
