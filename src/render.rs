//! Comment template rendering (`languageOutput.js` + `languageDifferent.js`).

use serde_json::{Map, Value};

use crate::config::{
    Config, SPECIAL_FILE_PATH, SPECIAL_LAST_EDIT_TIME, SPECIAL_LAST_EDITORS, SPECIAL_PARAM,
    SPECIAL_RETURN, builtin_symbol, template_value_text,
};
use crate::datetime;
use crate::language::{
    LanguageRef, RenderStyle, create_file_path, fs_path_fn, get_colon_pair,
    get_language_or_file_setting, get_special_option_name, get_special_options_key,
    no_link_head_end, render_style, replace_symbol_str, same_length_fn, space_string_fn,
};
use crate::textutil::utf16_len;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BuiltinFamily {
    Js,
    Html,
    Python,
    Lua,
    Vb,
    Shell,
}

fn builtin_family(name: &str) -> BuiltinFamily {
    match name {
        "html" => BuiltinFamily::Html,
        "python" => BuiltinFamily::Python,
        "lua" => BuiltinFamily::Lua,
        "vb" => BuiltinFamily::Vb,
        "shellscript" => BuiltinFamily::Shell,
        _ => BuiltinFamily::Js,
    }
}

fn custom_symbol(style: &RenderStyle) -> Option<&crate::config::CommentSymbol> {
    match style {
        RenderStyle::Custom(sym) | RenderStyle::FallbackCustom(sym) => Some(sym),
        RenderStyle::Builtin(_) => None,
    }
}

/// `newlineAddAnnotationFn`: puts the comment middle prefix on every line of
/// a multiline field value.
pub fn newline_add_annotation(value: &str, file_end: &LanguageRef, config: &Config) -> String {
    if !config.newline_add_annotation() {
        return value.to_owned();
    }
    let middle: Option<String> = if file_end.user_language {
        config
            .language_def(&file_end.name)
            .map(|def| def.middle)
            .or_else(|| Some(String::new()))
    } else if !file_end.is_no_match() {
        Some(builtin_symbol(&file_end.name).middle)
    } else if config.annotation_str_use() {
        Some(config.annotation_str().middle)
    } else {
        Some(builtin_symbol("javascript").middle)
    };
    let Some(middle) = middle else {
        return value.to_owned();
    };
    let marker = "\u{E000}obkoro1\u{E000}";
    let mut v = value.replace("\r\n", &format!("{marker}{middle}"));
    v = v.replace('\n', &format!("\n{middle}"));
    v = v.replace('\r', &format!("\r{middle}"));
    v = v.replace(marker, "\r\n");
    v
}

pub fn top_middle(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    key: &str,
    value: &str,
) -> String {
    let style = render_style(config, file_end, false);
    let colon = get_colon_pair(config, fs_path, "colon", file_end);
    if let Some(sym) = custom_symbol(&style) {
        return format!("{}{}{}{}\r\n", sym.middle, key, colon[0], value);
    }
    let at = get_colon_pair(config, fs_path, "atSymbol", file_end);
    let name = match &style {
        RenderStyle::Builtin(n) => n.as_str(),
        _ => "javascript",
    };
    match builtin_family(name) {
        BuiltinFamily::Js | BuiltinFamily::Html => {
            format!(" * {}{}{}{}\r\n", at[0], key, colon[0], value)
        }
        BuiltinFamily::Python | BuiltinFamily::Lua => format!("{}{}{}\r\n", key, colon[0], value),
        BuiltinFamily::Vb => format!("' {}{}{}{}\r\n", at[0], key, colon[0], value),
        BuiltinFamily::Shell => format!(" # {}{}{}{}\r\n", at[0], key, colon[0], value),
    }
}

pub fn middle_tpl(
    data: &Map<String, Value>,
    config: &Config,
    file_end: &LanguageRef,
    fs_path: &str,
) -> String {
    let mut out = String::new();
    for (key, value) in data {
        let value = template_value_text(value);
        let value = newline_add_annotation(&value, file_end, config);
        out.push_str(&top_middle(config, fs_path, file_end, key, &value));
    }
    out
}

pub fn top_head_end(config: &Config, file_end: &LanguageRef, str_body: &str) -> String {
    let style = render_style(config, file_end, false);
    if let Some(sym) = custom_symbol(&style) {
        return format!("{}\r\n{}{}\r\n", sym.head, str_body, sym.end);
    }
    let name = match &style {
        RenderStyle::Builtin(n) => n.as_str(),
        _ => "javascript",
    };
    match name {
        "lua" => format!("--[[\r\n{}--]]\r\n", str_body),
        "python" => format!("'''\r\n{}'''\r\n", str_body),
        "html" => format!("<!--\r\n{}-->\r\n", str_body),
        "vb" => format!("'\r\n{}'\r\n", str_body),
        "shellscript" => format!("###\r\n{}### \r\n", str_body),
        _ => format!("/*\r\n{} */\r\n", str_body),
    }
}

