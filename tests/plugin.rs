//! Integration tests for the host-facing plugin runtime, using the SDK's mock
//! IDE. They exercise command wiring, save/new-file event flows, optional
//! capability fallbacks, persistence, and git-backed header updates.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread::sleep;
use std::time::Duration;

use openidea_plugin::mock::{MockHost, Notification};
use openidea_plugin::{
    Error, Event, EventKind, FilesChanged, LogLevel, NotificationLevel, Plugin, Position,
    ProcessOutput, ProgramState, Range, host,
};
use openidea_plugin_koro_fileheader::KoroPlugin;
use openidea_plugin_koro_fileheader::datetime;

const REQUIRED: &[&str] = &[
    "editor.read",
    "editor.write",
    "events",
    "storage",
    "project.read",
    "project.write",
];
const WITH_COMMANDS: &[&str] = &[
    "editor.read",
    "editor.write",
    "events",
    "storage",
    "project.read",
    "project.write",
    "ide.commands",
];

const STALE_HEADER: &str = concat!(
    "/*\r\n",
    " * @Author: Alice\r\n",
    " * @Date: 2020-01-01 00:00:00\r\n",
    " * @LastEditors: Old\r\n",
    " * @LastEditTime: 2000-01-01 00:00:00\r\n",
    " * @FilePath: /old/path.js\r\n",
    " * @Description: Desc\r\n",
    " */\r\n",
    "const a = 1;\n",
);

const GIT_ERROR_NAME: &str = "error: git config user.name & please set dead value or install git";

/// A header without `LastEditTime`, so the save flow's replacement set is
/// deterministic for CheckFileChange diff-matching tests.
const CHECK_HEADER: &str = concat!(
    "/*\r\n",
    " * @Author: Alice\r\n",
    " * @Date: 2020-01-01 00:00:00\r\n",
    " * @LastEditors: Old\r\n",
    " * @FilePath: /old/path.js\r\n",
    " * @Description: Desc\r\n",
    " */\r\n",
    "const a = 1;\n",
);

/// An explicit header template, so save-time replacement includes FilePath.
/// (The original extension only refreshes FilePath when `customMade` defines it.)
const HEADER_FIELDS: &str = concat!(
    "[",
    r#"{"key":"Author","value":"git config user.name"},"#,
    r#"{"key":"Date","value":""},"#,
    r#"{"key":"LastEditors","value":"git config user.name"},"#,
    r#"{"key":"LastEditTime","value":""},"#,
    r#"{"key":"FilePath","value":""},"#,
    r#"{"key":"Description","value":"Desc"}"#,
    "]"
);

fn mock_with(capabilities: &[&str]) -> MockHost {
    MockHost::install().with_capabilities(capabilities)
}

fn activate(mock: &MockHost) -> KoroPlugin {
    let mut plugin = KoroPlugin::default();
    plugin
        .activate(&mock.context("zjx.korofileheader"))
        .unwrap();
    plugin
}

fn enable_git(mock: &MockHost, name: &str, email: &str) {
    mock.set_program_state("git", ProgramState::Ready);
    let name = name.to_owned();
    let email = email.to_owned();
    mock.on_process("git", move |args, _| {
        let stdout = match args {
            [cmd, flag, key]
                if cmd.as_str() == "config"
                    && flag.as_str() == "--get"
                    && key.as_str() == "user.name" =>
            {
                format!("{name}\n")
            }
            [cmd, flag, key]
                if cmd.as_str() == "config"
                    && flag.as_str() == "--get"
                    && key.as_str() == "user.email" =>
            {
                format!("{email}\n")
            }
            other => return Err(Error::Invalid(format!("unexpected git call: {other:?}"))),
        };
        Ok(ProcessOutput {
            status: Some(0),
            stdout,
            stderr: String::new(),
        })
    });
}

