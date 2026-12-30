//! Unit tests for the pure configuration, template, parsing and save-scan
//! logic. These never touch the OpenIDEA host.

use openidea_plugin::{Position, Range, TextEdit};
use openidea_plugin_koro_fileheader::config::{Config, DEFAULT_FILE_PATH_COLON, builtin_symbol};
use openidea_plugin_koro_fileheader::datetime;
use openidea_plugin_koro_fileheader::language::{
    LanguageRef, RenderStyle, auth_list, change_prototype_name_fn, create_file_path,
    file_end_match, fs_path_fn, get_colon_pair, get_language_or_file_setting,
    get_special_option_name, in_folder_blacklist, no_link_head_end, render_style,
    replace_symbol_str, same_length_fn, space_string_fn, special_language_fn,
};
use openidea_plugin_koro_fileheader::logic::{
    GitInfo, GitValue, LogicCtx, PluginLineEdit, build_function_annotation, change_tpl_value,
    cursor_option_handle_fn, diff_only_contains_plugin_edits, handle_tpl_fn, header_annotation,
    line_space_fn, needs_git, save_replace_time, set_git_config, should_auto_add,
    template_needs_git_text, throttle_allows, user_set,
};
use openidea_plugin_koro_fileheader::params::apply_function_params;
use openidea_plugin_koro_fileheader::render::{
    generate_function_tpl, get_type_val, newline_add_annotation,
};
use openidea_plugin_koro_fileheader::textutil::{
    apply_edits_to_text, effective_language_id, infer_language_from_path, leading_whitespace,
    path_file_name, split_lines, utf16_len,
};
use serde_json::{Map, Value, json};

const NOW: i64 = 1_700_000_000; // 2023-11-14 22:13:20 UTC
const NOW_STR: &str = "2023-11-14 22:13:20";
const NOW_STR_BEIJING: &str = "2023-11-15 06:13:20";
const PROJECT_ROOT: &str = "/project";

fn git_ok() -> GitInfo {
    GitInfo::ok("Alice", "alice@example.com")
}

fn ctx<'a>(
    config: &'a Config,
    git: &'a GitInfo,
    path: &'a str,
    language_id: &'a str,
) -> LogicCtx<'a> {
    LogicCtx {
        config,
        fs_path: path,
        language_id,
        project_root: Some(PROJECT_ROOT),
        now_unix: NOW,
        file_modified: None,
        git,
    }
}

// ---------------------------------------------------------------------------
// datetime
// ---------------------------------------------------------------------------

#[test]
fn formats_timestamps_with_offset_and_tokens() {
    assert_eq!(
        datetime::format_timestamp(0, 0, "YYYY-MM-DD HH:mm:ss"),
        "1970-01-01 00:00:00"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "YYYY-MM-DD HH:mm:ss"),
        NOW_STR
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 480, "YYYY-MM-DD HH:mm:ss"),
        "2023-11-15 06:13:20"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, -300, "YYYY-MM-DD HH:mm:ss"),
        "2023-11-14 17:13:20"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "YYYY/MM/DD"),
        "2023/11/14"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "YY-M-D H:m:s"),
        "23-11-14 22:13:20"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "dddd ddd dd d"),
        "Tuesday Tue Tu 2"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "MMMM MMM A a hh h"),
        "November Nov PM pm 10 10"
    );
    assert_eq!(datetime::format_timestamp(NOW, 480, "Z ZZ"), "+0800 +08:00");
    assert_eq!(
        datetime::format_timestamp(NOW, -330, "Z ZZ"),
        "-0530 -05:30"
    );
    assert_eq!(
        datetime::format_timestamp(NOW, 0, "X x [YYYY] \\Y"),
        "1700000000 1700000000000 YYYY Y"
    );
    // Midnight and negative timestamps.
    assert_eq!(
        datetime::format_timestamp(-1, 0, "YYYY-MM-DD HH:mm:ss"),
        "1969-12-31 23:59:59"
    );
    assert_eq!(
        datetime::format_timestamp(86_399, 0, "YYYY-MM-DD A hh:mm:ss"),
        "1970-01-01 PM 11:59:59"
    );
}

// ---------------------------------------------------------------------------
// text helpers
// ---------------------------------------------------------------------------

#[test]
fn text_and_path_helpers() {
    assert_eq!(utf16_len("abc"), 3);
    assert_eq!(utf16_len("你好"), 2);
    assert_eq!(utf16_len("a😀"), 3);
    assert_eq!(split_lines("a\r\nb\nc\rd"), vec!["a", "b", "c", "d"]);
    assert_eq!(split_lines("a\n"), vec!["a", ""]);
    assert_eq!(split_lines(""), vec![""]);
    assert_eq!(leading_whitespace("  \tx"), 3);
    assert_eq!(path_file_name("C:\\proj\\src\\a.js"), "a.js");
    assert_eq!(path_file_name("/proj/src/a.js"), "a.js");
    assert_eq!(infer_language_from_path("/a/foo.tsx"), "typescriptreact");
    assert_eq!(infer_language_from_path("/a/FLASK.PY"), "python");
    assert_eq!(infer_language_from_path("/a/README.unknown"), "text");
    assert_eq!(effective_language_id("text", "/a/b.js"), "javascript");
    assert_eq!(effective_language_id("PlainText", "/a/b.js"), "javascript");
    assert_eq!(effective_language_id("rust", "/a/b.js"), "rust");

    let edit = TextEdit {
        range: Range::new(Position::new(0, 0), Position::new(0, 3)),
        text: "你好".into(),
    };
    assert_eq!(
        apply_edits_to_text("abcdef", &[edit]).as_deref(),
        Some("你好def")
    );
    let overlapping = [
        TextEdit {
            range: Range::new(Position::new(0, 0), Position::new(0, 3)),
            text: "x".into(),
        },
        TextEdit {
            range: Range::new(Position::new(0, 2), Position::new(0, 4)),
            text: "y".into(),
        },
    ];
    assert_eq!(apply_edits_to_text("abcdef", &overlapping), None);
}

// ---------------------------------------------------------------------------
// config
// ---------------------------------------------------------------------------

#[test]
fn default_config_matches_original_defaults() {
    let config = Config::default();
    assert!(config.get_bool("createFileTime", false));
    assert!(config.get_bool("autoAdd", false));
    assert_eq!(config.get_int("autoAddLine", 0), 100);
    assert!(config.get_bool("autoAlready", false));
    assert_eq!(config.get_int("throttleTime", 0), 60_000);
    assert_eq!(config.date_format(), "YYYY-MM-DD HH:mm:ss");
    assert_eq!(config.wide_num(), 13);
    assert_eq!(config.function_wide_num(), 0);
    assert!(!config.annotation_str_use());
    assert_eq!(config.annotation_str().head, "/*");
    assert_eq!(config.annotation_str().middle, " * @");
    assert_eq!(config.annotation_str().end, " */");
    assert_eq!(config.file_path_colon(), DEFAULT_FILE_PATH_COLON);
    assert_eq!(
        config.get_string_array("prohibitAutoAdd", &[]),
        vec!["json".to_owned()]
    );
    assert_eq!(
        config.get_string_array("folderBlacklist", &[]),
        vec![
            "node_modules".to_owned(),
            "文件夹禁止自动添加头部注释".to_owned()
        ]
    );
    assert!(config.language_def("languagetest").is_some());
    let def = config.language_def("languagetest").unwrap();
    assert_eq!(def.head, "/$$");
    assert_eq!(def.middle, " $ @");
    assert_eq!(def.end, " $/");
    let fsym = def.function_symbol.clone().unwrap();
    assert_eq!(fsym.head, "/** ");
    assert_eq!(fsym.middle, " * @");
    assert_eq!(fsym.end, " */");
    assert_eq!(def.function_params.as_deref(), Some("js"));
    assert_eq!(config.timezone_offset_minutes(), 480);
    assert!(config.custom_made.is_empty());
    assert!(config.cursor_mode.is_empty());
    assert!(needs_git(&config, true));
    assert!(!needs_git(&config, false));
}

#[test]
fn settings_override_defaults_and_advanced_json_merges_last() {
    let config = Config::from_pairs(&[
        ("koroFileHeader.autoAdd", "false"),
        ("koroFileHeader.autoAddLine", "42"),
        ("koroFileHeader.dateFormat", "\"YYYY/MM/DD\""),
        ("koroFileHeader.checkFileChange", "true"),
        ("koroFileHeader.noMatchParams", "\"show all\""),
        ("koroFileHeader.functionParamsShape", "\"no bracket\""),
        ("koroFileHeader.prohibitAutoAdd", "[\"json\",\"txt\"]"),
        ("koroFileHeader.timezoneOffsetMinutes", "60"),
        ("koroFileHeader.writeLog", "not-json"),
        ("koroFileHeader.wideNum", "\"not-a-number\""),
        (
            "koroFileHeader.advancedConfigJson",
            "\"{\\\"autoAddLine\\\":7,\\\"annotationStr\\\":{\\\"use\\\":true},\\\"headInsertLine\\\":{\\\"*\\\":2},\\\"customHasHeadEnd\\\":{\\\"foo\\\":\\\"cancel head\\\"}}\"",
        ),
    ]);
    assert!(!config.get_bool("autoAdd", true));
    // advancedConfigJson wins over explicit schema settings.
    assert_eq!(config.get_int("autoAddLine", 0), 7);
    assert_eq!(config.date_format(), "YYYY/MM/DD");
    assert!(config.get_bool("CheckFileChange", false));
    assert_eq!(config.get_str("NoMatchParams", ""), "show all");
    assert_eq!(config.get("functionParamsShape"), Some(&json!(["", ""])));
    assert_eq!(
        config.get_string_array("prohibitAutoAdd", &[]),
        vec!["json".to_owned(), "txt".to_owned()]
    );
    assert_eq!(config.timezone_offset_minutes(), 60);
    // Malformed / wrongly typed settings fall back to defaults.
    assert!(!config.get_bool("writeLog", false));
    assert_eq!(config.wide_num(), 13);
    // Deep merge kept the default annotationStr fields.
    assert!(config.annotation_str_use());
    assert_eq!(config.annotation_str().head, "/*");
    assert_eq!(
        config
            .get("headInsertLine")
            .and_then(Value::as_object)
            .and_then(|m| m.get("*")),
        Some(&json!(2))
    );
}

