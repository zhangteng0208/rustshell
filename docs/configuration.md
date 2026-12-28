# RustShell 配置文件

GPUI 新主线的配置是一份可直接编辑的 TOML 文件，不再使用窗内设置弹窗。编辑器保存后，应用在约 300 ms 内读取并校验变更；无需逐项点按钮或重启。此页描述公开预发布 `v0.1.0-alpha.13`：在 alpha.12 的命令库说明、紧凑卡片、Rust Signal 图标与 alpha.11 的统一圆控基础上，加入文件目录树、当前 shell 工作目录自动跟随与右键用默认程序打开；`v0.1.0-alpha.9` 引入中文热加载 TOML 与双图标标题栏，更早 `v0.1.0-alpha.8` 仍使用旧的弹窗。

## 文件位置与打开方式

- 默认路径：`%APPDATA%\RustShell\config.toml`。
- 启动时若没有 `config.toml`，RustShell 原子创建一份完整的初始文件，包含可用默认值与本机发现的 Profiles。**之后应用不会把手动编辑的运行时配置写回**；做修改的是你的编辑器。
- 从 alpha.8 升级到 alpha.9 时，如果只有旧的 `%APPDATA%\RustShell\settings.json`，首次运行会导入到新的 `config.toml`，旧文件原样保留。已存在的 `config.toml` 始终优先。
- `rustshell-gpui.exe --config PATH` 可指定任意文件。缺失的显式路径也以 TOML 创建；现存旧 JSON 仍可读取，以保持已有脚本兼容。新文件使用 TOML。
- 按 `Ctrl+,` 或点击标题栏的白色三滑杆图标，会用系统记事本打开**当前实际加载的文件**。鼠标停在设置图标上会显示白色原生提示卡，介绍用途与快捷键；旁边的循环刷新图标用于检查更新，默认悬停说明为“检查更新 / 从 GitHub Releases 检查新版本”，状态改变时提示同步说明。你也可以在 VS Code、Neovim 等外部编辑器中修改同一路径。

## 最小示例

下面只列出常用的可配置项。省略的设置有默认值；初始生成的文件会列出全部字段、中文注释与字段说明、默认颜色及本机实际发现的 Profiles。TOML 的根键必须写在第一个表头之前。中文注释只用于新生成的初始文件；已经存在的手编配置不被补注释或重写。

```toml
version = 1
default_profile = "pwsh"
auto_discover_profiles = true

[appearance]
font_family = "Cascadia Mono"
font_size = 16.0
line_height = 1.45
padding = 12.0

[appearance.theme]
name = "my-rustshell"
foreground = "#f0f0fa"
background = "#10141c"
cursor = "#fe7715"
selection = "#334155"
# 普通色 8 项（黑、红、绿、黄、蓝、洋红、青、白），随后 8 项亮色。
palette = [
  "#17171b", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#d7dae0",
  "#5c6370", "#ff7b86", "#b4dc8b", "#f5d38f", "#82c4ff", "#dc96f0", "#7dd6e0", "#ffffff",
]

[terminal]
scrollback = 10000
cursor_style = "block"
cursor_blink = false
copy_on_select = false
right_click_paste = false

[starship]
preset = "spacex"

# 自定义（或覆盖自动发现的）启动项。绝对路径示例；请按本机安装位置调整。
[[profiles]]
id = "pwsh"
name = "PowerShell 7"
program = "C:\\Program Files\\PowerShell\\7\\pwsh.exe"
args = ["-NoLogo"]
cwd = "%USERPROFILE%"

[profiles.env]
RUSTSHELL_DEMO = "1"
```

这是配置示例，不是要整体替换自动生成文件的安装脚本。尤其不要把示例 `program` 路径直接用于未安装在该位置的机器；初始生成文件已经填好了本机发现的可执行路径。

## 字段参考

### 根键

