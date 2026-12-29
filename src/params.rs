//! Function parameter extraction for the nine supported language families.

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::language::{LanguageRef, space_string_fn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamItem {
    pub type_name: String,
    pub param: String,
}

impl ParamItem {
    fn new(type_name: impl Into<String>, param: impl Into<String>) -> Self {
        ParamItem {
            type_name: type_name.into(),
            param: param.into(),
        }
    }

    fn to_value(&self) -> Value {
        json!({ "type": self.type_name, "param": self.param })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Extractor {
    Js,
    Ts,
    Java,
    Python,
    Rust,
    Go,
    C,
    Php,
    Solidity,
}

fn extractor_from_name(name: &str) -> Option<Extractor> {
    match name {
        "javascript" | "javascriptreact" | "vue" | "html" => Some(Extractor::Js),
        "typescript" | "typescriptreact" => Some(Extractor::Ts),
        "java" => Some(Extractor::Java),
        "python" => Some(Extractor::Python),
        "rust" => Some(Extractor::Rust),
        "go" => Some(Extractor::Go),
        "c" | "cpp" => Some(Extractor::C),
        "php" => Some(Extractor::Php),
        "solidity" => Some(Extractor::Solidity),
        _ => None,
    }
}

fn first_capture<'a>(re: &Regex, text: &'a str, index: usize) -> Option<String> {
    let caps = re.captures(text)?;
    caps.get(index).map(|m| m.as_str().to_owned())
}

fn find_params_by_first<'a>(patterns: &[(&Regex, usize)], text: &'a str) -> String {
    for (re, index) in patterns {
        if let Some(params) = first_capture(re, text, *index) {
            return params;
        }
    }
    String::new()
}

fn parse_js(params: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"\s*([.\s]*)([A-Za-z_][A-Za-z0-9_]*)[^,]*").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let param = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let type_name = if prefix.starts_with("...") {
            "array"
        } else {
            "*"
        };
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_js(text: &str) -> Vec<ParamItem> {
    let match_function =
        Regex::new(r"(?-u:\b)function(?-u:\b)(\s?[A-Za-z_][A-Za-z0-9_]*?\s?)\((.*)\)").unwrap();
    let arrow_function =
        Regex::new(r"([A-Za-z_][A-Za-z0-9_]*?)\s*=\s*(async)?\s*?\(?(.*)\)?\s*=>").unwrap();
    let class_function = Regex::new(r"\s*([A-Za-z_][A-Za-z0-9_]*?)\s*\((.*)\)\s*\{").unwrap();
    let obj_function =
        Regex::new(r"^\s*([A-Za-z_][A-Za-z0-9_]*?)\s*:\s*(?-u:\b)function(?-u:\b)\s*[A-Za-z0-9_]*?\s*\((.*)\)\s*")
            .unwrap();
    let params = find_params_by_first(
        &[
            (&match_function, 2),
            (&arrow_function, 3),
            (&class_function, 2),
            (&obj_function, 2),
        ],
        text,
    );
    parse_js(&params)
}

fn parse_ts(params: &str) -> Vec<ParamItem> {
    let mut params = Regex::new(r"\(.*?\)")
        .unwrap()
        .replace_all(params, " korofunction ")
        .into_owned();
    params = Regex::new(r"\[+[^\[\]]+\]+")
        .unwrap()
        .replace_all(&params, " koroarray ")
        .into_owned();
    params = Regex::new(r"\{+[^{}]+\}+")
        .unwrap()
        .replace_all(&params, " koroobject ")
        .into_owned();
    let re = Regex::new(r"\s*([.\s]*)([A-Za-z_][A-Za-z0-9_]*)(\s*\??\s*:\s*([A-Za-z0-9_]+))?[^,]*")
        .unwrap();
    let koro_word = Regex::new(r"koro[A-Za-z0-9_]+").unwrap();
    let whitespace = Regex::new(r"\s+").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(&params) {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let raw_param = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let mut type_name = caps
            .get(4)
            .map(|m| whitespace.replace_all(m.as_str(), "").into_owned())
            .unwrap_or_else(|| "*".to_owned());
        let index = out.len();
        let param = koro_word
            .replace_all(raw_param, format!("param{}", index + 1))
            .into_owned();
        if let Some(rest) = type_name.strip_prefix("koro") {
            type_name = rest.to_owned();
        } else {
            type_name = type_name.replacen("koro", "", 1);
        }
        if prefix.starts_with("...") {
            type_name = "array".to_owned();
        }
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_ts(text: &str) -> Vec<ParamItem> {
    let match_function =
        Regex::new(r"(?-u:\b)function(?-u:\b)\s*([A-Za-z_][A-Za-z0-9_]*?)\s*[^\(\)]*\((.*)\)")
            .unwrap();
    let arrow_function =
        Regex::new(r"([A-Za-z_][A-Za-z0-9_]*?)\s*[^=]*=\s*(async)?\s*\(?(.+)\)?.*=>").unwrap();
    let class_function =
        Regex::new(r"^(\s*[A-Za-z0-9_]*?\s+)?\s*([A-Za-z_][A-Za-z0-9_]*?)[^\(\)]*\((.*)\)\s*.*?\{")
            .unwrap();
    let obj_function =
        Regex::new(r"^\s*([A-Za-z_][A-Za-z0-9_]*?)\s*:\s*(?-u:\b)function(?-u:\b)[^\(\)]*\((.*)\)")
            .unwrap();
    let params = find_params_by_first(
        &[
            (&match_function, 2),
            (&arrow_function, 3),
            (&class_function, 3),
            (&obj_function, 2),
        ],
        text,
    );
    parse_ts(&params)
}

fn parse_java(params: &str) -> Vec<ParamItem> {
    let re =
        Regex::new(r"\s*([A-Za-z0-9_\[\]\.\s]{2,}(\s*<.*?>)?)\s+([A-Za-z_][A-Za-z0-9_]*)[^,]*")
            .unwrap();
    let whitespace = Regex::new(r"\s+").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let type_name = whitespace
            .replace_all(caps.get(1).map(|m| m.as_str()).unwrap_or(""), "")
            .into_owned();
        let param = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_java(text: &str) -> Vec<ParamItem> {
    let mut text = text.trim().to_owned();
    for modifier in ["public", "private", "protected", "default"] {
        let re = Regex::new(&format!(r"^\s*(?:{modifier})\s+")).unwrap();
        text = re.replace(&text, "").into_owned();
    }
    let match_function =
        Regex::new(r"([A-Za-z_][A-Za-z0-9_]*?)\s+([A-Za-z0-9_]+)\s*\((.*?)\)").unwrap();
    let params = first_capture(&match_function, &text, 3).unwrap_or_default();
    parse_java(&params)
}

fn parse_star_language(params: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"\s*([*\s]*)([A-Za-z0-9_]+)(\s*:\s*([A-Za-z0-9_]+))?[^,]*").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let param = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let mut type_name = "*".to_owned();
        if prefix.contains("**") {
            type_name = "object".to_owned();
        } else if prefix.contains('*') {
            type_name = "array".to_owned();
        } else if let Some(t) = caps.get(4) {
            type_name = t.as_str().to_owned();
        }
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_python(text: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"(?-u:\b)def(?-u:\b)\s+([A-Za-z0-9_]+)\s*\((.*)\)").unwrap();
    let params = first_capture(&re, text, 2).unwrap_or_default();
    parse_star_language(&params)
}

fn extract_rust(text: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"(?-u:\b)fn(?-u:\b)\s+([A-Za-z0-9_]+)\s*\((.*)\)").unwrap();
    let params = first_capture(&re, text, 2).unwrap_or_default();
    parse_star_language(&params)
}

fn parse_go(params: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"\s*([A-Za-z_][A-Za-z0-9_]*)(\s+[^,]*)?[^,]*").unwrap();
    let whitespace = Regex::new(r"\s+").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let param = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let type_name = caps
            .get(2)
            .map(|m| whitespace.replace_all(m.as_str(), "").into_owned())
            .unwrap_or_else(|| "*".to_owned());
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_go(text: &str) -> Vec<ParamItem> {
    let match_function = Regex::new(r"(?-u:\b)func(?-u:\b).*([A-Za-z0-9_]+)\s*\((.*?)\)").unwrap();
    let match_no_name = Regex::new(r"(?-u:\b)func(?-u:\b)\s*\((.*?)\)").unwrap();
    let params = if let Some(p) = first_capture(&match_function, text, 2) {
        p
    } else {
        first_capture(&match_no_name, text, 1).unwrap_or_default()
    };
    parse_go(&params)
}

fn parse_c(params: &str) -> Vec<ParamItem> {
    let mut params = params.to_owned();
    for keyword in ["const", "struct"] {
        let re = Regex::new(&format!(r"\s*{keyword}\s+")).unwrap();
        params = re.replace_all(&params, "").into_owned();
    }
    let re = Regex::new(
        r"\s*([A-Za-z0-9_\[\]\.\s*&]{2,}(\s*<.*?>)?)\s+([A-Za-z_*&.]*[A-Za-z0-9_]*)[^,]*",
    )
    .unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(&params) {
        let type_name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let param = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_c(text: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"(\s*[A-Za-z0-9_]*?\s+)?\s*([A-Za-z_][A-Za-z0-9_]*?)\s*\((.*)\)").unwrap();
    let params = first_capture(&re, text, 3).unwrap_or_default();
    parse_c(&params)
}

fn parse_php(params: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"\s*([.\s]*)(([A-Za-z0-9_]+)\s+)?(\$[$A-Za-z0-9_]*)[^,]*").unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let param = caps.get(4).map(|m| m.as_str()).unwrap_or("");
        let mut type_name = "*".to_owned();
        if prefix.starts_with("...") {
            type_name = "array".to_owned();
        }
        if let Some(t) = caps.get(3) {
            if !t.as_str().is_empty() {
                type_name = t.as_str().to_owned();
            }
        }
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_php(text: &str) -> Vec<ParamItem> {
    let re =
        Regex::new(r"(?-u:\b)function(?-u:\b)(\s?[A-Za-z_][A-Za-z0-9_]*?\s?)\((.*)\)").unwrap();
    let params = first_capture(&re, text, 2).unwrap_or_default();
    parse_php(&params)
}

fn parse_solidity(params: &str) -> Vec<ParamItem> {
    let re =
        Regex::new(r"\s*([A-Za-z0-9_\[\]\.\s*]{2,}(\s*<.*?>)?)\s+([A-Za-z_*&][A-Za-z0-9_]*)[^,]*")
            .unwrap();
    let mut out = Vec::new();
    for caps in re.captures_iter(params) {
        let type_name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let param = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        out.push(ParamItem::new(type_name, param));
    }
    out
}

fn extract_solidity(text: &str) -> Vec<ParamItem> {
    let re = Regex::new(r"(?-u:\b)function(?-u:\b)\s*(\s*[A-Za-z0-9_]*?\s+)?\s*([A-Za-z_][A-Za-z0-9_]*?)\s*\((.*)\)")
        .unwrap();
    let params = first_capture(&re, text, 3).unwrap_or_default();
    parse_solidity(&params)
}

/// Returns the extracted parameters, or `None` when nothing was matched.
fn extract_params(kind: Extractor, text: &str) -> Option<Vec<ParamItem>> {
    let params = match kind {
        Extractor::Js => extract_js(text),
        Extractor::Ts => extract_ts(text),
        Extractor::Java => extract_java(text),
        Extractor::Python => extract_python(text),
        Extractor::Rust => extract_rust(text),
        Extractor::Go => extract_go(text),
        Extractor::C => extract_c(text),
        Extractor::Php => extract_php(text),
        Extractor::Solidity => extract_solidity(text),
    };
    if params.is_empty() {
        None
    } else {
        Some(params)
    }
}

/// Applies `FunctionParams`: parses `text` and, on a match, stores the
/// parameter array under the padded `param` key.
pub fn apply_function_params(
    config: &Config,
    data: &mut Map<String, Value>,
    language_id: &str,
    file_end: &LanguageRef,
    text: &str,
) -> bool {
    if !config.get_bool("openFunctionParamsCheck", true) {
        return false;
    }
    let mut kind: Option<Extractor> = None;
    if file_end.user_language {
        if let Some(def) = config.language_def(&file_end.name) {
            if let Some(fp) = def.function_params.as_deref() {
                kind = extractor_from_name(fp);
            }
        }
    }
    if kind.is_none() {
        kind = extractor_from_name(language_id);
    }
    let Some(kind) = kind else { return false };
    let Some(params) = extract_params(kind, text) else {
        return false;
    };
    let key = space_string_fn("param", config.function_wide_num(), config);
    let values = params.iter().map(ParamItem::to_value).collect();
    data.insert(key, Value::Array(values));
    true
}
