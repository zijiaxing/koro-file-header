//! Host-facing plugin runtime: commands, save/auto-add event flows, git
//! resolution, state persistence and error reporting.

use openidea_plugin::host;
use openidea_plugin::{
    Context, Document, Error, Event, EventKind, FileKind, FilesChanged, Invocation, LogLevel,
    NotificationLevel, Plugin, Project, TextEdit, TextEditor,
};
use serde_json::Value;

use crate::config::Config;
use crate::datetime;
use crate::language::{auth_list, file_end_match};
use crate::logic::{
    GitInfo, GitValue, LogicCtx, PluginLineEdit, build_function_annotation,
    diff_only_contains_plugin_edits, header_annotation, move_cursor_function_target,
    move_cursor_header_target, needs_git, save_replace_time, should_auto_add, throttle_allows,
};
use crate::textutil::{
    apply_edits_to_text, cursor_at_line_end, effective_language_id, line_insert_range,
    line_replace_range, path_file_name, path_style_sep, split_lines,
};

const OUTPUT_CHANNEL: &str = "koroFileHeader";
const STORAGE_AUTO_ADD_FILES: &str = "koroFileHeader.autoAddFiles";
const STORAGE_THROTTLE: &str = "koroFileHeader.throttle";
const MAX_THROTTLE_ENTRIES: usize = 30;
const MAX_AUTO_ADD_ENTRIES: usize = 200;
/// Safety expiry for saves triggered by the plugin itself. A matching
/// `file-saved` event consumes the entry; the expiry only keeps a missed event
/// from suppressing a later user save forever.
const SUPPRESS_TTL_MS: i64 = 3_000;

#[derive(Clone, Debug, Default)]
struct ThrottleEntry {
    file_name: String,
    last_time: Option<i64>,
}

#[derive(Clone, Debug)]
struct SuppressEntry {
    path: String,
    expires_ms: i64,
}

enum DocTarget<'a> {
    Editor(&'a TextEditor),
    Project(&'a Project, &'a str),
}

impl<'a> DocTarget<'a> {
    fn document(&self) -> Result<Document, Error> {
        match self {
            DocTarget::Editor(editor) => editor.document(),
            DocTarget::Project(project, path) => project.document(path),
        }
    }

    fn apply(&self, version: u64, edits: &[TextEdit]) -> Result<u64, Error> {
        match self {
            DocTarget::Editor(editor) => editor.apply_edits(version, edits),
            DocTarget::Project(project, path) => project.apply_document_edits(path, version, edits),
        }
    }
}

#[derive(Default)]
pub struct KoroPlugin {
    auto_add_files: Vec<String>,
    throttle: Vec<ThrottleEntry>,
    suppress: Vec<SuppressEntry>,
    capabilities: Vec<String>,
}

// ---------------------------------------------------------------------------
// Path and storage helpers
// ---------------------------------------------------------------------------

fn normalized_path(path: &str) -> String {
    let mut s = path.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

fn windows_style_path(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':') || path.contains('\\')
}

fn paths_equal(a: &str, b: &str) -> bool {
    let na = normalized_path(a);
    let nb = normalized_path(b);
    if na == nb {
        true
    } else if windows_style_path(a) || windows_style_path(b) {
        na.eq_ignore_ascii_case(&nb)
    } else {
        false
    }
}

fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with('\\')
        || (path.len() >= 2 && path.as_bytes()[1] == b':')
}

fn join_root(root: &str, relative: &str) -> String {
    if is_absolute_path(relative) {
        return relative.to_owned();
    }
    let sep = path_style_sep(root);
    let rel = relative.trim_start_matches(['/', '\\']);
    let rel = if sep == '\\' {
        rel.replace('/', "\\")
    } else {
        rel.replace('\\', "/")
    };
    format!("{}{}{}", root.trim_end_matches(['/', '\\']), sep, rel)
}

fn resolve_event_path(raw: &str, ctx: &Invocation) -> String {
    if is_absolute_path(raw) {
        return raw.to_owned();
    }
    match ctx.project().and_then(|p| p.root().ok()) {
        Some(root) => join_root(&root, raw),
        None => raw.to_owned(),
    }
}

