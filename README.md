# koroFileHeader for OpenIDEA

An OpenIDEA plugin port of the [koroFileHeader](https://github.com/OBKoro1/koro1FileHeader) VS Code extension. It is a standalone Rust/WASM component (`wasm32-wasip2`) under `openidea/`; the original VS Code extension in the repository root is left unchanged.

## Version 1 scope

Included:

- **File header comments** (`zjx.korofileheader.insert-fileheader`): inserts the built-in header or a custom template using the original language/symbol rules, special options, spacing, file-path modes, before/after annotations, and `headInsertLine`.
- **Function comments** (`zjx.korofileheader.insert-function-comment`): renders the cursor comment template and extracts parameters for the JavaScript/TypeScript, Java, Python, Go, C, C++, Rust, PHP, and Solidity families.
- **Save updates**: when a file is saved, refreshes `LastEditors`, `LastEditTime`, and `FilePath` in an existing header, honours `throttleTime`, and adds a header automatically to eligible files.
- **New-file headers** (`createHeader`): inserts a header when the IDE reports a newly created file, subject to the auto-add whitelist/blacklist.
- **Cursor helper** (`zjx.korofileheader.cursor-to-next-line-end`) and settings/permission shortcuts.
- **Common settings pages** (Chinese UI): 常规 (`general`), 头部注释模板 (`header`), 函数注释 (`function`), and 语言与符号 (`languages`).

Deferred in version 1:

- Code-design header illustrations (`headDesign` / `headDesignName`). If `headDesign` is enabled, the plugin shows a warning and inserts the standard text header instead.
- The 16 emoji/pattern commands from the original extension.

## Commands and keymaps

| Command | Default shortcut | Notes |
| --- | --- | --- |
| `zjx.korofileheader.insert-fileheader` | `Ctrl+Meta+I` | Inserts a header and saves the document. |
| `zjx.korofileheader.insert-function-comment` | `Ctrl+Meta+T` | Inserts a function comment; does not auto-save (same as the original). |
| `zjx.korofileheader.cursor-to-next-line-end` | `Alt+Y` (`Meta+Y` on macOS) | Moves the cursor to the end of the next line. |
| `zjx.korofileheader.open-settings` | — | Opens the plugin settings. |
| `zjx.korofileheader.open-permissions` | — | Opens the plugin permissions page. |

## Building and testing

Prerequisites: Rust with the `wasm32-wasip2` target and the `openidea-plugin` CLI (SDK tag `v0.1.63` is used by `Cargo.toml`).

From the repository root:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo test --manifest-path openidea/Cargo.toml
openidea-plugin build openidea
openidea-plugin check openidea
```

`openidea-plugin build` writes `openidea/dist/plugin.wasm` (ignored by git). To load the built plugin into a local OpenIDEA installation, run `openidea-plugin link openidea` from the repository root.

The test suite has two parts:

- `openidea/tests/pure.rs`: pure template, language, parameter-parsing, path, save-scan, diff, and cursor logic (no host required).
- `openidea/tests/plugin.rs`: mock-host integration tests covering activation/state restore, commands, save and new-file flows, optional permission fallbacks, git-backed updates, and `CheckFileChange`.

## Settings

Settings are under the `koroFileHeader.` prefix and are declared in four pages under `settings/`. The settings UI titles and descriptions are in Chinese. Every setting is optional; missing, wrong-typed, or malformed values fall back to the defaults below. Original `configObj` options are also accepted.

### General (`settings/general.json`)

| Key (`koroFileHeader.…`) | Default | Purpose |
| --- | --- | --- |
| `autoAdd` | `true` | Add headers automatically on save. |
| `autoAddLine` | `100` | Skip auto-add when the file has more lines than this. |
| `autoAlready` | `true` | Only auto-add when a language mapping matches. |
| `createHeader` | `false` | Add headers when files are created. |
| `prohibitAutoAdd` | `["json"]` | Extensions excluded from auto-add. |
| `supportAutoLanguage` | `[]` | If non-empty, extensions allowed for auto-add. |
| `folderBlacklist` | `["node_modules", "…"]` | Folder/file names excluded from auto-add. |
| `prohibitItemAutoAdd` | `["…"]` | Project folder names excluded from auto-add. |
| `moveCursor` | `true` | Move the cursor to the Description line after insertion. |
| `checkFileChange` | `false` | Revert a saved file when only header fields changed. |
| `throttleTime` | `60000` | Minimum milliseconds between save-flow runs per file. |
| `showErrorMessage` | `false` | Show notifications for errors. |
| `writeLog` | `false` | Write diagnostics to the `koroFileHeader` output channel. |
| `timezoneOffsetMinutes` | `480` | UTC offset used for date formatting; the default is Beijing time (UTC+8). |

### Header Template (`settings/header.json`)

| Key (`koroFileHeader.…`) | Default | Purpose |
| --- | --- | --- |
| `createFileTime` | `true` | Use the file timestamp for `Date` instead of the current time. |
| `dateFormat` | `YYYY-MM-DD HH:mm:ss` | Moment-style date format. |
| `wideSame` | `false` | Pad header field keys with spaces. |
| `wideNum` | `13` | Header field key width. |
| `filePathColon` | `路径分隔符替换` | Replacement for path separators in `FilePath`; the default disables replacement. |
| `headerFields` | `[]` | Ordered `{key, value}` rows for the header template; empty uses the built-in template (git user name only for `Author`/`LastEditors`). |
| `headerTemplateJson` | `""` | JSON object merged over `headerFields` (preserves key order). |
| `advancedConfigJson` | `""` | JSON object of original `configObj` options, deep-merged last. |

The built-in template fills `Author` and `LastEditors` with the git user name only (`git config user.name`), without an email address. Template values still support the original placeholders: `git config user.name && git config user.email`, `git config user.name`, `git config user.email`, `${git_name}`, `${git_email}`, `${git_name_email}`, and `${now_year}` for custom templates. `Date`, `LastEditTime`, and `FilePath` are filled automatically. A custom template refreshes `FilePath` on save only when it declares a `FilePath` field; the built-in template always refreshes it.

### Function Comment (`settings/function.json`)

| Key (`koroFileHeader.…`) | Default | Purpose |
| --- | --- | --- |
| `openFunctionParamsCheck` | `true` | Parse function parameters on the current line. |
| `functionWideNum` | `0` | Pad function comment key width (`0` disables padding). |
| `functionParamAddStr` | `""` | Text appended after each extracted parameter line. |
| `noMatchParams` | `no show param` | Controls `param`/`return` output when nothing matches (`show param`, `no show param`, `no show param and return`). |
| `typeParamOrder` | `type param` | Order of type and parameter name (`type param`, `param type`, `param`). |
| `functionTypeSymbol` | `*` | Type used when none is extracted. |
| `functionParamsShape` | `normal` | Type brackets (`normal`, `no bracket`, `no type`). |
| `functionFields` | `[]` | Ordered `{key, value}` rows for the function comment; keys starting with `param`/`return` receive extracted values. |
| `functionTemplateJson` | `""` | JSON object merged over `functionFields`. |

### Languages & Symbols (`settings/languages.json`)

| Key (`koroFileHeader.…`) | Default | Purpose |
| --- | --- | --- |
| `annotationStrUse` | `false` | Use the fallback comment symbols for unmapped languages. |
| `annotationStrHead` / `annotationStrMiddle` / `annotationStrEnd` | `/*`, ` * @`, ` */` | Fallback header comment symbols. |
| `customLanguages` | `[]` | Rows of `{name, head, middle, end, functionHead, functionMiddle, functionEnd, functionParams}` matched by language id or suffix. |
| `customLanguagesJson` | `""` | JSON object in the original `configObj.language` format, merged over `customLanguages`. |

Custom language symbols follow the original conventions: `middle` is written before each `key: value` line (for example ` * @` produces ` * @Author: …`). The built-in `languagetest` entry is retained.

## Permissions and fallbacks

Required capabilities: `editor.read`, `editor.write`, `events`, `storage`, `project.read`.

Optional capabilities:

- **`ide.commands`** — used to invoke `file.save` after header insertion, header field updates, and new-file auto-add. If it is not granted, or `file.save` fails, the edit stays in the editor and a warning notification asks you to save manually (`Save the file manually`). The plugin does not loop on its own save event: it records a one-shot suppression entry before calling `file.save`, consumes it on the resulting `FileSaved` event, and removes it if the command fails.
- **`process:git`** — used for `git config --get user.name` / `user.email` and, when `checkFileChange` is enabled, `git diff` / `git checkout --`. Without the capability (or when git fails), header templates fall back to the original error placeholder text and `CheckFileChange` reports the failing command through the diagnostics settings instead of restoring the file. `CheckFileChange` also requires the file to be in a project containing `.git`.

## Platform notes

- **Timezone**: WASI exposes no local timezone database, so timestamps are formatted in UTC plus `koroFileHeader.timezoneOffsetMinutes`. The default is `480` (UTC+8, Beijing time); set it to `0` for UTC or another offset as needed.
- **`createFileTime`**: OpenIDEA exposes a file's modified timestamp but not a creation timestamp. `Date` uses that timestamp when available and falls back to the current time when it is unavailable or yields a 1970 date.
- **`checkFileChange`**: only handles the original single-hunk, header-field-only case; diffs with other changes or multiple hunks are left untouched.
- **Logging**: errors are written to the `koroFileHeader` output channel when `writeLog` is enabled and shown as notifications when `showErrorMessage` is enabled, matching the original diagnostics switches.

## Project layout

```
openidea/
  plugin.toml              manifest: commands, keymaps, settings pages, capabilities
  Cargo.toml               standalone crate depending on openidea-plugin v0.1.63
  settings/*.json          settings schema for the four pages
  src/
    plugin.rs              host integration: commands, events, editor/project access, storage, git, file.save
    config.rs              platform-neutral config from host setting keys + defaults/JSON merge
    logic.rs               header/function rendering, save scanning, auto-add, diff check, cursor helpers
    language.rs            language matching, symbols, per-language settings, file path rules
    params.rs              function parameter extractors
    render.rs              comment template rendering and field helpers
    textutil.rs            UTF-16/text/path/edit utilities
    datetime.rs            timestamp formatting without a local timezone database
  tests/pure.rs            pure logic unit tests
  tests/plugin.rs          mock-host integration tests
```

Host access is isolated in `src/plugin.rs`; the other modules take configuration and runtime context explicitly, which keeps the behavior testable without a running IDE.
