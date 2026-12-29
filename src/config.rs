//! Plugin configuration.
//!
//! The OpenIDEA settings pages expose the common options as individual keys.
//! Inside the plugin they are assembled into the original `configObj`,
//! `customMade` and `cursorMode` shapes so the ported rendering logic stays
//! close to the VS Code extension. `advancedConfigJson` is deep-merged last.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

pub const SETTING_PREFIX: &str = "koroFileHeader.";

pub const SPECIAL_LAST_EDIT_TIME: &str = "LastEditTime";
pub const SPECIAL_LAST_EDITORS: &str = "LastEditors";
pub const SPECIAL_FILE_PATH: &str = "FilePath";
pub const SPECIAL_PARAM: &str = "param";
pub const SPECIAL_RETURN: &str = "return";
pub const SPECIAL_FN_DESCRIPTION: &str = "description";
pub const SPECIAL_HEAD_DESCRIPTION: &str = "Description";
pub const SPECIAL_AUTHOR: &str = "Author";
pub const SPECIAL_DATE: &str = "Date";

pub const SPECIAL_STRING: &str = "custom_string_obkoro";
pub const CUSTOM_STRING_CONST: &str = "symbol_custom_string_obkoro";
pub const CUSTOM_STRING_TIME: &str = "symbol_custom_string_obkoro10000";
pub const CUSTOM_STRING_COPYRIGHT: &str = "symbol_custom_string_obkoro10001";

pub const NO_MATCH_LANGUAGE: &str = "匹配不到语言_默认注释";
pub const DEFAULT_LINE_NUM: usize = 15;