fn clamp_insert_line(line: i64, line_count: usize) -> u32 {
    let last = line_count.saturating_sub(1);
    if line < 0 {
        0
    } else {
        (line as usize).min(last) as u32
    }
}

fn reported_language_for(path: &str) -> String {
    host::open_editors()
        .ok()
        .and_then(|editors| {
            editors
                .into_iter()
                .find(|editor| paths_equal(&editor.path, path))
                .map(|editor| editor.language)
        })
        .unwrap_or_default()
}

fn file_modified(project: Option<&Project>, path: &str) -> Option<i64> {
    project
        .and_then(|p| p.stat(path).ok())
        .and_then(|stat| stat.modified)
        .map(|seconds| seconds as i64)
}

// ---------------------------------------------------------------------------
// Git and reporting helpers
// ---------------------------------------------------------------------------

fn run_git_config(project: Option<&Project>, key: &str) -> GitValue {
    let args = vec!["config".to_owned(), "--get".to_owned(), key.to_owned()];
    let result = match project {
        Some(project) => project.run_process("git", &args, None),
        None => host::run_process("git", &args, None),
    };
    match result {
        Ok(output) if output.status == Some(0) => {
            let value = output.stdout.trim();
            if value.is_empty() {
                GitValue::Failed
            } else {
                GitValue::Ok(value.to_owned())
            }
        }
        _ => GitValue::Failed,
    }
}

fn resolve_git_info(project: Option<&Project>) -> GitInfo {
    GitInfo {
        name: run_git_config(project, "user.name"),
        email: run_git_config(project, "user.email"),
    }
}

fn report_error(config: &Config, tag: &str, message: &str) {
    if config.get_bool("writeLog", false) {
        let line = format!("[{tag}] {message}\n");
        let _ = host::output_append(OUTPUT_CHANNEL, &line);
        let _ = host::output_reveal(OUTPUT_CHANNEL);
    }
    if config.get_bool("showErrorMessage", false) {
        host::notify(NotificationLevel::Error, tag, message);
    }
}

fn notify_manual_save(path: &str, reason: &str) {
    let name = path_file_name(path);
    let body = format!(
        "{reason} The change in {name} was not saved automatically because the \
         \"file.save\" command is unavailable or not permitted. Save the file manually \
         (Ctrl+S), or grant the \"ide.commands\" permission so the plugin can save it."
    );
    host::notify(NotificationLevel::Warning, "koroFileHeader", &body);
}