#[test]
fn function_params_shape_setting_variants() {
    let normal = Config::from_pairs(&[("koroFileHeader.functionParamsShape", "\"normal\"")]);
    assert_eq!(normal.get("functionParamsShape"), Some(&json!(["{", "}"])));
    let no_bracket =
        Config::from_pairs(&[("koroFileHeader.functionParamsShape", "\"no bracket\"")]);
    assert_eq!(
        no_bracket.get("functionParamsShape"),
        Some(&json!(["", ""]))
    );
    let no_type = Config::from_pairs(&[("koroFileHeader.functionParamsShape", "\"no type\"")]);
    assert_eq!(no_type.get("functionParamsShape"), Some(&json!("no type")));
    let default = Config::from_pairs(&[("koroFileHeader.functionParamsShape", "\"bogus\"")]);
    assert_eq!(default.get("functionParamsShape"), Some(&json!(["{", "}"])));
}

#[test]
fn invalid_and_wrong_typed_settings_are_ignored() {
    let config = Config::from_pairs(&[
        ("koroFileHeader.autoAdd", "\"yes\""),
        ("koroFileHeader.autoAddLine", "12.5"),
        ("koroFileHeader.prohibitAutoAdd", "[1,2]"),
        ("koroFileHeader.dateFormat", "123"),
        ("koroFileHeader.annotationStrUse", "\"true\""),
        ("koroFileHeader.annotationStrHead", "null"),
        ("koroFileHeader.customLanguages", "{}"),
        ("koroFileHeader.customLanguagesJson", "\"not json\""),
        ("koroFileHeader.headerTemplateJson", "\"[1,2]\""),
        ("koroFileHeader.advancedConfigJson", "\"[]\""),
    ]);
    assert!(config.get_bool("autoAdd", true));
    assert_eq!(config.get_int("autoAddLine", 0), 100);
    assert_eq!(
        config.get_string_array("prohibitAutoAdd", &[]),
        vec!["json".to_owned()]
    );
    assert_eq!(config.date_format(), "YYYY-MM-DD HH:mm:ss");
    assert!(!config.annotation_str_use());
    assert!(config.custom_made.is_empty());
    assert!(config.cursor_mode.is_empty());
    assert!(config.language_def("languagetest").is_some());
}

#[test]
fn templates_and_custom_languages_from_settings() {
    let config = Config::from_pairs(&[
        (
            "koroFileHeader.customLanguages",
            r#"[{"name":"myext","head":"//[","middle":"// ","end":"//]","functionHead":"///","functionMiddle":"/// @","functionEnd":"///","functionParams":"php"}]"#,
        ),
        (
            "koroFileHeader.customLanguagesJson",
            r#""{\"myext\":{\"head\":\"//{\",\"tail\":\"x\"},\"blade.php\":{\"head\":\"{{--\",\"middle\":\" * @\",\"end\":\"--}}\"}}""#,
        ),
        (
            "koroFileHeader.headerFields",
            r#"[{"key":"Author","value":"Me"},{"key":"Note","value":"Hello"}]"#,
        ),
        (
            "koroFileHeader.headerTemplateJson",
            r#""{\"Note\":\"Overlay\",\"Extra\":\"Keep\"}""#,
        ),
        (
            "koroFileHeader.functionFields",
            r#"[{"key":"description","value":"DESC"},{"key":"param","value":""}]"#,
        ),
        (
            "koroFileHeader.functionTemplateJson",
            r#""{\"return\":\"RET\"}""#,
        ),
    ]);
    let myext = config.language_def("myext").unwrap();
    assert_eq!(myext.head, "//{");
    assert_eq!(myext.middle, "// ");
    assert_eq!(myext.end, "//]");
    assert_eq!(myext.function_params.as_deref(), Some("php"));

    let keys: Vec<&String> = config.custom_made.keys().collect();
    assert_eq!(keys, vec!["Author", "Note", "Extra"]);
    assert_eq!(config.custom_made.get("Author"), Some(&json!("Me")));
    assert_eq!(config.custom_made.get("Note"), Some(&json!("Overlay")));
    assert_eq!(config.custom_made.get("Extra"), Some(&json!("Keep")));

    let keys: Vec<&String> = config.cursor_mode.keys().collect();
    assert_eq!(keys, vec!["description", "param", "return"]);
    assert_eq!(config.cursor_mode.get("description"), Some(&json!("DESC")));
    assert_eq!(config.cursor_mode.get("return"), Some(&json!("RET")));

    // Custom language JSON adds dotted special keys and keeps the default entry.
    let blade = config.language_def("blade.php").unwrap();
    assert_eq!(blade.head, "{{--");
    assert_eq!(blade.middle, " * @");
    assert!(config.language_def("languagetest").is_some());
}

// ---------------------------------------------------------------------------
// language matching and symbols
// ---------------------------------------------------------------------------

#[test]
fn language_matching_builtins_and_custom() {
    let config = Config::default();
    assert_eq!(
        file_end_match("javascript", "/p/a.js", &config),
        LanguageRef::builtin("javascript")
    );
    assert_eq!(
        file_end_match("typescriptreact", "/p/a.tsx", &config),
        LanguageRef::builtin("javascript")
    );
    assert_eq!(
        file_end_match("python", "/p/a.py", &config),
        LanguageRef::builtin("python")
    );
    assert_eq!(
        file_end_match("lua", "/p/a.lua", &config),
        LanguageRef::builtin("lua")
    );
    assert_eq!(
        file_end_match("vb", "/p/a.vb", &config),
        LanguageRef::builtin("vb")
    );
    assert_eq!(
        file_end_match("markdown", "/p/a.md", &config),
        LanguageRef::builtin("html")
    );
    assert_eq!(
        file_end_match("shellscript", "/p/a.sh", &config),
        LanguageRef::builtin("shellscript")
    );
    assert_eq!(
        file_end_match("unknown", "/p/a.unknown", &config),
        LanguageRef::no_match()
    );
    assert_eq!(
        file_end_match("text", "/p/a.languagetest", &config),
        LanguageRef::user("languagetest")
    );
    assert_eq!(
        file_end_match("languagetest", "/p/a.whatever", &config),
        LanguageRef::user("languagetest")
    );
    assert_eq!(fs_path_fn("/p/a.js", &config), "js");
    assert_eq!(fs_path_fn("/p/a.languagetest", &config), "languagetest");
    assert_eq!(fs_path_fn("/p/a", &config), "a");

    // Slash-separated keys match any listed suffix.
    let slash = Config::from_pairs(&[(
        "koroFileHeader.customLanguagesJson",
        r#""{\"jsx/tsx\":{\"head\":\"<!--\",\"middle\":\" * @\",\"end\":\"-->\"}}""#,
    )]);
    assert_eq!(fs_path_fn("/p/a.tsx", &slash), "tsx");
    assert_eq!(
        file_end_match("text", "/p/a.tsx", &slash),
        LanguageRef::user("jsx/tsx")
    );

    // Longest configured multi-dot suffix wins.
    let multi = Config::from_pairs(&[(
        "koroFileHeader.customLanguagesJson",
        r#""{\"blade.php\":{\"head\":\"{{--\",\"middle\":\" * @\",\"end\":\"--}}\"},\"php\":{\"head\":\"/*\",\"middle\":\" * @\",\"end\":\" */\"}}""#,
    )]);
    assert_eq!(fs_path_fn("/p/index.blade.php", &multi), "blade.php");
    assert_eq!(
        file_end_match("php", "/p/index.blade.php", &multi),
        LanguageRef::user("blade.php")
    );
    assert!(special_language_fn("/p/index.blade.php", multi.language_map().unwrap()).is_some());
    assert!(special_language_fn("/p/blade.php", multi.language_map().unwrap()).is_none());
}