| 键 | 默认值 | 含义 |
| --- | --- | --- |
| `version` | `1` | 配置模式版本。当前仅接受 `1`；未来或不支持的版本会被拒绝。 |
| `default_profile` | 自动选择 | 新窗格默认使用的 Profile `id`；必须存在于最终 Profiles 集合中。 |
| `auto_discover_profiles` | `true` | 合并系统发现的 PowerShell、CMD、WSL 等 Profiles。显式配置的同 `id` 项优先；设为 `false` 可只保留文件内定义的项。 |
| `appearance` | 见下 | 字体、字号、行高、内边距和终端颜色。 |
| `terminal` | 见下 | 回滚缓冲、光标和鼠标复制/粘贴行为。 |
| `starship` | `preset = "off"` | 内置提示符预设选择。 |
| `profiles` | `[]` 加自动发现 | `[[profiles]]` 数组表；每项定义一个 shell 启动方式。 |

### `[appearance]` 与 `[appearance.theme]`

| 键 | 默认值 / 允许值 | 含义 |
| --- | --- | --- |
| `appearance.font_family` | `"Cascadia Mono"` | 非空的已安装终端字体族名称；字形缺失取决于字体与系统回退。 |
| `appearance.font_size` | `15.0`，范围 `6.0..=96.0` | 终端字号。 |
| `appearance.line_height` | `1.34`，范围 `1.0..=3.0` | 以字号为基准的行高倍数。 |
| `appearance.padding` | `10.0`，范围 `0.0..=64.0` | 终端内边距，逻辑像素，按窗口 DPI 缩放。 |
| `appearance.theme.name` | `"rustshell-dark"` | 主题名称标识；颜色取自本表的显式值，切换名称不会自动查找或选择另一套主题。 |
| `appearance.theme.foreground` | `"#f0f0fa"` | 默认前景色。 |
| `appearance.theme.background` | `"#000000"` | 默认背景色。 |
| `appearance.theme.cursor` | `"#f0f0fa"` | 非反显位置的普通光标颜色。 |
| `appearance.theme.selection` | `"#34343c"` | 选区底色。 |
| `appearance.theme.palette` | 16 项颜色数组 | ANSI 0–15 槽位：先 8 个普通色，后 8 个亮色。可只修改其中一项，但数组最终必须有 16 项。 |

`foreground`、`background`、`cursor`、`selection` 和每项 `palette` 接受 `#RRGGBB` 或 `#RGB`。初始文件里的颜色是明确的默认值，会逐项保留；编辑颜色不需要重新编译或打开调色对话框。应用不判断配色审美或保证任意自定义组合的可读对比度。

### `[terminal]`

| 键 | 默认值 | 含义 |
| --- | --- | --- |
| `scrollback` | `10000` | 保留的回滚行数，允许 `0..=1000000`。这是行数上限，不等于固定的内存上限。 |
| `cursor_style` | `"block"` | `block` 方块、`beam` 竖线、`underline` 下划线。 |
| `cursor_blink` | `false` | 是否在活动、有焦点的终端启用光标闪烁。 |
| `copy_on_select` | `false` | 鼠标选择完成后是否立即复制。 |
| `right_click_paste` | `false` | 是否启用右键粘贴；默认关闭。 |

### `[starship]`

| 值 | 显示名称 | 说明 |
| --- | --- | --- |
| `"off"` | 原生 · 原配置 | 不注入 RustShell 托管的 Starship 预设。 |
| `"night"` | Night · 品牌橙 | 内置 RustShell 配色。 |
| `"mono"` | Mono · 冷白 | 内置冷白单色预设。 |
| `"spacex"` | SpaceX · 黑白斜切 | 中性斜切模块，仅 Git 状态背景使用 Logo 橙并以黑字呈现。 |

