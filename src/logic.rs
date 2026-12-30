//! Core koroFileHeader logic: template data, insertion, save scanning and
//! auto-add decisions. Everything here is pure and takes its runtime context
//! explicitly, which keeps it unit-testable without host state.

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::config::{
    Config, DEFAULT_LINE_NUM, SPECIAL_DATE, SPECIAL_FILE_PATH, SPECIAL_FN_DESCRIPTION,
    SPECIAL_HEAD_DESCRIPTION, SPECIAL_LAST_EDIT_TIME, SPECIAL_LAST_EDITORS, template_value_text,
    value_truthy,
};
use crate::datetime;
use crate::language::{
    LanguageRef, auth_list, change_prototype_name_fn, create_file_path, file_end_match, fs_path_fn,
    get_colon_pair, get_language_or_file_setting, get_special_option_name, get_special_options_key,
    in_folder_blacklist, no_link_head_end, project_item_name, same_length_fn, special_language_fn,
};
use crate::params::apply_function_params;
use crate::render::{
    annotation_starts, generate_function_tpl, head_notes, last_editors_str, last_time_str,
    mock_create_middle,
};
use crate::textutil::{leading_whitespace, line_is_empty_or_whitespace, split_lines};
use openidea_plugin::Range;

/// Git identity used to expand the template's git placeholders/commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitValue {
    Ok(String),
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitInfo {
    pub name: GitValue,
    pub email: GitValue,
}

impl Default for GitInfo {
    fn default() -> Self {
        GitInfo::unavailable()
    }
}

impl GitInfo {
    pub fn unavailable() -> Self {
        GitInfo {
            name: GitValue::Failed,
            email: GitValue::Failed,
        }
    }

    pub fn ok(name: impl Into<String>, email: impl Into<String>) -> Self {
        GitInfo {
            name: GitValue::Ok(name.into()),
            email: GitValue::Ok(email.into()),
        }
    }
}

pub fn template_needs_git_text(text: &str) -> bool {
    text.contains("git config") || text.contains("${git_")
}

/// Whether resolving the configured templates needs to run `git config`.
pub fn needs_git(config: &Config, include_header: bool) -> bool {
    if include_header {
        if config.custom_made.is_empty() {
            return true;
        }
        if config
            .custom_made
            .values()
            .any(|v| template_needs_git_text(&template_value_text(v)))
        {
            return true;
        }
    }
    config
        .cursor_mode
        .values()
        .any(|v| template_needs_git_text(&template_value_text(v)))
}

fn git_result_value(value: &str, git: &GitInfo) -> Result<String, ()> {
    match value {
        "git config user.name" => match &git.name {
            GitValue::Ok(s) => Ok(s.trim().to_owned()),
            GitValue::Failed => Err(()),
        },
        "git config user.email" => match &git.email {
            GitValue::Ok(s) => Ok(s.trim().to_owned()),
            GitValue::Failed => Err(()),
        },
        "git config user.name && git config user.email" => {
            let name = match &git.name {
                GitValue::Ok(s) => s.trim(),
                GitValue::Failed => return Err(()),
            };
            let email = match &git.email {
                GitValue::Ok(s) => s.trim(),
                GitValue::Failed => return Err(()),
            };
            Ok(format!("{name} {email}"))
        }
        _ => Ok(String::new()),
    }
}

/// The port of `setGitConfig`: returns the configured value, the resolved git
/// value, or the original extension's error placeholder when git fails.
pub fn set_git_config(value: &str, git: &GitInfo) -> String {
    if !value.contains("git config") {
        return String::new();
    }
    let res = match git_result_value(value, git) {
        Ok(s) => s,
        Err(()) => return format!("error: {value} & please set dead value or install git"),
    };
    if !res.is_empty() {
        res
    } else {
        value.to_owned()
    }
}

fn resolve_git_command(value: &str, git: &GitInfo) -> String {
    let res = match git_result_value(value, git) {
        Ok(s) => s,
        Err(()) => return format!("error: {value} & please set dead value or install git"),
    };
    if !res.is_empty() {
        res
    } else {
        value.to_owned()
    }
}