pub fn head_notes(
    data: &Map<String, Value>,
    config: &Config,
    file_end: &LanguageRef,
    fs_path: &str,
    language_id: &str,
) -> String {
    let body = middle_tpl(data, config, file_end, fs_path);
    if no_link_head_end(config, file_end, fs_path, language_id, "head") {
        return body;
    }
    top_head_end(config, file_end, &body)
}

pub fn fn_middle_key(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    indent: &str,
    key: &str,
    value: &str,
) -> String {
    let style = render_style(config, file_end, true);
    let colon = get_colon_pair(config, fs_path, "colon", file_end);
    if let Some(sym) = custom_symbol(&style) {
        return format!("{}{}{}{}{}\r\n", indent, sym.middle, key, colon[1], value);
    }
    let at = get_colon_pair(config, fs_path, "atSymbol", file_end);
    let name = match &style {
        RenderStyle::Builtin(n) => n.as_str(),
        _ => "javascript",
    };
    match builtin_family(name) {
        BuiltinFamily::Js | BuiltinFamily::Html => {
            format!("{}* {}{}{}{}\r\n ", indent, at[1], key, colon[1], value)
        }
        BuiltinFamily::Python | BuiltinFamily::Lua => {
            format!("{}{}{}{}{}\r\n", indent, at[1], key, colon[1], value)
        }
        BuiltinFamily::Vb => format!("{}' {}{}{}{}\r\n", indent, at[1], key, colon[1], value),
        BuiltinFamily::Shell => format!("{} # {}{}{}{}\r\n", indent, at[1], key, colon[1], value),
    }
}

pub fn fn_middle_param(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    indent: &str,
    key: &str,
    type_val: &str,
) -> String {
    let style = render_style(config, file_end, true);
    if let Some(sym) = custom_symbol(&style) {
        return format!("{}{}{} {}\r\n", indent, sym.middle, key, type_val);
    }
    let at = get_colon_pair(config, fs_path, "atSymbol", file_end);
    let name = match &style {
        RenderStyle::Builtin(n) => n.as_str(),
        _ => "javascript",
    };
    match builtin_family(name) {
        BuiltinFamily::Js | BuiltinFamily::Html => {
            format!("{}* {}{} {}\r\n ", indent, at[1], key, type_val)
        }
        BuiltinFamily::Python | BuiltinFamily::Lua => {
            format!("{}{}{} {}\r\n", indent, at[1], key, type_val)
        }
        BuiltinFamily::Vb => format!("{}' {}{} {}\r\n", indent, at[1], key, type_val),
        BuiltinFamily::Shell => format!("{} # {}{} {}\r\n", indent, at[1], key, type_val),
    }
}

pub fn fn_closure(
    config: &Config,
    file_end: &LanguageRef,
    indent: &str,
    str_content: &str,
    next_line_exists: bool,
) -> String {
    let style = render_style(config, file_end, true);
    let mut res = if let Some(sym) = custom_symbol(&style) {
        format!(
            "{}{}\r\n{}{}{}",
            indent, sym.head, str_content, indent, sym.end
        )
    } else {
        let name = match &style {
            RenderStyle::Builtin(n) => n.as_str(),
            _ => "javascript",
        };
        match name {
            "python" => format!("{}'''\r\n{}{}'''", indent, str_content, indent),
            "lua" => format!("{}--[[\r\n{}{}--]]", indent, str_content, indent),
            "vb" => format!("{}'\r\n{}{}'", indent, str_content, indent),
            "shellscript" => format!("{}###\r\n{}{}###", indent, str_content, indent),
            _ => format!("{}/**\r\n {}{}*/", indent, str_content, indent),
        }
    };
    if !next_line_exists {
        res.push_str("\r\n");
    }
    res
}

/// `ChangeFont.star`: the comment start used when scanning for a header.
pub fn annotation_starts(
    config: &Config,
    file_end: &LanguageRef,
    fs_path: &str,
    language_id: &str,
) -> String {
    if no_link_head_end(config, file_end, fs_path, language_id, "head") {
        let style = render_style(config, file_end, false);
        if let Some(sym) = custom_symbol(&style) {
            return sym.middle.clone();
        }
    }
    let style = render_style(config, file_end, false);
    match &style {
        RenderStyle::Builtin(n) => builtin_symbol(n).head,
        RenderStyle::Custom(sym) | RenderStyle::FallbackCustom(sym) => sym.head.clone(),
    }
}

