//! Language matching, symbols, per-language settings and path helpers.

use serde_json::{Map, Value, json};

use crate::config::{
    CUSTOM_STRING_CONST, CUSTOM_STRING_COPYRIGHT, CUSTOM_STRING_TIME, CommentSymbol, Config,
    NO_MATCH_LANGUAGE, SPECIAL_AUTHOR, SPECIAL_DATE, SPECIAL_FILE_PATH, SPECIAL_FN_DESCRIPTION,
    SPECIAL_HEAD_DESCRIPTION, SPECIAL_LAST_EDIT_TIME, SPECIAL_LAST_EDITORS, SPECIAL_STRING,
    template_value_text, value_truthy,
};
use crate::textutil::{path_file_name, path_segments, path_style_sep};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageRef {
    pub name: String,
    pub user_language: bool,
}

impl LanguageRef {
    pub fn builtin(name: impl Into<String>) -> Self {
        LanguageRef {
            name: name.into(),
            user_language: false,
        }
    }

    pub fn user(name: impl Into<String>) -> Self {
        LanguageRef {
            name: name.into(),
            user_language: true,
        }
    }

    pub fn no_match() -> Self {
        LanguageRef::builtin(NO_MATCH_LANGUAGE)
    }

    pub fn is_no_match(&self) -> bool {
        !self.user_language && self.name == NO_MATCH_LANGUAGE
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderStyle {
    /// A built-in canonical language (`javascript`, `html`, `python`, ...).
    Builtin(String),
    /// A user-defined language from `language`.
    Custom(CommentSymbol),
    /// `NoMatchLanguage` rendered with the user's fallback `annotationStr`.
    FallbackCustom(CommentSymbol),
}

impl RenderStyle {
    pub fn is_custom(&self) -> bool {
        matches!(
            self,
            RenderStyle::Custom(_) | RenderStyle::FallbackCustom(_)
        )
    }
}

pub fn render_style(config: &Config, file_end: &LanguageRef, is_function: bool) -> RenderStyle {
    if file_end.user_language {
        if let Some(def) = config.language_def(&file_end.name) {
            return RenderStyle::Custom(def.symbol_for(is_function));
        }
        // A custom language that disappeared between matching and rendering.
        return RenderStyle::Custom(CommentSymbol {
            head: "/*".into(),
            middle: " * ".into(),
            end: " */".into(),
        });
    }
    if !file_end.is_no_match() {
        return RenderStyle::Builtin(file_end.name.clone());
    }
    if config.annotation_str_use() {
        RenderStyle::FallbackCustom(config.annotation_str())
    } else {
        RenderStyle::Builtin("javascript".into())
    }
}

/// `fsPathFn` / `getFsNameEnd`: get the file suffix, preferring the longest
/// multi-dot suffix configured in `language`.
pub fn fs_path_fn(fs_path: &str, config: &Config) -> String {
    let file_name = path_file_name(fs_path);
    let parts: Vec<&str> = file_name.split('.').collect();
    for index in 0..parts.len() {
        let candidate = parts[index + 1..].join(".");
        if config.has_language(&candidate) {
            return candidate;
        }
    }
    parts.last().map(|s| (*s).to_owned()).unwrap_or_default()
}

/// Finds the first configured special key (a key containing `.`, e.g.
/// `blade.php`) that is part of the file name but does not equal it.
pub fn special_language_fn(fs_path: &str, options: &Map<String, Value>) -> Option<String> {
    let file_name = path_file_name(fs_path);
    for key in options.keys() {
        if key.contains('.') && file_name.contains(key.as_str()) && file_name != key {
            return Some(key.clone());
        }
    }
    None
}

fn user_language_match(
    language_id: &str,
    fs_name: &str,
    fs_path: &str,
    config: &Config,
) -> Option<LanguageRef> {
    let language = config.language_map()?;
    if let Some(special) = special_language_fn(fs_path, language) {
        return Some(LanguageRef::user(special));
    }
    if language.contains_key(language_id) {
        return Some(LanguageRef::user(language_id));
    }
    if language.contains_key(fs_name) {
        return Some(LanguageRef::user(fs_name));
    }
    for key in language.keys() {
        if key.contains('/') {
            for item in key.split('/') {
                if item == fs_name {
                    return Some(LanguageRef::user(key.clone()));
                }
            }
        }
    }
    None
}

pub fn file_end_match(language_id: &str, fs_path: &str, config: &Config) -> LanguageRef {
    let fs_name = fs_path_fn(fs_path, config);
    if let Some(found) = user_language_match(language_id, &fs_name, fs_path, config) {
        return found;
    }
    let builtin = match language_id {
        "java" | "javascript" | "typescript" | "javascriptreact" | "typescriptreact" | "go"
        | "cpp" | "php" | "rust" | "dart" | "c" => "javascript",
        "python" => "python",
        "lua" => "lua",
        "vb" => "vb",
        "vue" | "html" | "markdown" => "html",
        "shellscript" => "shellscript",
        _ => return LanguageRef::no_match(),
    };
    LanguageRef::builtin(builtin)
}

/// `getLanguageOrFileSetting`: special file key -> language id -> file suffix
/// -> `defaultSetting` -> global setting -> default.
pub fn get_language_or_file_setting(
    config: &Config,
    fs_path: &str,
    language_id: &str,
    options_name: &str,
    global_setting: &str,
    default: Value,
) -> Value {
    let empty = Map::new();
    let language_options = config
        .config_obj
        .get(options_name)
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let fs_name = fs_path_fn(fs_path, config);
    if let Some(is_special) = special_language_fn(fs_path, language_options) {
        if let Some(value) = language_options.get(&is_special) {
            return value.clone();
        }
    }
    if let Some(value) = language_options.get(language_id) {
        return value.clone();
    }
    if let Some(value) = language_options.get(&fs_name) {
        return value.clone();
    }
    if let Some(value) = language_options.get("defaultSetting") {
        return value.clone();
    }
    if !global_setting.is_empty() {
        if let Some(value) = config.config_obj.get(global_setting) {
            return value.clone();
        }
    }
    default
}

pub fn custom_has_head_end(config: &Config, fs_path: &str, language_id: &str) -> String {
    let value = get_language_or_file_setting(
        config,
        fs_path,
        language_id,
        "customHasHeadEnd",
        "",
        Value::String(String::new()),
    );
    match value {
        Value::String(s) => s,
        _ => String::new(),
    }
}

pub fn no_link_head_end(
    config: &Config,
    file_end: &LanguageRef,
    fs_path: &str,
    language_id: &str,
    annotation_type: &str,
) -> bool {
    if !file_end.user_language {
        return false;
    }
    let custom = custom_has_head_end(config, fs_path, language_id);
    if custom == "cancel head and function" {
        return true;
    }
    if annotation_type == "function" && custom == "cancel function" {
        return true;
    }
    if annotation_type == "head" && custom == "cancel head" {
        return true;
    }
    false
}

/// JavaScript `String.prototype.padStart`-like padding with spaces, gated by
/// `wideSame` and limited by UTF-16 length.
pub fn space_string_fn(old: &str, max_num: i64, config: &Config) -> String {
    if !config.wide_same() {
        return old.to_owned();
    }
    if max_num <= 0 {
        return old.to_owned();
    }
    let diff = max_num - crate::textutil::utf16_len(old) as i64;
    if diff < 0 {
        return old.to_owned();
    }
    let mut out = old.to_owned();
    for _ in 0..diff {
        out.push(' ');
    }
    out
}

/// `sameLengthFn`: pads keys of a template object without changing order.
pub fn same_length_fn(data: Map<String, Value>, kind: &str, config: &Config) -> Map<String, Value> {
    let max_num = if kind == "head" {
        if !config.wide_same() {
            return data;
        }
        config.wide_num()
    } else {
        config.function_wide_num()
    };
    if max_num == 0 {
        return data;
    }
    let mut out = Map::new();
    for (key, value) in data {
        let new_key = space_string_fn(&key, max_num, config);
        out.insert(new_key, value);
    }
    out
}

/// Merged `specialOptions` (global + per-language/file).
pub fn merged_special_options(
    config: &Config,
    fs_path: &str,
    language_id: &str,
) -> Map<String, Value> {
    let mut merged = config.special_option_setting_map();
    let per_file = get_language_or_file_setting(
        config,
        fs_path,
        language_id,
        "specialOptions",
        "specialOptions",
        json!({}),
    );
    if let Value::Object(overlay) = per_file {
        for (k, v) in overlay {
            merged.insert(k, v);
        }
    }
    merged
}

/// Returns the mapped special option name if `is_has`, or the mapped (or
/// original) name otherwise.
pub fn get_special_option_name(
    config: &Config,
    fs_path: &str,
    language_id: &str,
    key: &str,
    is_has: bool,
) -> Option<String> {
    let options = merged_special_options(config, fs_path, language_id);
    let mapped = options
        .get(key)
        .filter(|v| value_truthy(v))
        .map(template_value_text);
    if is_has {
        mapped
    } else {
        Some(mapped.unwrap_or_else(|| key.to_owned()))
    }
}

pub fn get_special_options_key(
    config: &Config,
    fs_path: &str,
    language_id: &str,
    key: &str,
) -> String {
    let name = get_special_option_name(config, fs_path, language_id, key, false)
        .unwrap_or_else(|| key.to_owned());
    space_string_fn(&name, config.wide_num(), config)
}

/// `changePrototypeNameFn`: renames special fields and marks custom fields
/// with the sentinel prefix used by `replaceSymbolStr`.
pub fn change_prototype_name_fn(
    data: Map<String, Value>,
    config: &Config,
    fs_path: &str,
    language_id: &str,
) -> Map<String, Value> {
    let special = [
        SPECIAL_AUTHOR,
        SPECIAL_DATE,
        SPECIAL_HEAD_DESCRIPTION,
        SPECIAL_FN_DESCRIPTION,
        SPECIAL_LAST_EDIT_TIME,
        SPECIAL_LAST_EDITORS,
        SPECIAL_FILE_PATH,
    ];
    let mut out = Map::new();
    for (item, value) in data {
        if special.contains(&item.as_str()) {
            if let Some(mapped) = get_special_option_name(config, fs_path, language_id, &item, true)
            {
                out.insert(mapped, value);
                continue;
            }
        }
        if item.contains(SPECIAL_STRING) {
            if item == format!("{SPECIAL_STRING}1_copyright") {
                out.insert(CUSTOM_STRING_COPYRIGHT.to_owned(), value);
            } else if item == format!("{SPECIAL_STRING}1_date") {
                out.insert(CUSTOM_STRING_TIME.to_owned(), value);
            } else {
                out.insert(format!("symbol_{item}"), value);
            }
        } else {
            out.insert(item, value);
        }
    }
    out
}

pub fn normalize_symbol_array(value: Option<&Value>) -> [String; 2] {
    match value {
        Some(Value::Array(items)) => {
            let first = items
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let second = items
                .get(1)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            [first, second]
        }
        Some(Value::String(s)) => [s.clone(), s.clone()],
        _ => [String::new(), String::new()],
    }
}

/// `getColon`: resolves `atSymbol` or `colon` arrays for a file.
pub fn get_colon_arr(
    config: &Config,
    fs_path: &str,
    symbol_name: &str,
    file_end: &LanguageRef,
) -> [String; 2] {
    let (const_name, obj_name) = if symbol_name == "atSymbol" {
        ("atSymbol", "atSymbolObj")
    } else {
        ("colon", "colonObj")
    };
    let obj = config.config_obj.get(obj_name).and_then(Value::as_object);
    let fs_name = fs_path_fn(fs_path, config);
    let mut entry: Option<&Value> = None;
    if !file_end.name.is_empty() {
        entry = obj.and_then(|o| o.get(&file_end.name));
    }
    if entry.is_none() {
        entry = obj.and_then(|o| o.get(&fs_name));
    }
    let mut arr = match entry {
        Some(v) => normalize_symbol_array(Some(v)),
        None => normalize_symbol_array(config.config_obj.get(const_name)),
    };
    if symbol_name == "atSymbol"
        && (file_end.user_language || file_end.name == "py" || file_end.name == "python")
    {
        arr = [String::new(), String::new()];
    }
    arr
}

pub fn get_colon_value(
    config: &Config,
    fs_path: &str,
    symbol_name: &str,
    file_end: &LanguageRef,
    value_type: &str,
) -> String {
    let arr = get_colon_arr(config, fs_path, symbol_name, file_end);
    match value_type {
        "arr" => format!("{},{}", arr[0], arr[1]),
        "head" => arr[0].clone(),
        "fn" => arr[1].clone(),
        _ => String::new(),
    }
}

pub fn get_colon_pair(
    config: &Config,
    fs_path: &str,
    symbol_name: &str,
    file_end: &LanguageRef,
) -> [String; 2] {
    get_colon_arr(config, fs_path, symbol_name, file_end)
}

fn regex_escape(s: &str) -> String {
    regex::escape(s)
}

/// `replaceSymbolStr`: removes the optional `@`, sentinel key and colon from
/// custom field lines.
pub fn replace_symbol_str(
    tpl: &str,
    file_end: &LanguageRef,
    custom_name: &str,
    config: &Config,
    fs_path: &str,
) -> String {
    if !tpl.contains(CUSTOM_STRING_CONST) {
        return tpl.to_owned();
    }
    let colon = get_colon_value(config, fs_path, "colon", file_end, custom_name);
    let at = get_colon_value(config, fs_path, "atSymbol", file_end, custom_name);
    let mut pattern = String::new();
    if !at.is_empty() {
        // The original appends `?` to the symbol, making its last character optional.
        pattern.push_str(&format!("{}?", regex_escape(&at)));
    }
    pattern.push_str(&format!(
        "{}[0-9]+{}",
        regex_escape(CUSTOM_STRING_CONST),
        regex_escape(&colon)
    ));
    match regex::RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
    {
        Ok(re) => re.replace_all(tpl, "").into_owned(),
        Err(_) => tpl.to_owned(),
    }
}

pub fn auth_list(fs_path: &str, config: &Config) -> bool {
    let fs_name = fs_path_fn(fs_path, config);
    let prohibit = config.get_string_array("prohibitAutoAdd", &["json"]);
    let support = config.get_string_array("supportAutoLanguage", &[]);
    // Intended semantics (the original extension accidentally rejected every
    // file when the blacklist was empty): an empty blacklist allows everything.
    let prohibit_ok = prohibit.is_empty() || !prohibit.contains(&fs_name);
    let support_ok = support.is_empty() || support.contains(&fs_name);
    prohibit_ok && support_ok
}

pub fn in_folder_blacklist(fs_path: &str, config: &Config) -> bool {
    let blacklist = config.get_string_array(
        "folderBlacklist",
        &["node_modules", "文件夹禁止自动添加头部注释"],
    );
    path_segments(fs_path).any(|segment| blacklist.iter().any(|b| b == segment))
}

pub fn project_item_name(project_root: Option<&str>) -> String {
    let Some(root) = project_root else {
        return String::new();
    };
    let trimmed = root.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    path_file_name(trimmed).to_owned()
}

/// `getFileRelativeSite` + `createFilePath`.
pub fn create_file_path(
    config: &Config,
    file_path_value: &str,
    fs_path: &str,
    project_root: Option<&str>,
) -> String {
    let sep = path_style_sep(project_root.unwrap_or(fs_path));
    let item_name = project_item_name(project_root);
    let file_item_path = match project_root {
        Some(root) if !root.is_empty() => match fs_path.find(root) {
            Some(pos) => fs_path[pos + root.len()..].to_owned(),
            None => fs_path.to_owned(),
        },
        _ => fs_path.to_owned(),
    };
    let mut res = format!("{sep}{item_name}{file_item_path}");
    if file_path_value == "no item name" {
        res = file_item_path.clone();
    } else if file_path_value == "only file name" {
        res = path_file_name(&file_item_path).to_owned();
    } else if file_path_value == "only file name without ext" {
        let name = path_file_name(&file_item_path);
        let parts: Vec<&str> = name.split('.').collect();
        res = if parts.len() <= 1 {
            String::new()
        } else {
            parts[..parts.len() - 1].join(".")
        };
    }
    let file_path_colon = config.file_path_colon();
    if file_path_colon != crate::config::DEFAULT_FILE_PATH_COLON {
        res = if sep == '\\' {
            res.replace('\\', &file_path_colon)
        } else {
            res.replace('/', &file_path_colon)
        };
    }
    res
}