/// `changeTplValue`: expands `${now_year}` and git placeholders/commands.
/// The original replaced literal command strings; we also support the
/// documented `${git_name}`, `${git_email}` and `${git_name_email}`
/// placeholders that the original failed to substitute.
pub fn change_tpl_value(
    data: Map<String, Value>,
    git: &GitInfo,
    now_unix: i64,
    config: &Config,
) -> Map<String, Value> {
    let year = datetime::format_timestamp(now_unix, config.timezone_offset_minutes(), "YYYY");
    let combined = resolve_git_command("git config user.name && git config user.email", git);
    let name = resolve_git_command("git config user.name", git);
    let email = resolve_git_command("git config user.email", git);
    // Order matters only for equal-position matches (the combined raw command
    // starts with the name command); the scanner always prefers the longest
    // token at the earliest position.
    let tokens: [(&str, &str); 7] = [
        ("${now_year}", &year),
        ("${git_name_email}", &combined),
        ("${git_name}", &name),
        ("${git_email}", &email),
        ("git config user.name && git config user.email", &combined),
        ("git config user.name", &name),
        ("git config user.email", &email),
    ];
    let mut out = Map::new();
    for (key, value) in data {
        let text = template_value_text(&value);
        let mut res = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let mut best: Option<(usize, usize)> = None;
            for (idx, (token, _)) in tokens.iter().enumerate() {
                let Some(pos) = rest.find(token) else {
                    continue;
                };
                let better = match best {
                    None => true,
                    Some((best_pos, best_idx)) => {
                        pos < best_pos
                            || (pos == best_pos && token.len() > tokens[best_idx].0.len())
                    }
                };
                if better {
                    best = Some((pos, idx));
                }
            }
            match best {
                None => {
                    res.push_str(rest);
                    break;
                }
                Some((pos, idx)) => {
                    let (token, replacement) = tokens[idx];
                    res.push_str(&rest[..pos]);
                    res.push_str(replacement);
                    rest = &rest[pos + token.len()..];
                }
            }
        }
        out.insert(key, Value::String(res));
    }
    out
}

#[derive(Clone, Copy)]
pub struct LogicCtx<'a> {
    pub config: &'a Config,
    pub fs_path: &'a str,
    pub language_id: &'a str,
    pub project_root: Option<&'a str>,
    pub now_unix: i64,
    pub file_modified: Option<i64>,
    pub git: &'a GitInfo,
}

impl<'a> LogicCtx<'a> {
    fn now_str(&self) -> String {
        datetime::format_timestamp(
            self.now_unix,
            self.config.timezone_offset_minutes(),
            &self.config.date_format(),
        )
    }
}

fn default_header_template() -> Map<String, Value> {
    let mut data = Map::new();
    data.insert("Author".into(), json!("git config user.name"));
    data.insert("Date".into(), json!(""));
    data.insert("LastEditors".into(), json!("git config user.name"));
    data.insert("LastEditTime".into(), json!(""));
    data.insert("FilePath".into(), json!(""));
    data.insert(
        "Description".into(),
        json!("这是默认设置,请设置`customMade`, 打开koroFileHeader查看配置 进行设置: https://github.com/OBKoro1/koro1FileHeader/wiki/%E9%85%8D%E7%BD%AE"),
    );
    data
}

fn no_editor_value(mut data: Map<String, Value>, ctx: &LogicCtx) -> Map<String, Value> {
    let now_str = ctx.now_str();
    let mut time = now_str.clone();
    if ctx.config.create_file_time() {
        if let Some(modified) = ctx.file_modified {
            let formatted = datetime::format_timestamp(
                modified,
                ctx.config.timezone_offset_minutes(),
                &ctx.config.date_format(),
            );
            if !formatted.starts_with("1970") {
                time = formatted;
            }
        }
    }
    let date_key = format!("custom_string_obkoro1_date");
    if data.get(&date_key).is_some_and(value_truthy) {
        data.insert(date_key, Value::String(time.clone()));
    }
    if data.contains_key(SPECIAL_DATE) {
        data.insert(SPECIAL_DATE.into(), Value::String(time));
    }
    if data.contains_key(SPECIAL_LAST_EDIT_TIME) {
        data.insert(SPECIAL_LAST_EDIT_TIME.into(), Value::String(now_str));
    }
    if data.contains_key(SPECIAL_FILE_PATH) {
        let original = data
            .get(SPECIAL_FILE_PATH)
            .map(template_value_text)
            .unwrap_or_default();
        let path = create_file_path(ctx.config, &original, ctx.fs_path, ctx.project_root);
        data.insert(SPECIAL_FILE_PATH.into(), Value::String(path));
    }
    data
}