#[test]
fn colon_and_symbol_resolution() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r###""{\"atSymbolObj\":{\"js\":[\"# \",\"## \"],\"python\":[\"P\",\"F\"]},\"colonObj\":{\"python\":[\" -> \",\" => \"]},\"atSymbol\":[\"@\",\"#\"],\"colon\":[\": \",\"= \"]}""###,
    )]);
    let js = LanguageRef::builtin("javascript");
    assert_eq!(
        get_colon_pair(&config, "/p/a.js", "atSymbol", &js),
        [String::from("# "), String::from("## ")]
    );
    assert_eq!(
        get_colon_pair(&config, "/p/a.js", "colon", &js),
        [String::from(": "), String::from("= ")]
    );

    // Python clears the at-symbol but keeps its colon override.
    let py = LanguageRef::builtin("python");
    assert_eq!(
        get_colon_pair(&config, "/p/a.py", "atSymbol", &py),
        [String::new(), String::new()]
    );
    assert_eq!(
        get_colon_pair(&config, "/p/a.py", "colon", &py),
        [String::from(" -> "), String::from(" => ")]
    );

    // User languages clear the at-symbol as well and look up by language name.
    let user = Config::from_pairs(&[(
        "koroFileHeader.customLanguagesJson",
        r#""{\"languagetest\":{\"head\":\"/$$\",\"middle\":\" $ @\",\"end\":\" $/\",\"functionSymbol\":{\"head\":\"/** \",\"middle\":\" * @\",\"end\":\" */\"},\"functionParams\":\"js\"}}""#,
    )]);
    let lang = LanguageRef::user("languagetest");
    assert_eq!(
        get_colon_pair(&user, "/p/a.languagetest", "atSymbol", &lang),
        [String::new(), String::new()]
    );
    assert_eq!(
        get_colon_pair(&user, "/p/a.languagetest", "colon", &lang),
        [String::from(": "), String::from(": ")]
    );

    let fallback = Config::from_pairs(&[
        ("koroFileHeader.annotationStrUse", "true"),
        ("koroFileHeader.annotationStrHead", "\"<!--\""),
        ("koroFileHeader.annotationStrMiddle", "\" * \""),
        ("koroFileHeader.annotationStrEnd", "\" -->\""),
    ]);
    assert_eq!(
        render_style(&fallback, &LanguageRef::no_match(), false),
        RenderStyle::FallbackCustom(fallback.annotation_str())
    );
    assert_eq!(
        render_style(&Config::default(), &LanguageRef::no_match(), false),
        RenderStyle::Builtin("javascript".into())
    );
    assert_eq!(builtin_symbol("python").head, "'''");
    assert_eq!(builtin_symbol("lua").end, "--]]");
    assert_eq!(builtin_symbol("vb").middle, "' ");
    assert_eq!(builtin_symbol("html").end, " -->");
    assert_eq!(builtin_symbol("shellscript").head, "###");
}

#[test]
fn settings_per_language_lookup_order() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"functionBlankSpaceAll\":{\"blade.php\":1,\"javascript\":2,\"js\":3,\"defaultSetting\":4},\"functionBlankSpace\":9,\"customHasHeadEnd\":{\"javascript\":\"cancel head and function\"}}""#,
    )]);
    // Special dotted file key wins.
    assert_eq!(
        get_language_or_file_setting(
            &config,
            "/p/a.blade.php",
            "php",
            "functionBlankSpaceAll",
            "functionBlankSpace",
            json!(0)
        ),
        json!(1)
    );
    // Then language id.
    assert_eq!(
        get_language_or_file_setting(
            &config,
            "/p/a.js",
            "javascript",
            "functionBlankSpaceAll",
            "functionBlankSpace",
            json!(0)
        ),
        json!(2)
    );
    // Then suffix.
    assert_eq!(
        get_language_or_file_setting(
            &config,
            "/p/a.js",
            "typescript",
            "functionBlankSpaceAll",
            "functionBlankSpace",
            json!(0)
        ),
        json!(3)
    );
    // Then defaultSetting.
    assert_eq!(
        get_language_or_file_setting(
            &config,
            "/p/a.ts",
            "typescript",
            "functionBlankSpaceAll",
            "functionBlankSpace",
            json!(0)
        ),
        json!(4)
    );
    // Then global, then default.
    assert_eq!(
        get_language_or_file_setting(
            &config,
            "/p/a.ts",
            "typescript",
            "missingMap",
            "dateFormat",
            json!("d")
        ),
        json!("YYYY-MM-DD HH:mm:ss")
    );
    assert_eq!(
        get_language_or_file_setting(&config, "/p/a.ts", "typescript", "nothing", "", json!("d")),
        json!("d")
    );

    let custom = Config::from_pairs(&[(
        "koroFileHeader.customLanguages",
        r#"[{"name":"foo","head":"/*","middle":" * @","end":" */"}]"#,
    )]);
    let foo = LanguageRef::user("foo");
    assert!(!no_link_head_end(&custom, &foo, "/p/a.foo", "text", "head"));
    let canceled = Config::from_pairs(&[
        (
            "koroFileHeader.customLanguages",
            r#"[{"name":"foo","head":"/*","middle":" * @","end":" */"}]"#,
        ),
        (
            "koroFileHeader.advancedConfigJson",
            r#""{\"customHasHeadEnd\":{\"foo\":\"cancel head\"}}""#,
        ),
    ]);
    assert!(no_link_head_end(
        &canceled, &foo, "/p/a.foo", "text", "head"
    ));
    assert!(!no_link_head_end(
        &canceled, &foo, "/p/a.foo", "text", "function"
    ));
    assert!(!no_link_head_end(
        &canceled,
        &LanguageRef::builtin("javascript"),
        "/p/a.js",
        "javascript",
        "head"
    ));
}

#[test]
fn special_option_names_merge_and_rename() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"specialOptions\":{\"LastEditors\":\"LastEditedBy\",\"custom_string_obkoro1_date\":\"Ignored\"},\"specialOptionsPerFile\":{}}""#,
    )]);
    assert_eq!(
        get_special_option_name(&config, "/p/a.js", "javascript", "LastEditors", false).as_deref(),
        Some("LastEditedBy")
    );
    assert_eq!(
        get_special_option_name(&config, "/p/a.js", "javascript", "LastEditTime", false).as_deref(),
        Some("LastEditTime")
    );
    assert_eq!(
        get_special_option_name(&config, "/p/a.js", "javascript", "LastEditors", true).as_deref(),
        Some("LastEditedBy")
    );
    assert_eq!(
        get_special_option_name(&config, "/p/a.js", "javascript", "Author", true),
        None
    );

    let mut data = Map::new();
    data.insert("LastEditors".into(), json!("x"));
    data.insert("Author".into(), json!("me"));
    data.insert("custom_string_obkoro1_date".into(), json!("d"));
    data.insert("custom_string_obkoro1_copyright".into(), json!("c"));
    data.insert("custom_string_obkoro1_foo".into(), json!("f"));
    data.insert("custom_string_obkoro2_foo".into(), json!("g"));
    let out = change_prototype_name_fn(data, &config, "/p/a.js", "javascript");
    assert_eq!(out.get("LastEditedBy"), Some(&json!("x")));
    assert_eq!(out.get("Author"), Some(&json!("me")));
    assert_eq!(
        out.get("symbol_custom_string_obkoro10000"),
        Some(&json!("d"))
    );
    assert_eq!(
        out.get("symbol_custom_string_obkoro10001"),
        Some(&json!("c"))
    );
    assert_eq!(
        out.get("symbol_custom_string_obkoro1_foo"),
        Some(&json!("f"))
    );
    assert_eq!(
        out.get("symbol_custom_string_obkoro2_foo"),
        Some(&json!("g"))
    );
}

#[test]
fn replace_symbol_and_spacing() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"wideSame\":true,\"wideNum\":10,\"functionWideNum\":6}""#,
    )]);
    let js = LanguageRef::builtin("javascript");
    let tpl = " * @symbol_custom_string_obkoro10000: 2023\r\n * symbol_custom_string_obkoro20001: x\r\n * keep @symbol_custom_string_obkoro3: y";
    assert_eq!(
        replace_symbol_str(tpl, &js, "head", &config, "/p/a.js"),
        " * 2023\r\n * x\r\n * keep y"
    );
    // Without sentinels the string is untouched.
    assert_eq!(
        replace_symbol_str("plain", &js, "head", &config, "/p/a.js"),
        "plain"
    );

    assert_eq!(space_string_fn("abc", 5, &config), "abc  ");
    assert_eq!(space_string_fn("abcdef", 5, &config), "abcdef");
    assert_eq!(space_string_fn("你好", 5, &config), "你好   "); // 2 UTF-16 units
    assert_eq!(space_string_fn("abc", 0, &config), "abc");
    assert_eq!(space_string_fn("abc", -2, &config), "abc");
    assert_eq!(space_string_fn("abc", 5, &Config::default()), "abc");

    let mut data = Map::new();
    data.insert("A".into(), json!("1"));
    data.insert("LongName".into(), json!("2"));
    let padded = same_length_fn(data, "head", &config);
    let keys: Vec<&String> = padded.keys().collect();
    assert_eq!(keys, vec!["A         ", "LongName  "]);
    let mut fn_data = Map::new();
    fn_data.insert("A".into(), json!("1"));
    let fn_padded = same_length_fn(fn_data.clone(), "function", &config);
    assert_eq!(fn_padded.keys().next().unwrap(), "A     ");
    let fn_unpadded = same_length_fn(fn_data, "function", &Config::default());
    assert_eq!(fn_unpadded.keys().next().unwrap(), "A");
}