fn enable_git_with_diff(mock: &MockHost, diff: &str, runs: Rc<RefCell<Vec<Vec<String>>>>) {
    mock.set_program_state("git", ProgramState::Ready);
    let diff = diff.to_owned();
    mock.on_process("git", move |args, _| {
        runs.borrow_mut().push(args.to_vec());
        match args {
            [cmd, flag, key]
                if cmd.as_str() == "config"
                    && flag.as_str() == "--get"
                    && key.as_str() == "user.name" =>
            {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "Alice\n".into(),
                    stderr: String::new(),
                })
            }
            [cmd, flag, key]
                if cmd.as_str() == "config"
                    && flag.as_str() == "--get"
                    && key.as_str() == "user.email" =>
            {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "alice@example.com\n".into(),
                    stderr: String::new(),
                })
            }
            [flag, cmd, dash, _path]
                if flag.as_str() == "--literal-pathspecs"
                    && cmd.as_str() == "diff"
                    && dash.as_str() == "--" =>
            {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: diff.clone(),
                    stderr: String::new(),
                })
            }
            [flag, cmd, dash, _path]
                if flag.as_str() == "--literal-pathspecs"
                    && cmd.as_str() == "checkout"
                    && dash.as_str() == "--" =>
            {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                })
            }
            other => Err(Error::Invalid(format!("unexpected git call: {other:?}"))),
        }
    });
}

fn register_file_save(mock: &MockHost) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let calls = count.clone();
    mock.on_command("file.save", move |_| {
        calls.set(calls.get() + 1);
        Ok(None)
    });
    count
}

fn field_line<'a>(text: &'a str, prefix: &str) -> &'a str {
    text.split("\r\n")
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("missing line prefix {prefix:?} in {text:?}"))
}

fn assert_datetime(value: &str) {
    let chars: Vec<char> = value.chars().collect();
    assert_eq!(chars.len(), 19, "unexpected timestamp {value:?}");
    for (index, ch) in chars.iter().copied().enumerate() {
        let expected = match index {
            4 | 7 => ch == '-',
            10 => ch == ' ',
            13 | 16 => ch == ':',
            _ => ch.is_ascii_digit(),
        };
        assert!(expected, "unexpected timestamp {value:?}");
    }
}

fn warnings(notifications: &[Notification]) -> Vec<Notification> {
    notifications
        .iter()
        .filter(|notification| notification.level == NotificationLevel::Warning)
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// activation and state persistence
// ---------------------------------------------------------------------------

#[test]
fn activation_subscribes_and_restores_persisted_state() {
    let mock = mock_with(WITH_COMMANDS);
    let now = datetime::now_millis();
    host::storage::set("koroFileHeader.autoAddFiles", r#"["/project/src/old.js"]"#).unwrap();
    let throttle = format!(
        r#"[{{"fileName":"/project/src/blocked.js","lastTime":{}}}]"#,
        now + 100_000
    );
    host::storage::set("koroFileHeader.throttle", &throttle).unwrap();
    let saves = register_file_save(&mock);
    let mut plugin = activate(&mock);

    assert!(mock.subscriptions().contains(&EventKind::FileSaved));
    assert!(mock.subscriptions().contains(&EventKind::FilesChanged));

    let inv = mock.invocation();

    // The restored auto-added list suppresses automatic insertion for the path.
    mock.open_editor(
        "/project/src/old.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    plugin.handle_events(&[Event::FileSaved("/project/src/old.js".into())], &inv);
    assert_eq!(mock.editor_text(), "const a = 1;\n");
    assert_eq!(saves.get(), 0);

    // The restored throttle entry suppresses the whole save flow.
    mock.open_editor(
        "/project/src/blocked.js",
        "javascript",
        "const b = 2;\n",
        &[(0, 0, 0, 0)],
    );
    plugin.handle_events(&[Event::FileSaved("/project/src/blocked.js".into())], &inv);
    assert_eq!(mock.editor_text(), "const b = 2;\n");
    assert_eq!(saves.get(), 0);
}

// ---------------------------------------------------------------------------
// header insertion command
// ---------------------------------------------------------------------------

#[test]
fn insert_fileheader_command_inserts_header_saves_and_moves_cursor() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    assert_eq!(
        plugin
            .run_command(
                "zjx.korofileheader.insert-fileheader",
                &mock.invocation(),
                None,
            )
            .unwrap(),
        None
    );

    let text = mock.editor_text();
    assert!(text.starts_with("/*\r\n * @Author: Alice\r\n * @Date: "));
    assert_datetime(field_line(&text, " * @Date: "));
    assert!(text.contains("\r\n * @LastEditors: Alice\r\n"));
    assert_datetime(field_line(&text, " * @LastEditTime: "));
    assert!(text.contains("\r\n * @FilePath: /project/src/app.js\r\n * @Description: "));
    assert!(text.ends_with(" */\r\nconst a = 1;\n"));

    assert_eq!(saves.get(), 1, "the inserted header should be saved once");
    assert!(mock.notifications().is_empty());
    let runs = mock.process_runs();
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|run| run.program == "git"));

    let reveal = mock.revealed_ranges().last().copied().unwrap();
    assert_eq!(reveal.start.line, 6);
    assert_eq!(reveal.start, reveal.end);
}