预设由 Starship 渲染；启动时仍要求可找到 `starship` 与受支持的 PowerShell。RustShell 只写自己管理的预设文件，不修改你的 PowerShell profile 或原有 Starship 配置。Starship 预设切换会更新托管配置，**已经显示出来的旧提示符不会重写**；在受支持的新 PowerShell 窗格中输入或新开窗格才能看到后续提示符。`orbit` 早期本地草稿名仅作为 `spacex` 的兼容别名读入，规范写法是 `spacex`。

### `[[profiles]]`

每个 Profile 是一个数组表；`[profiles.env]` 属于紧邻的前一个 `[[profiles]]`。

| 键 | 约束 | 含义 |
| --- | --- | --- |
| `id` | 非空且唯一 | 内部标识，也是 `--profile`、`default_profile` 使用的值。 |
| `name` | 非空 | 界面显示名称。 |
| `program` | 非空 | 要启动的可执行文件；`%ENV%` 在载入时展开，未知变量保留原文。建议使用绝对路径或可经 PATH 找到的程序名。 |
| `args` | 字符串数组，默认 `[]` | 传给程序的参数，逐项保留，不经过 shell 再解释。 |
| `cwd` | 可选字符串 | 初始工作目录；支持 `%ENV%`，空字符串归一化为未设置。 |
| `env` | 字符串到字符串的表 | 只给该子进程增加的额外环境变量；键不得为空或包含 `=`、NUL，值不得包含 NUL。 |

Profile 只影响**之后新开的窗格**或重启后的进程；正在执行的 shell 的命令行、工作目录、环境变量不会被重写或重启。`--profile` 在一个进程内固定选择；未显式指定时采用当前配置的 `default_profile`（或自动选择的默认项）。环境变量只对 `program` 与 `cwd` 展开 `%NAME%`；`args`、`env` 的值按写入的文字传递。

## 保存、生效与错误恢复

1. **首次启动 / 指定新文件**：创建带注释的初始配置一次，再加载。文件内先写 `auto_discover_profiles = true` 等默认值与本机 Profiles，`--config` 不会去改已公开默认路径里的配置。
2. **有效修改**：外部编辑器保存后，后台 watcher 比较完整字节内容并解析。合法的外观、终端设置立即应用于当前窗口及窗格；例如底色、字号、行高、内边距、选色和回滚缓冲。应用不会回写或格式化你的 TOML。
3. **无效修改**：语法错误、错误类型、非法颜色、重复/空 `id`、不存在的默认 Profile、未知键、未来版本等使整份新快照被拒绝。**上一份完整有效配置继续生效**，标题栏下显示橙色非模态错误条，已运行的终端仍能执行命令。修正并保存有效文件后自动恢复，无需重启。
4. **Profiles 与 Starship**：更新被接受后，Profiles 供后来新开的窗格使用；Starship 切换影响后续提示符。已有 shell 保持原状，重启应用可得到完全一致的新进程环境。
5. **启动时文件已经无效**：报错退出，不初始化终端，也不覆盖该文件。删掉无效文件会走首次创建流程；更稳妥的是先备份或就地修正。运行中删除文件只会报告读取失败，应用仍保留上一份有效配置，不会自动重建。

未知键被严格拒绝，这是为了尽早指出 `font_sise` 一类拼写错误，而非忽略它后让你猜测哪项设置没生效。TOML 允许省略的键使用默认值，但正式使用建议从完整生成的初始文件开始。

## 命令库：与 TOML 分开保存

从公开预发布 `v0.1.0-alpha.11` 起（`alpha.12` 继续沿用），主窗口终端区域右上方常驻「命令库」入口。它与右上角的设置、更新及三个窗控共用 34×34 圆形描边样式：关闭侧栏时显示白色终端提示符 `>_`，展开时改为共享的关闭 `×` 符号；悬停与按下反馈也和窗控一致。设置、更新的滑杆与刷新仍为内嵌单色 SVG，其余符号使用同一居中布局的字形或描边。最小化在左键释放时触发，以便共享的按下态在窗口隐藏前清除。点击命令库入口后右侧展开命令侧栏，同时缩窄终端工作区而不是把终端盖住；再次点击同一按钮或按 `Esc` 可收起。