#[test]
fn file_path_creation_modes_and_separators() {
    let config = Config::default();
    assert_eq!(
        create_file_path(&config, "", "/project/src/a.js", Some("/project")),
        "/project/src/a.js"
    );
    assert_eq!(
        create_file_path(
            &config,
            "no item name",
            "/project/src/a.js",
            Some("/project")
        ),
        "/src/a.js"
    );
    assert_eq!(
        create_file_path(
            &config,
            "only file name",
            "/project/src/sub/a.js",
            Some("/project")
        ),
        "a.js"
    );
    assert_eq!(
        create_file_path(
            &config,
            "only file name without ext",
            "/project/src/foo.bar.js",
            Some("/project")
        ),
        "foo.bar"
    );
    assert_eq!(
        create_file_path(
            &config,
            "only file name without ext",
            "/project/src/README",
            Some("/project")
        ),
        ""
    );
    assert_eq!(
        create_file_path(
            &Config::default(),
            "",
            "C:\\project\\src\\a.js",
            Some("C:\\project")
        ),
        "\\project\\src\\a.js"
    );
    let custom_sep = Config::from_pairs(&[("koroFileHeader.filePathColon", "\"::\"")]);
    assert_eq!(
        create_file_path(&custom_sep, "", "/project/src/a.js", Some("/project")),
        "::project::src::a.js"
    );
    // Suffix style separator used when there is no project root.
    assert_eq!(
        create_file_path(&config, "", "C:\\a\\b.js", None),
        "\\C:\\a\\b.js"
    );
}

// ---------------------------------------------------------------------------
// auto-add permission and throttling
// ---------------------------------------------------------------------------

#[test]
fn auth_list_semantics_and_blacklists() {
    let config = Config::default();
    assert!(auth_list("/p/a.js", &config));
    assert!(!auth_list("/p/a.json", &config));

    let empty_prohibit = Config::from_pairs(&[("koroFileHeader.prohibitAutoAdd", "[]")]);
    assert!(auth_list("/p/a.js", &empty_prohibit));
    assert!(auth_list("/p/a.json", &empty_prohibit));

    let support = Config::from_pairs(&[
        ("koroFileHeader.prohibitAutoAdd", "[\"json\"]"),
        ("koroFileHeader.supportAutoLanguage", "[\"js\",\"py\"]"),
    ]);
    assert!(auth_list("/p/a.js", &support));
    assert!(auth_list("/p/a.py", &support));
    assert!(!auth_list("/p/a.md", &support));

    assert!(in_folder_blacklist("/p/node_modules/a.js", &config));
    assert!(in_folder_blacklist("C:\\p\\node_modules\\a.js", &config));
    assert!(!in_folder_blacklist(
        "/p/src/node_modules_backup/a.js",
        &config
    ));
}

#[test]
fn should_auto_add_conditions() {
    let config = Config::default();
    let js = LanguageRef::builtin("javascript");
    let no_match = LanguageRef::no_match();
    let ok = |c: &Config,
              path: &str,
              root: Option<&str>,
              end: &LanguageRef,
              has_annotation: bool,
              lines: usize,
              seen: &[String]| {
        should_auto_add(c, path, root, end, has_annotation, lines, seen)
    };
    assert!(ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        true,
        10,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/src/a.json",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/node_modules/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &no_match,
        false,
        10,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        101,
        &[]
    ));
    assert!(ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        100,
        &[]
    ));
    assert!(!ok(
        &config,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &["/project/src/a.js".to_owned()]
    ));

    let disabled = Config::from_pairs(&[("koroFileHeader.autoAdd", "false")]);
    assert!(!ok(
        &disabled,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &[]
    ));

    let allow_unknown = Config::from_pairs(&[("koroFileHeader.autoAlready", "false")]);
    assert!(ok(
        &allow_unknown,
        "/project/src/a.unknown",
        Some(PROJECT_ROOT),
        &no_match,
        false,
        10,
        &[]
    ));

    let prohibit_project =
        Config::from_pairs(&[("koroFileHeader.prohibitItemAutoAdd", "[\"project\"]")]);
    assert!(!ok(
        &prohibit_project,
        "/project/src/a.js",
        Some(PROJECT_ROOT),
        &js,
        false,
        10,
        &[]
    ));
}

#[test]
fn throttle_requires_gap_strictly_greater_than_configured() {
    assert!(throttle_allows(None, 1_000, 60_000));
    assert!(!throttle_allows(Some(1_000), 1_000, 0));
    assert!(throttle_allows(Some(1_000), 2_000, 999));
    assert!(!throttle_allows(Some(1_000), 2_000, 1_000));
    assert!(throttle_allows(Some(1_000), 2_001, 1_000));
}

// ---------------------------------------------------------------------------
// git placeholders / template value expansion
// ---------------------------------------------------------------------------

#[test]
fn git_config_values_and_error_placeholders() {
    let ok_git = git_ok();
    let failed = GitInfo::unavailable();
    assert_eq!(set_git_config("Alice", &ok_git), "");
    assert_eq!(set_git_config("git config user.name", &ok_git), "Alice");
    assert_eq!(
        set_git_config("git config user.email", &ok_git),
        "alice@example.com"
    );
    assert_eq!(
        set_git_config("git config user.name && git config user.email", &ok_git),
        "Alice alice@example.com"
    );
    assert_eq!(
        set_git_config("git config user.name", &failed),
        "error: git config user.name & please set dead value or install git"
    );
    let partial = GitInfo {
        name: GitValue::Ok("Alice".into()),
        email: GitValue::Failed,
    };
    assert_eq!(
        set_git_config("git config user.name && git config user.email", &partial),
        "error: git config user.name && git config user.email & please set dead value or install git"
    );
    // Blank output falls back to the literal command.
    let blank = GitInfo {
        name: GitValue::Ok("  ".into()),
        email: GitValue::Ok("a@b".into()),
    };
    assert_eq!(
        set_git_config("git config user.name", &blank),
        "git config user.name"
    );

    assert!(template_needs_git_text("git config user.name"));
    assert!(template_needs_git_text("${git_email}"));
    assert!(!template_needs_git_text("plain"));
    assert_eq!(needs_git(&ok_git_config_with_git(), true), true);
    assert_eq!(needs_git(&ok_git_config_with_git(), false), false);
}

fn ok_git_config_with_git() -> Config {
    Config::from_pairs(&[(
        "koroFileHeader.headerFields",
        r#"[{"key":"Author","value":"git config user.name"}]"#,
    )])
}

#[test]
fn change_tpl_value_uses_single_pass_replacement() {
    let config = Config::default();
    let ok_git = git_ok();
    let mut data = Map::new();
    data.insert(
        "a".into(),
        json!("Y${now_year} ${git_name} <${git_email}> [${git_name_email}]"),
    );
    data.insert(
        "b".into(),
        json!("git config user.name && git config user.email | git config user.name | git config user.email"),
    );
    data.insert("c".into(), json!("no tokens"));
    let out = change_tpl_value(data, &ok_git, NOW, &config);
    assert_eq!(
        out.get("a").and_then(Value::as_str),
        Some("Y2023 Alice <alice@example.com> [Alice alice@example.com]")
    );
    assert_eq!(
        out.get("b").and_then(Value::as_str),
        Some("Alice alice@example.com | Alice | alice@example.com")
    );
    assert_eq!(out.get("c").and_then(Value::as_str), Some("no tokens"));

    // Error text inserted by a failed git lookup is not rewritten again.
    let failed = GitInfo::unavailable();
    let mut data = Map::new();
    data.insert(
        "x".into(),
        json!(
            "${git_name_email} and ${git_name} and git config user.name && git config user.email"
        ),
    );
    let out = change_tpl_value(data, &failed, NOW, &config);
    let text = out.get("x").and_then(Value::as_str).unwrap();
    let err_combined = "error: git config user.name && git config user.email & please set dead value or install git";
    let err_name = "error: git config user.name & please set dead value or install git";
    assert_eq!(
        text,
        format!("{err_combined} and {err_name} and {err_combined}")
    );
}

// ---------------------------------------------------------------------------
// header / template rendering
// ---------------------------------------------------------------------------

#[test]
fn default_header_annotation_for_javascript() {
    let config = Config::default();
    let git = git_ok();
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let annotation = header_annotation(&c, false).unwrap();
    assert_eq!(annotation.line, 0);
    assert_eq!(
        annotation.text,
        concat!(
            "/*\r\n",
            " * @Author: Alice\r\n",
            " * @Date: 2023-11-15 06:13:20\r\n",
            " * @LastEditors: Alice\r\n",
            " * @LastEditTime: 2023-11-15 06:13:20\r\n",
            " * @FilePath: /project/src/test.js\r\n",
            " * @Description: 这是默认设置,请设置`customMade`, 打开koroFileHeader查看配置 进行设置: https://github.com/OBKoro1/koro1FileHeader/wiki/%E9%85%8D%E7%BD%AE\r\n",
            " */\r\n"
        )
    );
}

#[test]
fn header_annotation_for_python_and_time_zone_and_create_file_time() {
    let config = Config::from_pairs(&[("koroFileHeader.timezoneOffsetMinutes", "480")]);
    let git = git_ok();
    let c = ctx(&config, &git, "/project/src/test.py", "python");
    let annotation = header_annotation(&c, false).unwrap();
    assert!(
        annotation
            .text
            .starts_with("'''\r\nAuthor: Alice\r\nDate: 2023-11-15 06:13:20\r\n")
    );
    assert!(annotation.text.ends_with("\r\n'''\r\n"));
    assert!(
        annotation
            .text
            .contains("FilePath: /project/src/test.py\r\n")
    );

    // createFileTime uses the supplied file modified timestamp for Date only.
    let fixed = 1_600_000_000; // 2020-09-13 12:26:40 UTC
    let c = LogicCtx {
        config: &config,
        fs_path: "/project/src/test.js",
        language_id: "javascript",
        project_root: Some(PROJECT_ROOT),
        now_unix: NOW,
        file_modified: Some(fixed),
        git: &git,
    };
    let data = user_set(&c);
    assert_eq!(
        data.get("Date").and_then(Value::as_str),
        Some("2020-09-13 20:26:40")
    );
    assert_eq!(
        data.get("LastEditTime").and_then(Value::as_str),
        Some("2023-11-15 06:13:20")
    );

    // A 1970 (unavailable birth time) timestamp falls back to now.
    let c1970 = LogicCtx {
        file_modified: Some(0),
        ..c
    };
    let data = user_set(&c1970);
    assert_eq!(
        data.get("Date").and_then(Value::as_str),
        Some("2023-11-15 06:13:20")
    );

    let no_create_time = Config::from_pairs(&[("koroFileHeader.createFileTime", "false")]);
    let c = LogicCtx {
        config: &no_create_time,
        ..c1970
    };
    let data = user_set(&c);
    assert_eq!(
        data.get("Date").and_then(Value::as_str),
        Some(NOW_STR_BEIJING)
    );
}