#[test]
fn insert_fileheader_from_menus_writes_selected_project_files_without_opening_them() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.add_file("src/a.js", "const a = 1;\n");
    mock.add_file("src/b.ts", "export const b = 2;\n");
    mock.open_editor(
        "/project/src/active.py",
        "python",
        "print(1)\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);
    mock.select_paths(&["/project/src/a.js", "/project/src/b.ts"]);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    assert_eq!(mock.editor_text(), "print(1)\n");
    assert_eq!(saves.get(), 0);
    let project = host::project_of("/project/src/a.js").unwrap();
    let a = project.read_file("/project/src/a.js").unwrap();
    assert!(a.starts_with("/*\r\n * @Author: Alice\r\n"));
    assert!(a.contains(" * @FilePath: /project/src/a.js\r\n"));
    assert!(a.ends_with(" */\r\nconst a = 1;\n"));
    let b = project.read_file("/project/src/b.ts").unwrap();
    assert!(b.starts_with("/*\r\n * @Author: Alice\r\n"));
    assert!(b.contains(" * @FilePath: /project/src/b.ts\r\n"));
    assert!(b.ends_with(" */\r\nexport const b = 2;\n"));
}

#[test]
fn insert_fileheader_from_context_menu_edits_the_active_open_file() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);
    mock.select_paths(&["/project/src/app.js"]);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    let text = mock.editor_text();
    assert!(text.starts_with("/*\r\n * @Author: Alice\r\n"));
    assert!(text.ends_with(" */\r\nconst a = 1;\n"));
    assert_eq!(saves.get(), 1);
}

#[test]
fn insert_fileheader_skips_selected_directories() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    mock.add_dir("src/empty");
    let mut plugin = activate(&mock);
    mock.select_paths(&["/project/src/empty"]);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    let notes = mock.notifications();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NotificationLevel::Info);
    assert!(notes[0].body.contains("Select one or more files"));
}

#[test]
fn insert_fileheader_without_git_permission_uses_error_placeholder() {
    let mock = mock_with(WITH_COMMANDS);
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    let text = mock.editor_text();
    assert!(text.contains(&format!(" * @Author: {GIT_ERROR_NAME}\r\n")));
    assert!(text.contains(&format!(" * @LastEditors: {GIT_ERROR_NAME}\r\n")));
    assert!(mock.process_runs().is_empty());
    assert_eq!(saves.get(), 1);
}