fn header_field_line(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    name: &str,
    value: &str,
) -> String {
    let style = render_style(config, file_end, false);
    let colon = get_colon_pair(config, fs_path, "colon", file_end);
    if let Some(sym) = custom_symbol(&style) {
        return format!("{}{}{}{}", sym.middle, name, colon[0], value);
    }
    let at = get_colon_pair(config, fs_path, "atSymbol", file_end);
    let builtin = match &style {
        RenderStyle::Builtin(n) => n.as_str(),
        _ => "javascript",
    };
    match builtin_family(builtin) {
        BuiltinFamily::Js | BuiltinFamily::Html => {
            format!(" * {}{}{}{}", at[0], name, colon[0], value)
        }
        BuiltinFamily::Python | BuiltinFamily::Lua => format!("{}{}{}", name, colon[0], value),
        BuiltinFamily::Vb => format!("' {}{}{}{}", at[0], name, colon[0], value),
        BuiltinFamily::Shell => format!(" # {}{}{}{}", at[0], name, colon[0], value),
    }
}

pub fn last_editors_str(
    config: &Config,
    fs_path: &str,
    language_id: &str,
    file_end: &LanguageRef,
    value: &str,
) -> String {
    let name = get_special_options_key(config, fs_path, language_id, SPECIAL_LAST_EDITORS);
    header_field_line(config, fs_path, file_end, &name, value)
}

pub fn last_time_str(
    config: &Config,
    fs_path: &str,
    language_id: &str,
    file_end: &LanguageRef,
    now_unix: i64,
) -> String {
    let name = get_special_options_key(config, fs_path, language_id, SPECIAL_LAST_EDIT_TIME);
    let date = datetime::format_timestamp(
        now_unix,
        config.timezone_offset_minutes(),
        &config.date_format(),
    );
    header_field_line(config, fs_path, file_end, &name, &date)
}

/// `mockCreateMiddle`: renders just the FilePath field and applies the original
/// split/rejoin quirk for prefixes containing `\r\n`.
pub fn mock_create_middle(
    config: &Config,
    file_path_value: &str,
    file_end: &LanguageRef,
    fs_path: &str,
    language_id: &str,
    project_root: Option<&str>,
) -> String {
    let path = create_file_path(config, file_path_value, fs_path, project_root);
    let name = get_special_option_name(config, fs_path, language_id, SPECIAL_FILE_PATH, false)
        .unwrap_or_else(|| SPECIAL_FILE_PATH.to_owned());
    let mut data = Map::new();
    data.insert(name, Value::String(path));
    let data = same_length_fn(data, "head", config);
    let mut result = String::new();
    for (key, value) in data {
        let res = top_middle(
            config,
            fs_path,
            file_end,
            &key,
            &template_value_text(&value),
        );
        let parts: Vec<&str> = res.split("\r\n").collect();
        result = if parts.len() >= 2 {
            format!("{}{}", parts[1], parts[0])
        } else {
            parts[0].to_owned()
        };
    }
    result
}

fn shape_pair(config: &Config) -> (String, String) {
    match config.config_obj.get("functionParamsShape") {
        Some(Value::Array(items)) => {
            let open = items
                .first()
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let close = items
                .get(1)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            (open, close)
        }
        Some(Value::String(s)) if s == "no type" => (String::new(), String::new()),
        _ => ("{".to_owned(), "}".to_owned()),
    }
}

fn parameter_shape_is_no_type(config: &Config) -> bool {
    matches!(config.config_obj.get("functionParamsShape"), Some(Value::String(s)) if s == "no type")
}

pub fn get_todo_type(config: &Config, item: Option<&Map<String, Value>>) -> String {
    let (open, close) = shape_pair(config);
    let item_type = item.and_then(|o| o.get("type")).and_then(Value::as_str);
    let configured = config.get_str("functionTypeSymbol", "*");
    let symbol = match item_type {
        None | Some("*") => configured.as_str(),
        Some(other) => other,
    };
    if configured == "match param no type" {
        return format!("{open}{close}");
    }
    format!("{open}{symbol}{close}")
}