#[test]
fn header_annotation_custom_language_and_fallback_symbols() {
    let config = Config::default();
    let git = git_ok();
    let c = ctx(&config, &git, "/project/src/a.languagetest", "text");
    let annotation = header_annotation(&c, false).unwrap();
    assert!(annotation.text.starts_with("/$$\r\n $ @Author: Alice\r\n"));
    assert!(
        annotation
            .text
            .contains(" $ @FilePath: /project/src/a.languagetest\r\n")
    );
    assert!(annotation.text.ends_with(" $/\r\n"));

    // create=true skips unmatched languages.
    let unknown = ctx(&config, &git, "/project/src/a.unknown", "unknown");
    assert!(header_annotation(&unknown, true).is_none());
    let no_match = header_annotation(&unknown, false).unwrap();
    assert!(no_match.text.starts_with("/*\r\n * @Author:"));
    assert!(no_match.text.ends_with(" */\r\n"));

    let fallback = Config::from_pairs(&[
        ("koroFileHeader.annotationStrUse", "true"),
        ("koroFileHeader.annotationStrHead", "\"<!--\""),
        ("koroFileHeader.annotationStrMiddle", "\"  * \""),
        ("koroFileHeader.annotationStrEnd", "\" -->\""),
    ]);
    let c = ctx(&fallback, &git, "/project/src/a.unknown", "unknown");
    let annotation = header_annotation(&c, false).unwrap();
    assert_eq!(
        annotation.text,
        concat!(
            "<!--\r\n",
            "  * Author: Alice\r\n",
            "  * Date: 2023-11-15 06:13:20\r\n",
            "  * LastEditors: Alice\r\n",
            "  * LastEditTime: 2023-11-15 06:13:20\r\n",
            "  * FilePath: /project/src/a.unknown\r\n",
            "  * Description: 这是默认设置,请设置`customMade`, 打开koroFileHeader查看配置 进行设置: https://github.com/OBKoro1/koro1FileHeader/wiki/%E9%85%8D%E7%BD%AE\r\n",
            " -->\r\n"
        )
    );
}

#[test]
fn custom_language_from_settings_renders_own_symbols_and_function_symbol() {
    let config = Config::from_pairs(&[
        (
            "koroFileHeader.customLanguages",
            r#"[{"name":"myext","head":"//[","middle":"// ","end":"//]","functionHead":"///","functionMiddle":"/// @","functionEnd":"///","functionParams":"javascript"}]"#,
        ),
        (
            "koroFileHeader.headerFields",
            r#"[{"key":"Author","value":"Me"},{"key":"FilePath","value":""}]"#,
        ),
    ]);
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/a.myext", "text");
    assert_eq!(
        header_annotation(&c, false).unwrap().text,
        "//[\r\n// Author: Me\r\n// FilePath: /project/a.myext\r\n//]\r\n"
    );

    let lines = vec!["function test(a, b) {}".to_owned()];
    let selections = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let annotation = build_function_annotation(&lines, &selections, &c);
    assert_eq!(
        annotation.font_tpl,
        concat!(
            "///\r\n",
            "/// @description: \r\n",
            "/// @param {*} a\r\n",
            "/// @param {*} b\r\n",
            "/// @return {*}\r\n",
            "///\r\n"
        )
    );
}

#[test]
fn custom_head_less_template_and_special_options() {
    let config = Config::from_pairs(&[
        (
            "koroFileHeader.customLanguages",
            r#"[{"name":"myext","head":"//[","middle":"// ","end":"//]","functionHead":"///","functionMiddle":"/// @","functionEnd":"///"}]"#,
        ),
        (
            "koroFileHeader.advancedConfigJson",
            r#""{\"customHasHeadEnd\":{\"myext\":\"cancel head and function\"}}""#,
        ),
        (
            "koroFileHeader.headerFields",
            r#"[{"key":"Author","value":"Me"},{"key":"LastEditors","value":"Bob"}]"#,
        ),
    ]);
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/a.myext", "text");
    assert_eq!(
        header_annotation(&c, false).unwrap().text,
        "// Author: Me\r\n// LastEditors: Bob\r\n"
    );

    // Special options rename field names in the header output.
    let renamed = Config::from_pairs(&[
        (
            "koroFileHeader.headerFields",
            r#"[{"key":"LastEditors","value":"Bob"},{"key":"LastEditTime","value":""}]"#,
        ),
        (
            "koroFileHeader.advancedConfigJson",
            r#""{\"specialOptions\":{\"LastEditors\":\"Edited By\",\"LastEditTime\":\"Edited At\"}}""#,
        ),
    ]);
    let c = ctx(&renamed, &git, "/project/a.js", "javascript");
    let text = header_annotation(&c, false).unwrap().text;
    assert_eq!(
        text,
        "/*\r\n * @Edited By: Bob\r\n * @Edited At: 2023-11-15 06:13:20\r\n */\r\n"
    );
}

#[test]
fn cursor_option_template_and_sentinel_fields() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"annotationStr\":{\"use\":true,\"head\":\"/*\",\"middle\":\" * @\",\"end\":\" */\"}}""#,
    )]);
    let git = git_ok();
    let c = ctx(&config, &git, "/project/a.js", "javascript");
    let data = user_set(&c);
    // user_set emits the plain default keys.
    let keys: Vec<&String> = data.keys().collect();
    assert_eq!(
        keys,
        vec![
            "Author",
            "Date",
            "LastEditors",
            "LastEditTime",
            "FilePath",
            "Description"
        ]
    );

    let custom = Config::from_pairs(&[
        (
            "koroFileHeader.headerFields",
            r#"[{"key":"custom_string_obkoro1_date","value":"x"},{"key":"custom_string_obkoro1_copyright","value":"(c) Me"},{"key":"Author","value":"Me"}]"#,
        ),
        (
            "koroFileHeader.advancedConfigJson",
            r#""{\"switch\":{\"newlineAddAnnotation\":true}}""#,
        ),
    ]);
    let c = ctx(&custom, &git, "/project/a.js", "javascript");
    let text = header_annotation(&c, false).unwrap().text;
    assert_eq!(
        text,
        "/*\r\n * 2023-11-15 06:13:20\r\n * (c) Me\r\n * @Author: Me\r\n */\r\n"
    );

    // With newlineAddAnnotation off, explicit newlines in values are not prefixed.
    let config_no_newline = Config::from_pairs(&[
        ("koroFileHeader.switch.newlineAddAnnotation", "false"),
        (
            "koroFileHeader.advancedConfigJson",
            r#""{\"switch\":{\"newlineAddAnnotation\":false}}""#,
        ),
    ]);
    let js = LanguageRef::builtin("javascript");
    assert_eq!(
        newline_add_annotation("a\nb", &js, &config_no_newline),
        "a\nb"
    );
    assert_eq!(newline_add_annotation("a\nb", &js, &config), "a\n * b");
    assert_eq!(
        newline_add_annotation("a\r\nb", &LanguageRef::builtin("python"), &config),
        "a\r\nb"
    );
    assert_eq!(
        newline_add_annotation("a\nb", &LanguageRef::builtin("html"), &config),
        "a\n * b"
    );

    // Cursor option template with all fields and \${now_year}.
    let cursor_cfg = Config::from_pairs(&[(
        "koroFileHeader.functionFields",
        r#"[{"key":"description","value":"${now_year}"},{"key":"param","value":""},{"key":"return","value":""}]"#,
    )]);
    let c = ctx(&cursor_cfg, &git, "/project/a.js", "javascript");
    let data = cursor_option_handle_fn(&c);
    assert_eq!(
        data.get("description").and_then(Value::as_str),
        Some("2023")
    );
    let lines = vec!["function test(a, b) {}".to_owned()];
    let sel = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let annotation = build_function_annotation(&lines, &sel, &c);
    assert!(
        annotation
            .font_tpl
            .starts_with("/**\r\n * @description: 2023\r\n")
    );
    assert!(annotation.font_tpl.contains(" * @param {*} a\r\n"));
    assert!(annotation.font_tpl.contains(" * @param {*} b\r\n"));
    assert!(annotation.font_tpl.contains(" * @return {*}\r\n */\r\n"));
}