#[test]
fn insert_fileheader_uses_python_symbols() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let _saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.py",
        "python",
        "print(1)\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    let text = mock.editor_text();
    assert!(text.starts_with("'''\r\nAuthor: Alice\r\nDate: "));
    assert!(text.contains("\r\nFilePath: /project/src/app.py\r\n"));
    assert!(text.ends_with("\r\n'''\r\nprint(1)\n"));
    assert!(!text.contains("@Author"));
    assert!(!text.contains("@Date"));
}

#[test]
fn head_design_warns_and_inserts_standard_header() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.set_setting(
        "koroFileHeader.advancedConfigJson",
        r#""{\"headDesign\":true}""#,
    );
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    assert!(
        mock.editor_text()
            .starts_with("/*\r\n * @Author: Alice\r\n")
    );
    assert_eq!(saves.get(), 1);
    let notes = mock.notifications();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NotificationLevel::Warning);
    assert!(notes[0].body.contains("headDesign"));
    assert!(notes[0].body.contains("not supported"));
}

// ---------------------------------------------------------------------------
// save event flow
// ---------------------------------------------------------------------------

#[test]
fn save_flow_updates_header_fields_and_handles_throttle_and_suppression() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    mock.set_setting("koroFileHeader.headerFields", HEADER_FIELDS);
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        STALE_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);
    let inv = mock.invocation();

    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    let text = mock.editor_text();
    assert!(text.contains(" * @LastEditors: Alice\r\n"));
    assert!(!text.contains(" * @LastEditors: Old\r\n"));
    assert!(text.contains(" * @FilePath: /project/src/app.js\r\n"));
    assert!(!text.contains(" * @LastEditTime: 2000-01-01 00:00:00\r\n"));
    assert_datetime(field_line(&text, " * @LastEditTime: "));
    assert!(text.contains(" * @Description: Desc\r\n"));
    assert_eq!(saves.get(), 1);
    assert_eq!(mock.process_runs().len(), 2);

    // The file-saved event caused by our own file.save is consumed once.
    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    assert_eq!(mock.process_runs().len(), 2);

    // The default throttle window blocks another save flow run.
    sleep(Duration::from_millis(5));
    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    assert_eq!(mock.process_runs().len(), 2);

    // With a zero throttle the next event runs the flow again.
    mock.set_setting("koroFileHeader.throttleTime", "0");
    sleep(Duration::from_millis(5));
    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    assert_eq!(mock.process_runs().len(), 4);
}

#[test]
fn save_flow_auto_adds_header_and_persists_auto_added_files() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/auto.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("src/auto.js".into())],
        &mock.invocation(),
    );

    let text = mock.editor_text();
    assert!(text.starts_with("/*\r\n * @Author: Alice\r\n"));
    assert!(text.contains(" * @FilePath: /project/src/auto.js\r\n"));
    assert!(text.ends_with(" */\r\nconst a = 1;\n"));
    assert_eq!(saves.get(), 1);
    assert_eq!(
        mock.storage()
            .get("koroFileHeader.autoAddFiles")
            .map(String::as_str),
        Some(r#"["/project/src/auto.js"]"#)
    );
}