pub fn get_type_val(config: &Config, item: Option<&Map<String, Value>>) -> String {
    let type_val = get_todo_type(config, item);
    let param = item.and_then(|o| o.get("param")).and_then(Value::as_str);
    let item_type = item.and_then(|o| o.get("type"));
    if parameter_shape_is_no_type(config) {
        return match param {
            Some(p) => p.to_owned(),
            None => String::new(),
        };
    }
    if item_type.is_none() && param.is_none() {
        return type_val;
    }
    let order = config.get_str("typeParamOrder", "type param");
    let param_str = param.unwrap_or("");
    let mut res = String::new();
    match order.as_str() {
        "type param" => res = format!("{type_val} {param_str}"),
        "param type" => res = format!("{param_str} {type_val}"),
        "param" => res = param_str.to_owned(),
        _ => {}
    }
    let add = config.get_str("functionParamAddStr", "");
    if !add.is_empty() {
        return format!("{res}{add}");
    }
    res
}

fn params_handle(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    indent: &str,
    key: &str,
    value: &Value,
) -> String {
    if let Value::Array(items) = value {
        let mut params = String::new();
        for item in items {
            let type_val = get_type_val(config, item.as_object());
            params.push_str(&fn_middle_param(
                config, fs_path, file_end, indent, key, &type_val,
            ));
        }
        params
    } else {
        let type_val = get_type_val(config, None);
        fn_middle_param(config, fs_path, file_end, indent, key, &type_val)
    }
}

fn handle_param_return(
    config: &Config,
    fs_path: &str,
    file_end: &LanguageRef,
    language_id: &str,
    indent: &str,
    key: &str,
    value: &Value,
    no_match: &mut bool,
) -> String {
    let mut display_key = key.to_owned();
    let special_param = get_special_option_name(config, fs_path, language_id, SPECIAL_PARAM, true);
    let special_return =
        get_special_option_name(config, fs_path, language_id, SPECIAL_RETURN, true);
    let func_wide = config.function_wide_num();
    if key.starts_with("param") {
        if let Some(sp) = special_param {
            display_key = space_string_fn(&sp, func_wide, config);
        }
    } else if key.starts_with("return") {
        if let Some(sr) = special_return {
            display_key = space_string_fn(&sr, func_wide, config);
        }
    }
    let no_match_params = config.get_str("NoMatchParams", "no show param");
    if key.starts_with("param") && !value.is_array() {
        *no_match = true;
        if no_match_params == "no show param" {
            return String::new();
        }
    }
    if no_match_params == "no show param and return" && *no_match {
        return String::new();
    }
    params_handle(config, fs_path, file_end, indent, &display_key, value)
}

/// The port of `FunctionTplStr.generate()`.
#[allow(clippy::too_many_arguments)]
pub fn generate_function_tpl(
    data: &Map<String, Value>,
    config: &Config,
    file_end: &LanguageRef,
    fs_path: &str,
    language_id: &str,
    line_space: u32,
    next_line_exists: bool,
) -> String {
    let blank = get_language_or_file_setting(
        config,
        fs_path,
        language_id,
        "functionBlankSpaceAll",
        "functionBlankSpace",
        Value::Number(0.into()),
    );
    let blank_num = match blank {
        Value::Number(n) => n.as_i64().unwrap_or(0),
        Value::String(s) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    };
    let total_indent = (line_space as i64 + blank_num).max(0) as usize;
    let indent = " ".repeat(total_indent);
    let mut str_content = String::new();
    let mut no_match = false;
    for (key, value) in data {
        if key.starts_with("param") || key.starts_with("return") {
            str_content.push_str(&handle_param_return(
                config,
                fs_path,
                file_end,
                language_id,
                &indent,
                key,
                value,
                &mut no_match,
            ));
        } else {
            str_content.push_str(&fn_middle_key(
                config,
                fs_path,
                file_end,
                &indent,
                key,
                &template_value_text(value),
            ));
        }
    }
    let tpl = if no_link_head_end(config, file_end, fs_path, language_id, "function") {
        str_content
    } else {
        fn_closure(config, file_end, &indent, &str_content, next_line_exists)
    };
    replace_symbol_str(&tpl, file_end, "fn", config, fs_path)
}

/// `sameLengthFn` helper used by filePath mock rendering.
pub fn same_length_head(data: Map<String, Value>, config: &Config) -> Map<String, Value> {
    same_length_fn(data, "head", config)
}

/// Formatting helper exposed for tests: the effective symbol for a language.
pub fn effective_symbol(
    config: &Config,
    file_end: &LanguageRef,
    is_function: bool,
) -> crate::config::CommentSymbol {
    match render_style(config, file_end, is_function) {
        RenderStyle::Builtin(name) => builtin_symbol(&name),
        RenderStyle::Custom(sym) | RenderStyle::FallbackCustom(sym) => sym,
    }
}

pub fn fs_suffix(path: &str, config: &Config) -> String {
    fs_path_fn(path, config)
}

#[allow(dead_code)]
fn _utf16_len_used(s: &str) -> usize {
    utf16_len(s)
}