#[test]
fn head_insert_line_and_before_after_annotations() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"headInsertLine\":{\"php\":2,\"*\":3},\"beforeAnnotation\":{\"php\":\"<?php\",\"*\":\"BEFORE\"},\"afterAnnotation\":{\"php\":\"AFTER\"}}""#,
    )]);
    let php = LanguageRef::user("php");
    let tpl = "BODY".to_owned();
    let handled = handle_tpl_fn(tpl.clone(), "/p/a.php", &config, &php);
    assert_eq!(handled.line_num, 1);
    assert_eq!(handled.new_tpl, "<?php\nBODYAFTER\n");

    let js = LanguageRef::builtin("javascript");
    let handled = handle_tpl_fn(tpl.clone(), "/p/a.js", &config, &js);
    assert_eq!(handled.line_num, 2);
    assert_eq!(handled.new_tpl, "BEFORE\nBODY");

    let after_newline = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"afterAnnotation\":{\"*\":\"\\n\"}}""#,
    )]);
    assert_eq!(
        handle_tpl_fn(tpl.clone(), "/p/a.js", &after_newline, &js).new_tpl,
        "BODY\n"
    );
    assert_eq!(
        handle_tpl_fn(tpl, "/p/a.js", &Config::default(), &js).line_num,
        0
    );

    // headInsertLine 0 means "not configured".
    let zero = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"headInsertLine\":{\"*\":0}}""#,
    )]);
    assert_eq!(
        handle_tpl_fn("BODY".into(), "/p/a.js", &zero, &js).line_num,
        0
    );
}

// ---------------------------------------------------------------------------
// function comment placement and rendering
// ---------------------------------------------------------------------------

#[test]
fn function_annotation_js_exact_output() {
    let config = Config::default();
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let lines = vec!["function test(a, b) {}".to_owned(), String::new()];
    let selections = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let annotation = build_function_annotation(&lines, &selections, &c);
    assert_eq!(annotation.line, 0);
    assert_eq!(annotation.line_space, 0);
    assert_eq!(annotation.next_line, None);
    assert_eq!(
        annotation.font_tpl,
        concat!(
            "/**\r\n",
            " * @description: \r\n",
            " * @param {*} a\r\n",
            " * @param {*} b\r\n",
            " * @return {*}\r\n",
            " */\r\n"
        )
    );
}

#[test]
fn function_annotation_uses_next_line_when_current_line_is_empty() {
    let config = Config::default();
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let lines = vec![
        String::new(),
        "    function test(a, b) {}".to_owned(),
        String::new(),
    ];
    let selections = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let annotation = build_function_annotation(&lines, &selections, &c);
    assert_eq!(annotation.line, 0);
    assert_eq!(annotation.line_space, 4);
    assert_eq!(annotation.next_line, Some(1));
    // nextLine exists, so no trailing newline is appended.
    assert!(annotation.font_tpl.ends_with("     */"));
    assert!(annotation.font_tpl.starts_with("    /**\r\n"));
    assert!(annotation.font_tpl.contains("\r\n     * @description: "));
}

#[test]
fn function_annotation_uses_next_line_indent_and_last_line_behavior() {
    let config = Config::default();
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    // Empty last line: treated as current line, no next line.
    let lines = vec!["function a() {}".to_owned(), "   ".to_owned()];
    let sel = [Range::new(Position::new(1, 0), Position::new(1, 0))];
    let ls = line_space_fn(&lines, &sel, &c);
    assert_eq!(ls.line, 1);
    assert_eq!(ls.next_line, None);
    assert_eq!(ls.line_space, 3);
    let annotation = build_function_annotation(&lines, &sel, &c);
    assert!(annotation.font_tpl.starts_with("   /**\r\n"));
    assert!(annotation.font_tpl.ends_with("*/\r\n"));

    // cursorModeInternal moves to the next line for non-empty current lines.
    let internal = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"cursorModeInternalAll\":{\"javascript\":true}}""#,
    )]);
    let c = ctx(&internal, &git, "/project/src/test.js", "javascript");
    let lines = vec!["function a() {}".to_owned(), "    const x = 1;".to_owned()];
    let sel = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let ls = line_space_fn(&lines, &sel, &c);
    assert_eq!(ls.line, 1);
    assert_eq!(ls.line_space, 0); // indent came from the empty current line? No: leading ws of original line 0 is 0.
}

#[test]
fn function_annotation_multiline_selection_and_parameter_parsing() {
    let config = Config::default();
    let git = GitInfo::unavailable();
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let lines = vec![
        "    const x = 1;".to_owned(),
        "    function download(axiosMethods, apiLink, fileName) {".to_owned(),
        "    }".to_owned(),
    ];
    let sel = [Range::new(Position::new(0, 2), Position::new(2, 0))];
    let annotation = build_function_annotation(&lines, &sel, &c);
    assert_eq!(annotation.line, 0);
    assert_eq!(annotation.line_space, 4);
    assert_eq!(annotation.next_line, None);
    assert!(
        annotation
            .font_tpl
            .contains(" * @param {*} axiosMethods\r\n")
    );
    assert!(annotation.font_tpl.contains(" * @param {*} apiLink\r\n"));
    assert!(annotation.font_tpl.contains(" * @param {*} fileName\r\n"));

    // Reversed selection coordinates are normalized.
    let sel_rev = [Range::new(Position::new(2, 0), Position::new(0, 2))];
    assert_eq!(line_space_fn(&lines, &sel_rev, &c).line, 0);
    assert_eq!(line_space_fn(&lines, &sel_rev, &c).line_space, 4);

    // cursorModeInternal with a multiline selection inserts after the last non-empty line.
    let internal = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"cursorModeInternalAll\":{\"js\":true}}""#,
    )]);
    let c = ctx(&internal, &git, "/project/src/test.js", "javascript");
    let lines = vec![
        "    const x = 1;".to_owned(),
        String::new(),
        "    function f() {}".to_owned(),
    ];
    let sel = [Range::new(Position::new(1, 0), Position::new(2, 0))];
    let ls = line_space_fn(&lines, &sel, &c);
    assert_eq!(ls.line, 3);
    assert_eq!(ls.line_space, 4);
    assert_eq!(ls.line_text, "    function f() {}");
}

#[test]
fn function_annotation_language_variants_and_parameter_shapes() {
    let git = GitInfo::unavailable();

    // Python comment closure and no at-symbol.
    let config = Config::default();
    let c = ctx(&config, &git, "/project/a.py", "python");
    let lines = vec!["def test(a, *args, **kwargs):".to_owned()];
    let sel = [Range::new(Position::new(0, 0), Position::new(0, 0))];
    let py = build_function_annotation(&lines, &sel, &c);
    assert_eq!(
        py.font_tpl,
        concat!(
            "'''\r\n",
            "description: \r\n",
            "param {*} a\r\n",
            "param {array} args\r\n",
            "param {object} kwargs\r\n",
            "return {*}\r\n",
            "'''\r\n"
        )
    );

    // No parameters: NoMatchParams default hides param but keeps return.
    let c_js = ctx(&config, &git, "/project/a.js", "javascript");
    let lines = vec!["const x = 1;".to_owned()];
    let no_match = build_function_annotation(&lines, &sel, &c_js);
    assert!(!no_match.font_tpl.contains("@param"));
    assert!(no_match.font_tpl.contains(" * @return {*}\r\n"));

    // "no show param and return" hides both; "show all" keeps param.
    let hide_all = Config::from_pairs(&[(
        "koroFileHeader.noMatchParams",
        "\"no show param and return\"",
    )]);
    let c = ctx(&hide_all, &git, "/project/a.js", "javascript");
    let hidden = build_function_annotation(&lines, &sel, &c);
    assert!(!hidden.font_tpl.contains("@param"));
    assert!(!hidden.font_tpl.contains("@return"));
    let show = Config::from_pairs(&[("koroFileHeader.noMatchParams", "\"show all\"")]);
    let c = ctx(&show, &git, "/project/a.js", "javascript");
    assert!(
        build_function_annotation(&lines, &sel, &c)
            .font_tpl
            .contains(" * @param {*}\r\n")
    );

    // Type/param order and add string.
    let order = Config::from_pairs(&[
        ("koroFileHeader.typeParamOrder", "\"param type\""),
        ("koroFileHeader.functionParamAddStr", "\" --\""),
        ("koroFileHeader.functionTypeSymbol", "\"T\""),
    ]);
    let c = ctx(&order, &git, "/project/a.py", "python");
    let lines = vec!["def test(a, b):".to_owned()];
    let ann = build_function_annotation(&lines, &sel, &c);
    assert!(ann.font_tpl.contains("param a {T} --\r\n"));
    assert!(ann.font_tpl.contains("return {T}\r\n"));

    // "param" order omits the type; no-type shape emits the bare param.
    let param_only = Config::from_pairs(&[("koroFileHeader.typeParamOrder", "\"param\"")]);
    let c = ctx(&param_only, &git, "/project/a.py", "python");
    assert!(
        build_function_annotation(&lines, &sel, &c)
            .font_tpl
            .contains("param a\r\n")
    );
    let no_type = Config::from_pairs(&[("koroFileHeader.functionParamsShape", "\"no type\"")]);
    let c = ctx(&no_type, &git, "/project/a.py", "python");
    let ann = build_function_annotation(&lines, &sel, &c);
    assert!(ann.font_tpl.contains("param a\r\n"));
    assert!(ann.font_tpl.contains("param b\r\n"));
    assert!(ann.font_tpl.contains("return \r\n"));

    // functionTypeSymbol "match param no type" yields empty brackets.
    let empty_type = Config::from_pairs(&[(
        "koroFileHeader.functionTypeSymbol",
        "\"match param no type\"",
    )]);
    let c = ctx(&empty_type, &git, "/project/a.py", "python");
    assert!(
        build_function_annotation(&lines, &sel, &c)
            .font_tpl
            .contains("param {} a\r\n")
    );

    // Raw get_type_val variants.
    assert_eq!(get_type_val(&order, None), "{T}");
    let mut item = Map::new();
    item.insert("type".into(), json!("string"));
    item.insert("param".into(), json!("x"));
    assert_eq!(get_type_val(&config, Some(&item)), "{string} x");
    assert_eq!(get_type_val(&no_type, Some(&item)), "x");
}