#[test]
fn auto_add_respects_prohibited_suffix_and_disable_setting() {
    let mock = mock_with(WITH_COMMANDS);
    let saves = register_file_save(&mock);
    let mut plugin = activate(&mock);
    let inv = mock.invocation();

    mock.open_editor("/project/src/data.json", "json", "{}", &[(0, 0, 0, 0)]);
    plugin.handle_events(&[Event::FileSaved("/project/src/data.json".into())], &inv);
    assert_eq!(mock.editor_text(), "{}");
    assert_eq!(saves.get(), 0);

    mock.set_setting("koroFileHeader.autoAdd", "false");
    mock.open_editor(
        "/project/src/off.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    plugin.handle_events(&[Event::FileSaved("/project/src/off.js".into())], &inv);
    assert_eq!(mock.editor_text(), "const a = 1;\n");
    assert_eq!(saves.get(), 0);
}

#[test]
fn file_save_failure_warns_and_clears_suppression() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    mock.set_setting("koroFileHeader.headerFields", HEADER_FIELDS);
    // No `file.save` handler is registered, so execute_command fails.
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        STALE_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);
    let inv = mock.invocation();

    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    assert!(
        mock.editor_text()
            .contains(" * @FilePath: /project/src/app.js\r\n")
    );
    assert_eq!(mock.process_runs().len(), 2);

    let warned = warnings(&mock.notifications());
    assert_eq!(warned.len(), 1);
    assert!(warned[0].body.contains("file.save"));
    assert!(warned[0].body.contains("Save the file manually"));

    // The failed self-save cleared suppression, so the next event runs the flow.
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        STALE_HEADER,
        &[(0, 0, 0, 0)],
    );
    mock.set_setting("koroFileHeader.throttleTime", "0");
    sleep(Duration::from_millis(5));
    plugin.handle_events(&[Event::FileSaved("/project/src/app.js".into())], &inv);
    assert_eq!(mock.process_runs().len(), 4);
    assert!(
        mock.editor_text()
            .contains(" * @FilePath: /project/src/app.js\r\n")
    );
    assert_eq!(warnings(&mock.notifications()).len(), 2);
}

#[test]
fn missing_ide_commands_capability_does_not_save_and_warns() {
    let mock = mock_with(REQUIRED);
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        "const a = 1;\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin
        .run_command(
            "zjx.korofileheader.insert-fileheader",
            &mock.invocation(),
            None,
        )
        .unwrap();

    assert!(mock.editor_text().starts_with("/*\r\n"));
    assert_eq!(saves.get(), 0);
    let notes = mock.notifications();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NotificationLevel::Warning);
    assert!(notes[0].body.contains("Save the file manually"));
    assert!(notes[0].body.contains("ide.commands"));
}

// ---------------------------------------------------------------------------
// new file creation flow
// ---------------------------------------------------------------------------

#[test]
fn files_changed_creates_header_for_new_files() {
    let mock = mock_with(WITH_COMMANDS);
    enable_git(&mock, "Alice", "alice@example.com");
    let saves = register_file_save(&mock);
    mock.set_setting("koroFileHeader.createHeader", "true");
    mock.add_file("src/new.ts", "export const x = 1;\n");
    mock.add_file("src/data.json", "{}");
    let mut plugin = activate(&mock);
    let inv = mock.invocation();

    plugin.handle_events(
        &[Event::FilesChanged(FilesChanged {
            project: Some("/project".into()),
            generation: Some(1),
            created: vec!["src/new.ts".into()],
            modified: vec![],
            removed: vec![],
        })],
        &inv,
    );

    // The new file is written through the project without opening an editor.
    assert_eq!(mock.editor_text(), "");
    assert!(inv.editor().is_none());
    assert_eq!(saves.get(), 0);
    assert_eq!(mock.process_runs().len(), 2);
    let project = host::project_of("/project/src/new.ts").unwrap();
    let text = project.read_file("/project/src/new.ts").unwrap();
    assert!(text.starts_with("/*\r\n * @Author: Alice\r\n"));
    assert!(text.contains(" * @FilePath: /project/src/new.ts\r\n"));
    assert!(text.ends_with(" */\r\nexport const x = 1;\n"));

    // Prohibited extensions are skipped before any project access.
    plugin.handle_events(
        &[Event::FilesChanged(FilesChanged {
            project: Some("/project".into()),
            generation: Some(2),
            created: vec!["src/data.json".into()],
            modified: vec![],
            removed: vec![],
        })],
        &inv,
    );
    assert_eq!(project.read_file("/project/src/data.json").unwrap(), "{}");
    assert_eq!(mock.editor_text(), "");
    assert_eq!(saves.get(), 0);
    assert_eq!(mock.process_runs().len(), 2);
}