fn change_data_option_fn(data: Map<String, Value>, ctx: &LogicCtx) -> Map<String, Value> {
    let data = no_editor_value(data, ctx);
    let data = change_prototype_name_fn(data, ctx.config, ctx.fs_path, ctx.language_id);
    let data = change_tpl_value(data, ctx.git, ctx.now_unix, ctx.config);
    same_length_fn(data, "head", ctx.config)
}

/// `userSet`: builds the ordered header template data.
pub fn user_set(ctx: &LogicCtx) -> Map<String, Value> {
    let data = if ctx.config.custom_made.is_empty() {
        default_header_template()
    } else {
        ctx.config.custom_made.clone()
    };
    change_data_option_fn(data, ctx)
}

/// `cursorOptionHandleFn`: builds the ordered function comment template data.
pub fn cursor_option_handle_fn(ctx: &LogicCtx) -> Map<String, Value> {
    let mut data = if ctx.config.cursor_mode.is_empty() {
        let mut d = Map::new();
        d.insert("description".into(), json!(""));
        d.insert("param".into(), json!(""));
        d.insert("return".into(), json!(""));
        d
    } else {
        ctx.config.cursor_mode.clone()
    };
    if data.contains_key(SPECIAL_DATE) {
        data.insert(SPECIAL_DATE.into(), Value::String(ctx.now_str()));
    }
    let data = change_prototype_name_fn(data, ctx.config, ctx.fs_path, ctx.language_id);
    let data = change_tpl_value(data, ctx.git, ctx.now_unix, ctx.config);
    same_length_fn(data, "function", ctx.config)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineSpace {
    pub line_space: u32,
    pub line: usize,
    pub next_line: Option<usize>,
    pub line_text: String,
}

fn selection_of(selections: &[Range]) -> Range {
    selections.first().copied().unwrap_or_default()
}

/// `lineSpaceFn`: decides where the function comment is inserted and how much
/// indentation it gets.
pub fn line_space_fn(lines: &[String], selections: &[Range], ctx: &LogicCtx) -> LineSpace {
    let total = lines.len().max(1);
    let sel = selection_of(selections);
    let start_raw = sel.start.line as usize;
    let end_raw = sel.end.line as usize;
    let line_at = |i: usize| lines.get(i).map(String::as_str).unwrap_or("");
    let cursor_internal = value_truthy(&get_language_or_file_setting(
        ctx.config,
        ctx.fs_path,
        ctx.language_id,
        "cursorModeInternalAll",
        "cursorModeInternal",
        Value::Bool(false),
    ));

    if start_raw != end_raw {
        let mut start = start_raw.min(total - 1);
        let mut end = end_raw.min(total - 1);
        if start > end {
            std::mem::swap(&mut start, &mut end);
        }
        let mut combined = String::new();
        for line in lines.iter().take(end + 1).skip(start) {
            combined.push_str(line);
        }
        let mut active_line = (start..=end)
            .find(|i| !line_is_empty_or_whitespace(line_at(*i)))
            .unwrap_or(start);
        let mut line_space = leading_whitespace(line_at(active_line));
        if cursor_internal {
            let end_no_empty = (start..=end)
                .rev()
                .find(|i| !line_is_empty_or_whitespace(line_at(*i)))
                .unwrap_or(end);
            active_line = end_no_empty + 1;
            line_space = leading_whitespace(line_at(end_no_empty));
        }
        return LineSpace {
            line_space,
            line: active_line,
            next_line: None,
            line_text: combined,
        };
    }

    let mut active_line = start_raw.min(total - 1);
    let mut line_text = line_at(active_line).to_owned();
    let mut line_space = leading_whitespace(&line_text);
    let mut next_line = None;
    if line_is_empty_or_whitespace(&line_text) && total != active_line + 1 {
        let next = active_line + 1;
        next_line = Some(next);
        line_text = line_at(next).to_owned();
        line_space = leading_whitespace(&line_text);
    } else if cursor_internal {
        active_line += 1;
    }
    LineSpace {
        line_space,
        line: active_line,
        next_line,
        line_text,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandleTplResult {
    pub new_tpl: String,
    pub line_num: i64,
}

fn get_file_end_config(config: &Config, config_name: &str, file_end: &str) -> Option<Value> {
    let map = config
        .config_obj
        .get(config_name)
        .and_then(Value::as_object)?;
    if let Some(v) = map.get(file_end) {
        if value_truthy(v) {
            return Some(v.clone());
        }
    }
    if let Some(v) = map.get("*") {
        if value_truthy(v) {
            return Some(v.clone());
        }
    }
    None
}

fn value_as_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// `handleTplFn`: applies `headInsertLine`, before/after annotations and the
/// custom-field sentinel cleanup.
pub fn handle_tpl_fn(
    tpl: String,
    fs_path: &str,
    config: &Config,
    file_end: &LanguageRef,
) -> HandleTplResult {
    let mut suffix = fs_path_fn(fs_path, config);
    if let Some(language_map) = config.language_map() {
        if let Some(special) = special_language_fn(fs_path, language_map) {
            suffix = special;
        }
    }
    let mut line_num = 0i64;
    if let Some(v) = get_file_end_config(config, "headInsertLine", &suffix) {
        if let Some(n) = value_as_number(&v) {
            if n != 0.0 {
                line_num = n as i64 - 1;
            }
        }
    }
    let before = get_file_end_config(config, "beforeAnnotation", &suffix)
        .filter(value_truthy)
        .map(|v| template_value_text(&v));
    let after = get_file_end_config(config, "afterAnnotation", &suffix)
        .filter(value_truthy)
        .map(|v| template_value_text(&v));
    let mut new_tpl = crate::language::replace_symbol_str(&tpl, file_end, "head", config, fs_path);
    if let Some(before) = before {
        new_tpl = format!("{before}\n{new_tpl}");
    }
    if let Some(after) = after {
        if after == "\n" {
            new_tpl.push('\n');
        } else {
            new_tpl.push_str(&after);
            new_tpl.push('\n');
        }
    }
    HandleTplResult { new_tpl, line_num }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderAnnotation {
    /// Insertion line (0-based, may need clamping for short documents).
    pub line: i64,
    pub text: String,
}

/// Builds the header comment insertion. Returns `None` when `create` is true
/// and the language cannot be matched.
pub fn header_annotation(ctx: &LogicCtx, create: bool) -> Option<HeaderAnnotation> {
    let file_end = file_end_match(ctx.language_id, ctx.fs_path, ctx.config);
    if create && file_end.is_no_match() {
        return None;
    }
    let data = user_set(ctx);
    let tpl = head_notes(&data, ctx.config, &file_end, ctx.fs_path, ctx.language_id);
    let handled = handle_tpl_fn(tpl, ctx.fs_path, ctx.config, &file_end);
    Some(HeaderAnnotation {
        line: handled.line_num,
        text: handled.new_tpl,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionAnnotation {
    pub font_tpl: String,
    pub line: usize,
    pub line_space: u32,
    pub next_line: Option<usize>,
}

/// Builds the function comment insertion at the cursor/selection.
pub fn build_function_annotation(
    lines: &[String],
    selections: &[Range],
    ctx: &LogicCtx,
) -> FunctionAnnotation {
    let file_end = file_end_match(ctx.language_id, ctx.fs_path, ctx.config);
    let ls = line_space_fn(lines, selections, ctx);
    let mut data = cursor_option_handle_fn(ctx);
    apply_function_params(
        ctx.config,
        &mut data,
        ctx.language_id,
        &file_end,
        &ls.line_text,
    );
    let font_tpl = generate_function_tpl(
        &data,
        ctx.config,
        &file_end,
        ctx.fs_path,
        ctx.language_id,
        ls.line_space,
        ls.next_line.is_some(),
    );
    FunctionAnnotation {
        font_tpl,
        line: ls.line,
        line_space: ls.line_space,
        next_line: ls.next_line,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveReplacement {
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveScan {
    pub has_annotation: bool,
    pub replacements: Vec<SaveReplacement>,
}

fn special_line_regex(at_symbol: &str, key: &str) -> Option<Regex> {
    let pattern = format!(
        "[^A-Za-z0-9_]?{}{}[^A-Za-z0-9_]",
        regex::escape(at_symbol),
        regex::escape(key)
    );
    Regex::new(&pattern).ok()
}

/// `saveReplaceTime`: scans the first lines for a header comment and computes
/// full-line replacements for LastEditors/LastEditTime/FilePath.
pub fn save_replace_time(lines: &[String], ctx: &LogicCtx) -> SaveScan {
    let file_end = file_end_match(ctx.language_id, ctx.fs_path, ctx.config);
    let data = user_set(ctx);
    let annotation_start = annotation_starts(ctx.config, &file_end, ctx.fs_path, ctx.language_id);
    let at_symbol = get_colon_pair(ctx.config, ctx.fs_path, "atSymbol", &file_end)[0].clone();
    let total_line = lines.len().saturating_sub(1);
    let mut enter = false;
    let mut has_annotation = false;
    let mut author_found = false;
    let mut last_time_found = false;
    let mut file_path_found = false;
    let mut replacements = Vec::new();
    let mut line_limit = DEFAULT_LINE_NUM;
    if ctx.config.get_bool("designAddHead", false) {
        line_limit = 100;
    }

    let key_last_editors = get_special_options_key(
        ctx.config,
        ctx.fs_path,
        ctx.language_id,
        SPECIAL_LAST_EDITORS,
    );
    let key_date = get_special_options_key(ctx.config, ctx.fs_path, ctx.language_id, SPECIAL_DATE);

    for i in 0..line_limit {
        if i >= lines.len() {
            break;
        }
        let line_no_trim = lines[i].as_str();
        let line = line_no_trim.trim();
        if !enter {
            if no_link_head_end(ctx.config, &file_end, ctx.fs_path, ctx.language_id, "head") {
                if line.starts_with(&annotation_start) {
                    enter = true;
                }
            } else if annotation_start == line || annotation_start == line_no_trim {
                enter = true;
            }
        } else {
            let matches = |name: &str| -> bool {
                let key = get_special_options_key(ctx.config, ctx.fs_path, ctx.language_id, name);
                special_line_regex(&at_symbol, &key).is_some_and(|re| re.is_match(line))
            };
            if !author_found && matches(SPECIAL_LAST_EDITORS) {
                has_annotation = true;
                author_found = true;
                let last_editors = data
                    .get(&key_last_editors)
                    .map(template_value_text)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Please set LastEditors".to_owned());
                let text = last_editors_str(
                    ctx.config,
                    ctx.fs_path,
                    ctx.language_id,
                    &file_end,
                    &last_editors,
                );
                replacements.push(SaveReplacement { line: i, text });
            } else if !last_time_found && matches(SPECIAL_LAST_EDIT_TIME) {
                has_annotation = true;
                last_time_found = true;
                let text = last_time_str(
                    ctx.config,
                    ctx.fs_path,
                    ctx.language_id,
                    &file_end,
                    ctx.now_unix,
                );
                replacements.push(SaveReplacement { line: i, text });
            } else if !file_path_found && matches(SPECIAL_FILE_PATH) {
                has_annotation = true;
                // The built-in default template always has a FilePath field; refresh it
                // on save just like LastEditors/LastEditTime. With an explicit custom
                // template, only refresh FilePath when the template declares it.
                let original = if ctx.config.custom_made.is_empty() {
                    Some(String::new())
                } else {
                    ctx.config
                        .custom_made
                        .get(SPECIAL_FILE_PATH)
                        .map(template_value_text)
                };
                if let Some(original) = original {
                    file_path_found = true;
                    let text = mock_create_middle(
                        ctx.config,
                        &original,
                        &file_end,
                        ctx.fs_path,
                        ctx.language_id,
                        ctx.project_root,
                    );
                    replacements.push(SaveReplacement { line: i, text });
                }
            } else if at_symbol_regex_matches(&at_symbol, &key_date, line) {
                has_annotation = true;
            }
        }
        if total_line == i {
            break;
        }
    }
    SaveScan {
        has_annotation,
        replacements,
    }
}

fn at_symbol_regex_matches(at_symbol: &str, key: &str, line: &str) -> bool {
    special_line_regex(at_symbol, key).is_some_and(|re| re.is_match(line))
}

/// `isAutoAddFn` using the intended whitelist/blacklist semantics.
pub fn should_auto_add(
    config: &Config,
    fs_path: &str,
    project_root: Option<&str>,
    file_end: &LanguageRef,
    has_annotation: bool,
    line_count: usize,
    auto_add_files: &[String],
) -> bool {
    if config.get_int("autoAddLine", 100) < line_count as i64 {
        return false;
    }
    if !config.get_bool("autoAdd", true) {
        return false;
    }
    if has_annotation {
        return false;
    }
    if in_folder_blacklist(fs_path, config) {
        return false;
    }
    if !auth_list(fs_path, config) {
        return false;
    }
    let item_name = project_item_name(project_root);
    let prohibit_items = config.get_string_array(
        "prohibitItemAutoAdd",
        &["项目的全称, 整个项目禁止自动添加头部注释, 可以使用快捷键添加"],
    );
    if prohibit_items.iter().any(|item| item == &item_name) {
        return false;
    }
    if auto_add_files.iter().any(|p| p == fs_path) {
        return false;
    }
    if config.get_bool("autoAlready", true) && file_end.is_no_match() {
        return false;
    }
    true
}

/// Original throttle condition: run when there is no previous run or the gap
/// since the last run is strictly greater than `gap_ms`.
pub fn throttle_allows(last_time_ms: Option<i64>, now_ms: i64, gap_ms: i64) -> bool {
    match last_time_ms {
        None => true,
        Some(last) => now_ms - last > gap_ms,
    }
}

/// One line replacement applied by the plugin's save flow: the line before the
/// edit and the exact text written in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginLineEdit {
    pub old: String,
    pub new: String,
}

/// Returns true only when `diff` consists of exactly the line edits that the
/// plugin itself applied in this save flow. That requires a content-only diff
/// for one file with a single hunk whose removed and added lines match the
/// old and new lines of `edits` exactly (as multisets). A diff containing any
/// other change, or an empty edit list, is never safe to revert.
pub fn diff_only_contains_plugin_edits(diff: &str, edits: &[PluginLineEdit]) -> bool {
    if edits.is_empty() {
        return false;
    }
    let mut file_count = 0usize;
    let mut hunk_count = 0usize;
    let mut in_hunk = false;
    let mut removed: Vec<String> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            if file_count > 0 || hunk_count > 0 {
                return false;
            }
            file_count += 1;
            continue;
        }
        if line.starts_with("@@ ") {
            if hunk_count > 0 {
                return false;
            }
            hunk_count += 1;
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            // Only the ordinary headers of a content-only diff may precede
            // the hunk. Mode changes, renames, copies, binary diffs and the
            // like mean there are changes the plugin did not write.
            let allowed =
                line.starts_with("index ") || line.starts_with("--- ") || line.starts_with("+++ ");
            if !allowed {
                return false;
            }
            continue;
        }
        match line.as_bytes().first().copied() {
            Some(b' ') => {}
            Some(b'-') => removed.push(line[1..].to_owned()),
            Some(b'+') => added.push(line[1..].to_owned()),
            _ => return false,
        }
    }
    if hunk_count != 1 {
        return false;
    }
    let mut expected_old: Vec<&str> = edits.iter().map(|edit| edit.old.as_str()).collect();
    let mut expected_new: Vec<&str> = edits.iter().map(|edit| edit.new.as_str()).collect();
    removed.sort();
    added.sort();
    expected_old.sort_unstable();
    expected_new.sort_unstable();
    removed.iter().map(String::as_str).eq(expected_old)
        && added.iter().map(String::as_str).eq(expected_new)
}

/// Finds the line containing the header Description field after insertion.
pub fn move_cursor_header_target(
    lines: &[String],
    tpl: &str,
    config: &Config,
    fs_path: &str,
    language_id: &str,
) -> Option<usize> {
    if !config.move_cursor() {
        return None;
    }
    let name = get_special_option_name(
        config,
        fs_path,
        language_id,
        SPECIAL_HEAD_DESCRIPTION,
        false,
    )?;
    let tpl_line_count = split_lines(tpl).len();
    for i in 0..tpl_line_count {
        let Some(line) = lines.get(i) else { break };
        if line.contains(&name) {
            return Some(i);
        }
        if lines.len().saturating_sub(1) == i {
            break;
        }
    }
    None
}

/// Finds the line containing the function `description` field after insertion.
pub fn move_cursor_function_target(
    lines: &[String],
    font_tpl: &str,
    insert_line: usize,
    config: &Config,
    fs_path: &str,
    language_id: &str,
) -> Option<usize> {
    if !config.move_cursor() {
        return None;
    }
    let new_line_count = split_lines(font_tpl).len().saturating_sub(1);
    if new_line_count == 0 {
        return None;
    }
    let name =
        get_special_option_name(config, fs_path, language_id, SPECIAL_FN_DESCRIPTION, false)?;
    let start = insert_line.saturating_sub(1);
    for i in start..lines.len() {
        if lines[i].contains(&name) {
            return Some(i);
        }
    }
    None
}