#[test]
fn function_annotation_other_builtin_languages() {
    let config = Config::default();
    let git = GitInfo::unavailable();
    let sel = [Range::new(Position::new(0, 0), Position::new(0, 0))];

    let lines = vec!["function f() {}".to_owned()];
    let lua = build_function_annotation(&lines, &sel, &ctx(&config, &git, "/p/a.lua", "lua"));
    assert!(lua.font_tpl.starts_with("--[[\r\n"));
    assert!(lua.font_tpl.ends_with("--]]\r\n"));
    assert!(lua.font_tpl.contains("\r\n@description: \r\n"));

    let vb = build_function_annotation(&lines, &sel, &ctx(&config, &git, "/p/a.vb", "vb"));
    assert!(vb.font_tpl.starts_with("'\r\n"));
    assert!(vb.font_tpl.contains("\r\n' @description: \r\n"));

    let sh = build_function_annotation(&lines, &sel, &ctx(&config, &git, "/p/a.sh", "shellscript"));
    assert!(sh.font_tpl.starts_with("###\r\n"));
    assert!(sh.font_tpl.ends_with("###\r\n"));
    assert!(sh.font_tpl.contains("\r\n # @description: \r\n"));

    let html = build_function_annotation(&lines, &sel, &ctx(&config, &git, "/p/a.html", "html"));
    assert!(html.font_tpl.starts_with("/**\r\n"));
    assert!(html.font_tpl.contains(" * @description: \r\n"));
}

// ---------------------------------------------------------------------------
// parameter extractors (golden values from the original JS modules)
// ---------------------------------------------------------------------------

fn params_for(language_id: &str, path: &str, line: &str) -> Option<Value> {
    let config = Config::default();
    let file_end = file_end_match(language_id, path, &config);
    let mut data = Map::new();
    data.insert("param".into(), json!(""));
    data.insert("return".into(), json!(""));
    if apply_function_params(&config, &mut data, language_id, &file_end, line) {
        data.get("param").cloned()
    } else {
        None
    }
}

#[test]
fn parameter_extractors_match_original_modules() {
    let cases: &[(&str, &str, &str, Value)] = &[
        (
            "javascript",
            "/p/a.js",
            "function test(a, b) {}",
            json!([{"type":"*","param":"a"},{"type":"*","param":"b"}]),
        ),
        (
            "javascript",
            "/p/a.js",
            "export const download = async ( axiosMethods, apiLink, opts, fileName) => {};",
            json!([
                {"type":"*","param":"axiosMethods"},
                {"type":"*","param":"apiLink"},
                {"type":"*","param":"opts"},
                {"type":"*","param":"fileName"}
            ]),
        ),
        (
            "javascript",
            "/p/a.js",
            "async function test2(a, ...b) {}",
            json!([{"type":"*","param":"a"},{"type":"array","param":"b"}]),
        ),
        (
            "typescript",
            "/p/a.ts",
            "function test(a: string, b?: number) {}",
            json!([{"type":"string","param":"a"},{"type":"number","param":"b"}]),
        ),
        (
            "typescript",
            "/p/a.ts",
            "const f = (a: string, b: Array<number>) => {}",
            json!([{"type":"string","param":"a"},{"type":"Array","param":"b"}]),
        ),
        (
            "typescript",
            "/p/a.ts",
            "function test(a: {x:number}, b: number[]) {}",
            json!([{"type":"object","param":"a"},{"type":"number","param":"b"}]),
        ),
        (
            "java",
            "/p/A.java",
            "public String test(int a, String b) {",
            json!([{"type":"int","param":"a"},{"type":"String","param":"b"}]),
        ),
        (
            "java",
            "/p/A.java",
            "private void foo(final List<String> names) {",
            json!([{"type":"finalList<String>","param":"names"}]),
        ),
        (
            "go",
            "/p/a.go",
            "func (s *Server) Add(a int, b string) error {",
            json!([{"type":"int","param":"a"},{"type":"string","param":"b"}]),
        ),
        (
            "go",
            "/p/a.go",
            "var Add = func(a, b int) int {",
            json!([{"type":"*","param":"a"},{"type":"int","param":"b"}]),
        ),
        (
            "c",
            "/p/a.c",
            "int test(const char *a, struct Foo b, int *c) {",
            json!([{"type":"char","param":"*a"},{"type":"Foo","param":"b"},{"type":"int","param":"*c"}]),
        ),
        (
            "c",
            "/p/a.cpp",
            "void test(std::vector<int>& a, int b) {",
            json!([{"type":"int","param":"b"}]),
        ),
        (
            "php",
            "/p/a.php",
            "function test(string $a, int $b = 5, ...$rest) {",
            json!([
                {"type":"string","param":"$a"},
                {"type":"int","param":"$b"},
                {"type":"array","param":"$rest"}
            ]),
        ),
        (
            "php",
            "/p/a.php",
            "public function test($a) {",
            json!([{"type":"*","param":"$a"}]),
        ),
        (
            "python",
            "/p/a.py",
            "def test(a, *args, **kwargs):",
            json!([
                {"type":"*","param":"a"},
                {"type":"array","param":"args"},
                {"type":"object","param":"kwargs"}
            ]),
        ),
        (
            "python",
            "/p/a.py",
            "def test(a: int, b: str):",
            json!([{"type":"int","param":"a"},{"type":"str","param":"b"}]),
        ),
        (
            "rust",
            "/p/a.rs",
            "pub fn test(a: i32, b: &str) -> bool {",
            json!([{"type":"i32","param":"a"},{"type":"*","param":"b"}]),
        ),
        (
            "solidity",
            "/p/a.sol",
            "function transfer(address to, uint256 amount) public {",
            json!([{"type":"address","param":"to"},{"type":"uint256","param":"amount"}]),
        ),
    ];
    for (language, path, line, expected) in cases {
        assert_eq!(
            params_for(language, path, line).as_ref(),
            Some(expected),
            "{language}: {line}"
        );
    }
    assert_eq!(params_for("rust", "/p/a.rs", "fn main() {}"), None);
    assert_eq!(
        params_for("unknown", "/p/a.unknown", "function f(a) {}"),
        None
    );
}

#[test]
fn parameter_parsing_respects_check_and_custom_language_function_params() {
    let disabled = Config::from_pairs(&[("koroFileHeader.openFunctionParamsCheck", "false")]);
    let mut data = Map::new();
    data.insert("param".into(), json!(""));
    assert!(!apply_function_params(
        &disabled,
        &mut data,
        "javascript",
        &LanguageRef::builtin("javascript"),
        "function test(a, b) {}"
    ));
    assert_eq!(data.get("param"), Some(&json!("")));

    // A user language can select its parameter parser.
    let config = Config::from_pairs(&[(
        "koroFileHeader.customLanguages",
        r#"[{"name":"myphp","head":"/*","middle":" * @","end":" */","functionParams":"php"}]"#,
    )]);
    let file_end = LanguageRef::user("myphp");
    let mut data = Map::new();
    assert!(apply_function_params(
        &config,
        &mut data,
        "text",
        &file_end,
        "function test($a) {"
    ));
    assert_eq!(data.get("param"), Some(&json!([{"type":"*","param":"$a"}])));

    // Unknown parser falls back to the editor language id.
    let fallback = Config::from_pairs(&[(
        "koroFileHeader.customLanguages",
        r#"[{"name":"weird","head":"/*","middle":" * @","end":" */","functionParams":"js"}]"#,
    )]);
    let mut data = Map::new();
    assert!(apply_function_params(
        &fallback,
        &mut data,
        "javascript",
        &LanguageRef::user("weird"),
        "function test(a) {}"
    ));
    assert_eq!(data.get("param"), Some(&json!([{"type":"*","param":"a"}])));
}

// ---------------------------------------------------------------------------
// save scanning and CheckFileChange diff logic
// ---------------------------------------------------------------------------

#[test]
fn save_replace_time_replaces_editor_time_and_file_path() {
    let config = Config::from_pairs(&[(
        "koroFileHeader.headerFields",
        r#"[{"key":"Author","value":"Me"},{"key":"LastEditors","value":"git config user.name"},{"key":"LastEditTime","value":""},{"key":"FilePath","value":""},{"key":"Description","value":"Desc"}]"#,
    )]);
    let git = GitInfo::ok("Bob", "bob@example.com");
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let lines: Vec<String> = concat!(
        "/*\r\n",
        " * @Author: Me\r\n",
        " * @LastEditors: Old\r\n",
        " * @LastEditTime: 2000-01-01 00:00:00\r\n",
        " * @FilePath: /old/test.js\r\n",
        " * @Description: Desc\r\n",
        " */\r\n",
        "const a = 1;\r\n"
    )
    .lines()
    .map(str::to_owned)
    .collect();
    // `lines()` above strips the CR; the scanner trims anyway.
    let scan = save_replace_time(&lines, &c);
    assert!(scan.has_annotation);
    assert_eq!(scan.replacements.len(), 3);
    assert_eq!(scan.replacements[0].line, 2);
    assert_eq!(scan.replacements[0].text, " * @LastEditors: Bob");
    assert_eq!(scan.replacements[1].line, 3);
    assert_eq!(
        scan.replacements[1].text,
        " * @LastEditTime: 2023-11-15 06:13:20"
    );
    assert_eq!(scan.replacements[2].line, 4);
    assert_eq!(
        scan.replacements[2].text,
        " * @FilePath: /project/src/test.js"
    );
}

