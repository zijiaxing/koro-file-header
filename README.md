# koroFileHeader（OpenIDEA 插件）

这是 [koroFileHeader](https://github.com/OBKoro1/koro1FileHeader) VS Code 扩展的 OpenIDEA 插件移植版，采用独立的 Rust/WASM 组件（`wasm32-wasip2`）实现。

## 第一版范围

已包含：

- **文件头部注释**（`zjx.korofileheader.insert-fileheader`）：按照原版的注释符号、语言、特殊字段、对齐、文件路径模式、前后追加内容以及 `headInsertLine` 规则，插入内置模板或自定义模板的头部注释。该命令同时出现在编辑器、编辑器标签页和项目文件列表的右键菜单中；从项目文件列表执行时会直接处理选中的文件，不会在编辑器中打开它们。
- **函数注释**（`zjx.korofileheader.insert-function-comment`）：根据光标处模板生成函数注释，并支持 JavaScript/TypeScript、Java、Python、Go、C、C++、Rust、PHP 和 Solidity 系列的参数提取。
- **保存时更新**：保存文件时刷新已有头部注释中的 `LastEditors`、`LastEditTime` 和 `FilePath`，遵循 `throttleTime` 节流设置，并为符合条件的文件自动添加头部注释。
- **新建文件头部注释**（`createHeader`）：IDE 报告新建文件时，根据自动添加的白名单/黑名单决定是否插入头部注释；文件未在编辑器中打开时直接写入项目文件，不会在编辑器中打开该文件。
- **光标辅助命令**（`zjx.korofileheader.cursor-to-next-line-end`）以及设置/权限快捷命令。
- **常用设置页**（中文界面）：常规（`general`）、头部注释模板（`header`）、函数注释（`function`）和语言与符号（`languages`）。

第一版暂未包含：

- 代码注释插画（`headDesign` / `headDesignName`）。如果启用了 `headDesign`，插件会显示警告并改为插入标准文本头部注释。
- 原版扩展中的 16 个表情/图案命令。

## 命令与快捷键

| 命令 | Windows / Linux 菜单显示快捷键 | macOS 菜单显示快捷键 | 说明 |
| --- | --- | --- | --- |
| `zjx.korofileheader.insert-fileheader` | `Ctrl+Meta+I`（Meta 即 Win 键） | `⌃⌘I`（即 Ctrl+Meta+I） | 插入头部注释并保存文档；也可在编辑器、编辑器标签页和项目文件列表的右键菜单中执行，右键菜单会显示当前系统对应的快捷键。 |
| `zjx.korofileheader.insert-function-comment` | `Ctrl+Meta+T`（Meta 即 Win 键） | `⌃⌘T`（即 Ctrl+Meta+T） | 插入函数注释；不会自动保存（与原版一致）。 |
| `zjx.korofileheader.cursor-to-next-line-end` | `Alt+Y` | `⌘Y`（即 Meta+Y） | 将光标移动到下一行末尾。 |
| `zjx.korofileheader.open-settings` | — | — | 打开插件设置。 |
| `zjx.korofileheader.open-permissions` | — | — | 打开插件权限页面。 |

右键菜单中的快捷键由 OpenIDEA 根据命令当前的主按键映射自动显示：Windows/Linux 原样显示修饰键名称，macOS 使用符号（`⌃` 为 Ctrl、`⌘` 为 Meta）。OpenIDEA 的按键语法只支持 `Ctrl`、`Alt`、`Shift`、`Meta`，不支持 `Win` 修饰键；在 Windows 上 `Meta` 对应的物理按键就是 Win 键，因此菜单中显示为 `Ctrl+Meta+I`。默认键位若与当前键位方案冲突会被 OpenIDEA 丢弃，此时可在键位设置中手动重新绑定。

## 构建与测试

前置条件：已安装 Rust（包含 `wasm32-wasip2` 目标）以及 `openidea-plugin` CLI（`Cargo.toml` 使用 SDK 标签 `v0.1.63`）。

在仓库根目录执行：

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo test
openidea-plugin build .
openidea-plugin check .
```

`openidea-plugin build` 会生成 `dist/plugin.wasm`（已被 git 忽略）。如果要在本地 OpenIDEA 中加载构建好的插件，可在仓库根目录运行 `openidea-plugin link .`。

测试套件分为两部分：

- `tests/pure.rs`：纯逻辑测试，覆盖模板、语言、参数解析、路径、保存扫描、差异判断和光标逻辑（无需宿主环境）。
- `tests/plugin.rs`：基于模拟宿主的集成测试，覆盖激活与状态恢复、命令、保存和新建文件流程、可选权限降级、基于 git 的更新以及 `CheckFileChange`。

## 设置

设置项统一使用 `koroFileHeader.` 前缀，并在 `settings/` 下分为四个页面声明。设置界面的标题和说明均为中文。所有设置项都是可选的；缺失、类型错误或格式错误的值会回退到下方默认值。同时也支持原版的 `configObj` 配置项。

### 常规（`settings/general.json`）

| 配置项（`koroFileHeader.…`） | 默认值 | 用途 |
| --- | --- | --- |
| `autoAdd` | `true` | 保存时自动添加头部注释。 |
| `autoAddLine` | `100` | 文件行数超过此值时跳过自动添加。 |
| `autoAlready` | `true` | 仅在匹配到语言映射时自动添加。 |
| `createHeader` | `false` | 新建文件时添加头部注释。 |
| `prohibitAutoAdd` | `["json"]` | 不自动添加头部注释的文件后缀。 |
| `supportAutoLanguage` | `[]` | 不为空时，只有这些后缀允许自动添加。 |
| `folderBlacklist` | `["node_modules", "…"]` | 不自动添加头部注释的文件夹/文件名。 |
| `prohibitItemAutoAdd` | `["…"]` | 不自动添加头部注释的项目文件夹名称。 |
| `moveCursor` | `true` | 插入后将光标移动到 Description 行。 |
| `checkFileChange` | `false` | 仅头部字段发生变化时还原已保存文件。 |
| `throttleTime` | `60000` | 同一文件两次保存流程运行之间的最小间隔（毫秒）。 |
| `showErrorMessage` | `false` | 出错时显示通知。 |
| `writeLog` | `false` | 将诊断信息写入 `koroFileHeader` 输出面板。 |
| `timezoneOffsetMinutes` | `480` | 日期格式化使用的 UTC 偏移；默认东八区北京时间（UTC+8）。 |

### 头部注释模板（`settings/header.json`）

| 配置项（`koroFileHeader.…`） | 默认值 | 用途 |
| --- | --- | --- |
| `createFileTime` | `true` | 使用文件时间戳而不是当前时间填写 `Date`。 |
| `dateFormat` | `YYYY-MM-DD HH:mm:ss` | Moment 风格的日期格式。 |
| `wideSame` | `false` | 使用空格对齐头部字段名。 |
| `wideNum` | `13` | 头部字段名宽度。 |
| `filePathColon` | `路径分隔符替换` | 替换 `FilePath` 中的路径分隔符；使用默认值时不替换。 |
| `headerFields` | `[]` | 按顺序排列的 `{key, value}` 头部模板字段；留空时使用内置模板（`Author`/`LastEditors` 只使用 git 用户名）。 |
| `headerTemplateJson` | `""` | 合并并覆盖 `headerFields` 的 JSON 对象（保留键顺序）。 |
| `advancedConfigJson` | `""` | 原版 `configObj` 配置项组成的 JSON 对象，最后进行深度合并。 |

内置模板只使用 git 用户名（`git config user.name`）填写 `Author` 和 `LastEditors`，不包含邮箱地址。自定义模板的值仍支持原版占位符：`git config user.name && git config user.email`、`git config user.name`、`git config user.email`、`${git_name}`、`${git_email}`、`${git_name_email}` 以及 `${now_year}`。`Date`、`LastEditTime` 和 `FilePath` 会自动填充。自定义模板在保存时仅当声明了 `FilePath` 字段才会刷新它；内置模板始终会刷新。

### 函数注释（`settings/function.json`）

| 配置项（`koroFileHeader.…`） | 默认值 | 用途 |
| --- | --- | --- |
| `openFunctionParamsCheck` | `true` | 解析当前行的函数参数。 |
| `functionWideNum` | `0` | 函数注释字段名对齐宽度（`0` 表示不补空格）。 |
| `functionParamAddStr` | `""` | 附加在每个提取出的参数行之后的文本。 |
| `noMatchParams` | `no show param` | 未匹配到参数时控制 `param`/`return` 的输出（可选 `show param`、`no show param`、`no show param and return`）。 |
| `typeParamOrder` | `type param` | 类型与参数名的排列顺序（可选 `type param`、`param type`、`param`）。 |
| `functionTypeSymbol` | `*` | 未提取到类型时使用的默认类型。 |
| `functionParamsShape` | `normal` | 类型括号形式（可选 `normal`、`no bracket`、`no type`）。 |
| `functionFields` | `[]` | 按顺序排列的 `{key, value}` 函数注释字段；以 `param`/`return` 开头的键会接收提取出的值。 |
| `functionTemplateJson` | `""` | 合并并覆盖 `functionFields` 的 JSON 对象。 |

### 语言与符号（`settings/languages.json`）

| 配置项（`koroFileHeader.…`） | 默认值 | 用途 |
| --- | --- | --- |
| `annotationStrUse` | `false` | 对未映射语言使用默认注释符号。 |
| `annotationStrHead` / `annotationStrMiddle` / `annotationStrEnd` | `/*`、` * @`、` */` | 默认头部注释符号。 |
| `customLanguages` | `[]` | 按语言 ID 或后缀匹配的 `{name, head, middle, end, functionHead, functionMiddle, functionEnd, functionParams}` 行。 |
| `customLanguagesJson` | `""` | 原版 `configObj.language` 格式的 JSON 对象，合并并覆盖 `customLanguages`。 |

自定义语言符号遵循原版约定：`middle` 会写在每个 `key: value` 行之前（例如 ` * @` 会生成 ` * @Author: …`）。内置的 `languagetest` 条目会被保留。

## 权限与降级行为

必需权限：`editor.read`、`editor.write`、`events`、`storage`、`project.read`、`project.write`。

可选权限：

- **`ide.commands`** —— 用于在插入头部注释、更新头部字段和新建文件（该文件已在编辑器中打开）自动添加头部注释后调用 `file.save`。如果未授予该权限或 `file.save` 执行失败，编辑内容会保留在编辑器中，同时显示警告通知提示手动保存（`Save the file manually`）。插件不会因自身触发的保存事件而循环：在调用 `file.save` 前会记录一条一次性抑制标记，收到对应的 `FileSaved` 事件时消费该标记；如果命令执行失败则会移除该标记。文件未在编辑器中打开时，`createHeader` 通过 `project.write` 直接写入磁盘，不需要 `ide.commands`。
- **`process:git`** —— 用于执行 `git config --get user.name` / `user.email`，以及在启用 `checkFileChange` 时执行 `git --literal-pathspecs diff -- <路径>` / `git --literal-pathspecs checkout -- <路径>`（按字面路径匹配，避免文件名中的通配符匹配到其他文件）。缺少该权限（或 git 执行失败）时，头部模板会回退为原版的错误占位文本；`CheckFileChange` 会根据诊断设置报告失败的命令，而不会还原文件。`CheckFileChange` 还要求目标文件位于包含 `.git` 的项目中。

## 平台相关说明

- **时区**：WASI 不提供本地时区数据库，因此时间戳按 UTC 加上 `koroFileHeader.timezoneOffsetMinutes` 进行格式化。默认值为 `480`（UTC+8，北京时间）；如需 UTC 或其他偏移，可将其设置为 `0` 或对应数值。
- **`createFileTime`**：OpenIDEA 提供文件的修改时间戳，但不提供创建时间戳。`Date` 在可用时会使用该时间戳；如果不可用或格式化后得到 1970 年的日期，则回退为当前时间。
- **`checkFileChange`**：只有差异为单个文件、单个 hunk，且增删行与本次保存流程中插件实际写入的头部字段替换完全一致时，才会还原文件；包含其他改动、其他文件、多个 hunk 或非文本变更（如权限/重命名）时保持不变。插件未写入任何内容时不会执行还原。
- **日志**：启用 `writeLog` 时，错误会写入 `koroFileHeader` 输出面板；启用 `showErrorMessage` 时，会以通知形式显示，与原版的诊断开关一致。

## 项目结构

```
plugin.toml              插件清单：命令、快捷键、设置页、权限
Cargo.toml               独立 crate，依赖 openidea-plugin v0.1.63
settings/*.json          四个设置页的配置结构定义
src/
  plugin.rs              宿主集成：命令、事件、编辑器/项目访问、存储、git、file.save
  config.rs              不含平台依赖的配置处理：从宿主设置键读取并合并默认值/JSON
  logic.rs               头部/函数注释渲染、保存扫描、自动添加、差异检查、光标辅助
  language.rs            语言匹配、注释符号、按语言设置、文件路径规则
  params.rs              函数参数提取器
  render.rs              注释模板渲染与字段辅助函数
  textutil.rs            UTF-16/文本/路径/编辑相关工具
  datetime.rs            不依赖本地时区数据库的时间戳格式化
tests/pure.rs            纯逻辑单元测试
tests/plugin.rs          基于模拟宿主的集成测试
```

宿主访问被隔离在 `src/plugin.rs` 中；其他模块显式接收配置与运行时上下文，因此无需启动 IDE 即可测试相关行为。