#[test]
fn files_changed_ignores_new_files_without_create_header_setting() {
    let mock = mock_with(WITH_COMMANDS);
    let saves = register_file_save(&mock);
    mock.add_file("src/new.ts", "export const x = 1;\n");
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FilesChanged(FilesChanged {
            project: Some("/project".into()),
            generation: Some(1),
            created: vec!["src/new.ts".into()],
            modified: vec![],
            removed: vec![],
        })],
        &mock.invocation(),
    );

    assert_eq!(mock.editor_text(), "");
    assert_eq!(saves.get(), 0);
}

// ---------------------------------------------------------------------------
// function comment and utility commands
// ---------------------------------------------------------------------------

#[test]
fn insert_function_comment_command_inserts_template_and_moves_cursor() {
    let mock = mock_with(WITH_COMMANDS);
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/fn.js",
        "javascript",
        "function test(a, b) {}\n",
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin
        .run_command(
            "zjx.korofileheader.insert-function-comment",
            &mock.invocation(),
            None,
        )
        .unwrap();

    assert_eq!(
        mock.editor_text(),
        "/**\r\n * @description: \r\n * @param {*} a\r\n * @param {*} b\r\n * @return {*}\r\n */\r\nfunction test(a, b) {}\n"
    );
    let reveal = mock.revealed_ranges().last().copied().unwrap();
    assert_eq!(reveal.start.line, 1);
    assert_eq!(reveal.start, reveal.end);
    assert_eq!(saves.get(), 0);
}

#[test]
fn commands_open_settings_permissions_cursor_and_report_no_editor() {
    let mock = mock_with(REQUIRED);
    let mut plugin = activate(&mock);
    let inv = mock.invocation();

    assert_eq!(
        plugin
            .run_command("zjx.korofileheader.open-settings", &inv, None)
            .unwrap(),
        None
    );
    assert_eq!(mock.opened_settings(), vec![None]);
    assert_eq!(
        plugin
            .run_command("zjx.korofileheader.open-permissions", &inv, None)
            .unwrap(),
        None
    );
    assert_eq!(mock.opened_permissions(), 1);
    assert!(matches!(
        plugin.run_command("zjx.korofileheader.missing", &inv, None),
        Err(Error::NotFound(_))
    ));

    plugin
        .run_command("zjx.korofileheader.insert-fileheader", &inv, None)
        .unwrap();
    let notes = mock.notifications();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].level, NotificationLevel::Info);
    assert!(notes[0].body.contains("Open a file in an editor first"));

    mock.open_editor("/project/notes.txt", "text", "aa\nbb\ncc", &[(0, 0, 0, 0)]);
    plugin
        .run_command("zjx.korofileheader.cursor-to-next-line-end", &inv, None)
        .unwrap();
    let expected = Range::new(Position::new(1, 2), Position::new(1, 2));
    assert_eq!(inv.editor().unwrap().selections().unwrap(), vec![expected]);
    assert_eq!(mock.revealed_ranges().last().copied().unwrap(), expected);

    // On the last line the cursor stays on that line.
    mock.open_editor("/project/notes.txt", "text", "aa\nbb\ncc", &[(2, 0, 2, 0)]);
    plugin
        .run_command("zjx.korofileheader.cursor-to-next-line-end", &inv, None)
        .unwrap();
    assert_eq!(
        inv.editor().unwrap().selections().unwrap(),
        vec![Range::new(Position::new(2, 2), Position::new(2, 2))]
    );
}

// ---------------------------------------------------------------------------
// CheckFileChange
// ---------------------------------------------------------------------------