pub const DEFAULT_FILE_PATH_COLON: &str = "路径分隔符替换";
/// Default date formatting offset: UTC+8 (Beijing time).
pub const DEFAULT_TIMEZONE_OFFSET_MINUTES: i64 = 480;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentSymbol {
    pub head: String,
    pub middle: String,
    pub end: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageDef {
    pub head: String,
    pub middle: String,
    pub end: String,
    pub function_symbol: Option<CommentSymbol>,
    pub function_params: Option<String>,
}

impl LanguageDef {
    pub fn header_symbol(&self) -> CommentSymbol {
        CommentSymbol {
            head: self.head.clone(),
            middle: self.middle.clone(),
            end: self.end.clone(),
        }
    }

    pub fn symbol_for(&self, is_function: bool) -> CommentSymbol {
        if is_function {
            if let Some(sym) = &self.function_symbol {
                return sym.clone();
            }
        }
        self.header_symbol()
    }

    pub fn from_value(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let get = |key: &str| {
            obj.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let function_symbol = obj
            .get("functionSymbol")
            .and_then(Value::as_object)
            .map(|fs| {
                let g = |key: &str| {
                    fs.get(key)
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                };
                CommentSymbol {
                    head: g("head"),
                    middle: g("middle"),
                    end: g("end"),
                }
            });
        let function_params = obj
            .get("functionParams")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        Some(LanguageDef {
            head: get("head"),
            middle: get("middle"),
            end: get("end"),
            function_symbol,
            function_params,
        })
    }
}

pub fn builtin_symbol(name: &str) -> CommentSymbol {
    match name {
        "python" => CommentSymbol {
            head: "'''".into(),
            middle: String::new(),
            end: "'''".into(),
        },
        "lua" => CommentSymbol {
            head: "--[[".into(),
            middle: String::new(),
            end: "--]]".into(),
        },
        "vb" => CommentSymbol {
            head: "'".into(),
            middle: "' ".into(),
            end: "'".into(),
        },
        "html" => CommentSymbol {
            head: "<!--".into(),
            middle: " * ".into(),
            end: " -->".into(),
        },
        "shellscript" => CommentSymbol {
            head: "###".into(),
            middle: " # ".into(),
            end: "###".into(),
        },
        // "javascript" and any unexpected canonical name fall back to the block comment.
        _ => CommentSymbol {
            head: "/*".into(),
            middle: " * ".into(),
            end: " */".into(),
        },
    }
}

pub fn default_config_obj() -> Map<String, Value> {
    let v = json!({
        "createFileTime": true,
        "language": {
            "languagetest": {
                "head": "/$$",
                "middle": " $ @",
                "end": " $/",
                "functionSymbol": {
                    "head": "/** ",
                    "middle": " * @",
                    "end": " */"
                },
                "functionParams": "js"
            }
        },
        "autoAdd": true,
        "autoAddLine": 100,
        "autoAlready": true,
        "annotationStr": {
            "head": "/*",
            "middle": " * @",
            "end": " */",
            "use": false
        },
        "headInsertLine": { "php": 2, "sh": 2 },
        "beforeAnnotation": { "文件后缀": "该文件后缀的头部注释之前添加某些内容" },
        "afterAnnotation": { "文件后缀": "该文件后缀的头部注释之后添加某些内容" },
        "specialOptions": { "特殊字段": "自定义比如LastEditTime/LastEditors" },
        "switch": { "newlineAddAnnotation": true },
        "supportAutoLanguage": [],
        "prohibitAutoAdd": ["json"],
        "folderBlacklist": ["node_modules", "文件夹禁止自动添加头部注释"],
        "prohibitItemAutoAdd": ["项目的全称, 整个项目禁止自动添加头部注释, 可以使用快捷键添加"],
        "moveCursor": true,
        "dateFormat": "YYYY-MM-DD HH:mm:ss",
        "atSymbol": ["@", "@"],
        "atSymbolObj": { "文件后缀": ["头部注释@符号", "函数注释@符号"] },
        "colon": [": ", ": "],
        "colonObj": { "文件后缀": ["头部注释冒号", "函数注释冒号"] },
        "filePathColon": DEFAULT_FILE_PATH_COLON,
        "showErrorMessage": false,
        "writeLog": false,
        "wideSame": false,
        "wideNum": 13,
        "functionWideNum": 0,
        "CheckFileChange": false,
        "createHeader": false,
        "useWorker": false,
        "designAddHead": false,
        "headDesignName": "random",
        "headDesign": false,
        "cursorModeInternalAll": {},
        "openFunctionParamsCheck": true,
        "functionParamsShape": ["{", "}"],
        "functionBlankSpaceAll": {},
        "functionTypeSymbol": "*",
        "typeParamOrder": "type param",
        "customHasHeadEnd": {},
        "throttleTime": 60000,
        "functionParamAddStr": "",
        "NoMatchParams": "no show param"
    });
    match v {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// The assembled original `configObj`, including advanced JSON overrides.
    pub config_obj: Map<String, Value>,
    /// Explicit header template (empty means use the built-in default template).
    pub custom_made: Map<String, Value>,
    /// Explicit function template (empty means use the built-in default template).
    pub cursor_mode: Map<String, Value>,
    /// UTC offset used for all moment-style formatting.
    pub timezone_offset_minutes: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_lookup(|_| None)
    }
}

impl Config {
    pub fn load() -> Self {
        Self::from_lookup(|key| openidea_plugin::host::setting(key))
    }

    pub fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        Self::from_lookup(|key| map.get(key).map(|s| (*s).to_owned()))
    }

    pub fn from_map(map: &HashMap<String, String>) -> Self {
        Self::from_lookup(|key| map.get(key).cloned())
    }

    pub fn from_lookup<F: Fn(&str) -> Option<String>>(lookup: F) -> Self {
        let get = |key: &str| lookup(&format!("{SETTING_PREFIX}{key}"));
        let get_json =
            |key: &str| get(key).and_then(|raw| serde_json::from_str::<Value>(&raw).ok());

        let mut config_obj = default_config_obj();

        // ---- general.json ----
        set_bool_setting(&mut config_obj, &get_json, "autoAdd", "autoAdd");
        set_int_setting(&mut config_obj, &get_json, "autoAddLine", "autoAddLine");
        set_bool_setting(&mut config_obj, &get_json, "autoAlready", "autoAlready");
        set_bool_setting(&mut config_obj, &get_json, "createHeader", "createHeader");
        set_string_array_setting(
            &mut config_obj,
            &get_json,
            "prohibitAutoAdd",
            "prohibitAutoAdd",
        );
        set_string_array_setting(
            &mut config_obj,
            &get_json,
            "supportAutoLanguage",
            "supportAutoLanguage",
        );
        set_string_array_setting(
            &mut config_obj,
            &get_json,
            "folderBlacklist",
            "folderBlacklist",
        );
        set_string_array_setting(
            &mut config_obj,
            &get_json,
            "prohibitItemAutoAdd",
            "prohibitItemAutoAdd",
        );
        set_bool_setting(&mut config_obj, &get_json, "moveCursor", "moveCursor");
        set_bool_setting(
            &mut config_obj,
            &get_json,
            "checkFileChange",
            "CheckFileChange",
        );
        set_int_setting(&mut config_obj, &get_json, "throttleTime", "throttleTime");
        set_bool_setting(
            &mut config_obj,
            &get_json,
            "showErrorMessage",
            "showErrorMessage",
        );
        set_bool_setting(&mut config_obj, &get_json, "writeLog", "writeLog");

        // ---- header.json ----
        set_bool_setting(
            &mut config_obj,
            &get_json,
            "createFileTime",
            "createFileTime",
        );
        set_string_setting(&mut config_obj, &get_json, "dateFormat", "dateFormat");
        set_bool_setting(&mut config_obj, &get_json, "wideSame", "wideSame");
        set_int_setting(&mut config_obj, &get_json, "wideNum", "wideNum");
        set_string_setting(&mut config_obj, &get_json, "filePathColon", "filePathColon");

        // ---- function.json ----
        set_bool_setting(
            &mut config_obj,
            &get_json,
            "openFunctionParamsCheck",
            "openFunctionParamsCheck",
        );
        set_int_setting(
            &mut config_obj,
            &get_json,
            "functionWideNum",
            "functionWideNum",
        );
        set_string_setting(
            &mut config_obj,
            &get_json,
            "functionParamAddStr",
            "functionParamAddStr",
        );
        set_string_setting(&mut config_obj, &get_json, "noMatchParams", "NoMatchParams");
        set_string_setting(
            &mut config_obj,
            &get_json,
            "typeParamOrder",
            "typeParamOrder",
        );
        set_string_setting(
            &mut config_obj,
            &get_json,
            "functionTypeSymbol",
            "functionTypeSymbol",
        );
        if let Some(shape) = get_json("functionParamsShape") {
            match shape {
                Value::String(s) => match s.as_str() {
                    "normal" => {
                        config_obj.insert("functionParamsShape".into(), json!(["{", "}"]));
                    }
                    "no bracket" => {
                        config_obj.insert("functionParamsShape".into(), json!(["", ""]));
                    }
                    "no type" => {
                        config_obj.insert(
                            "functionParamsShape".into(),
                            Value::String("no type".into()),
                        );
                    }
                    _ => {}
                },
                Value::Array(arr) if arr.len() >= 2 && arr[0].is_string() && arr[1].is_string() => {
                    config_obj.insert("functionParamsShape".into(), Value::Array(arr));
                }
                _ => {}
            }
        }

        // ---- languages.json: fallback symbols ----
        if let Some(use_it) = opt_bool(&get_json, "annotationStrUse") {
            set_nested(&mut config_obj, "annotationStr", "use", json!(use_it));
        }
        set_nested_string(
            &mut config_obj,
            &get_json,
            "annotationStrHead",
            "annotationStr",
            "head",
        );
        set_nested_string(
            &mut config_obj,
            &get_json,
            "annotationStrMiddle",
            "annotationStr",
            "middle",
        );
        set_nested_string(
            &mut config_obj,
            &get_json,
            "annotationStrEnd",
            "annotationStr",
            "end",
        );

        // ---- languages.json: custom languages table ----
        if let Some(Value::Array(rows)) = get_json("customLanguages") {
            let mut language = config_obj
                .get("language")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for row in rows {
                let Some(item) = row.as_object() else {
                    continue;
                };
                let name = item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if name.is_empty() {
                    continue;
                }
                let text = |key: &str, default: &str| {
                    item.get(key)
                        .and_then(Value::as_str)
                        .unwrap_or(default)
                        .to_string()
                };
                let mut entry = Map::new();
                entry.insert("head".into(), json!(text("head", "/*")));
                entry.insert("middle".into(), json!(text("middle", " * ")));
                entry.insert("end".into(), json!(text("end", " */")));
                entry.insert(
                    "functionSymbol".into(),
                    json!({
                        "head": text("functionHead", "/**"),
                        "middle": text("functionMiddle", " * @ "),
                        "end": text("functionEnd", " */"),
                    }),
                );
                let params = text("functionParams", "javascript");
                if !params.is_empty() {
                    entry.insert("functionParams".into(), json!(params));
                }
                language.insert(name.to_owned(), Value::Object(entry));
            }
            config_obj.insert("language".into(), Value::Object(language));
        }
        if let Some(raw) = get_json("customLanguagesJson").and_then(|v| value_text(&v)) {
            if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
                if let Some(overlay) = parsed.as_object() {
                    if let Some(language) = config_obj
                        .get_mut("language")
                        .and_then(Value::as_object_mut)
                    {
                        deep_merge_map(language, overlay);
                    }
                }
            }
        }

        // ---- header template table + JSON ----
        let mut custom_made = Map::new();
        if let Some(Value::Array(rows)) = get_json("headerFields") {
            for row in rows {
                let Some(item) = row.as_object() else {
                    continue;
                };
                let Some(key) = item.get("key").and_then(Value::as_str) else {
                    continue;
                };
                if key.is_empty() {
                    continue;
                }
                let value = item.get("value").cloned().unwrap_or_else(|| json!(""));
                custom_made.insert(key.to_owned(), value);
            }
        }
        if let Some(raw) = get_json("headerTemplateJson").and_then(|v| value_text(&v)) {
            if let Ok(Value::Object(overlay)) = serde_json::from_str::<Value>(&raw) {
                for (k, v) in overlay {
                    custom_made.insert(k, v);
                }
            }
        }

        // ---- function template table + JSON ----
        let mut cursor_mode = Map::new();
        if let Some(Value::Array(rows)) = get_json("functionFields") {
            for row in rows {
                let Some(item) = row.as_object() else {
                    continue;
                };
                let Some(key) = item.get("key").and_then(Value::as_str) else {
                    continue;
                };
                if key.is_empty() {
                    continue;
                }
                let value = item.get("value").cloned().unwrap_or_else(|| json!(""));
                cursor_mode.insert(key.to_owned(), value);
            }
        }
        if let Some(raw) = get_json("functionTemplateJson").and_then(|v| value_text(&v)) {
            if let Ok(Value::Object(overlay)) = serde_json::from_str::<Value>(&raw) {
                for (k, v) in overlay {
                    cursor_mode.insert(k, v);
                }
            }
        }

        // ---- advanced config JSON, merged last over configObj ----
        if let Some(raw) = get_json("advancedConfigJson").and_then(|v| value_text(&v)) {
            if let Ok(Value::Object(overlay)) = serde_json::from_str::<Value>(&raw) {
                deep_merge_map(&mut config_obj, &overlay);
            }
        }

        let timezone_offset_minutes = match get_json("timezoneOffsetMinutes") {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(DEFAULT_TIMEZONE_OFFSET_MINUTES),
            _ => DEFAULT_TIMEZONE_OFFSET_MINUTES,
        };

        Config {
            config_obj,
            custom_made,
            cursor_mode,
            timezone_offset_minutes,
        }
    }

    // ---- generic typed reads over config_obj ----

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.config_obj.get(key)
    }

    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.config_obj
            .get(key)
            .map(value_truthy)
            .unwrap_or(default)
    }

    pub fn get_int(&self, key: &str, default: i64) -> i64 {
        match self.config_obj.get(key) {
            Some(Value::Number(n)) => n
                .as_i64()
                .or_else(|| n.as_f64().map(|f| f as i64))
                .unwrap_or(default),
            Some(Value::String(s)) => s.trim().parse::<i64>().unwrap_or(default),
            _ => default,
        }
    }

    pub fn get_str(&self, key: &str, default: &str) -> String {
        match self.config_obj.get(key) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Null) | None => default.to_owned(),
            Some(other) => other.to_string(),
        }
    }

    pub fn get_string_array(&self, key: &str, default: &[&str]) -> Vec<String> {
        match self.config_obj.get(key) {
            Some(Value::Array(items)) if items.iter().all(Value::is_string) => items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => default.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    pub fn date_format(&self) -> String {
        self.get_str("dateFormat", "YYYY-MM-DD HH:mm:ss")
    }

    pub fn timezone_offset_minutes(&self) -> i64 {
        self.timezone_offset_minutes
    }

    pub fn create_file_time(&self) -> bool {
        self.get_bool("createFileTime", true)
    }

    pub fn wide_same(&self) -> bool {
        self.get_bool("wideSame", false)
    }

    pub fn wide_num(&self) -> i64 {
        self.get_int("wideNum", 13)
    }

    pub fn function_wide_num(&self) -> i64 {
        self.get_int("functionWideNum", 0)
    }

    pub fn move_cursor(&self) -> bool {
        self.get_bool("moveCursor", true)
    }

    pub fn file_path_colon(&self) -> String {
        self.get_str("filePathColon", DEFAULT_FILE_PATH_COLON)
    }

    pub fn newline_add_annotation(&self) -> bool {
        self.config_obj
            .get("switch")
            .and_then(Value::as_object)
            .and_then(|o| o.get("newlineAddAnnotation"))
            .map(value_truthy)
            .unwrap_or(true)
    }

    pub fn annotation_str(&self) -> CommentSymbol {
        let obj = self
            .config_obj
            .get("annotationStr")
            .and_then(Value::as_object);
        let get = |key: &str, default: &str| {
            obj.and_then(|o| o.get(key))
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_string()
        };
        CommentSymbol {
            head: get("head", "/*"),
            middle: get("middle", " * @"),
            end: get("end", " */"),
        }
    }

    pub fn annotation_str_use(&self) -> bool {
        self.config_obj
            .get("annotationStr")
            .and_then(Value::as_object)
            .and_then(|o| o.get("use"))
            .map(value_truthy)
            .unwrap_or(false)
    }

    pub fn language_map(&self) -> Option<&Map<String, Value>> {
        self.config_obj.get("language").and_then(Value::as_object)
    }

    pub fn language_def(&self, name: &str) -> Option<LanguageDef> {
        self.language_map()?
            .get(name)
            .and_then(LanguageDef::from_value)
    }

    pub fn has_language(&self, name: &str) -> bool {
        self.language_map().is_some_and(|m| m.contains_key(name))
    }

    pub fn get_language_entry(&self, name: &str) -> Option<&Value> {
        self.language_map()?.get(name)
    }

    pub fn special_option_setting_map(&self) -> Map<String, Value> {
        self.config_obj
            .get("specialOptions")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }
}

pub fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub fn value_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

pub fn template_value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn deep_merge_map(base: &mut Map<String, Value>, overlay: &Map<String, Value>) {
    for (k, v) in overlay {
        match (base.get_mut(k), v) {
            (Some(Value::Object(base_child)), Value::Object(overlay_child)) => {
                deep_merge_map(base_child, overlay_child);
            }
            _ => {
                base.insert(k.clone(), v.clone());
            }
        }
    }
}

fn opt_bool(get_json: &impl Fn(&str) -> Option<Value>, key: &str) -> Option<bool> {
    match get_json(key)? {
        Value::Bool(b) => Some(b),
        _ => None,
    }
}

fn set_bool_setting(
    config_obj: &mut Map<String, Value>,
    get_json: &impl Fn(&str) -> Option<Value>,
    setting: &str,
    target: &str,
) {
    if let Some(v) = opt_bool(get_json, setting) {
        config_obj.insert(target.into(), Value::Bool(v));
    }
}

fn set_int_setting(
    config_obj: &mut Map<String, Value>,
    get_json: &impl Fn(&str) -> Option<Value>,
    setting: &str,
    target: &str,
) {
    if let Some(Value::Number(n)) = get_json(setting) {
        if let Some(i) = n.as_i64() {
            config_obj.insert(target.into(), json!(i));
        }
    }
}

fn set_string_setting(
    config_obj: &mut Map<String, Value>,
    get_json: &impl Fn(&str) -> Option<Value>,
    setting: &str,
    target: &str,
) {
    if let Some(Value::String(s)) = get_json(setting) {
        config_obj.insert(target.into(), Value::String(s));
    }
}

fn set_string_array_setting(
    config_obj: &mut Map<String, Value>,
    get_json: &impl Fn(&str) -> Option<Value>,
    setting: &str,
    target: &str,
) {
    if let Some(Value::Array(items)) = get_json(setting) {
        if items.iter().all(Value::is_string) {
            config_obj.insert(target.into(), Value::Array(items));
        }
    }
}

fn set_nested(config_obj: &mut Map<String, Value>, parent: &str, key: &str, value: Value) {
    if let Some(obj) = config_obj.get_mut(parent).and_then(Value::as_object_mut) {
        obj.insert(key.to_owned(), value);
    }
}

fn set_nested_string(
    config_obj: &mut Map<String, Value>,
    get_json: &impl Fn(&str) -> Option<Value>,
    setting: &str,
    parent: &str,
    key: &str,
) {
    if let Some(Value::String(s)) = get_json(setting) {
        set_nested(config_obj, parent, key, Value::String(s));
    }
}