#[test]
fn save_replace_time_refreshes_default_file_path_and_respects_custom_templates() {
    let config = Config::default();
    let git = GitInfo::ok("Bob", "bob@example.com");
    let c = ctx(&config, &git, "/project/src/test.js", "javascript");
    let lines: Vec<String> = concat!(
        "/*\r\n",
        " * @Author: Alice\r\n",
        " * @Date: 2020-01-01 00:00:00\r\n",
        " * @LastEditors: Old\r\n",
        " * @LastEditTime: 2000-01-01 00:00:00\r\n",
        " * @FilePath: /old/test.js\r\n",
        " * @Description: Desc\r\n",
        " */\r\n"
    )
    .lines()
    .map(str::to_owned)
    .collect();
    let scan = save_replace_time(&lines, &c);
    assert!(scan.has_annotation);
    let indices: Vec<usize> = scan.replacements.iter().map(|r| r.line).collect();
    assert_eq!(indices, vec![3, 4, 5]);
    // The default template's LastEditors uses git, which produced the Bob header data.
    assert_eq!(scan.replacements[0].text, " * @LastEditors: Bob");
    assert_eq!(
        scan.replacements[2].text,
        " * @FilePath: /project/src/test.js"
    );

    // A custom template without FilePath leaves an existing FilePath line alone.
    let no_path = Config::from_pairs(&[(
        "koroFileHeader.headerFields",
        r#"[{"key":"Author","value":"Me"},{"key":"Description","value":"D"}]"#,
    )]);
    let c = ctx(&no_path, &git, "/project/src/test.js", "javascript");
    let scan = save_replace_time(&lines, &c);
    assert!(scan.has_annotation);
    let indices: Vec<usize> = scan.replacements.iter().map(|r| r.line).collect();
    assert_eq!(indices, vec![3, 4]);
    assert_eq!(
        scan.replacements[0].text,
        " * @LastEditors: Please set LastEditors"
    );

    // Missing LastEditors value falls back to the placeholder message.
    let custom = Config::from_pairs(&[(
        "koroFileHeader.headerFields",
        r#"[{"key":"LastEditTime","value":""},{"key":"Description","value":"D"}]"#,
    )]);
    let c = ctx(&custom, &git, "/project/src/test.js", "javascript");
    let lines = vec![
        "/*".to_owned(),
        " * @LastEditors: old".to_owned(),
        " * @LastEditTime: old".to_owned(),
        " */".to_owned(),
    ];
    let scan = save_replace_time(&lines, &c);
    assert!(scan.has_annotation);
    assert_eq!(
        scan.replacements[0].text,
        " * @LastEditors: Please set LastEditors"
    );
    assert_eq!(
        scan.replacements[1].text,
        " * @LastEditTime: 2023-11-15 06:13:20"
    );
}

#[test]
fn save_replace_time_requires_annotation_and_handles_no_match_and_custom_symbols() {
    let git = GitInfo::unavailable();
    let config = Config::default();
    let c = ctx(&config, &git, "/project/a.js", "javascript");
    let lines = vec!["const a = 1;".to_owned(), " * @LastEditors: old".to_owned()];
    let scan = save_replace_time(&lines, &c);
    assert!(!scan.has_annotation);
    assert!(scan.replacements.is_empty());

    // Annotation later than 15 lines is not found; designAddHead raises to 100.
    let mut lines: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
    lines.push("/*".to_owned());
    lines.push(" * @LastEditors: old".to_owned());
    lines.push(" */".to_owned());
    let scan = save_replace_time(&lines, &c);
    assert!(!scan.has_annotation);
    let design = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"designAddHead\":true}""#,
    )]);
    let c = ctx(&design, &git, "/project/a.js", "javascript");
    assert!(save_replace_time(&lines, &c).has_annotation);

    // A Date-only header still counts as an annotation.
    let c = ctx(&config, &git, "/project/a.js", "javascript");
    let lines = vec![
        "/*".to_owned(),
        " * @Date: 2020".to_owned(),
        " */".to_owned(),
    ];
    assert!(save_replace_time(&lines, &c).has_annotation);

    // Python uses ''' and no @ prefix.
    let c = ctx(&config, &git, "/project/a.py", "python");
    let lines = vec![
        "'''".to_owned(),
        "LastEditors: old".to_owned(),
        "LastEditTime: old".to_owned(),
        "'''".to_owned(),
    ];
    let scan = save_replace_time(&lines, &c);
    assert!(scan.has_annotation);
    assert_eq!(
        scan.replacements[0].text,
        "LastEditors: error: git config user.name & please set dead value or install git"
    );
    assert_eq!(
        scan.replacements[1].text,
        "LastEditTime: 2023-11-15 06:13:20"
    );
}

#[test]
fn diff_only_contains_plugin_edits_requires_exact_single_file_hunk() {
    let edits = vec![
        PluginLineEdit {
            old: " * @LastEditors: old".into(),
            new: " * @LastEditors: new".into(),
        },
        PluginLineEdit {
            old: " * @FilePath: /old".into(),
            new: " * @FilePath: /new".into(),
        },
    ];
    let exact = concat!(
        "diff --git a/src/a.js b/src/a.js\n",
        "index 1111111..2222222 100644\n",
        "--- a/src/a.js\n",
        "+++ b/src/a.js\n",
        "@@ -2,4 +2,4 @@\n",
        " /*\n",
        "- * @LastEditors: old\n",
        "- * @FilePath: /old\n",
        "+ * @LastEditors: new\n",
        "+ * @FilePath: /new\n",
        " */\n"
    );
    assert!(diff_only_contains_plugin_edits(exact, &edits));

    // Any line the plugin did not write blocks the revert.
    let code_change = concat!(
        "diff --git a/src/a.js b/src/a.js\n",
        "--- a/src/a.js\n",
        "+++ b/src/a.js\n",
        "@@ -2,4 +2,4 @@\n",
        "- * @LastEditors: old\n",
        "+ * @LastEditors: new\n",
        "+const x = 2;\n"
    );
    assert!(!diff_only_contains_plugin_edits(code_change, &edits));

    // A user-edited header line that the plugin did not write is rejected.
    let manual_header = concat!(
        "@@ -1,1 +1,1 @@\n",
        "- * @FilePath: 1\n",
        "+ * @FilePath: 2\n"
    );
    assert!(!diff_only_contains_plugin_edits(manual_header, &edits));

    // Two hunks block the revert.
    let two_hunks = concat!(
        "@@ -2,2 +2,2 @@\n",
        "- * @LastEditors: old\n",
        "+ * @LastEditors: new\n",
        "@@ -20,2 +20,2 @@\n",
        "- * @FilePath: /old\n",
        "+ * @FilePath: /new\n"
    );
    assert!(!diff_only_contains_plugin_edits(two_hunks, &edits));

    // Empty diff or no plugin edits can never be confirmed.
    assert!(!diff_only_contains_plugin_edits("", &edits));
    assert!(!diff_only_contains_plugin_edits(exact, &[]));

    // A second file (for example, matched by an unescaped wildcard) is rejected.
    let second_file = format!(
        "{exact}diff --git a/src/note.js b/src/note.js\n\
         --- a/src/note.js\n\
         +++ b/src/note.js\n\
         @@ -1,1 +1,1 @@\n\
         - * @FilePath: 1\n\
         + * @FilePath: 2\n"
    );
    assert!(!diff_only_contains_plugin_edits(&second_file, &edits));

    // Mode or rename metadata means there are changes the plugin did not write.
    let mode_change = concat!(
        "diff --git a/src/a.js b/src/a.js\n",
        "old mode 100644\n",
        "new mode 100755\n",
        "--- a/src/a.js\n",
        "+++ b/src/a.js\n",
        "@@ -2,2 +2,2 @@\n",
        "- * @LastEditors: old\n",
        "+ * @LastEditors: new\n"
    );
    assert!(!diff_only_contains_plugin_edits(mode_change, &edits));

    // CRLF line endings in git's output are tolerated.
    let crlf = exact.replace('\n', "\r\n");
    assert!(diff_only_contains_plugin_edits(&crlf, &edits));
}

#[test]
fn cursor_option_default_template_and_wide_alignment() {
    let git = GitInfo::unavailable();
    let config = Config::from_pairs(&[(
        "koroFileHeader.advancedConfigJson",
        r#""{\"wideSame\":true,\"wideNum\":12,\"functionWideNum\":8}""#,
    )]);
    let c = ctx(&config, &git, "/project/a.js", "javascript");
    let data = cursor_option_handle_fn(&c);
    let keys: Vec<String> = data.keys().cloned().collect();
    assert_eq!(keys, vec!["description", "param   ", "return  "]);
    let mut data_with_param = data.clone();
    data_with_param.insert("param   ".into(), json!(""));
    let tpl = generate_function_tpl(
        &data_with_param,
        &config,
        &LanguageRef::builtin("javascript"),
        "/project/a.js",
        "javascript",
        0,
        false,
    );
    // Default cursorMode has no parameters, so param is hidden, return remains.
    assert!(tpl.starts_with("/**\r\n * @description: \r\n"));
    assert!(tpl.contains(" * @return   {*}\r\n"));
}