#[test]
fn check_file_change_reverts_when_only_header_fields_changed() {
    let mock = mock_with(WITH_COMMANDS);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let diff = concat!(
        "diff --git a/src/app.js b/src/app.js\n",
        "index 1111111..2222222 100644\n",
        "--- a/src/app.js\n",
        "+++ b/src/app.js\n",
        "@@ -4,2 +4,2 @@\n",
        "- * @LastEditors: Old\n",
        "- * @FilePath: /old/path.js\n",
        "+ * @LastEditors: Alice\n",
        "+ * @FilePath: /project/src/app.js\n",
    );
    enable_git_with_diff(&mock, diff, calls.clone());
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        CHECK_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/src/app.js".into())],
        &mock.invocation(),
    );

    let recorded = calls.borrow().clone();
    assert!(recorded.iter().any(|args| args
        == &vec![
            "--literal-pathspecs".to_owned(),
            "diff".to_owned(),
            "--".to_owned(),
            "/project/src/app.js".to_owned()
        ]));
    assert!(recorded.iter().any(|args| args
        == &vec![
            "--literal-pathspecs".to_owned(),
            "checkout".to_owned(),
            "--".to_owned(),
            "/project/src/app.js".to_owned()
        ]));
    assert!(
        mock.logs()
            .iter()
            .any(|(level, message)| *level == LogLevel::Info && message.contains("file restored"))
    );
    assert_eq!(saves.get(), 1);
}

#[test]
fn check_file_change_does_not_revert_other_changes() {
    let mock = mock_with(WITH_COMMANDS);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let diff = concat!(
        "diff --git a/src/app.js b/src/app.js\n",
        "--- a/src/app.js\n",
        "+++ b/src/app.js\n",
        "@@ -1,2 +1,2 @@\n",
        "-const a = 1;\n",
        "+const a = 2;\n",
    );
    enable_git_with_diff(&mock, diff, calls.clone());
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        STALE_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/src/app.js".into())],
        &mock.invocation(),
    );

    let recorded = calls.borrow().clone();
    assert!(recorded.iter().any(|args| args.len() == 4
        && args[0] == "--literal-pathspecs"
        && args[1] == "diff"
        && args[2] == "--"));
    assert!(
        !recorded
            .iter()
            .any(|args| args.len() == 4 && args[1] == "checkout")
    );
    assert_eq!(saves.get(), 1);
}

#[test]
fn check_file_change_rejects_manual_header_change_not_written_by_plugin() {
    let mock = mock_with(WITH_COMMANDS);
    let calls = Rc::new(RefCell::new(Vec::new()));
    // The diff contains only header fields, but it is a user's manual edit,
    // not the exact replacement set applied by this plugin save.
    let diff = concat!(
        "diff --git a/src/app.js b/src/app.js\n",
        "--- a/src/app.js\n",
        "+++ b/src/app.js\n",
        "@@ -1,1 +1,1 @@\n",
        "- * @FilePath: 1\n",
        "+ * @FilePath: 2\n",
    );
    enable_git_with_diff(&mock, diff, calls.clone());
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        CHECK_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/src/app.js".into())],
        &mock.invocation(),
    );

    let recorded = calls.borrow().clone();
    assert!(
        recorded
            .iter()
            .any(|args| args.len() == 4 && args[1] == "diff")
    );
    assert!(
        !recorded
            .iter()
            .any(|args| args.len() == 4 && args[1] == "checkout")
    );
    assert_eq!(saves.get(), 1);
}