公开预发布 **`v0.1.0-alpha.12`** 进一步收紧了命令列表：卡片内边距、卡片间距和滚动区内边距均比上版更小；每张卡片上方是等宽字体的命令，下方是较小的说明文字，二者各自最多显示两行，超出部分不在卡片内展开。未填写说明的条目显示「暂无说明」。卡片右侧的垃圾桶图标与添加表单底部的 `+` 都是共享 `chrome_control` 构造的圆形按钮，外框尺寸、描边、默认/悬停/按下颜色与最小化、最大化按钮一致；删除确认时仅垃圾桶图标变为橙色，添加按钮仍使用清晰的加号提示。

侧栏打开时，底部自动聚焦命令输入框。命令与可选说明均为单行：可直接键入（含空格、符号与中文）、`Backspace` 删除末字符、`Ctrl+V` 粘贴单行文本；`Tab` 在命令与说明之间切换，`Enter`（或 `Shift+Enter`，须命令非空）或底部 `+` 保存，`Esc` 取消未提交草稿。聚焦空字段时仍保留橙色光标和暗色占位提示，输入后仅显示已输入内容及光标。点击终端会把焦点还给终端，未提交草稿仍留在输入框。粘贴中的末尾换行会被移除，内部换行或控制字符会被拒绝。

新增命令会去除首尾空白；空命令、重复命令、超过 200 条或单条命令超过 4096 个字符会被拒绝。说明也是可选、去首尾空白、最多 160 个字符的单行可见文本；说明不参与命令去重，也不会发送到 shell 或 PTY。卡片按新增到旧排列，点击卡片正文会把该条命令写入当前活动窗格的命令行，保留可打印文本和空格，不附加回车或换行，也不自动执行。侧栏保持打开；随后物理按下的 `Enter` 或其它终端键走既有 PTY 键路径。若活动终端已结束或写入失败，侧栏显示对应提示，不声称已填入。

每张卡片右侧的垃圾桶按钮需要在**同一张卡片**上再次点击才写盘；第一次点击仅把图标和边框提示切换为橙色确认态，提示条显示「确认删除」，不更改文件或内存中的库。点击别处、输入或选择其它卡片会取消确认；保存失败会恢复内存快照并保留确认态以便重试。

命令库保存在活动配置同目录的 `commands.json`，不写入 `config.toml`，不会重写手编 TOML、注释或格式。使用 `--config D:\isolated\config.toml` 时，命令库位于 `D:\isolated\commands.json`；默认位置随当前配置目录。首次没有该文件时显示空库，首次成功添加才创建文件。`v0.1.0-alpha.12` 写入 UTF-8 JSON 的版本 2，说明可以为空字符串：

```json
{
  "version": 2,
  "next_id": 3,
  "commands": [
    { "id": 1, "command": "Get-Location", "description": "查看当前目录" }
  ]
}
```

版本 1 的旧文件（条目没有 `description` 字段）仍可读取，缺失的说明按空字符串处理；加载本身不改写磁盘，下一次成功保存时升级为版本 2。`v0.1.0-alpha.11` 及更早构建只接受版本 1，回退到旧版前应先备份命令库并去掉版本 2 文件或恢复其版本 1 副本。`id` 在库内唯一且删除后不复用；添加或删除先写同目录临时文件并刷新，再原子替换旧快照。读取失败、JSON 损坏、重复或非法 `id`、多行文本、说明超长、超限集合或其它版本会显示只读错误并保留原文件，重启读取修正后的文件。保存失败、只读文件和损坏快照的单元测试覆盖模型与面板回滚；真实自动回归使用隔离目录，不修改日常 `%APPDATA%\RustShell`。当前版本没有已有条目的命令或说明编辑入口，也没有拖拽排序、分类、参数模板或跨设备同步；输入框不承诺任意鼠标选区或 IME 组合编辑，这些不属于本轮交付。