fn no_editor_notice() -> Result<(), Error> {
    host::notify(
        NotificationLevel::Info,
        "koroFileHeader",
        "Open a file in an editor first.",
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Plugin implementation
// ---------------------------------------------------------------------------

impl KoroPlugin {
    fn has_capability(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|c| c == capability)
    }

    fn git_info(
        &self,
        project: Option<&Project>,
        config: &Config,
        include_header: bool,
    ) -> GitInfo {
        if !needs_git(config, include_header) {
            return GitInfo::unavailable();
        }
        if !self.has_capability("process:git") {
            return GitInfo::unavailable();
        }
        resolve_git_info(project)
    }

    // ---- persisted state ----

    fn restore_state(&mut self) {
        if let Ok(Some(raw)) = host::storage::get(STORAGE_AUTO_ADD_FILES) {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) {
                self.auto_add_files = items
                    .into_iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect();
                if self.auto_add_files.len() > MAX_AUTO_ADD_ENTRIES {
                    let excess = self.auto_add_files.len() - MAX_AUTO_ADD_ENTRIES;
                    self.auto_add_files.drain(0..excess);
                }
            }
        }
        if let Ok(Some(raw)) = host::storage::get(STORAGE_THROTTLE) {
            if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&raw) {
                let mut entries = Vec::new();
                for item in items {
                    let Some(obj) = item.as_object() else {
                        continue;
                    };
                    let Some(file_name) = obj.get("fileName").and_then(Value::as_str) else {
                        continue;
                    };
                    let last_time = obj.get("lastTime").and_then(Value::as_i64);
                    entries.push(ThrottleEntry {
                        file_name: file_name.to_owned(),
                        last_time,
                    });
                }
                if entries.len() > MAX_THROTTLE_ENTRIES {
                    let excess = entries.len() - MAX_THROTTLE_ENTRIES;
                    entries.drain(0..excess);
                }
                self.throttle = entries;
            }
        }
    }

    fn persist_auto_add(&self) {
        let items: Vec<Value> = self
            .auto_add_files
            .iter()
            .map(|path| Value::String(path.clone()))
            .collect();
        let _ = host::storage::set(STORAGE_AUTO_ADD_FILES, &Value::Array(items).to_string());
    }

    fn persist_throttle(&self) {
        let items: Vec<Value> = self
            .throttle
            .iter()
            .map(|entry| {
                let mut obj = serde_json::Map::new();
                obj.insert(
                    "fileName".to_owned(),
                    Value::String(entry.file_name.clone()),
                );
                obj.insert(
                    "lastTime".to_owned(),
                    entry.last_time.map(Value::from).unwrap_or(Value::Null),
                );
                Value::Object(obj)
            })
            .collect();
        let _ = host::storage::set(STORAGE_THROTTLE, &Value::Array(items).to_string());
    }

    fn record_auto_add(&mut self, path: &str) {
        if self.auto_add_files.iter().any(|p| paths_equal(p, path)) {
            return;
        }
        if self.auto_add_files.len() >= MAX_AUTO_ADD_ENTRIES {
            self.auto_add_files.remove(0);
        }
        self.auto_add_files.push(path.to_owned());
        self.persist_auto_add();
    }

    /// Moves `path` to the end of the LRU list and returns its previous run
    /// timestamp.
    fn touch_throttle(&mut self, path: &str) -> Option<i64> {
        let entry = match self
            .throttle
            .iter()
            .position(|e| paths_equal(&e.file_name, path))
        {
            Some(index) => self.throttle.remove(index),
            None => {
                if self.throttle.len() >= MAX_THROTTLE_ENTRIES {
                    self.throttle.remove(0);
                }
                ThrottleEntry {
                    file_name: path.to_owned(),
                    last_time: None,
                }
            }
        };
        let last_time = entry.last_time;
        self.throttle.push(entry);
        last_time
    }

    fn set_throttle_time(&mut self, path: &str, now_ms: i64) {
        if let Some(entry) = self
            .throttle
            .iter_mut()
            .find(|e| paths_equal(&e.file_name, path))
        {
            entry.last_time = Some(now_ms);
        }
        self.persist_throttle();
    }

    // ---- self-save suppression ----

    fn suppress_path(&mut self, path: &str) {
        let now = datetime::now_millis();
        self.suppress.retain(|e| e.expires_ms > now);
        self.suppress.retain(|e| !paths_equal(&e.path, path));
        self.suppress.push(SuppressEntry {
            path: path.to_owned(),
            expires_ms: now + SUPPRESS_TTL_MS,
        });
    }

    fn remove_suppress(&mut self, path: &str) {
        self.suppress.retain(|e| !paths_equal(&e.path, path));
    }

    /// Returns true once for a save we triggered ourselves; the entry is
    /// consumed so the next real save is processed normally.
    fn take_suppressed(&mut self, path: &str) -> bool {
        let now = datetime::now_millis();
        self.suppress.retain(|e| e.expires_ms > now);
        if let Some(index) = self
            .suppress
            .iter()
            .position(|e| paths_equal(&e.path, path))
        {
            self.suppress.remove(index);
            true
        } else {
            false
        }
    }

    /// Saves the active editor after an edit made by the plugin. Uses the
    /// optional `ide.commands` capability for the stable `file.save` action and
    /// falls back to prompting the user when it is unavailable or refused.
    fn try_save_file(&mut self, path: &str, reason: &str) {
        if !self.has_capability("ide.commands") {
            notify_manual_save(path, reason);
            return;
        }
        self.suppress_path(path);
        if let Err(_error) = host::execute_command("file.save", None) {
            self.remove_suppress(path);
            notify_manual_save(path, reason);
        }
    }

    // ---- commands ----

    fn warn_head_design(&self, config: &Config) {
        if config.get_bool("headDesign", false) {
            host::notify(
                NotificationLevel::Warning,
                "koroFileHeader",
                "Header illustrations (headDesign) are not supported in the OpenIDEA version yet. \
                 Inserting a standard header comment instead.",
            );
        }
    }

    fn cmd_insert_fileheader(&mut self, ctx: &Invocation, arg: Option<&str>) -> Result<(), Error> {
        let config = Config::load();
        let window_project = ctx.project();

        let mut selected = ctx.selected_paths();
        if selected.is_empty() {
            if let Some(arg) = arg.filter(|path| is_absolute_path(path)) {
                selected.push(arg.to_owned());
            }
        }

        if !selected.is_empty() {
            self.warn_head_design(&config);
            let mut paths: Vec<String> = Vec::new();
            for raw in &selected {
                let path = resolve_event_path(raw, ctx);
                if !paths.iter().any(|existing| paths_equal(existing, &path)) {
                    paths.push(path);
                }
            }

            let mut file_count = 0usize;
            for path in paths {
                let fallback_project = if window_project.is_none() {
                    host::project_of(&path)
                } else {
                    None
                };
                let project = window_project.as_ref().or(fallback_project.as_ref());
                let is_directory = project
                    .and_then(|p| p.stat(&path).ok())
                    .is_some_and(|stat| stat.kind == FileKind::Directory);
                if is_directory {
                    continue;
                }
                file_count += 1;
                if let Err(error) =
                    self.insert_header_for_file(&path, &config, project, None, ctx, false)
                {
                    report_error(&config, "fileHeader: headerAnnotation", &error.to_string());
                }
            }
            if file_count == 0 {
                host::notify(
                    NotificationLevel::Info,
                    "koroFileHeader",
                    "Select one or more files to insert the file header comment.",
                );
            }
            return Ok(());
        }

        let Some(editor) = ctx.editor() else {
            return no_editor_notice();
        };
        self.warn_head_design(&config);
        self.insert_header_for_file(
            &editor.path(),
            &config,
            window_project.as_ref(),
            None,
            ctx,
            false,
        )
    }

    fn cmd_insert_function_comment(&mut self, ctx: &Invocation) -> Result<(), Error> {
        let Some(editor) = ctx.editor() else {
            return no_editor_notice();
        };
        let config = Config::load();
        let path = editor.path();
        let window_project = ctx.project();
        let project = window_project.or_else(|| host::project_of(&path));
        let root = project.as_ref().and_then(|p| p.root().ok());
        let language_id = effective_language_id(&editor.language(), &path);
        let modified = file_modified(project.as_ref(), &path);
        let git = self.git_info(project.as_ref(), &config, false);
        let logic_ctx = LogicCtx {
            config: &config,
            fs_path: &path,
            language_id: &language_id,
            project_root: root.as_deref(),
            now_unix: datetime::now_unix(),
            file_modified: modified,
            git: &git,
        };

        let doc = editor.document()?;
        let lines = split_lines(&doc.text);
        let selections = editor.selections().unwrap_or_default();
        let annotation = build_function_annotation(&lines, &selections, &logic_ctx);
        let insert_line = clamp_insert_line(annotation.line as i64, lines.len());
        let edit = TextEdit {
            range: line_insert_range(insert_line),
            text: annotation.font_tpl.clone(),
        };
        editor.apply_edits(doc.version, std::slice::from_ref(&edit))?;

        let new_text =
            apply_edits_to_text(&doc.text, std::slice::from_ref(&edit)).unwrap_or_default();
        let new_lines = split_lines(&new_text);
        if let Some(target) = move_cursor_function_target(
            &new_lines,
            &annotation.font_tpl,
            insert_line as usize,
            &config,
            &path,
            &language_id,
        ) {
            if let Some(line_text) = new_lines.get(target) {
                let cursor = cursor_at_line_end(target as u32, line_text);
                let _ = editor.set_selections(&[cursor]);
                let _ = editor.reveal(cursor);
            }
        }
        Ok(())
    }

    fn cmd_cursor_to_next_line_end(&self, ctx: &Invocation) -> Result<(), Error> {
        let Some(editor) = ctx.editor() else {
            return no_editor_notice();
        };
        let doc = editor.document()?;
        let lines = split_lines(&doc.text);
        let selections = editor.selections().unwrap_or_default();
        let active_line = selections
            .first()
            .map(|range| range.start.line)
            .unwrap_or(0) as usize;
        let next_line = active_line
            .saturating_add(1)
            .min(lines.len().saturating_sub(1));
        let line_text = lines.get(next_line).map(String::as_str).unwrap_or("");
        let cursor = cursor_at_line_end(next_line as u32, line_text);
        editor.set_selections(&[cursor])?;
        let _ = editor.reveal(cursor);
        Ok(())
    }

    // ---- save event flow ----

    fn handle_file_saved(&mut self, path: &str, ctx: &Invocation) {
        if self.take_suppressed(path) {
            return;
        }
        let config = Config::load();
        let now_ms = datetime::now_millis();
        let gap_ms = config.get_int("throttleTime", 60_000).max(0);
        let last_time = self.touch_throttle(path);
        if !throttle_allows(last_time, now_ms, gap_ms) {
            return;
        }
        self.set_throttle_time(path, now_ms);
        if let Err(error) = self.run_save_flow(path, &config, ctx) {
            report_error(&config, "fileHeader: documentSaveFn", &error.to_string());
        }
    }

    fn run_save_flow(
        &mut self,
        path: &str,
        config: &Config,
        ctx: &Invocation,
    ) -> Result<(), Error> {
        let editor = ctx.editor();
        let editor_matches = editor
            .as_ref()
            .is_some_and(|e| paths_equal(&e.path(), path));
        let project = ctx.project().or_else(|| host::project_of(path));
        let root = project.as_ref().and_then(|p| p.root().ok());
        let language_id = if editor_matches {
            effective_language_id(&editor.as_ref().expect("checked above").language(), path)
        } else {
            effective_language_id(&reported_language_for(path), path)
        };
        let modified = file_modified(project.as_ref(), path);
        let git = self.git_info(project.as_ref(), config, true);
        let logic_ctx = LogicCtx {
            config,
            fs_path: path,
            language_id: &language_id,
            project_root: root.as_deref(),
            now_unix: datetime::now_unix(),
            file_modified: modified,
            git: &git,
        };

        let target = if editor_matches {
            DocTarget::Editor(editor.as_ref().expect("checked above"))
        } else if let Some(project) = project.as_ref() {
            DocTarget::Project(project, path)
        } else {
            return Err(Error::NotFound(format!(
                "{path} is not open in an editor and has no project"
            )));
        };

        let doc = target.document()?;
        let lines = split_lines(&doc.text);
        let scan = save_replace_time(&lines, &logic_ctx);

        let mut replacements = Vec::new();
        let mut plugin_edits = Vec::new();
        for replacement in &scan.replacements {
            if let Some(line) = lines.get(replacement.line) {
                if line != &replacement.text {
                    plugin_edits.push(PluginLineEdit {
                        old: line.clone(),
                        new: replacement.text.clone(),
                    });
                    replacements.push(TextEdit {
                        range: line_replace_range(replacement.line as u32, line),
                        text: replacement.text.clone(),
                    });
                }
            }
        }
        if !replacements.is_empty() {
            target.apply(doc.version, &replacements)?;
            self.try_save_file(path, "The header fields were updated.");
        }

        if !scan.has_annotation {
            let file_end = file_end_match(&language_id, path, config);
            if should_auto_add(
                config,
                path,
                root.as_deref(),
                &file_end,
                scan.has_annotation,
                lines.len(),
                &self.auto_add_files,
            ) {
                self.record_auto_add(path);
                if let Some(annotation) = header_annotation(&logic_ctx, false) {
                    let current = target.document()?;
                    let current_lines = split_lines(&current.text);
                    let line = clamp_insert_line(annotation.line, current_lines.len());
                    let edit = TextEdit {
                        range: line_insert_range(line),
                        text: annotation.text,
                    };
                    match target.apply(current.version, std::slice::from_ref(&edit)) {
                        Ok(_) => self.try_save_file(path, "A file header comment was added."),
                        Err(error) => {
                            report_error(config, "fileHeader: headerAnnotation", &error.to_string())
                        }
                    }
                }
            }
        }

        if config.get_bool("CheckFileChange", false) && !plugin_edits.is_empty() {
            self.run_repeal_change(
                path,
                config,
                project.as_ref(),
                root.as_deref(),
                &plugin_edits,
            );
        }
        Ok(())
    }

    fn run_repeal_change(
        &self,
        path: &str,
        config: &Config,
        project: Option<&Project>,
        root: Option<&str>,
        plugin_edits: &[PluginLineEdit],
    ) {
        let Some(project) = project else { return };
        let Some(root) = root else { return };
        if !project.exists(".git").unwrap_or(false) {
            return;
        }

        let diff_args = vec![
            "--literal-pathspecs".to_owned(),
            "diff".to_owned(),
            "--".to_owned(),
            path.to_owned(),
        ];
        let diff_cmd = format!("cd {root} && git --literal-pathspecs diff -- {path}");
        let diff = match project.run_process("git", &diff_args, None) {
            Ok(output) if output.status == Some(0) => output.stdout,
            _ => {
                report_error(config, "fileHeader: RepealChange", &diff_cmd);
                return;
            }
        };

        if diff_only_contains_plugin_edits(&diff, plugin_edits) {
            let checkout_args = vec![
                "--literal-pathspecs".to_owned(),
                "checkout".to_owned(),
                "--".to_owned(),
                path.to_owned(),
            ];
            let checkout_cmd = format!("cd {root} && git --literal-pathspecs checkout -- {path}");
            match project.run_process("git", &checkout_args, None) {
                Ok(output) if output.status == Some(0) => {
                    host::log(LogLevel::Info, "koroFileHeader: file restored");
                }
                _ => report_error(config, "fileHeader: RepealChange", &checkout_cmd),
            }
        }
    }

    // ---- files created flow ----

    fn handle_files_changed(&mut self, changed: &FilesChanged, ctx: &Invocation, config: &Config) {
        if !config.get_bool("createHeader", false) || changed.created.is_empty() {
            return;
        }
        let window_project = ctx.project();
        let window_root = window_project.as_ref().and_then(|p| p.root().ok());
        let base_root = changed.project.clone().or(window_root);
        for raw in &changed.created {
            let abs = match &base_root {
                Some(root) if !is_absolute_path(raw) => join_root(root, raw),
                _ => raw.clone(),
            };
            if !auth_list(&abs, config) {
                continue;
            }
            if let Err(error) = self.create_header_for_file(
                &abs,
                config,
                window_project.as_ref(),
                changed.project.as_deref(),
                ctx,
            ) {
                report_error(
                    config,
                    "fileHeader: 自动添加注释",
                    &format!("{abs}: {error}"),
                );
            }
        }
    }

    fn create_header_for_file(
        &mut self,
        abs: &str,
        config: &Config,
        window_project: Option<&Project>,
        changed_project: Option<&str>,
        ctx: &Invocation,
    ) -> Result<(), Error> {
        self.insert_header_for_file(abs, config, window_project, changed_project, ctx, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_header_for_file(
        &mut self,
        abs: &str,
        config: &Config,
        window_project: Option<&Project>,
        changed_project: Option<&str>,
        ctx: &Invocation,
        create: bool,
    ) -> Result<(), Error> {
        let fallback_project = if window_project.is_none() {
            host::project_of(abs)
        } else {
            None
        };
        let project = window_project.or(fallback_project.as_ref());
        let root = project
            .and_then(|p| p.root().ok())
            .or_else(|| changed_project.map(str::to_owned));

        let editor_handle = ctx.editor().filter(|e| paths_equal(&e.path(), abs));

        let language_id = if let Some(editor) = editor_handle.as_ref() {
            effective_language_id(&editor.language(), abs)
        } else {
            effective_language_id(&reported_language_for(abs), abs)
        };
        let modified = file_modified(project, abs);
        let git = self.git_info(project, config, true);
        let logic_ctx = LogicCtx {
            config,
            fs_path: abs,
            language_id: &language_id,
            project_root: root.as_deref(),
            now_unix: datetime::now_unix(),
            file_modified: modified,
            git: &git,
        };

        if let Some(editor) = editor_handle {
            let target = DocTarget::Editor(&editor);
            let doc = target.document()?;
            let lines = split_lines(&doc.text);
            let Some(annotation) = header_annotation(&logic_ctx, create) else {
                return Ok(());
            };
            let line = clamp_insert_line(annotation.line, lines.len());
            let edit = TextEdit {
                range: line_insert_range(line),
                text: annotation.text.clone(),
            };
            target.apply(doc.version, std::slice::from_ref(&edit))?;
            if !create {
                let new_text =
                    apply_edits_to_text(&doc.text, std::slice::from_ref(&edit)).unwrap_or_default();
                let new_lines = split_lines(&new_text);
                if let Some(target_line) = move_cursor_header_target(
                    &new_lines,
                    &annotation.text,
                    config,
                    abs,
                    &language_id,
                ) {
                    if let Some(line_text) = new_lines.get(target_line) {
                        let cursor = cursor_at_line_end(target_line as u32, line_text);
                        let _ = editor.set_selections(&[cursor]);
                        let _ = editor.reveal(cursor);
                    }
                }
            }
            let reason = if create {
                "A file header comment was added to the new file."
            } else {
                "The file header comment was inserted."
            };
            self.try_save_file(abs, reason);
            return Ok(());
        }

        let Some(project) = project else {
            return Err(Error::NotFound(format!(
                "{abs} is not open in an editor and has no project"
            )));
        };
        let text = project.read_file(abs)?;
        let lines = split_lines(&text);
        let Some(annotation) = header_annotation(&logic_ctx, create) else {
            return Ok(());
        };
        let line = clamp_insert_line(annotation.line, lines.len());
        let edit = TextEdit {
            range: line_insert_range(line),
            text: annotation.text,
        };
        let Some(new_text) = apply_edits_to_text(&text, std::slice::from_ref(&edit)) else {
            return Err(Error::Invalid(format!(
                "{abs}: could not apply header annotation"
            )));
        };
        project.write_file(abs, &new_text)?;
        Ok(())
    }
}

impl Plugin for KoroPlugin {
    fn activate(&mut self, ctx: &Context) -> Result<(), Error> {
        self.capabilities = ctx.capabilities.clone();
        let config = Config::load();
        for kind in [EventKind::FileSaved, EventKind::FilesChanged] {
            if let Err(error) = host::subscribe(kind) {
                let message = format!("subscribe {kind:?}: {error}");
                host::log(LogLevel::Warn, &format!("koroFileHeader: {message}"));
                report_error(&config, "fileHeader: activate context", &message);
            }
        }
        self.restore_state();
        Ok(())
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        match id {
            "zjx.korofileheader.open-settings" => {
                host::open_settings(None)?;
                Ok(None)
            }
            "zjx.korofileheader.open-permissions" => {
                host::open_permissions()?;
                Ok(None)
            }
            "zjx.korofileheader.insert-fileheader" => {
                let config = Config::load();
                if let Err(error) = self.cmd_insert_fileheader(ctx, arg) {
                    report_error(&config, "fileHeader: headerAnnotation", &error.to_string());
                }
                Ok(None)
            }
            "zjx.korofileheader.insert-function-comment" => {
                let config = Config::load();
                if let Err(error) = self.cmd_insert_function_comment(ctx) {
                    report_error(
                        &config,
                        "fileHeader: functionAnnotation",
                        &error.to_string(),
                    );
                }
                Ok(None)
            }
            "zjx.korofileheader.cursor-to-next-line-end" => {
                let config = Config::load();
                if let Err(error) = self.cmd_cursor_to_next_line_end(ctx) {
                    report_error(
                        &config,
                        "fileHeader: cursorToNextLineEnd",
                        &error.to_string(),
                    );
                }
                Ok(None)
            }
            other => Err(Error::NotFound(format!("command {other}"))),
        }
    }

    fn handle_events(&mut self, events: &[Event], ctx: &Invocation) {
        for event in events {
            match event {
                Event::FileSaved(raw_path) => {
                    let path = resolve_event_path(raw_path, ctx);
                    self.handle_file_saved(&path, ctx);
                }
                Event::FilesChanged(changed) => {
                    let config = Config::load();
                    self.handle_files_changed(changed, ctx, &config);
                }
                _ => {}
            }
        }
    }
}