#[test]
fn check_file_change_uses_literal_pathspecs_for_wildcard_filename() {
    let mock = mock_with(WITH_COMMANDS);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let diff = concat!(
        "diff --git a/*.js b/*.js\n",
        "--- a/*.js\n",
        "+++ b/*.js\n",
        "@@ -4,2 +4,2 @@\n",
        "- * @LastEditors: Old\n",
        "- * @FilePath: /old/path.js\n",
        "+ * @LastEditors: Alice\n",
        "+ * @FilePath: /project/*.js\n",
    );
    enable_git_with_diff(&mock, diff, calls.clone());
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    let saves = register_file_save(&mock);
    mock.open_editor("/project/*.js", "javascript", CHECK_HEADER, &[(0, 0, 0, 0)]);
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/*.js".into())],
        &mock.invocation(),
    );

    let recorded = calls.borrow().clone();
    assert!(recorded.iter().any(|args| args
        == &vec![
            "--literal-pathspecs".to_owned(),
            "diff".to_owned(),
            "--".to_owned(),
            "/project/*.js".to_owned()
        ]));
    assert!(recorded.iter().any(|args| args
        == &vec![
            "--literal-pathspecs".to_owned(),
            "checkout".to_owned(),
            "--".to_owned(),
            "/project/*.js".to_owned()
        ]));
    assert_eq!(saves.get(), 1);
}

#[test]
fn check_file_change_does_not_revert_when_diff_also_contains_another_file() {
    let mock = mock_with(WITH_COMMANDS);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let diff = concat!(
        "diff --git a/*.js b/*.js\n",
        "--- a/*.js\n",
        "+++ b/*.js\n",
        "@@ -4,2 +4,2 @@\n",
        "- * @LastEditors: Old\n",
        "- * @FilePath: /old/path.js\n",
        "+ * @LastEditors: Alice\n",
        "+ * @FilePath: /project/*.js\n",
        "diff --git a/note.js b/note.js\n",
        "--- a/note.js\n",
        "+++ b/note.js\n",
        "@@ -1,1 +1,1 @@\n",
        "- * @FilePath: 1\n",
        "+ * @FilePath: 2\n",
    );
    enable_git_with_diff(&mock, diff, calls.clone());
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    let saves = register_file_save(&mock);
    mock.open_editor("/project/*.js", "javascript", CHECK_HEADER, &[(0, 0, 0, 0)]);
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/*.js".into())],
        &mock.invocation(),
    );

    let recorded = calls.borrow().clone();
    assert!(recorded.iter().any(|args| args
        == &vec![
            "--literal-pathspecs".to_owned(),
            "diff".to_owned(),
            "--".to_owned(),
            "/project/*.js".to_owned()
        ]));
    assert!(
        !recorded
            .iter()
            .any(|args| args.len() == 4 && args[1] == "checkout")
    );
    assert_eq!(saves.get(), 1);
}

#[test]
fn check_file_change_without_git_permission_logs_instead_of_failing() {
    let mock = mock_with(WITH_COMMANDS);
    mock.add_dir(".git");
    mock.set_setting("koroFileHeader.headerFields", HEADER_FIELDS);
    mock.set_setting("koroFileHeader.checkFileChange", "true");
    mock.set_setting("koroFileHeader.writeLog", "true");
    mock.set_setting("koroFileHeader.showErrorMessage", "true");
    let saves = register_file_save(&mock);
    mock.open_editor(
        "/project/src/app.js",
        "javascript",
        STALE_HEADER,
        &[(0, 0, 0, 0)],
    );
    let mut plugin = activate(&mock);

    plugin.handle_events(
        &[Event::FileSaved("/project/src/app.js".into())],
        &mock.invocation(),
    );

    // The save flow still updated the header fields using the fallback placeholder.
    let text = mock.editor_text();
    assert!(text.contains(&format!(" * @LastEditors: {GIT_ERROR_NAME}\r\n")));
    assert!(text.contains(" * @FilePath: /project/src/app.js\r\n"));
    assert_eq!(saves.get(), 1);
    assert!(mock.process_runs().is_empty());

    let output = mock.output();
    let log = output.get("koroFileHeader").cloned().unwrap_or_default();
    assert!(log.contains("[fileHeader: RepealChange]"));
    assert!(log.contains("git --literal-pathspecs diff --"));
    assert!(mock.notifications().iter().any(|notification| {
        notification.level == NotificationLevel::Error
            && notification.title == "fileHeader: RepealChange"
            && notification
                .body
                .contains("git --literal-pathspecs diff --")
    }));
}