## 文件目录：当前 shell 的目录树

从 `v0.1.0-alpha.13` 起，终端区域右上方、命令库按钮正下方新增同宽的**文件目录**按钮，沿用共享的 34×34 圆形描边与默认、悬停、按下反馈。点击后右侧展开目录面板：顶部显示「文件目录 / FILE TREE / SHELL CWD」与当前根路径，下方是目录树和滚动条。目录在前、文件在后，子目录按需异步读取，不阻塞终端输入与渲染；点击目录行展开或收起，点击文件不向终端写入任何内容，也不会打开文件。

目录来自**当前活动窗格的真实 shell**，不是启动 RustShell 时的工作目录猜测。面板读取 PTY 的目录报告（`OSC 7` 与受管 PowerShell 7 提示符的 `OSC 9;9`）；受管 PowerShell 7 的集成保留已有用户提示符并追加报告。没有报告的 Windows shell 使用向平台查询的进程当前目录作为回退。切换活动窗格、点击其他窗格或执行会改变目录的窗格操作会收起面板，下次打开读取新的活动窗格。再次点击文件目录按钮或命令库按钮、按 `Esc`、点击面板外区域会收起面板；命令库与文件目录互斥。

面板已打开时，若当前 shell 继续报告目录（例如在受管 PowerShell 7 里输入 `cd apps`），根目录会自动切换到新位置、重建该目录树并保留等价路径（仅大小写/分隔符差异）或同一窗格的展开状态；不需要关掉再点一次。没有目录报告的 shell 在后台无法被可靠地推断目录变化，再次点击文件目录按钮会重新查询当前目录。轮询与刷新都不向 shell 注入命令，也不修改你的 PowerShell profile；缺失或不可读的子目录不会使其他目录失效。

在目录树中**右键普通文件或文件夹**，会在光标所在位置显示菜单：条目图标、名称、「文件」或「文件夹」类型，以及分隔线下的「用默认程序打开」。点击该动作会经 Windows 系统文件关联后台启动对应程序（文件交给其默认打开方式，文件夹交给文件资源管理器），不会把路径作为命令输入终端。鼠标按下动作即消费并关闭浮层；`Esc`、在面板空白处左键或外部点击只关浮层并保留当前目录树与滚动。其他条目类型不提供右键菜单。启动失败会在面板底部显示「打开失败」，已关闭或已换目标的迟到结果不会改动当前界面。此项依赖本机已注册的文件关联，不提供“选择程序”、编辑、重命名、删除、复制路径或键盘导航。

## 当前边界

这是一份带校验与热加载的 RustShell 配置，不是任意脚本，也不是 Ghostty 配置格式的复刻。本版可配置的是既有外观、终端、Starship 预设和 shell Profiles。窗口几何、任意键位重绑、按键表、字体字重/特性、每 Profile 独立主题、脚本事件钩子等尚无配置字段；未知键会被拒绝。旧 `rustshell-desktop` 壳继续使用它的原有配置路径；alpha.8 及更早构建也不包含本改造。

## 验证入口

```powershell
# 真实 release 或调试构建；始终用隔离目录，不碰日常配置
.\scripts\smoke-gpui-config.ps1 `
  -Executable .\target\alpha9-release-target\release\rustshell-gpui.exe `
  -ResultDirectory .\target\alpha9-release-run1
```

公开预发布 `v0.1.0-alpha.13` 的 release 为 **10,979,328 字节**，SHA-256 `5E7BD065FAF98FF39B6A2D81469EE1A7EEC6E6ADAA369A805BEDD0A15C912BE1`，`--version` 输出 `RustShell GPUI 0.1.0-alpha.13`。最终源通过格式检查、全目标 Clippy、隔离 release 构建及 **196 项默认单测、1 项资源压力测试 ignored**。最终 release 的文件目录按钮、右键菜单、默认程序启动与延迟结果过滤见[测试记录 §2.50](testing.md)；目录树、自动跟随和系统关联修复的冻结前候选验收分别见 [§2.48–§2.49](testing.md)，完整发布资产与摘要见 [alpha.13 发布说明](releases/v0.1.0-alpha.13.md)。

历史 `v0.1.0-alpha.12` 的 release 为 **10,755,584 字节**，SHA-256 `5EBA587E2289ADAB68573990B36CF317233C2B5E28C27DE4EE28982CB6E2DBF2`，`--version` 输出 `RustShell GPUI 0.1.0-alpha.12`。最终源通过格式检查、全目标 Clippy、隔离 release 构建及 **181 项默认单测、1 项资源压力测试 ignored**。最终 release 的图标嵌入、标题栏内嵌标识和隔离启动见[测试记录 §2.47](testing.md)；命令库说明字段、紧凑列表及添加/删除圆控在源码冻结前同源候选上的真实桌面回归见 [§2.46](testing.md)，完整发布资产与摘要见 [alpha.12 发布说明](releases/v0.1.0-alpha.12.md)。

历史 `v0.1.0-alpha.11` 的 release 为 **11,505,152 字节**，SHA-256 `639FB9E90074D745876306BE4B7138B3A37C0018549A82D919DA515ADD8A0E20`，`--version` 输出 `RustShell GPUI 0.1.0-alpha.11`。本地验证为 178 项默认单测通过、1 项资源压力测试 ignored，fmt、全目标 Clippy 和隔离 release 构建通过。命令库入口与上方新圆控样式的真实桌面回归使用下列独立目录，不以早期 alpha.9 配置烟测代替：

```powershell
.\scripts\smoke-command-library.ps1 `
  -Executable .\target\alpha11-release-target\release\rustshell-gpui.exe `
  -ResultDirectory .\target\alpha11-command-run1
```

两次独立本地报告各 **52/52**、各 9 张 PNG：核对新圆形入口的默认/悬停/按下、旧橙色胶囊清零、再次点击开合与重新打开；并复核真实键盘添加两条、点击只填入而不自动执行、物理按 Enter 才生成 shell 回执、二次确认只删目标、第三次启动读回幸存条目。最终 release 的另一次受控指针截图核对六个按钮的默认/悬停/按下反馈、最大化/还原样式及最小化恢复后的按下态清除，详见[验证审计](evidence/command-library-alpha11/audit.json)及[测试记录 §2.45](testing.md)。只读、损坏及写失败回滚由单测覆盖，真实 GUI 回归限于单机受控 Windows 桌面与隔离配置，不外推所有输入法、shell 或长期稳定性。完整发布资产与摘要见 [alpha.11 发布说明](releases/v0.1.0-alpha.11.md)。

历史 `v0.1.0-alpha.10` 的最终 release 为 **11,529,728 字节**，SHA-256 `288f0c9bf37a205c64140a0f9ea3dd970d9d29ba486ef92a8dc5fb3c0c00de1a`；当时命令库入口为 52×36 黑底白描边橙色提示符胶囊，两次真实桌面报告各 **47/47**。该版的行为回归与边界保留在[命令库运行报告](evidence/command-library/run1/result.json)、[历史审计](evidence/command-library/audit.json)、[测试记录 §2.44](testing.md)及 [alpha.10 发布说明](releases/v0.1.0-alpha.10.md)，不代表 alpha.11 的按钮外观或验证身份。

更早 `v0.1.0-alpha.9` 的最终隔离 release 为 **11,340,800 字节**，SHA-256 `72d3de54aec1f93f06edc07c2bc1707b546ad9d51994bc0f380b12d5acbcf553`，其配置烟测保留两份各 69/69 的历史报告，详情见[测试记录 §2.43](testing.md)及 [alpha.9 发布说明](releases/v0.1.0-alpha.9.md)。
