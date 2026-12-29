<p align="center">
  <img src="assets/branding/rustshell-logo.png" width="144" alt="RustShell logo">
</p>

# RustShell

RustShell 是一个面向 Windows 的原生终端宿主，使用 Rust、ConPTY、终端状态核心与可替换的桌面前端，不基于 Windows Terminal 或 WezTerm 的应用代码库。现在有两条并存的前端路径：**`rustshell-gpui` 是正在迁移的新主线，基于官方 GPUI 0.2.2；`rustshell-desktop` 保留为功能更全的 legacy 对照壳，仍用 winit、wgpu 与 glyphon。** 两者共享终端、PTY 和配置 crate。

当前版本号是 `0.1.0-alpha.18`（公开预发布，Windows x64），处于 **M0 可行性验证阶段**。旧壳保留一条较宽的真实 PowerShell 纵向切片；新 GPUI 主线可持续构建、运行真实 PowerShell 并绘制彩色终端，在配置文件中调整外观、终端、Starship 与 shell Profiles，支持窗口内多个独立 PTY 窗格、GitHub Releases 更新检查及下载校验。本版新增多个独立会话与可收起的紧凑左侧工作区会话栏：本地新会话和已保存 SSH 登录各自拥有独立 PTY，后台继续运行，命令库填入当前选中会话；alpha.17 的 Docker 容器列表与对应 shell 日志、命令库删除布局修复及更早的终端原生中文输入等继续保留。仍未签名，未达到默认终端所需的完整稳定性门槛。详见 [配置文件指南](docs/configuration.md)、[M0 基线与未完成项](docs/milestones/M0-baseline.md)、[alpha.18 发布说明](docs/releases/v0.1.0-alpha.18.md)与[测试记录 §2.68](docs/testing.md#268-alpha18-版本提升与发布)。

**`v0.1.0-alpha.18`：多个独立会话、后台 PTY 与可收起的紧凑左侧会话栏。** 点击 `+ NEW SESSION` 或已保存的 SSH 条目会新增独立会话，原会话在后台继续接收输出；每个会话保留自己的窗格、屏幕与输入路由。命令库只填入当前选中会话的当前窗格，不自动回车；切换、关闭与空转后的新会话沿同一后台读循环处理。标题栏品牌右侧的圆形按钮可收起/展开左侧会话栏，收起时终端、工具列与命令抽屉按剩余空间重排，不销毁或重建会话。发布 exe 为 **11,639,296 字节**，SHA-256 `884FFA0BD69B1EF66049A77AF26C7E002A2F3892F2A0B8830F6BFFB6D7FF921F`，`--version` 为 `RustShell GPUI 0.1.0-alpha.18`；**228 项默认测试通过、1 ignored**。同版最终程序回归及边界见 [alpha.18 发布说明](docs/releases/v0.1.0-alpha.18.md)与[测试记录 §2.68](docs/testing.md#268-alpha18-版本提升与发布)。升级会结束当前并发的终端会话，请先保存工作。
**历史 `v0.1.0-alpha.17`：Docker 容器列表、shell 查看日志与命令库删除修复。** Docker 入口跟随当前活动的本地或 SSH 终端，一次 `docker ps -a` 读取全部容器（含已停止），显示名称、镜像与运行等状态；点击任意容器行或「查看日志」，面板收起，对应活动 shell 自动执行 `docker logs --tail 200 <完整容器 ID>`，日志留在普通终端中显示并返回提示符。命令库展开时，文件目录、SSH、Docker 入口移至缩窄终端区域的右缘，侧栏中的垃圾桶完整可点，关闭侧栏后入口回到主窗口最右列。公开 exe 为 **11,562,496 字节**，SHA-256 `6EA23855800D5F4AF28AA27B2AEB4A57720247F94E3AB5D096A19D033BCFDCDE`，`--version` 为 `RustShell GPUI 0.1.0-alpha.17`；**223 项默认测试通过、1 ignored**。同版最终程序回归及边界见 [alpha.17 发布说明](docs/releases/v0.1.0-alpha.17.md)与[测试记录 §2.61–§2.63](docs/testing.md)。

**左侧会话栏与命令路由。** 多会话入口位于标题栏下的左侧 **Sessions** 栏：`WORKSPACE / SESSIONS` 标题、右侧活动会话计数、纯黑底冷白细线的 SpaceX 风格，以及黑底白字的 `+ NEW SESSION` 胶囊。紧凑布局把栏宽收至 **192 逻辑像素**，缩短标题区、按钮与会话卡片的留白和高度，保持等距排列、清晰文字层级与稳定点击区域；标题栏和终端配色保持原样。点击新会话使用当前配置创建独立的本地 PowerShell，每个会话以白字 `SHELL n` 标签显示在独立的黑底细描边卡片中，选中项用冷白边框、深灰填充和较亮文字区分。点击卡片切换会话，后台会话继续运行并处理输出，切回时保留屏幕与回溯；悬停按钮与卡片有明确的对比度反馈，按下态与选中态分离。每个本地会话可继续使用原有的分屏；已保存 SSH 入口新建独立会话登录。点击命令卡片只向**当前选中的会话**的当前窗格填入命令，不自动回车；两个以上会话时才显示各卡片的 `×`，关闭当前会话会选中相邻项，最后一个会话保留。命令库展开时会话栏按当前显隐状态决定是否显示，终端缩窄在剩余空间，工具入口停在终端右缘而不遮挡命令卡片。标题栏品牌右侧的圆形面板按钮可随时收起或展开会话栏：默认展开，收起后释放整列宽度并重新测量终端，保留所有会话、后台 PTY 与当前输入输出，面板图标以实轨/空心轨和亮度区分状态。开发过程与历史快照见[测试记录 §2.64–§2.67](docs/testing.md)，最终质量门与同一最终 release 的证据见[§2.68](docs/testing.md#268-alpha18-版本提升与发布)。

**历史开发快照（未单独发布，已整合至 alpha.16）：Docker 镜像入口。** 在公开 alpha.15 之后先加入第四个圆形入口，只对活动终端检测 Docker，面板只读列出镜像与运行中标记；本机没有真实 Docker，以受控 CLI 和回环 SSH 夹具验证显示、错误与主机隔离。该 Docker-only 快照版本字符串仍为 `0.1.0-alpha.15`，通过严格 Clippy、**217 项默认测试**（1 ignored）及五组当时 release 的桌面回归；保留为[测试记录 §2.57](docs/testing.md)的历史证据。

**历史开发快照（未单独发布，已整合至 alpha.16）：终端原生中文输入。** 在上述 Docker 入口之上，将终端普通文本交给 GPUI 原生字符/IME 通路，预编辑仅预览、上屏才写入活动 PTY。该快照通过严格 Clippy、**221 项默认测试**（1 ignored）及同一 release 的终端 IME 与 SSH 表单回归；保留为[测试记录 §2.58](docs/testing.md)与[终端中文命令实拍](docs/evidence/terminal/ime-output.png)的历史记录。

**历史开发快照（版本提升前，已整合至 alpha.16）：线性文件夹图标。** 在上述 Docker 与终端输入改动之上加入内嵌圆头细线文件夹；版本提升前最终候选版本字符串仍为 `0.1.0-alpha.15`，大小 **11,557,376 字节**、SHA-256 `2A895E40346A0427B0BBF0BB8609102F4036D1BA308C8D8F02BC05A3191C6FE6`，通过严格 Clippy、**222 项默认测试**（1 ignored）与真实桌面验收。保留为[测试记录 §2.59](docs/testing.md)的历史记录；公开 alpha.16 的身份由本页当前版本段与发布说明给出。

**历史 `v0.1.0-alpha.15`：SSH 表单粘贴、原生中文输入与矢量入口。** 在 SSH 表单支持 `Ctrl+V`、`Shift+Insert` 与字段右键「粘贴 Ctrl+V」，并接入原生 Unicode/IME 输入，组合中只预览、上屏才提交；第三个圆形入口由字母改为显示器终端矢量图标。凭据、OpenSSH 一键登录、服务端 SFTP 目录树与 DPAPI 保护沿用 alpha.14。发布 exe 为 **11,361,280 字节**，SHA-256 `ABC8D45309097B283638CF526C69C7F43369659D7332F4C950D1ECDAB4A17DB4`，`--version` 为 `RustShell GPUI 0.1.0-alpha.15`，**210 项默认测试通过、1 ignored**；完整记录见 [alpha.15 发布说明](docs/releases/v0.1.0-alpha.15.md)与[测试记录 §2.56](docs/testing.md)。

**历史 `v0.1.0-alpha.14`：SSH 凭据、一键登录与服务端目录树。** 文件目录按钮下方新增同样 34×34 圆形描边的 SSH 按钮。点击展开深色连接面板，可新建、保存和移除连接；支持密码或带可选口令的私钥，点击已保存的凭据即可在独立分屏登录。凭据保存在活动配置旁的 `ssh-credentials.json`，密码或私钥口令经当前 Windows 用户的 DPAPI 加密，面板不保存明文。登录由系统 OpenSSH 执行，本应用通过 askpass 传入密码或私钥口令；终端与目录读取使用隔离的 `ssh_known_hosts`，不接管系统 SSH Agent。SSH 分屏激活时点击文件目录，面板读取远端的真实 SFTP 目录树，根目录为登录用户主目录，可逐级展开、折叠、滚动；本地分屏仍显示本地目录，远端路径不交给本机默认程序打开。发布 exe 为 **11,290,624 字节**，SHA-256 `26668AD9FF696588E8D1237839240763DFB235B2F9DFA7158599774E235633B5`，`--version` 为 `RustShell GPUI 0.1.0-alpha.14`；**205 项默认测试通过、1 ignored**（GPUI 69、pty 9、term-core 25、settings 34、desktop 62、desktop config_cli 4、独立 pty-tests 2），实际桌面验收与边界见 [alpha.14 发布说明](docs/releases/v0.1.0-alpha.14.md)及[测试记录 §2.51–§2.52](docs/testing.md)。

**历史 `v0.1.0-alpha.13`：文件目录树、实时跟随与右键默认程序打开。** 命令库按钮下方新增同样 34×34 圆形描边的文件目录按钮，默认、悬停、按下与展开反馈沿用现有控件。点击后右侧显示「文件目录 / FILE TREE / SHELL CWD」、当前路径和可展开、折叠、滚动的目录树；子目录在后台读取，不阻塞终端，命令库与目录面板互斥。已打开的面板跟随受支持 shell 的目录报告并保留等价路径的展开状态，无目录报告的 shell 可在再次点击时回退查询进程当前目录。右键普通文件或文件夹可用系统 `ShellExecuteW` 后台启动默认程序；不向终端注入命令，失败在面板底部提示。发布 exe 为 **10,979,328 字节**，SHA-256 `5E7BD065FAF98FF39B6A2D81469EE1A7EEC6E6ADAA369A805BEDD0A15C912BE1`，`--version` 为 `RustShell GPUI 0.1.0-alpha.13`；**196 项默认单测通过、1 ignored**。实际桌面验收与边界见 [alpha.13 发布说明](docs/releases/v0.1.0-alpha.13.md)及[测试记录 §2.48–§2.50](docs/testing.md)。

**历史 `v0.1.0-alpha.12`：Rust Signal 新图标，命令库支持说明、紧凑列表与圆控。** 可执行文件嵌入的 Windows 图标、标题栏左侧内嵌品牌图和 README 标识统一替换为 `rust-signal-v1.0` 的 RustShell 套件：深炭圆角板、冷银 `>` 提示符、橙色光标与信号点，ICO 含 16–256 px 的 9 个尺寸。右侧命令库新增可选单行说明（最多 160 字符），每张卡片上方是命令、下方是说明或「暂无说明」，两者各最多两行；卡片内边距、间距与滚动区留白收紧。添加 `+` 与垃圾桶删除圆控复用最小化、最大化按钮的圆形外框、描边和默认/悬停/按下反馈，删除仍须同卡二次确认，确认时仅图标变为橙色。命令库写入版本 2 `commands.json`，可直接读取版本 1 旧库并在下次保存时升级。发布 exe 为 **10,755,584 字节**，SHA-256 `5EBA587E2289ADAB68573990B36CF317233C2B5E28C27DE4EE28982CB6E2DBF2`，`--version` 为 `RustShell GPUI 0.1.0-alpha.12`；**181 项默认单测通过、1 ignored**（GPUI 49、settings 34、其余 98），实际桌面验收与边界见 [alpha.12 发布说明](docs/releases/v0.1.0-alpha.12.md)及[测试记录 §2.46–§2.47](docs/testing.md)。

**历史 `v0.1.0-alpha.11`：右上角按钮统一为同一套圆形描边控件。** 设置、更新、命令库入口与最小化、最大化/还原、关闭共用 34×34 圆形外框、1 px 描边、居中图标及相同的默认、悬停、按下反馈，最小化改为左键释放触发。发布 exe 为 **11,505,152 字节**，SHA-256 `639FB9E90074D745876306BE4B7138B3A37C0018549A82D919DA515ADD8A0E20`，178 项默认单测通过、1 ignored，两次独立真实桌面回归各 **52/52**；见 [alpha.11 发布说明](docs/releases/v0.1.0-alpha.11.md)、[测试记录 §2.45](docs/testing.md) 与[验证审计](docs/evidence/command-library-alpha11/audit.json)。

**历史 `v0.1.0-alpha.10`：右侧命令库、独立持久化与「填入后按 Enter」执行。** 该版在终端区域右上方加入入口，点击展开右侧面板，终端工作区缩窄而不被覆盖；面板自动聚焦单行输入，可键入或粘贴、按 `Enter`／点击「+ 添加」保存，`Esc` 取消草稿；点击卡片只把命令写入当前活动终端的输入行，不附加回车、不自动执行，由用户随后物理按 `Enter` 执行。删除要求在同一张卡片上二次点击「确认删除」；只读或损坏的库显示错误，保存失败回滚。命令保存在独立 `commands.json`，不修改 `config.toml`。该版发布 exe 为 **11,529,728 字节**，SHA-256 `288F0C9BF37A205C64140A0F9EA3DD970D9D29BA486EF92A8DC5FB3C0C00DE1A`，两次真实桌面报告各 **47/47**、各 9 张截图，见 [alpha.10 发布说明](docs/releases/v0.1.0-alpha.10.md)、[测试记录 §2.44](docs/testing.md) 与[历史验证审计](docs/evidence/command-library/audit.json)。更早的 [alpha.9 发布说明](docs/releases/v0.1.0-alpha.9.md)保留中文热加载 TOML、双图标标题栏及其验证记录；下文旧版资产与描述对应各自公开构建。

## 下载、版本与更新源

- 公开仓库：[zhangteng0208/rustshell](https://github.com/zhangteng0208/rustshell)。
- 最新公开预发布：[v0.1.0-alpha.18](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.18)，新增可收起的紧凑左侧工作区会话栏、各自独立的本地/SSH 会话与后台持续读取的 PTY，命令库只填入当前选中会话；上一版 [v0.1.0-alpha.17](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.17) 将 Docker 镜像入口改为全状态容器列表并支持在对应本地/SSH shell 查看日志，同时修复命令库展开时的删除按钮遮挡；[v0.1.0-alpha.16](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.16) 引入 Docker 镜像面板、终端原生中文输入与线性文件夹，[v0.1.0-alpha.15](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.15) 为 SSH 表单加入剪贴板、右键粘贴与原生中文输入。
- 更早的公开预发布：[v0.1.0-alpha.15](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.15)，为 SSH 表单加入剪贴板、右键粘贴与原生中文输入，并把 SSH 入口改用矢量图标；上一版 [v0.1.0-alpha.14](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.14) 新增 SSH 凭据保存、点击一键登录与服务端 SFTP 目录树，[v0.1.0-alpha.13](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.13) 新增文件目录、当前 shell 工作目录自动跟随与右键默认程序打开，[v0.1.0-alpha.12](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.12) 换上 Rust Signal 应用图标并优化命令库，[v0.1.0-alpha.11](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.11) 统一右上角入口与窗控按钮的圆形描边样式，[v0.1.0-alpha.10](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.10) 新增右侧命令库，[v0.1.0-alpha.9](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.9) 提供中文热加载 TOML 与双图标标题栏。更早版本为 [v0.1.0-alpha.8](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.8)、[v0.1.0-alpha.7](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.7)、[v0.1.0-alpha.6](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.6)、[v0.1.0-alpha.5](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.5)、[v0.1.0-alpha.4](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.4)、[v0.1.0-alpha.3](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.3)、[v0.1.0-alpha.2](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.2) 与 [v0.1.0-alpha.1](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.1)。Windows x64 便携包、独立 `rustshell-gpui.exe`、`SHA256SUMS.txt` 与机器可读 `latest.json` / `version.json` 随 Release 发布。
- **已公开的 `v0.1.0-alpha.8`：Starship 提示符预设（旧弹窗构建，当前工作区已改为配置文件）。** 该公开构建在 `Ctrl+,` 设置弹窗右列提供 `Starship 提示符`，自动探测 PATH 中的 Starship：未安装时禁用切换并可重新检测；安装后可选择 `原生 · 原配置`、`Night · 品牌橙`、`Mono · 冷白`、`SpaceX · 黑白斜切`。三档预设采用内置 RustShell 配色，保留当前窗格，新开的受支持 PowerShell 窗格继承预设；选择原生则回到未注入的提示符。SpaceX 以纯黑画布、纯白主色、冷白反白、石墨灰次色构造两行斜切模块，仅 Git 状态以 Logo 橙 `#fe7715` 背景配纯黑粗体字强调，输入语法着色仍由 shell 决定。预设从隔离配置旁的受管文件加载，3000 ms 命令超时预算覆盖慢 Git 查询，不写用户的 profile 或 `starship.toml`。发布 exe 为 **10,976,768 字节**，SHA-256 `8476f462911bbd1cdd5826f219cf37ff82869216a6f4546ff40f160edfa20d18`，`--version` 为 `RustShell GPUI 0.1.0-alpha.8`。168 项默认测试通过（另 1 项资源压力 ignored）；真实 Starship 1.27.0 与 PowerShell 7 上两份独立正式报告各 **260/260**，每份两轮、58 张 PNG，共 16 次应用启动正常退出与回收。详见 [alpha.8 发布说明](docs/releases/v0.1.0-alpha.8.md)、[测试记录 §2.42](docs/testing.md)、[已保存的 SpaceX 设置](docs/evidence/gpui-starship/run1/spacex-r1/03-settings-spacex-saved.png)、[Night／SpaceX 双窗格](docs/evidence/gpui-starship/run1/spacex-r1/04-night-and-spacex-panes.png)及[审计摘要](docs/evidence/gpui-starship/audit.json)。
- **前一版 `v0.1.0-alpha.7`：真正的多窗格分屏。** 在 GPUI 主窗内为每个窗格启动独立真实 ConPTY／PowerShell，递归二叉分割支持左右、上下混合布局，最多 8 个窗格。`Ctrl+Alt+Enter` 右分、`Ctrl+Alt+Shift+Enter` 下分；`Ctrl+Alt+方向键` 聚焦，`Ctrl+Alt+Shift+方向键` 每次调整当前分屏 5%，`Ctrl+Alt+Z` 临时放大/还原当前窗格，`Ctrl+Alt+E` 全部均分，`Ctrl+Alt+W` 关闭当前窗格（最后一个关闭窗口）。鼠标可点击窗格聚焦、拖动 1 px 分隔条（命中带约 5 px）或滚轮滚动指针下的窗格；缩放只改变布局，不销毁其它 PTY。发布 exe 为 **10,877,952 字节**，SHA-256 `d77d7f2cdfcf06d1e5a00ed1df88449dce0ac2c70a64c473bd5aba00e2519e13`，`--version` 为 `RustShell GPUI 0.1.0-alpha.7`。两轮真实应用烟测各 **114/114** 检查通过，共四个应用、十二个独立 shell 正常退出回收。详见 [alpha.7 发布说明](docs/releases/v0.1.0-alpha.7.md)、[测试记录 §2.41](docs/testing.md)、[三窗格实拍](docs/evidence/gpui-panes/run1/r1-10b-nested-equalized.png)与[像素审计](docs/evidence/gpui-panes/pixel-audit.json)。五个发布资产的名称、大小和摘要见发布说明；`v0.1.0-alpha.6` 可在设置中点击“再次检查”，发现本版后下载、校验、重启替换。
- **历史 `v0.1.0-alpha.5` 修复真实 PowerShell 中空格键被丢弃：GPUI 将 Windows 的 `VK_SPACE` 报告为无 `key_char` 的命名键 `space`，GPUI 文本编码现在将其映射为 ASCII 空格，并保留 `Ctrl+Space` 的 NUL 与 `Alt+Space` 的 ESC+空格。最终 release 两轮真实逐键输入 `alpha beta  gamma delta`，回显与 shell 写回均保留单词间单空格和 `beta`／`gamma` 之间两个连续空格，各 11/11 检查通过。详见 [alpha.5 发布说明](docs/releases/v0.1.0-alpha.5.md)、[修复前](docs/evidence/gpui-alpha5/repro-before-enter.png)与[修复后](docs/evidence/gpui-alpha5/run1/space-after-enter.png)及[测试记录 §2.39](docs/testing.md)。
- `v0.1.0-alpha.4` 将标题栏左侧内嵌的 RustShell 品牌图标放大并重新对齐：方形图标边长为 38 px，等于 `RUSTSHELL` 字标行高 27 px 与 `MISSION TERMINAL / DESKTOP` 副标题行高 11 px 之和，两列同顶对齐、同底收束，间距仍为 10 px。图标继续随可执行文件加载，不依赖外部图片或启动目录。这是上一版的布局记录，详见 [alpha.4 发布说明](docs/releases/v0.1.0-alpha.4.md)。
- 新版本通过 `v*` 标签触发 [Release 工作流](.github/workflows/release.yml) 自动构建、测试、打包并发布；本地可用 [package-release.ps1](scripts/package-release.ps1) 预检。
- `rustshell-gpui` 在标题栏提供“检查更新”：后台查询公开 GitHub Releases，按 SemVer 选择较新的版本，校验清单、大小、SHA-256 与 `MZ` 头后由独立 helper 等待旧进程退出、替换并带原参数重启。只替换 `rustshell-gpui.exe`，不覆盖配置或终端会话数据；状态与进度在非模态提示条显示。清单与发布流程见 [发布与更新源](docs/RELEASING.md)。
- 源码以 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双许可提供；内嵌字体的 OFL 许可证位于 `apps/rustshell-gpui/assets/fonts/`。

## GPUI 新前端：已落地的纵向切片与边界

- **真 GPUI 主窗与深色编辑器式重设计**：`apps/rustshell-gpui` 使用官方 `gpui = "=0.2.2"`（关闭默认特性、启用 `windows-manifest`），不是只在旧窗口上加依赖。GPUI 负责窗口、焦点、布局、文字 shaping 与绘制；标题栏使用 `TitlebarOptions { appears_transparent: true }` 去掉 Windows 原生绘制，最上方直接是近黑自绘栏，不再有额外白色系统标题栏。2026-12-21 的界面以近黑、白与冷白、细微描边、清晰字重层级和留白重构：左侧是醒目的大号 Inter Heavy `RustShell` 字标与会话名，右侧保留一个描边设置入口和三个低饱和描边窗控；自定义窗口图标由 `build.rs` 嵌入可执行资源。历史 alpha.6 进一步移除了右侧技术状态和设置按钮里的重复快捷键提示，保留简洁的主操作区。终端内容仍使用真实主题色。字体仅内嵌 Inter 与 JetBrains Mono；GPUI 0.2.2 没有字距样式入口，以字重、字号、行高和空间区分层级，不宣称逐像素复刻网页 brief。
- **历史 alpha.15：SSH 表单粘贴、原生中文输入与矢量入口图标**：`apps/rustshell-gpui/src/text_input.rs` 为表单接入 GPUI 元素输入处理器，`ssh.rs` 管理字段级粘贴菜单、剪贴板文本校验、IME 临时组合与提交，`design.rs` 新增共享的显示器终端矢量图标。所有凭证仍由 `remote.rs` 的 DPAPI 密文存储与系统 OpenSSH 处理，远端目录继续按活动 SSH 分屏读取。详见[配置指南](docs/configuration.md#ssh-连接与远端目录树)及 [alpha.15 发布说明](docs/releases/v0.1.0-alpha.15.md)。
- **历史 alpha.16：Docker 镜像、终端原生中文输入与线性文件夹**：`docker.rs` 跟随活动且有存活 PTY 的终端分屏决定本机或 SSH 服务器目标，检测、`docker images`/`docker ps` 与输出上限在后台处理，迟到结果按请求和主机丢弃，不可用时隐藏第四入口；`terminal_input.rs` 与根 `EntityInputHandler` 分流终端的预编辑、提交和取消，`main.rs` 只在终端光标处绘制带下划线的预览覆盖层；`assets/icons/folder.svg` 内嵌为共享的圆头细线矢量，`design.rs` 保留调用方颜色与 18×18 绘制尺寸。没有新增依赖或 TOML 字段。详见[配置指南](docs/configuration.md#docker-容器跟随活动终端主机与查看日志)、[终端输入说明](docs/configuration.md#终端原生中文输入与输入法预编辑)及 [alpha.16 发布说明](docs/releases/v0.1.0-alpha.16.md)。
- **公开 alpha.18：独立会话与可收起的左侧会话栏**：`apps/rustshell-gpui/src/tabs.rs` 的 `TabSet<T>` 管理多个各带 `Workspace`、窗格与 PTY 的标签；`main.rs` 将标签改为标题栏下可收起的紧凑左侧会话栏并保留终端与工具列适配，`commands.rs` 只插入当前选中会话，`ssh.rs` 为已保存 SSH 登录新建标签，`design.rs` 提供黑白面板状态矢量。后台读循环覆盖所有标签，最后一个标签保留；侧栏显隐仅改变布局，不销毁会话。没有新增依赖、TOML 字段或会话持久化，详见[配置指南](docs/configuration.md#多标签会话左侧工作区侧栏)、[alpha.18 发布说明](docs/releases/v0.1.0-alpha.18.md)与[测试记录 §2.68](docs/testing.md#268-alpha18-版本提升与发布)。
- **历史 alpha.17：Docker 容器、shell 日志与命令库删除修复**：`apps/rustshell-gpui/src/docker.rs` 以单次 `docker ps -a --no-trunc --format "{{json .}}"` 读取全部状态容器，保留本地/SSH 主机隔离与过期回执过滤；整行或「查看日志」经 `view_docker_container_logs` 再次核对活动目标，只把验证过的容器 ID 插入 `docker logs --tail 200 <ID>` 并回车写入同一活动 PTY。`main.rs` 将目录、SSH、Docker 出口放进 `terminal_area` 的右缘，命令库展开时停在抽屉左侧，关闭后回最右列；删除仍为同卡二次确认。不新增依赖或 TOML 字段，详见[配置指南](docs/configuration.md#docker-容器跟随活动终端主机与查看日志)与 [alpha.17 发布说明](docs/releases/v0.1.0-alpha.17.md)。
- **历史 alpha.14：SSH 连接、DPAPI 凭据与服务端目录树**：`apps/rustshell-gpui/src/ssh.rs` 实现共享圆控入口、凭据列表、密码/密钥表单、二次确认移除与分屏登录；`apps/rustshell-gpui/src/remote.rs` 实现凭据校验、DPAPI 加密存储、系统 OpenSSH 参数、自调用 askpass 和内嵌 SFTP v3 客户端。`directory.rs` 区分本地与远端来源，按所选活动分屏显示对应目录树，远端根目录由服务端解析且子目录按需读取；本地 `ShellExecuteW` 菜单不作用于远端。详见[配置指南](docs/configuration.md#ssh-连接与远端目录树)及 [alpha.14 发布说明](docs/releases/v0.1.0-alpha.14.md)。
- **历史 alpha.13：文件目录、实时跟随与右键打开**：`apps/rustshell-gpui/src/directory.rs` 独立建模目录树读取、面板状态、默认程序启动回执与右键浮层，`crates/pty-windows/src/process_directory.rs` 提供当前进程目录回退。PTY 的 `OSC 7` 与 PowerShell `OSC 9;9` 报告进入终端核心，受管 PowerShell 7 提示符保留用户配置并追加目录报告。目录按钮沿用现有 `chrome_control`，子目录在工作线程读取，右键菜单只对普通文件/文件夹提供「用默认程序打开」，启动结果异步回到 UI，迟到或旧代结果丢弃。详见[配置指南](docs/configuration.md#文件目录当前-shell-的目录树)及 [alpha.13 发布说明](docs/releases/v0.1.0-alpha.13.md)。
- **公开 alpha.12：Rust Signal 图标与命令库细节**：`apps/rustshell-gpui/assets/windows/rustshell.ico` 由 Windows 资源编译嵌入 exe，`main.rs` 的 `brand_asset("branding/rustshell-logo.png")` 内嵌标题栏与 README 使用的品牌图，三份资产来自 `rust-signal-v1.0` RustShell 套件，旧图标被整体替换，不增加运行时图片路径或配置字段。命令库模型新增可选 `description` 并兼容旧版库，面板添加第二个单行字段、说明卡片行和更紧凑的间距；添加与删除使用 `chrome_control` 的圆框，仍保留各自点击动作、删除确认、草稿、只读错误和原子保存。详见 [配置指南](docs/configuration.md#命令库与-toml-分开保存)及[alpha.12 发布说明](docs/releases/v0.1.0-alpha.12.md)。
- **公开 alpha.11：统一右上角控件（alpha.12 继续沿用）**：`apps/rustshell-gpui/src/design.rs` 的 `chrome_control` 定义共享的圆形描边、尺寸、内嵌单色矢量/中性字形图层、默认/悬停/按下色；`main.rs` 的设置、更新、最小化、最大化/还原、关闭、`commands.rs` 的命令库入口以及 alpha.12 的添加/删除按钮都使用同一构造，并各自提供图标、提示与事件处理。最小化由左键释放触发，让 `:active` 在窗口隐藏前清除；命令库只调整入口外观，主终端宽度仍随侧栏打开缩窄，未提交草稿不会进入 shell，点击已保存卡片只经活动窗格写入原始命令字节，不带 Enter。错误、只读等边界由模型/视图单测覆盖，不声称超出记录范围的系统或输入法矩阵。入口说明与边界以 [配置指南](docs/configuration.md)为准。
- **真实 shell 与实时画面**：默认读取同一 RustShell JSON 配置并选择 profile；切片以真实 `pwsh.exe` ConPTY 子进程验证。专用 GPUI 任务每约 8 ms 非阻塞排空输出并通知视图刷新，核心快照按连续风格单元绘制主题文字与多色块。普通字母、空格、Enter 等真实键盘输入已抵达 shell，输入内容真实回显；退出时结束子进程。支持的基本编辑键、控制键和剪贴板路径见 ADR，未声称完整键位兼容矩阵。
- **公开 alpha.8 的设置是深色编辑器式窗内模态面板（当前源码已移除）**：按 `Ctrl+,` 或点标题栏设置入口，主窗口出现近黑遮罩与居中的大圆角深色面板；背景终端仍在同一窗内但被遮挡，键盘和滚轮只到弹窗。面板以醒目的 `Settings` 标题、眉题、留白与清晰的分组层级组织内容，包含 `APPEARANCE / 外观` 与 `TERMINAL / 终端` 两列；底部固定 footer 呈现保存状态与键位提示。`Esc` 或 `Ctrl+,` 关闭后恢复未压暗的终端与键盘输入。它是应用窗内模态，不是独立设置窗口或系统级全局模态。当前本地改造已将其替换为 [TOML 配置文件与外部编辑器入口](docs/configuration.md)。
- **弹窗内的十一项设置**：左列是字号、行高、内边距、字体族、配色；右列是光标样式、选中即复制、光标闪烁、右键粘贴、回滚缓冲、Starship 提示符。`↑/↓`、`Home/End` 移动选择；`←/→` 按既有模型步进数值、循环离散项，`Enter/Space` 切换或展开当前选择器；鼠标可点击行以及每行的 `−`/`+`。字体族、配色与光标样式提供面板内的下拉选择器（支持真实鼠标点选，长列表按可用高度上翻或下翻，固定 footer 不遮住选项）；选择立即原子保存，字体改变后重新度量布局，配色即时重建终端主题，回滚缓冲变更按既有规则裁剪/接纳历史、重启读回。数值行 `Enter` 不提交，右箭头增加、左箭头减少。
- **可读的悬停态与活跃窗光标闪烁**：设置行与描边按钮的悬停使用深色填充和清晰的前景对比，不把白底配白字用于选中反馈。开启“光标闪烁”后，实际渲染的光标在约 600 ms 显示 / 400 ms 隐藏间交替；只有 RustShell 是前台窗口且设置模态未遮挡终端时才闪烁，失焦或无焦点时保持稳定可见，输入和窗口操作会重置相位。
- **先保存，再应用**：调整生成候选配置并原子写盘；写盘成功后显示“已保存”并应用可实时同步的字段，失败恢复修改前完整配置并显示错误。保存失败恢复路径仍由独立模型测试覆盖；本轮真实发布回归验证正常可写保存、即时应用与重启读回，没有对 GPUI 新面板注入只读失败。
- **设置入口与窗口按钮的窗口级路由**：使用 `App::intercept_keystrokes` 注册应用级键盘拦截器，在窗口第一次绘制焦点节点前即可识别 `Ctrl+,`（包含主键盘逗号/`<` 及对应字符键形，排除 Alt/Super），再交给根视图处理；设置按钮用 GPUI 鼠标按下事件打开同一个模态，终端内容焦点不拦截。最小化、最大化/还原、关闭也已改为 GPUI 客户区的自绘按钮事件，不再依赖原生非客户区命中。自绘标题栏的留白区域在真实左键拖动时进入 GPUI/Windows 的原生移动回路，拖动普通窗口会移动整个窗口；拖动最大化窗口会先恢复再定位，双击标题栏可最大化。拖动面与设置入口、窗控按钮保持独立命中区域。关闭按钮移除最后一个窗并正常回收 shell；最小化调用 GPUI 窗口方法；最大化/还原在 Windows 经过 GPUI 的 `raw-window-handle` 取得原生 HWND，用与后端一致的异步 `ShowWindowAsync` 排队，随后由窗口消息驱动重排和重绘。
- **早期 GPUI 纵向切片证据**：旧版 GPUI 切片曾在本机两轮通过真实 PowerShell 子进程、键入字母或空格回显、弹窗遮挡与关闭恢复、行高 `1.34→1.39`、光标 `块→细线`、字号 `15→16 pt`、原子保存、正常退出回收、重启画面与弹窗读回。详见 [测试记录 §2.31](docs/testing.md)；该记录保留历史版本，不是当前 SpaceX 重构的验收。
- **标题栏与设置入口修复的历史真机回归**：该轮的蓝灰预设 release `rustshell-gpui.exe` 为 7,672,832 字节，SHA-256 `6F6CFAD3270F78E1B8CFEB8377FBA8F20F6207F570B7ECE3AB4333A3F4AC9C54`，两轮各 32/32，窗口控制与快捷键入口修复的证据保留在 [测试记录 §2.32](docs/testing.md)。该构建随后被本轮视觉重构取代，不能把其中的旧颜色断言当作新 UI 证据。
- **SpaceX 视觉重构的历史发布版回归**：该阶段 `rustshell-gpui.exe` 为 **8,779,264 字节**，SHA-256 `152E2BF1F69FBF171568607A1D212871DFA13C73EDE37FCD8262FB8DF86560B4`。`scripts/smoke-gpui-spacex.ps1` 通过真实系统键盘和鼠标驱动两轮，每轮两个独立进程，共四个 GPUI 主进程与四个受控真实 `pwsh` 样例全部正常退出并回收；检查 **34/34** 通过、`status=ok`、`passed=true`、四个应用退出码均为 0、stdout 均为空、无预期外 stderr。实屏截图最上方直接是深色标题栏，无白色原生 caption。真实 `Ctrl+,` 在未点击终端时打开模态，按 `→` 将字号从 `15 pt` 调到 `16 pt` 并原子保存；真实鼠标点击白描边设置按钮再次打开十项模态。鼠标点圆形最大化按钮后窗口铺满显示区、GPUI 网格重排并绘出六色样例，再点同一按钮回到原 `1136 × 729` 边界；点最小化后由系统恢复并重绘，再点设置仍可用，点最右关闭按钮退出且回收样例。两轮每轮 12 张 PNG；屏幕截图的顶栏内部为纯黑、白与冷白字及深灰发丝线可见，旧冷蓝 UI 色为 0；最大化和还原后仍可读。视觉抽查了实屏基线、鼠标打开的模态、字号已保存模态、最大化实屏及第二轮基线、模态、最大化与还原的画面；抽查不代替每轮 24 张的逐张人工审美签收。实屏图的底部中央可能叠有 Windows 任务栏缩略预览浮卡，属操作系统叠加；完整窗口 `PrintWindow` 图用于核对应用自身的标题栏、模态和页脚，实屏原图未作隐藏。完整步骤、像素计数、逐图哈希和时间见 [测试记录 §2.33](docs/testing.md)，关键画面见 [run1 实屏基线](docs/evidence/gpui-spacex/run1/r1-01a-terminal-onscreen.png)、[鼠标打开的设置弹窗](docs/evidence/gpui-spacex/run1/r1-03a-settings-open-by-mouse-onscreen.png)、[保存后的字号](docs/evidence/gpui-spacex/run1/r1-04-settings-font-adjusted.png)与[最大化后的实屏终端](docs/evidence/gpui-spacex/run1/r1-05a-maximized-onscreen.png)。
- **自绘标题栏拖动修复的历史发布版回归**：该阶段 `rustshell-gpui.exe` 为 **8,784,384 字节**，SHA-256 `E2ABF6034AA80FF43194E24411C03E38828956DF3A8229BE13FB0DD6640875B6`；`scripts/smoke-gpui-drag.ps1`（32,943 字节）通过真实 Windows 指针与键盘输入驱动两轮，每轮两个独立进程，共四个 GPUI 主进程与四个受控真实 `pwsh` 样例正常退出并回收，**26/26** 检查通过、`status=ok`、`passed=true`、每轮退出码为 `0`、stdout 为空、无预期外 stderr。每轮对 `1136 × 729` 普通窗口的深色标题栏留白执行 12 步真实左键拖动，窗口边界精确移动 `(+88, +64)` 且尺寸不变，反向拖动回到起点；随后真实 `Ctrl+,` 与鼠标点击设置仍能打开/关闭模态，键盘输入 `gpuipass` 被样例真实回执。真实双击同一标题栏将其最大化到 `1904 × 1072`（布局重排为 `212 × 48`），再从最大化标题栏拖动，系统恢复为 `1136 × 729` 并移动到新位置。两轮各 14 张 PNG；安装证据见 [测试记录 §2.34](docs/testing.md)，关键画面见 [普通窗口拖动后](docs/evidence/gpui-drag/run1/r1-after-titlebar-drag.png)、[双击最大化](docs/evidence/gpui-drag/run2/r2-maximized-by-titlebar-double-click.png) 与 [拖动后的鼠标设置弹窗](docs/evidence/gpui-drag/run2/r2-settings-mouse-after-drag.png)。这轮使用正常关闭验证，未重新逐项验证按钮路径；真实实体鼠标手感、贴靠分屏、标题栏右键菜单、Esc 取消拖动与高 DPI 不在本轮结论内。
- **历史 alpha.6 标题栏精简与真实交互回归**：`v0.1.0-alpha.6` 在 GitHub Release 公开提供的 `rustshell-gpui.exe` 为 **10,835,968 字节**，SHA-256 `99a8102458c8b66e06bee93156c3e51e171b186632ff8428d8d470659f98c8cd`（由 Release 工作流以 `rustc 1.100.1` 独立构建）。同一提交的本机验证构建（`rustc 1.100.0`）为 10,836,480 字节、SHA-256 `0290b3284965bbdfc70389e24f870988de8d25720b91ca2c17fbc68131b62135`；下方归档记录本机验证构建，发布后另对实际下载的 CI 产物独立重跑两轮各 35/35，见[发布二进制 run1](docs/evidence/gpui-alpha6-published/run1/result.json) 与 [run2](docs/evidence/gpui-alpha6-published/run2/result.json)。[标题栏烟测脚本](scripts/smoke-gpui-alpha6.ps1)用真实键盘/鼠标、真实 `pwsh` 样例、窗口几何、磁盘配置与 `PrintWindow` 取证。两次独立运行各含两组内部重复，合计八个隔离 GPUI 进程与八个真实 shell 正常退出并回收，stdout 为空；两轮各 **35/35** 项通过。每组实例一验证鼠标设置入口与 `Ctrl+,` 仍可开合模态、逐键 `gpuipass` 在样例中回显并由 shell 回执，再以自绘关闭按钮退出；实例二读回隔离配置、真实拖动标题栏空白区域精确位移 `(+48,+32)` 并正常关闭。两次运行各归档 14 张 PNG，像素审计确认右侧技术状态区域清空、品牌与窗控区不变。结果见 [run1](docs/evidence/gpui-alpha6/run1/result.json)、[run2](docs/evidence/gpui-alpha6/run2/result.json)、[测试记录 §2.40](docs/testing.md) 与 [像素审计](docs/evidence/gpui-alpha6/pixel-audit.json)。证据限于单个受控 Windows 桌面、默认尺寸与列出的操作，不声称全量迁移、全量主题/字体组合、高 DPI、触控或逐张主观审美验收。
- **前一版空格输入回归**：`v0.1.0-alpha.5` 的 `rustshell-gpui.exe` 为 **10,843,136 字节**，SHA-256 `0729d608d27dd6ff7c7b718debcd762ab89eedf47f2c60050b5bcd442e34acd8`。[空格烟测脚本](scripts/smoke-gpui-space.ps1)以真实 `SendInput` 逐键发送字母、四个空格与 Enter，核对 shell 的 UTF-8 回执；`alpha beta  gamma delta` 的 23 个字符（含四个空格）逐字符一致。两轮各 **11/11**，应用正常退出且 stdout 为空。结果见 [run1](docs/evidence/gpui-alpha5/run1/result.json)、[run2](docs/evidence/gpui-alpha5/run2/result.json) 与 [测试记录 §2.39](docs/testing.md)。该修复保留在后续版本中；[alpha.4 Logo 回归](docs/releases/v0.1.0-alpha.4.md)与 [alpha.2 更新/悬停/光标证据](docs/releases/v0.1.0-alpha.2.md)各属对应历史构建。
- **从旧预发布更新**：在标题栏点击“检查更新”，发现新版本后下载、校验 SHA-256、关闭当前会话并由更新助手替换后重启。更新会结束当前并发的终端会话，请先保存工作；当前源码把旧 `settings.json` 一次性导入到 `config.toml` 并保留旧文件。更新助手尚未针对新配置文件做真机升级验证；本地配置验收不代表已发布更新源。alpha.7 的多窗格、主题、键鼠及关闭回收证据保留在 [alpha.7 发布说明](docs/releases/v0.1.0-alpha.7.md)。
- **明确尚未迁移**：GPUI 主线的多标签、原生 IME 与候选窗、完整鼠标选择与应用上报、查找、WT 导入、自定义调色板/直接十六进制/整主题历史、托盘，以及旧壳的完整时延、资源和长稳数据。分屏已落地为下述独立 PTY 多窗格切片，不代表多标签或完整布局持久化已完成；不要从下方 legacy 功能清单推断新壳已经具备它们。

### GPUI 构建、运行与回归

```powershell
# 新主线；首次解析依赖需联网，缓存齐全后可加 --offline
cargo build --release -p rustshell-gpui
.\target\release\rustshell-gpui.exe --config .\my-settings.json --profile pwsh

# 未改动的 legacy 对照壳
cargo build --release -p rustshell-desktop
.\target\release\rustshell-desktop.exe

# 基础真实窗口／键盘／弹窗／重启回归；使用隔离配置，不覆盖日常配置
.\scripts\smoke-gpui.ps1 -ResultDirectory target\gpui-final-1

# 自绘标题栏、鼠标设置与窗口控制、快捷键窗口级路由的真实回归
.\scripts\smoke-gpui-chrome.ps1 -ResultDirectory target\gpui-chrome-final-1

# SpaceX 启发的黑白 UI、真实热键和鼠标导航、最大化/还原/最小化与模态保存回归
.\scripts\smoke-gpui-spacex.ps1 -ResultDirectory target\spacex-final-1

# 自绘标题栏的原生拖动、最大化标题栏拖动恢复、双击最大化以及拖动后的设置/终端回归
.\scripts\smoke-gpui-drag.ps1 -ResultDirectory target\gpui-drag-final-1

# 当前深色编辑器式界面：两列设置、行内菜单、高对比主题、真实输入/拖动与重启回归
.\scripts\smoke-gpui-redesign.ps1 -ResultDirectory target\gpui-redesign-final-1

# 最终构建的真实键盘空格/双空格与 shell 回执回归
.\scripts\smoke-gpui-space.ps1 -ResultDirectory target\gpui-space-final-1

# alpha.7 多窗格：独立 PTY、焦点/输入/滚动、分隔条、缩放/关闭与窗口回收回归（已发布）
.\scripts\smoke-gpui-panes.ps1 -ResultDirectory target\gpui-panes-local-1

# 公开 alpha.11：新版圆形入口与标题栏样式，及命令库添加、填入、Enter 执行、确认删除和持久化回归
.\scripts\smoke-command-library.ps1 -Executable .\target\alpha11-release-target\release\rustshell-gpui.exe -ResultDirectory target\alpha11-command-local

# 已公开 alpha.8 的历史 Starship 弹窗回归脚本保留作归档复现；不再驱动当前源码
# .\scripts\smoke-gpui-starship.ps1 -ResultDirectory target\gpui-starship-alpha8-local1

# 模型单测与整个工作区回归
cargo test -p rustshell-gpui --offline
cargo test --workspace --offline
```

新壳参数支持 `--config PATH`、`--profile ID`、`--list-profiles`、`--help`、`--version`。未指定 `--config` 时读取 `%APPDATA%\RustShell\config.toml`，首次启动生成带中文注释的默认配置；旧 `settings.json` 仅作一次性导入。测试脚本始终传隔离路径。新壳的配置和命令库的 `commands.json` 使用同目录暂存文件与原子替换持久化，不使用共享全局命令库。

## `rustshell-desktop`（legacy 对照壳）当前已实现

- **原生窗口与 GPU 合成**：`winit` 事件循环、`wgpu` 管线、`glyphon` 字形图集；支持原生系统标题栏、窗口缩放与 DPI 感知。
- **真实 shell 进程**：Windows ConPTY 会话、异步读取、有界队列支持的异步输入写入、resize 与退出回收；默认发现 PowerShell 7、Windows PowerShell、CMD 和 WSL。
- **多标签会话**：单窗口内可新建、切换、拖动重排和关闭多个独立 shell 标签；非活动会话继续接收输出，切回时保留各自的网格、回溯和查找状态；标签标题随 shell 标题更新。标签栏按窗口宽度保留固定数量的固定宽度槽位；标签超过可见容量时在两端按需显示左右箭头，点击可切换到相邻的隐藏标签，切换、新建或重排活动标签时自动平移窗口以保持它可见。关闭运行中的标签前会要求确认，只剩一个标签时关闭的是窗口。
- **终端核心**：基于 `alacritty_terminal` / VTE 的解析与网格；块/梁/下划线光标、宽字符与组合字符合并、滚动回溯、文本选择、备用屏幕及标题事件。
- **会话内查找**：对当前屏幕与滚动回溯做字面量搜索，高亮全部命中与当前命中；跳转时自动滚动到历史位置，查询变化或窗口重排后刷新。
- **渲染**：主题前景色/背景色/光标色、16 色与 256 色、粗体/斜体/下划线/删除线/反显/暗显、选择高亮。
- **可选光标闪烁**：`terminal.cursor_blink` 默认关闭；开启后光标每约 530 ms 在显示与隐藏间切换，按键、鼠标操作或新输出会恢复显示并重置周期。设置面板与查找打开、IME 预编辑、窗口失焦/被遮挡或离开实时滚动视口时暂停，回到可闪烁状态后继续。
- **鼠标与选择**：本地拖选、双击选词、三击选行、`Ctrl+C` 复制/透传；应用鼠标上报（SGR 1006，含按下/松开/拖动/滚轮/移动）；备用屏幕 `DECSET 1007` 滚轮转方向键；`Shift` 旁路本地选择。可选的 `terminal.right_click_paste` 默认关闭；开启后，在活动终端网格内且右键未交给应用的鼠标上报时，单次右键把文本剪贴板按与 `Ctrl+V` 相同的路径粘贴到活动 shell，不改变鼠标选中方式或标签栏、设置、查找和选择器的路由。
- **输入与焦点事件**：Windows `WM_KEYDOWN` / `WM_CHAR` 与 IME 组合流程、预编辑下划线、候选窗定位；微软拼音真机提交 `你好` 已验证。终端应用显式启用 xterm 模式 `1004` 后，RustShell 记录前台子进程的焦点上报状态：窗口聚焦时发送 `CSI I`，失焦、切到后台或新建标签前发送 `CSI O`；后台标签不收到 `CSI I`，未启用或退出的会话不产生焦点报告。
- **键盘与剪贴板**：方向键、Home/End、Insert/Delete、PageUp/PageDown、F1–F12 在按下 Shift/Ctrl/Alt 时保留 xterm 修饰参数；未修饰的方向键与 Home/End 尊重应用光标模式，Shift+Tab、Ctrl/Alt+Backspace 和 Ctrl/AltGr 字符有专门编码，支持括号粘贴和剪贴板读写。正常屏幕支持本地键盘浏览回溯：`Shift+PageUp/PageDown`（也可加 `Ctrl`）、`Ctrl+Shift+↑/↓`、`Ctrl+Shift+Home/End`；浏览时不向应用发送这些键，发出用户输入时自动返回实时视口。`Ctrl+Shift+K` 只在本地清空普通屏幕保留的历史并回到实时底部，当前可见屏幕、进程和配置上限保持不变，重复执行不产生变化；备用屏幕下该组合不改变历史或选择。备用屏幕和设置面板/查找/IME 预编辑期间的输入有独立路由。
- **键盘字号缩放**：在终端输入路径中，`Ctrl+=`（主键盘 `=` 或小键盘 `+`，可加 `Shift`）把 `appearance.font_size` 增加 `1 pt`；`Ctrl+-`（主键盘 `-` 或小键盘 `-`）与 `Ctrl+0`（主键盘或小键盘 `0`）须不带 `Shift`，分别减少 `1 pt` 与恢复默认 `15 pt`。字号保持 `6–96 pt` 范围；修改即时重建字体并按新单元尺寸重排活动终端网格，成功保存到当前配置，设置面板/查找/选择器开启或 IME 预编辑不触发缩放。重复请求到达边界或已是默认值时无操作。该快捷键不发送给 shell，不改变字体族、行高倍率或历史上限；保存或重建失败时恢复旧字号与布局。真机验证限于普通单标签，多标签、停放恢复与其他 DPI 仍待专项覆盖。
- **JSON 配置**：首次运行生成配置；支持选择终端配置、配置内环境变量覆盖、原子保存与加载时校验。
- **新标签终端配置选择器（早期增量）**：`Ctrl+Shift+N` 在窗口底部列出当前配置中的终端；默认预选当前标签的配置。可用 `↑/↓`（首尾循环）、`Home/End` 选择，`Enter` 创建独立标签，`Esc` 取消且保留原会话。新标签记住实际使用的配置，随后 `Ctrl+Shift+T` 沿用该标签的配置；面板中的普通字符不会进入 shell。
- **内联设置面板（早期增量）**：`Ctrl+,` 在当前窗口底部打开设置，可调整字号、行高、内边距、光标样式、选中即复制、光标闪烁、回滚缓冲上限、字体族、配色和右键粘贴；外观与历史上限在保存成功后应用，变更原子写入当前配置，保存或字体重建失败时回滚并显示错误。字体项只列出本机字体库识别为等宽的字体，修改后通过实际字体重建与布局度量生效；字号也可在终端用上述键盘缩放，两者写同一字段并保留另一字段的设置。配色项可在内置的暗色、亮色与高对比度预设间切换，保存后即时重着色活动与后台会话的现有单元格，重启继续使用保存的预设。调低上限可即时裁掉现有会话的较旧历史，调高只对后续输出开放容量；终端进程保持运行，`Esc` 关闭面板并返回终端。默认关闭的“右键粘贴”是独立可选项：开启并保存后，在活动终端网格内且右键未交给应用的鼠标上报时，单次右键将文本剪贴板按与 `Ctrl+V` 相同的编码和括号粘贴路径送入活动 shell；它不开启选中即复制、不改变指针事件路由，也不在标签栏、设置、查找或选择器中触发。设置列表下方的“导入 WT 配置”由 `Enter` 进入只读预览：`PageUp/PageDown` 每次滚动十行（不足十行时按实际余量），`Home/End` 到顶底；浮层内 `Enter` 才显式保存候选，`Esc` 取消且不写 RustShell 或 Windows Terminal 配置。保存后设置面板显示“已保存；重启后应用外观与会话设置”，现有标签继续按当前运行参数绘制，重启后加载候选；也可在设置面板内再次打开预览。其下“自定义颜色”以 `Enter` 打开独立配色编辑器：可在前景、背景、光标、选区与 ANSI 0–15 共 20 个角色间移动，以 `Tab`/`Shift+Tab` 循环 R/G/B 通道，用 `←`/`→` 将当前通道加减 `16` 并钳制在 `0…255`，每次有效修改立即原子保存并重着色现有及后台终端，`Enter`/`Esc` 返回设置面板。编辑器只改所选通道，保留其它角色与完整自定义主题；保存失败走设置事务回滚旧颜色并显示错误。除逐通道步进外，浏览态按 `E` 或 `F2` 可打开当前角色的十六进制文本草稿：键入数字或 `a–f`（大写按小写处理），`#` 仅可作开头，`Backspace` 删除；输入态的方向键与 `Tab` 不改选角色、通道或提交草稿。`Enter` 接受可选的 `#` 与 3 或 6 位色值、将缩写扩展为规范小写 `#rrggbb` 并沿用同一原子保存/重着色路径；等价于当前规范色时不写盘，长度错误或非法字符显示错误且保留草稿，`Esc` 取消草稿。浏览态按 `R` 把当前所选角色还原为打开编辑器时捕获的入口颜色，保留其他角色已经提交的修改和主题内部名称；它不是恢复整套预设。重复还原已等于入口规范色的角色不写盘、不重着色，失败或未捕获的基线不修改设置；十六进制草稿获得焦点时 `R` 仍作为一个普通输入字符校验，不触发还原。编辑器在浏览态支持有界的整主题多级撤销/重做：`Ctrl+Z` 撤销，`Ctrl+Y` 或 `Ctrl+Shift+Z` 重做。每次通过逐通道步进、`R` 角色还原或有效十六进制提交成功保存并重着色的变化记为一个步骤，撤销/重做恢复该步骤另一侧的完整主题配置，而不是只反向修改一个角色。最多保留 32 步撤销历史和对应的重做分支；撤销后新提交会清空旧的重做分支，旧条目按上限淘汰。无可用步骤、边界步进、无效或等价提交不入栈；新动作的保存失败回滚当前主题与磁盘字节，也不移动历史游标。历史只在本次打开的子编辑器中存在，`Enter`/`Esc` 关闭或进程重启后丢弃，不写入配置文件；重开时保留已保存主题但从零计数。`R` 的入口快照独立于历史。十六进制草稿输入态忽略这些组合，文本和草稿保持不变。尚无颜色拾取器或独立主题文件导入/导出。
- **Windows Terminal 导入（FR-10 早期增量）**：配套命令行程序只读解析 Windows Terminal 的 JSONC 配置，映射静态终端、字体、配色等已支持字段，预览或显式写入独立的 RustShell 配置；动态配置、动作/键位等尚未支持的项目会逐项报告。发布版另在十二项设置下提供“导入 WT 配置”预览入口：`Enter` 打开带来源与分类计数的可滚动预览浮层，可再次打开、滚动、取消或显式保存候选到隔离的 RustShell 配置；保存的候选供新标签选择器使用，外观与会话设置重启后生效，源 Windows Terminal 文件保持只读。

## 环境要求

- Windows 10 版本 1809 或更高（ConPTY）。
- Rust 1.88 或更高；本机验证使用 Rust 1.100.0、MSVC 工具链。
- 新 GPUI 壳需要可用的 Windows 图形环境及 GPUI 的 Windows 依赖；legacy 壳默认使用 `wgpu` 的 Windows 后端。配置字体默认 `Cascadia Mono`，没有该名称时使用字体系统的可用回退。
- 仅限 Windows 桌面；Linux/macOS 尚未移植。

## legacy 壳构建与运行

```powershell
# 构建优化版
cargo build --release -p rustshell-desktop

# 运行默认终端配置
.\target\release\rustshell-desktop.exe

# 指定配置或终端配置
.\target\release\rustshell-desktop.exe --config .\my-settings.json --profile cmd
.\target\release\rustshell-desktop.exe --list-profiles
.\target\release\rustshell-desktop.exe --help
```

依赖已经缓存时，可在各条 Cargo 命令后加 `--offline`，无需访问 crates.io。

从源码直接运行可用 `cargo run --release -p rustshell-desktop`。`--config` / `--profile` 等选项要放在 Cargo 的分隔符之后，例如 `cargo run -p rustshell-desktop -- --profile powershell`。

## 配置

默认配置文件是 `%APPDATA%\RustShell\settings.json`，首次启动时写入完整默认值。新 GPUI 壳在 **模态弹窗** 中修改前述十项，修改即时保存并在成功路径上应用；legacy 壳才使用下文的内联底部设置面板与十二行列表。两者共享配置模型，但并非所有 legacy 字段都在新壳已接入，且均不声称配置文件热重载。以下为 legacy 壳的配置与交互细节。

下面是一个可工作的最小自定义示例：只覆盖部分字段，未写的字段取默认值。`%SystemRoot%` 等环境变量会在加载时展开。

```json
{
  "version": 1,
  "default_profile": "powershell-env",
  "auto_discover_profiles": true,
  "appearance": {
    "font_family": "Cascadia Mono",
    "font_size": 15.0,
    "line_height": 1.34,
    "padding": 10.0
  },
  "terminal": {
    "scrollback": 10000,
    "cursor_style": "beam",
    "copy_on_select": false,
    "right_click_paste": true
  },
  "profiles": [
    {
      "id": "powershell-env",
      "name": "Windows PowerShell（自定义环境）",
      "program": "%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
      "args": ["-NoLogo"],
      "cwd": "%USERPROFILE%",
      "env": {
        "RUSTSHELL_PROFILE": "powershell-env"
      }
    }
  ]
}
```

- `appearance.font_family`、`font_size`、`line_height`、`padding` 分别控制字体族、字号、行高倍率和单元格内边距；旧配置缺少 `line_height` 时使用默认值 `1.34`。字体族必须非空；内联设置中的列表来自运行时本机字体库的等宽族名，按字体族名排序。指定名称不可用时由字体系统回退，不等同于已验证该配置指定字体的全部字形覆盖。直接编辑字体族或从外部替换配置仍需重启。
- `appearance.font_size` 默认 `15`，允许 `6–96 pt`，行高倍率是相对字号的比例。终端获得输入焦点时，`Ctrl+=` / `Ctrl+-` 可按步长增减并即时保存，`Ctrl+0` 恢复默认值；设置面板的“字号”与快捷键共用配置，下次启动采用最后成功保存的字号。缩放按当前窗口的缩放因子重建字形并重算可用网格，不切换系统 DPI 或显示器。
- `appearance.theme` 可设置 `foreground`、`background`、`cursor`、`selection` 和 `palette`（16 个 ANSI 颜色，支持 `#RRGGBB` 或 `#RGB`），首次启动默认为暗色。内联设置中的“配色”在内置 `dark`、`light`、`contrast` 三套预设间切换：暗色使用黑色背景与柔和前景；亮色使用暖纸色背景、深色前景及适配亮底的语句色；高对比度使用黑底、白/亮黄前景及高亮 ANSI 色。保存预设会更新当前配置的 `appearance.theme`（含光标、选择与 16 色表），不只改变默认前景/背景；后台已停放终端随后切换时也继承新预设。完整颜色不再等于三套预设时显示“自定义”，仍可循环回内置预设；也可从第十二行“自定义颜色”进入逐通道编辑器，调整前景、背景、光标、选区及 16 个 ANSI 颜色，保存后即时重着色活动与后台会话。编辑器的 `R` 仅把当前角色还原到本次打开时的颜色，不改其他已编辑角色或主题名；草稿输入态的 `R` 是待校验的文本。直接修改配置文件或从外部替换主题仍需重启。整主题撤销/重做历史只存在于当前编辑器会话，不写入配置；成功步进、角色还原与十六进制提交可进入历史，关闭子编辑器或重启后清除。
- `cursor_style` 支持 `block`、`beam`、`underline`。`terminal.cursor_blink` 默认 `false`，开启后由应用定时器驱动光标显示/隐藏，也可在设置面板切换；周期固定约 530 ms。仅在已聚焦、未遮挡、处于实时视口且没有设置面板、查找或 IME 预编辑时运行，输入与输出活动会恢复显示并重置计时。
- `terminal.scrollback` 是保留的历史行数上限，默认 `10000`，配置接受不超过 `1000000` 的非负整数。用内联设置面板可按 `1000` 行步进即时调整（钳位到 `0…1000000`），保存成功后作用于活动会话和后台已停放会话，无需重启；降低上限立即裁剪较旧历史并夹紧视口，提高上限只给后续输出增加空间，不恢复已丢弃的行。更改上限会清除相关选择，后台标签的缓存查找也会失效并在下次使用时重建。直接编辑配置文件仍需重启；旧会话配置或经 CLI 导入的配置在新建会话或重启后生效。
- `terminal.right_click_paste` 未写时默认 `false`，保持旧配置的右键行为；内联设置第十项“右键粘贴”可切换并即时保存。开启后，活动终端未退出、没有打开的查找/设置/选择器，且该右键不被应用送往终端鼠标上报（包括未启用上报，以及按住 `Shift` 临时旁路上报）时，活动终端网格内的一次右键会读取文本剪贴板，复用 `Ctrl+V` 的换行规范化和括号粘贴路径。它不改变本地左键选择规则，也不在标签栏、设置、查找、选择器或终端外区域触发，不因开关而启用 `copy_on_select`；修改配置文件仍需重启。
- `profile.env` 会合并到继承的父进程环境中；同名变量按 Windows 规则不区分大小写。`cwd` 指向不存在的目录时会阻止该会话启动并给出错误。
- 加载失败时保留原文件，不回写默认值。可通过 `--config` 隔离实验配置。

### 导入 Windows Terminal 配置

`rustshell-config.exe` 提供独立控制台入口，不需要启动图形窗口；发布版桌面也能通过 `Ctrl+,` → 选择“导入 WT 配置” → `Enter` 预览，浮层内 `Enter` 才保存到启动时的 RustShell 配置（`Esc` 取消）。两条入口都只读取源 Windows Terminal 文件，图形预览与写入细节及真机证据见下文“Windows Terminal 图形导入”。CLI 示例：

```powershell
# 只预览：读取 WT 设置，不创建或改写目标文件
.\target\release\rustshell-config.exe import-wt --source "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json"

# 将导入候选写入独立的 RustShell 配置；已有无关终端配置保留
.\target\release\rustshell-config.exe import-wt --source .\wt-settings.json --config .\imported-settings.json --write

# 查看导入后的终端及星标默认项
.\target\release\rustshell-config.exe list-profiles --config .\imported-settings.json
```

当前映射静态 `commandline`、`startingDirectory`、`hidden`、`guid`、字体 `face`/`size`，以及默认静态终端的 `cursorShape`、`colorScheme`、全局 `copyOnSelect` 和可解析的 `schemes`。导入的终端 ID 为 `wt-<guid>`（旧式数组为 `wt-profile-<序号>`），再次导入同一 ID 会替换该导入项，不删除其他终端。源文件始终只读；`--source` 与 `--config` 指向同一文件、源 JSONC 无效或目标写入失败时返回错误，不破坏已有目标配置。

尚未支持动态 `source`（例如已安装的 PowerShell/CMD 包）、`actions`/`keybindings`、`themes`、透明度/亚克力/背景图及其他外观选项；这些项会在报告中列出并跳过，而不是执行或猜测其行为。如果 WT 默认终端无法静态导入，保留 RustShell 原来的默认终端；引用未定义配色的项回退默认颜色并给出提示。这不是 Windows Terminal 设置的完整兼容层，也不会修改 Windows Terminal 文件。

### Windows Terminal 图形导入（早期增量）

图形入口位于设置列表最下方，不是第十一个可调设置项：它沿用窗口加载时的配置路径与源 Windows Terminal 设置路径。`Ctrl+,` 打开设置，`End`（或向下）移到“导入 WT 配置”，`Enter` 生成**内存候选**并打开可滚动的只读预览；再次打开会重新读取源文件。预览按“已导入 / 未支持 / 注意”分组显示条目；浮层内 `PageUp/PageDown` 每次滚动十行（不足十行时按实际余量），`Home/End` 到顶底，`Esc` 取消，`Enter` 显式原子保存到隔离的 RustShell 配置。保存后会清除待处理候选、刷新设置与下一次新标签选择器使用的配置；当前已经运行的标签及其配色、字体和 shell 不热切换，重启后才使用保存的外观、终端默认、选中即复制和终端列表。再次打开只会读取源文件，不自动写入。此入口是受控的静态映射与预览，不是任意 Windows Terminal 设置的完整 GUI 编辑器；保存失败或源文件损坏时的图形错误路径、动态 `source` 和全部 schema 仍按下述边界验收。

## 交互

| 操作 | 行为 |
| --- | --- |
| 鼠标左键拖动 / 双击 / 三击 | 选择文本范围 / 选词 / 选整行；有选中文本时 `Ctrl+C` 复制，否则发送中断 |
| `Ctrl+Shift+C` / `Ctrl+Insert` | 复制选中文本 |
| `Ctrl+Shift+V` / `Ctrl+V` / `Shift+Insert` | 粘贴文本 |
| 鼠标滚轮 | 应用开启鼠标上报时发送滚轮事件；否则在回溯历史与当前屏幕间滚动；备用屏幕且开启 `1007` 时发送方向键；按住 `Shift` 时走本地选择/滚动 |
| `Ctrl+Shift+↑` / `Ctrl+Shift+↓` | 正常屏幕中在当前回溯视口逐行上滚 / 下滚，保持视口偏移且不向应用发送这些键；备用屏幕中不滚动本地历史 |
| `Shift+PageUp` / `Shift+PageDown` | 正常屏幕中每次上翻 / 下翻一页回溯（`Ctrl+Shift+PageUp/PageDown` 同样有效）；不向应用发送这些键 |
| `Ctrl+Shift+Home` / `Ctrl+Shift+End` | 正常屏幕中跳到回溯历史顶部 / 返回底部实时视口；不向应用发送这些键 |
| 回溯浏览后发送输入 | 用户按键、文本、粘贴或控制输入写入应用前自动回到底部并恢复实时光标；应用主动产生的输出不强行拉回正在浏览的历史 |
| 应用鼠标模式 | 应用启用 `1000` / `1002` / `1003` 与 SGR `1006` 时上报按下、松开、拖动、移动和滚轮；`Shift` 保持本地选择 |
| 调整窗口大小 | 按新客户区重新计算行列，重排网格、更新 GPU 表面并通知 ConPTY / shell |
| 中文输入 | 使用系统输入法与候选窗；组合文本在预编辑期间带下划线 |
| `Ctrl+Shift+N` | 打开新标签终端配置选择器，预选当前标签实际使用的配置；配置面板或查找的模态路由不会泄漏输入 |
| 选择器中 `↑` / `↓`、`Home` / `End` | 在已配置的终端之间移动高亮；上下键首尾循环 |
| 选择器中 `Enter` / `Esc` | 用高亮配置创建独立终端标签并设为活动 / 取消并返回原会话；字母等普通输入不会进入 shell |
| `Ctrl+Shift+T` | 新建标签页，沿用当前终端配置；首个新标签页出现时显示顶部标签栏 |
| `Ctrl+Shift+W` | 关闭当前标签页；其中进程仍在运行时先弹出原生确认框。仅剩一个标签时关闭窗口 |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | 切换到下一个 / 上一个标签页并首尾循环 |
| `Alt+1` … `Alt+9` | 有多个标签页时，切换到对应序号的标签页 |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | 将当前活动标签向左 / 向右移动一个相邻槽位，不切换到其他标签；已在最左 / 最右时保持不动，不首尾环绕，原 shell 继续运行并保持活动 |
| 标签栏左键点击 / 拖动 / 中键 | 左键点击切换标签；按住左键横向拖过其他槽位时重排标签顺序，不改变各标签的 shell、parked 状态或活动标签归属；中键关闭指向的标签（运行中的进程仍先确认），当前标签或后台标签均可关闭 |
| 标签栏左 / 右箭头 | 只在对应方向还有隐藏标签时显示；左键点击激活紧邻当前窗口的上一项或下一项隐藏标签，并平移让该标签完整可见。箭头不改变模型中的标签顺序，也不关闭或重建会话 |
| `Ctrl+Shift+F` | 打开或关闭会话内查找；查询通过系统输入法或键盘录入 |
| `Enter` / `F3` / `↓`，`Shift+Enter` / `Shift+F3` / `↑` | 跳到下一个或上一个命中并自动滚动；首尾循环 |
| 查找中 `Esc` / 再次 `Ctrl+Shift+F` | 关闭查找并把键盘交还给终端 |
| `Ctrl+,` | 打开或关闭内联设置面板；面板打开期间键盘输入不再发送给 shell |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | 增加 / 减小 / 重置活动窗口字号（`1 pt` 步进、`6–96 pt`、默认 `15 pt`）；增加可用主键盘 `=` 或小键盘 `+`（可加 `Shift`），减小与重置可用主键盘或对应小键盘键且不加 `Shift`，不可加 `Alt`；保存成功时即时重建字体并重排活动终端，模态打开或 IME 预编辑期间不触发，失败保留旧布局 |
| `Ctrl+Shift+Home` / `Ctrl+Shift+End` | 在普通屏幕跳到当前保留历史的最旧 / 最新一行；与设置或查找面板的键盘路由分开 |
| `Ctrl+Shift+K` | 仅普通屏幕：本地丢弃已保留的回溯历史，清除选择并把视口返回实时底部；当前屏幕内容与配置的缓冲上限不变，也不向 shell 发送字节。空闲时重复按下无变化；备用屏幕或设置/查找等模态期间不执行 |
| 活动终端网格中右键 | `terminal.right_click_paste` 默认关闭；开启并保存后，对不交给应用鼠标上报的右键（未启用上报或按住 `Shift` 临时旁路），执行一次与 `Ctrl+V` 相同路径的文本粘贴。应用鼠标上报开启时，未按 `Shift` 的普通右键仍归应用；不适用于已退出会话、模态面板、标签栏或终端外区域 |
| 设置面板中在“回滚缓冲”按 `←` / `→` | 每次减少 / 增加 `1000` 行，范围 `0…1000000`；保存成功后即时调整活动与后台已停放会话，面板显示千位分隔 |
| 设置面板中 `↑` / `↓`、`Home` / `End` | 移动当前设置项 |
| 设置面板中 `←` / `→` | 减小 / 增大字号、行高、内边距或切换字体族，或切换光标样式、选中即复制、光标闪烁、配色与右键粘贴；字体族按系统等宽字体清单循环，配色在暗色/亮色/高对比度间循环，保存成功后按需重排或重着色，失败时保留原设置并显示错误 |
| 设置面板中 `Enter` / `Space` | 切换当前离散项（光标样式、选中即复制、光标闪烁、右键粘贴），也可进入“导入 WT 配置”预览或“自定义颜色”编辑器；连续项由左右键调整 |
| 设置面板中 `Esc` | 关闭面板并把键盘交还给终端 |
| 自定义颜色编辑器中 `↑` / `↓`、`Home` / `End` | 在 20 个颜色角色间循环或到首尾；只保留十行滚动窗口，始终显示选中角色 |
| 自定义颜色编辑器中 `Tab` / `Shift+Tab` | 正向 / 反向循环 R、G、B 三个通道，保留所选角色 |
| 自定义颜色编辑器中 `←` / `→` | 当前角色当前通道减 / 加 `16`，范围 `0…255`；有效修改即时原子保存并重着色活动及后台会话，边界无操作，失败回滚并显示错误 |
| 自定义颜色编辑器中 `E` / `F2` | 从浏览态打开当前角色的十六进制文本草稿，不提交或改变当前颜色；`Ctrl`/`Alt` 和弦不写入草稿 |
| 十六进制草稿中输入、`Backspace` / `Enter` / `Esc` | 数字与 `a–f` 可输入（大写按小写处理），`#` 仅接受在开头；其他字符显示错误并保持草稿。`Backspace` 删除并更新草稿；`Enter` 接受可选的 `#` 加 3 或 6 位值，缩写展开并规范化为小写 `#rrggbb`。等价规范色不写盘；有效改色即时原子保存并重着色活动及后台会话，失败回滚并显示错误。`Esc` 只取消录入并回到浏览态，不写盘，不关闭设置面板 |
| 自定义颜色编辑器浏览态 `R` | 仅把当前角色还原为打开子编辑器时的入口颜色；其他角色的已保存编辑与主题名保留。有效变化即时原子保存并重着色活动与后台会话，保存失败回滚；已是入口色（含等价 RGB 的规范形式）时不写盘、不重着色。草稿输入态不触发此动作，`R` 按非法或合法十六进制字符处理；关闭后重新进入才捕获新快照 |
| 自定义颜色编辑器浏览态 `Ctrl+Z` / `Ctrl+Y` 或 `Ctrl+Shift+Z` | 撤销 / 重做整份主题的上一次成功提交；每次步进、角色还原或有效十六进制提交各计一步，最多保留 32 步。新提交丢弃旧重做分支；无可撤销/重做步骤时不写盘，保存失败保留当前主题、磁盘字节与历史游标；十六进制草稿输入态不触发这些组合 |
| 自定义颜色编辑器中 `Enter` / `Esc`（浏览态） | 返回仍打开的设置面板，已保存颜色保留；`Ctrl+,` 仍直接关闭设置面板 |

查找为单行字面量查询，最长 256 个字符；查询全为小写时忽略大小写，含大写字符时按原样匹配。复制行为可在配置或设置面板中切换。当前是单窗口、多标签；同一时刻只显示活动标签，可用鼠标在可见槽位间拖动或用上述键盘快捷键移动标签重排。标签栏超出可用槽位时不是连续像素滚动或自动缩窄，而是以固定宽度槽位显示窗口的一段，使用左右箭头平移；尚无拖出为独立窗口或分屏。新标签选择器可消费启动时已加载的终端配置并让后续 `Ctrl+Shift+T` 继承所选配置；它不编辑配置列表。内联设置面板目前有十二项，包括默认关闭的可选右键粘贴，并在末尾提供 Windows Terminal 导入预览/保存与自定义颜色编辑入口；配色可循环内置预设，也可逐通道调整 20 个角色、在所选角色上用键盘直接输入十六进制色值，或在浏览态撤销/重做已成功保存的整主题变化，完整配置不再匹配预设时显示“自定义”。颜色拾取器、独立主题文件导入/导出、字体搜索或逐字形配置、图形化终端配置编辑/新增/排序与配置热重载仍属于后续工作。

## 架构

```text
rustshell-desktop (bin)
  ├─ winit 窗口 / 输入 / IME / 剪贴板
  ├─ wgpu + glyphon 渲染与单元格布局
  └─ App：把输入、PTY 输出、终端核心、配置连接起来
          │
          ├── rustshell-term-core ── alacritty_terminal / VTE
          ├── rustshell-pty-windows ── ConPTY / CreateProcessW
          └── rustshell-settings ── JSON 持久化与校验
```

| 目录 | 职责 |
| --- | --- |
| [`apps/rustshell-desktop`](apps/rustshell-desktop) | 可执行程序、窗口、输入、GPU 渲染与会话协调 |
| [`crates/term-core`](crates/term-core) | 独立于界面的终端解析、网格、选择、快照和主题解析 |
| [`crates/pty-windows`](crates/pty-windows) | ConPTY 生命周期、进程启动、输入/输出和尺寸同步 |
| [`crates/settings`](crates/settings) | 配置模型、发现终端配置、验证和原子保存 |
| [`docs/architecture`](docs/architecture) | 架构决策记录 |
| [`docs/milestones`](docs/milestones) | 里程碑范围和验收记录 |

设计取舍见 [ADR-0001：Rust 原生 Windows 终端](docs/architecture/0001-native-rust-windows-terminal.md)；复现步骤和数据见 [测试与性能记录](docs/testing.md)。

## 验证

```powershell
# 单元测试与真实 ConPTY 进程测试
cargo test --workspace

# 无额外依赖的终端核心微基准（release）
cargo run --release -p rustshell-term-core --example terminal_bench

# 真实的 16 MiB ConPTY 输入压力测试（默认忽略，约需数十秒）
cargo test --offline -p rustshell-pty-windows --test large_input -- --ignored --nocapture

# 发布版 CPU 侧时延：每个 shell 120 个真实键盘样本 + 300 行输出突发
.\scripts\measure-latency.ps1 -Samples 120 -TerminalProfile pwsh

# 发布版静止窗口空闲 CPU 与重绘门禁：预热 20 秒后采样 300 秒
.\scripts\measure-idle.ps1 -DurationSeconds 300 -WarmupSeconds 20 -SampleSeconds 5

# 发布版真实 GUI 生命周期烟测：缩小、放大、最大化、还原、鼠标拖角，并核对 ConPTY 尺寸事件与截图
.\scripts\smoke-resize.ps1

# 发布版真实滚轮烟测：普通会话回溯/回底、应用上报与 Shift 本地旁路
.\scripts\smoke-scrollback.ps1

# 发布版真实多标签烟测：新建、后台输出、键盘/鼠标切换、关闭确认与中键关闭
.\scripts\smoke-tabs.ps1

# 发布版真实设置面板烟测：键盘调整、即时保存、关闭后 shell 存活、重启读取
.\scripts\smoke-settings-panel.ps1

# 发布版真实光标闪烁烟测：默认关闭、设置开启与重启、呈现帧交替/输入重置、模态暂停、关闭后静止
.\scripts\smoke-cursor-blink.ps1

# 发布版真实键盘回溯烟测：九次本地视图快捷键动作、零按键泄漏、输入自动回底及真实退出
.\scripts\smoke-viewport-keys.ps1

# 发布版真实滚回上限烟测：即时裁剪/保留、提高后新输出填充、二次裁剪、重启读回与退出
.\scripts\smoke-scrollback-limit.ps1

# 发布版真实配色设置烟测：九项面板、暗色/亮色/高对比度循环、现有 GPU 单元格重着色、保存值/重启读回与原生关闭
.\scripts\smoke-theme-settings.ps1

# 发布版真实字体设置烟测：等宽字体清单、GPU 重建/布局度量、只读保存失败回滚、重启读回
.\scripts\smoke-font-settings.ps1

# 发布版真实交互式粘贴矩阵：ShellKind 可选 pwsh、powershell、cmd、bash
.\scripts\smoke-interactive-paste.ps1 -ShellKind powershell -ResultDirectory target\interactive-paste-powershell
.\scripts\smoke-interactive-paste.ps1 -ShellKind cmd -ResultDirectory target\interactive-paste-cmd

# 发布版真实键盘协议烟测：13 组修饰键 + Ctrl+F12 结束标记，核对探针收到的原始 VT 字节
.\scripts\smoke-keyboard-protocol.ps1

# 发布版真实焦点切换烟测：应用与独立窗口来回切换，核对模式 1004 的原始焦点报告
.\scripts\smoke-focus-reporting.ps1

# 发布版多标签焦点烟测：三个独立探针、窗口失焦/回焦、标签切换与关闭，核对逐进程原始报告
.\scripts\smoke-tabs-focus.ps1

# 发布版多标签重排烟测：默认以真实鼠标拖动活动/后台标签，核对顺序、各 shell PID 与关闭回收
.\scripts\smoke-tabs-reorder.ps1

# 同一脚本的真实键盘模式：活动标签相邻移动、两端边界不环绕，核对原 shell、点击路由与关闭回收
.\scripts\smoke-tabs-reorder.ps1 -InputMode Keyboard

# 发布版新标签终端配置选择器：三配置导航/模态字符隔离/原始报告核对/确认 Beta 与继承
.\scripts\smoke-profile-picker.ps1

# 发布版固定容量标签窗口烟测：真实七探针、左右边缘箭头、隐藏标签路由、中键关闭与拖拽重排
.\scripts\smoke-tab-overflow.ps1

# 发布版本地清空回溯烟测：真实 Ctrl+Shift+K，保留实时屏幕、重复无操作、空历史边界与原始输入隔离
.\scripts\smoke-clear-scrollback.ps1

# 发布版右键粘贴烟测：默认忽略、十项设置开启、原始括号探针字节核对、保存后重启右键粘贴
.\scripts\smoke-right-click-paste.ps1

# 发布版字号缩放烟测：真实快捷键、只读失败回滚、即时度量重排与重启读回
.\scripts\smoke-font-zoom.ps1

# 发布版 Windows Terminal 图形导入：受控源文件、预览滚动/取消/保存、源只读、候选重启生效
.\scripts\smoke-wt-import.ps1

# 发布版自定义配色编辑器：逐通道保存、现有终端即时重着色、重启读回
.\scripts\smoke-theme-editor.ps1

# 发布版十六进制配色录入：三位缩写/六位值、等价无写入、非法草稿取消、即时重着色与重启读回
.\scripts\smoke-theme-hex.ps1

# 按角色还原入口快照：保留其他修改、等价无写入、草稿 R 当普通字符、重启只读复核
.\scripts\smoke-theme-reset.ps1
.\scripts\smoke-theme-history.ps1
```

alpha.8 默认测试 **167 项**全部通过，另有 1 项显式资源压力测试默认 ignored；其中旧壳 117 项、新 GPUI 前端 49 项（alpha.7 的 160 项记录保留在历史测试段；新增 Starship 路径探测、受支持 PowerShell 启动计划、参数旁路、内嵌三套配色令牌与原子受管文件测试，以及设置预设往返、SpaceX 四档选择持久化和旧本地草稿 `orbit` 别名迁移的模型覆盖）。新增 11 项纯窗格布局/快捷键测试覆盖二轴递归分割、独立窗格编号、几何方向聚焦、缩放保留布局、各方向扩大活动窗格、比例限制、全树均分、关闭折叠与邻格激活、8 个上限及 AltGr 文本保护；真实 GPU/PTY 行为见 §2.41。以下旧桌面壳的测试、烟测与数值仅作历史对照，不能当作 alpha.8 公开发布或真机重验记录。既有 GPUI 模型/视图测试包含应用级快捷键与窗口控制、裸空格 ASCII 编码及控制修饰语义、颜色对比、弹层尺寸/可见项/上下翻转化、两列十一项设置模型、字体与配色下拉菜单、真实窗口活跃状态下的光标闪烁相位、更新清单与版本比较、重定向安全、文件替换与失败恢复、标题栏品牌 PNG 内嵌及 38 px 组合高度关系；更新模块另有 9 项单测。以下旧桌面壳的测试、烟测与数值仅作历史对照。以下覆盖核心解析/快照/选择/查找/鼠标协议与显式启用的焦点上报、ConPTY 真实子进程输入输出与环境覆盖、配置发现/校验/原子保存、Windows Terminal JSONC 导入与 CLI 隔离写回、图形导入预览的候选/计数保留、限定十行的滚动夹紧、空报告说明、源读取拒绝错误、预览浮层的滚动/保存/失败/窄网格以及设置导入入口的十二行布局、自定义颜色编辑器的 20 角色/3 通道循环与编号覆盖、单通道 ±16 钳位/规范化十六进制/原子修改/预设识别恢复、单角色还原到入口快照且保留其它已提交角色与主题名/重复及未变化惰性/未捕获与坏基线拒绝、缩写与畸形色值拒绝、十行滚动和失败/紧凑布局、十六进制录入草稿仅接受开头 `#` 与大小写数字/字母、拒绝键与超长输入保留草稿、Backspace 清除错误、取消不改角色与通道、三或六位提交的规范小写与缩写展开、等价规范色不写盘、恢复原色重新识别预设、仅改目标角色且保留主题名和配置合法性、桌面连击/滚轮、退出通知、标签页状态/标题逻辑、标签跨槽位重排夹紧与键盘相邻移动/边界保持、固定容量标签窗口的完整页/追加/活动右侧保留/最小平移/负向夹紧/空与收缩模型及缩放后边缘箭头命中、普通屏幕清空回溯保留可见快照/重置视口与选择/限额不变/重复无操作/备用屏无副作用、新标签配置选择器的预选/循环/回退/空列表/取消与重开及覆盖层选择样式/预留八行滚动/窄网格、设置面板十二项状态/调整/覆盖层布局、键盘字号缩放的一分步进/上下界/默认值重置/无变化与仅改字号/物理键及 Shift 与 AltGr 边界、可选右键粘贴的默认关闭/仅右键启用/旧配置兼容与保存重载、三种配色预设的默认值/校验/循环选择/现有与后台终端重着色、字体族循环与默认值回退、光标闪烁定时/活动重置/停止恢复、运行中回滚上限的裁剪/增长/备用屏/选择失效与活动及 parked 同步、回溯页/顶底导航边界及键盘快捷键作用域，、整主题多级撤销/重做栈的完整快照/32 步上限与最旧条目淘汰/新分支清空重做/零深度无操作/保留入口基线、浏览态历史快捷键要求 Ctrl 并区分与排除 Shift、Alt、Super、非 Y 字母及全角字符，以及命名键的修饰参数与 AltGr 文本保持；配置继承和多个独立 Beta 进程由下述真实 GUI 矩阵核对，没有完整应用的专用继承单测。发布版已用真实系统键盘对 PowerShell 7、Windows PowerShell、CMD 各收集 120 个单键样本并发送 300 行输出命令：`input_to_submit` p95 为 2.59–3.09 ms，p99 为 2.82–13.65 ms；其中 `pwsh` 本轮出现两个约 11–16 ms 的输入到输出离群点（共 120 个样本）。这是 CPU 侧“输入→GPU 提交入队”的观测，不是显示扫描输出时延。鼠标路径另有发布版真实输入烟测：三行拖选/复制/透传、双击选词、三击选行，以及应用鼠标上报的左/右/中键、拖动、滚轮 SGR 字节核对。窗口路径已用发布版真实 GUI 跑完整生命周期：两轮都从 `936×599` 缩/放到 `1256×819`，最大化到 `1904×1072`、还原回 `1256×819`，再由系统鼠标输入拖右下角到 `1106×735`；每轮 24 个一致的 ConPTY 尺寸事件，最终网格 `79×33`，截图显示 shell 内尺寸标记连续更新且无截断、重叠或异常遮挡。真实滚轮路径也已跑两轮 release 烟测：普通会话到达历史顶部并回到底部；开启鼠标上报时，普通向上滚轮只交付两个 SGR 报告，`Shift` 滚轮只在本地上滚到顶再回底、零报告泄漏到子进程。多标签路径在发布版连续两轮通过 20 项断言：真实按键创建/切换标签，两个交互式 `pwsh` 拥有不同 PID 且后台标签继续完成输出，鼠标点击切换、关闭确认的取消与确认、中键关闭后台标签以及最终正常退出均验证；截图确认标签栏高亮、标题和退出后单会话布局。设置面板在发布版连续两轮通过真实系统键盘验证：打开后字号 `15 → 16`、行高 `1.34 → 1.39`、光标 `block → beam`、选中即复制 `关 → 开`，逐项从磁盘读回原子保存结果；`Esc` 关闭后真实粘贴的命令仍由原 PowerShell 执行并写出标记，重启后重新打开面板显示相同值，两次运行退出码均为 0、stderr 为空。原始记录、配置与截图见 [测试与性能记录](docs/testing.md) 2.10 及[设置面板证据](docs/evidence/settings-panel/run2/result.json)。真实剪贴板交互粘贴矩阵也在同一最终 release 上连续通过：PowerShell 7、Windows PowerShell、CMD、Git Bash 各 3 次；四种入口都由真实系统 `Ctrl+V`、`Enter` 驱动，shell 自己写出的两行 ASCII/中文报告、Enter 前后的标题标记与正常退出（退出码 0、stderr 空）一致。前三种在 Enter 前已执行两条报告命令、最后一条标题命令待 Enter；Git Bash 的报告则在 Enter 后才出现。统计、字节差异、截图观察与边界见 [测试与性能记录](docs/testing.md) 2.4 和[矩阵摘要](docs/evidence/interactive-paste-matrix/matrix-summary.json)。键盘协议也经发布版两轮真实系统 `SendInput` 闭环：向专用原始 VT 探针发送 13 组 Ctrl/Shift/Alt 命名键及 `Ctrl+F12` 标记，两轮实际收到的 86 字节均与期望十六进制逐字节一致，随后探针正常退出、应用以 `Enter` 正常关闭，退出码 0、stderr 为空；方法与原始记录见 [测试与性能记录](docs/testing.md) 2.11 和[键盘协议运行 1](docs/evidence/keyboard-protocol/run1/keys-result.json)。焦点上报也在同一 release 上完成两轮真实系统输入验证：报告探针启用模式 1004 后，应用与独立窗口之间连续四次切换，探针两轮都逐字节收到 `out → in → out → in` 的 12 字节（十六进制 `1b5b4f1b5b491b5b4f1b5b49`），与应用内部四个焦点事件一致；第一枚 Enter 由探针消费后应用正常显示退出提示，第二枚 Enter 使应用正常退出，退出码均为 0。详见 [测试与性能记录](docs/testing.md) 2.12 和[焦点上报运行 1](docs/evidence/focus-reporting/run1/focus-result.json)。Windows Terminal 导入已对本机已安装的真实配置完成隔离导入并实际启动其中的导入 CMD 终端执行回显命令；真实配置摘要、CLI 输出与运行截图见 [测试与性能记录](docs/testing.md) 2.9。完整 2 小时混合负载运行也已通过：独立 release 副本连续 7201.421 s、722 样本全部响应，240 个周期输出 36,000 行，零采样失败、正常退出且 stderr 为空；预热后 Working Set 在约 62–78 MiB 波动，Private Bytes 进入约 446 MiB 平台，句柄、线程、GDI/USER 无持续增长。结论只覆盖采样的进程指标，详见 [测试与性能记录](docs/testing.md) 第 7 节与[原始运行摘要](docs/evidence/soak/2h-rerun/soak-summary.json)。静止 release 窗口另通过 300 s 空闲门禁：预热 20 s 后 61 个样本全部响应，帧计数保持 3 → 3、无新呈现，进程 CPU 增量 0.25 s，折合单逻辑核平均 0.08331%，最大 5 s 区间 0.93841%；通过事件跟踪定位并移除了获得焦点时的无效重绘，详见 [测试与性能记录](docs/testing.md) 第 8 节。GUI 其余行为仍按 [测试记录](docs/testing.md) 做人工/真机验证，当前没有像素级自动化 GUI 测试套件。
多标签焦点转发随后在 release 上连续两轮逐字节验证：三个独立探针由真实系统按键切换并关闭，各轮 19 条应用焦点事件与三个探针分别收到的 21 / 21 / 15 字节原始焦点报告一致；窗口失焦不发 `in`，新标签就绪补发初始 `in`，关闭活动标签后仅为新前台会话发 `in`。方法与边界见[测试与性能记录](docs/testing.md) 2.13，原始记录见[运行 1](docs/evidence/tabs-focus/run1/tabs-focus-result.json) 与[运行 2](docs/evidence/tabs-focus/run2/tabs-focus-result.json)。

多标签鼠标重排也已在最终 release 上连续两轮通过 14 项检查：三个独立交互式 `pwsh`（标签由左到右为 ALPHA、BRAVO、CHARLIE）由真实系统鼠标把活动 ALPHA 从槽 0 经槽 1 拖到槽 2，保持其原始 PID 且继续激活；再把后台 CHARLIE 从槽 1 拖到槽 0，切回时仍是其原始 PID。随后对重排后的中槽、右槽做真实点击并执行报告命令，分别激活 BRAVO、ALPHA 的原 shell；左槽已由拖拽激活并验证原 CHARLIE PID，重排后每个槽位均经实际 shell 报告核对。两次拖拽各产生 `id=1 from=0 to=1 → from=1 to=2` 和 `id=3 from=1 to=0` 的相邻移动，额外点击没有产生 reorder 诊断，最终顺序保持 CHARLIE、BRAVO、ALPHA。两轮均为正常确认关闭、退出码 0、forced_close=false、无预期外 stderr，三个 shell 均已回收。方法与边界见[测试与性能记录](docs/testing.md) 2.14，原始记录见[运行 1](docs/evidence/tabs-reorder/run1/tabs-reorder-result.json) 与[运行 2](docs/evidence/tabs-reorder/run2/tabs-reorder-result.json)。

多标签键盘重排在最终 release 上连续两轮通过 17 项检查：真实 `Ctrl+Shift+←` 把活动 CHARLIE 从槽 2 移到槽 1，再移到槽 0；到最左后再按一次左键，应用实际收到按键但不移动、不环绕，CHARLIE 仍活动并写出其原 PID 报告。`Ctrl+Tab` 按新槽位切到 ALPHA，真实 `Ctrl+Shift+→` 把此前后台的 ALPHA 向右移一槽到末端，原 PID、内容和活动归属保持；在末端再次按右键同样只收到输入而不移动。两轮分别观察 3 次左键、2 次右键的 `Arrow` 输入，恰有 3 次键盘重排，随后真实点击新槽位由 BRAVO、ALPHA 的原 shell 报告确认路由。两轮均正常确认关闭、退出码 0、无预期外 stderr、三个 shell 已回收。方法与边界见[测试与性能记录](docs/testing.md) 2.15，原始记录见[键盘运行 1](docs/evidence/tabs-keyboard-reorder/run1/tabs-reorder-result.json) 与[键盘运行 2](docs/evidence/tabs-keyboard-reorder/run2/tabs-reorder-result.json)。

可选光标闪烁在最终 release（SHA-256 `0108B58C5991DC32214B44F2DF426EBBCE1D1E158726EFEAEEC1E9CAD33A12A8`）上连续两轮通过 19 项检查。默认配置下静止观察帧数保持 `2 → 2`、零闪烁诊断且面板显示“关”；真实 `Ctrl+,`、`End`、`Enter` 开启后磁盘值与“已保存”一致，重启后自动闪烁。只在渲染提交后按实际提交的 `snapshot.cursor` 记录显示态：run1 稳态三次状态切换间隔为 `530.440 / 531.314 ms`，run2 四次切换间隔为 `529.567 / 530.043 / 531.336 ms`；隐藏时 Shift 键的实际输入先恢复可见，再于约 `531.502 / 529.333 ms` 后隐藏。两轮隐藏截图的 SHA-256 均与可见截图不同，输入恢复后的截图哈希与可见截图完全一致；打开设置面板及关闭闪烁后各静止 1.5 s，帧数与提交的闪烁呈现次数均不增加。两轮均以真实粘贴 `exit` 正常退出两个进程、退出码 0、无预期外 stderr。方法与边界见[测试与性能记录](docs/testing.md) 2.16，原始记录见[闪烁运行 1](docs/evidence/cursor-blink/run1/result.json)、[运行 2](docs/evidence/cursor-blink/run2/result.json)、[run2 隐藏帧](docs/evidence/cursor-blink/run2/03-blink-hidden.png) 与 [run2 可见帧](docs/evidence/cursor-blink/run2/04-blink-visible.png)。同一最终 release 也通过旧设置面板脚本回归：原 `pwsh` 存活并写出 `SETTINGS_SHELL_OK`，两轮退出码 0、stderr 空；该回归目录保留在 `target/settings-panel-regression-r20`，不替换原五项版本的历史证据。

本地键盘回溯已在最终 release（SHA-256 `3CA2C68A3F2F109A4A2DC3AE864003DA9755FEA5F0C4F4D1F9B37C1A3F098DCC`）上连续两轮通过 18 项检查。原始 VT 探针不开启鼠标上报；真实系统 `SendInput` 逐次发出 `Ctrl+Shift+PageUp`、`Ctrl+Shift+PageDown`、`Ctrl+Shift+Home`、`Ctrl+Shift+↓`、`Ctrl+Shift+↑`、`Ctrl+Shift+End`，再验证不带 `Ctrl` 的 `Shift+PageUp/PageDown`。九次动作均被应用本地消费：非零偏移的翻页、逐行与首尾切换、回底，以及再次在底部上翻，均符合应用状态；在可见视口浏览时不向原始探针写入任何这些按键。第一次真实输入由剪贴板 `Ctrl+V` 插入一个 `q` 返回应用，视口偏移从 34 自动归零；探针仅收到 1 个数据字节 `0x71`，随后真实 `Enter` 结束读取并正常退出。两轮均为 `status=ok`、18/18、应用退出码 0、未强制关闭、原始 stdout 为空且无预期外 stderr。两轮顶部的可见编号行数分别为 33 / 32，对应探针启动时 ConPTY 历史前导 1 / 2 个空行，应用报告的 `history_size` 为 129 / 130；各自截图与状态一致。底部、翻页后回底及自动回底后的截图逐像素相同，退出后的截图确认 `SCROLLKEYS_OK` 与退出通知均在实时底部可见。方法与边界见[测试与性能记录](docs/testing.md) 2.17，原始记录见[回溯运行 1](docs/evidence/viewport-keys/run1/viewport-keys-result.json) 与[回溯运行 2](docs/evidence/viewport-keys/run2/viewport-keys-result.json)。

运行中回滚缓冲上限也在最终 release（桌面 SHA-256 `28069490F14A91C2CABC435DA88C3FAC3997DF32D68CE8FDFBF2633ED759F4EF`，探针 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`）上连续两轮通过全部 18 项检查。全新隔离配置先以 `1500` 行上限启动真实探针并写满历史，再以真实系统按键打开七项面板；`←` 把上限原子保存为 `500`，应用立即把实际历史从 `1500` 裁到 `500`，此后本地导航仍能到顶部偏移 `500`。`→` 提高到 `1500`、`2500` 时磁盘值更新而实际历史仍为 `500`，没有伪造旧行；粘贴 `m` 让探针写出第二批 1200 行，历史接受真实输出后成为 `1701` 行（旧 `500` 增加 `1201`，含第二批 `1200` 行与真实粘贴的回显/提交行，未超过新上限），实时输入把视口从偏移 `500` 归零，探针只收到 `m` 和终止 Enter（原始十六进制 `6d0d`）。浏览新历史后把上限从 `2500` 降到 `1500` 再降到 `500`，实际历史分别立即成为 `1500`、`500`，顶部及偏移仍受正确钳位；正常退出后以同一配置重启，实际历史只恢复 `500` 行。再次打开面板把上限升到 `1500`、`2500` 后，本进程仍只有重新接纳的 `500` 行，磁盘保存最终值 `2500`，随后真实 Enter 正常关闭无粘贴探针。两轮应用与探针全部正常退出、退出码 0、未强制关闭、无预期外 stderr；实际采集间隔各约 27–28 秒。方法与边界见[测试与性能记录](docs/testing.md) 2.18，原始记录见[上限运行 1](docs/evidence/scrollback-limit/run1/scrollback-limit-result.json)、[上限运行 2](docs/evidence/scrollback-limit/run2/scrollback-limit-result.json)、[裁剪后顶部](docs/evidence/scrollback-limit/run1/08-top-after-trimming-filled.png) 与[再次提高后的面板](docs/evidence/scrollback-limit/run1/10-panel-after-raise-2500.png)。这仅验证普通屏幕、单标签专用探针、默认块光标和 100% DPI 的短时功能，不外推多标签真机同步、备用屏实机、宽字符/自动折行或 GPU 资源压力。

新标签终端配置选择器在最终 release（桌面 SHA-256 `AC4A4F3FC8E4304EF56AB353DBEB3036A394DEB5FDFB0F356AE628368C9F1778`，探针 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`）上连续两轮通过 26 项检查，窗口采样 DPI 为 `96`。隔离配置包含 Alpha（原始按键探针）、Beta（专用焦点探针）和 Gamma（待启动的 CMD）三项，默认 Alpha。脚本不使用剪贴板或重试粘贴命令。真实 `Ctrl+Shift+N` 打开底部选择器并预选当前标签的 Alpha；真实 `↓` 三次验证 `Alpha → Beta → Gamma → Alpha` 环绕，`End` / `Home` 到末项与首项，再由 `↑` 从首项回绕到 Gamma。此时按下真实 `X` 只进入当前模态窗口：应用收到 `KeyX` 诊断，但选择、进程集合和选择器事件不变；`Esc` 取消后该字母也没有排入原终端。随后 `Ctrl+F12` 作为原始探针的结束标记送达原 Alpha，其完整报告仅为 7 字节控制序列 `1b5b32343b357e`，不含 `78`（`x`），证明被模态吞下的字符没有泄漏；探针退出码 0 后原标签仍被保留。重新打开时预选已退出的 Alpha（索引 0），`↓` 到 Beta 并 `Enter`，确认出现 Beta 的独立真实探针进程；从 Beta 再开选择器预选 Beta（2/3），`Esc` 后原 Beta 仍为同一存活进程。之后在 Beta 上经 `Ctrl+Shift+N` 确认选择 Beta，再由 `Ctrl+Shift+T` 继承当前 Beta，得到另一个独立 Beta 探针而非默认 Alpha；`Alt+1` 回到原标签，标题与画面显示其退出通知，原始报告仍保留。Gamma CMD 从未启动。每轮 13 条选择器事件与预期逐条一致；复核最终实际子进程路径、同轮不同 Beta PID、两个就绪标记及正常退出，应用及子进程全部回收、应用退出码 0、无强制关闭、无预期外 stderr、stdout 为空。两轮 16 张截图均已核对：三个选项及名称/ID、高亮变化、取消后原 `KEYS_READY`、Beta 活动标签与 `FOCUS_READY`、Beta 上重开预选、继承后的三标签，以及回 Alpha 后仅含结束标记的原始报告和退出提示均清楚可见。六张中间状态 PNG 两轮哈希相同；首张与最终报告截图因输出时序/计时文字不同而哈希不同，未声称全部逐字节相同。方法与边界见[测试与性能记录](docs/testing.md) 2.19，原始记录见[选择器运行 1](docs/evidence/profile-picker/run1/profile-picker-result.json)、[运行 2](docs/evidence/profile-picker/run2/profile-picker-result.json)、[三项选择器](docs/evidence/profile-picker/run1/01-picker-open-alpha.png)、[Beta 继承后的三标签](docs/evidence/profile-picker/run1/07-duplicated-beta-independent-tab.png) 与[保留的原 Alpha 标签及原始报告](docs/evidence/profile-picker/run1/08-alpha-original-tab-preserved.png)。

发布版字体设置也已在桌面 SHA-256 `BFE5F260C89C546778823CB45BF4743BE7870095C4267DF2B3314823CFDE7601`、探针 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7` 上连续两轮通过 25 项检查，窗口 DPI 实测 `96`。隔离配置指定默认 `Cascadia Mono` 并启动写有 70 行的真实原始探针；运行时的本机字体库清单返回 13 个标记为等宽的族名，由脚本独立按序数排序核对，默认 `Cascadia Mono` 不在清单内但通过字体回退可用，测得宽度 `13.469`、行高 `20`。真实 `Ctrl+,` 打开八项面板，`End` 到“字体”行；每轮先让配置文件只读，再真实按 `→`。保存被拒后应用显示真实 `os error 5` 保存失败信息，保留原字体与布局，磁盘字节不变；观察期间原 shell 的 `HISTORY`/就绪输出仍在。恢复写入权限后，真实 `→` 选中并重建为 `Consolas`（上/下实测宽度 `8.247`、行高仍 `20`），再按一次 `→` 保存为 `Courier New`（宽度 `9.001`、行高 `20`），两次都从磁盘读回字体名与“已保存”状态；`Enter` 在字体行不触发保存或重建。`Esc` 后终端画面已用对应字体重新排版；关闭原探针及第一进程后，以同一配置启动新探针，未输入前初始化已报告采用保存的 `Courier New` 和相同的实际度量，重开面板仍是八项并显示该字体。两轮应用和探针均正常退出（退出码 0、未强制关闭、已回收），只读失败是预期注入，除此之外无预期外 stderr，应用 stdout 为空。两轮使用同一桌面 release，记录起点为 `2026-12-18T17:25:36.5980923+08:00` / `17:26:10.3458862+08:00`；[run1 结果](docs/evidence/font-settings/run1/font-settings-result.json) SHA-256 `730403E46761CE2D1409212AEAF2F473D4559AD9CF2BC2005FC8E5F0DAC00E23`，[run2 结果](docs/evidence/font-settings/run2/font-settings-result.json) `BA5982840A922CCE8B44726A006E1570DDC8B4901B05EE8D09CC49344A330CA1`。视觉和像素核对确认面板项、真实错误、已保存状态及重启读回文字；已应用与重启的终端客户区逐像素相同，窗口标题栏文字/抗锯齿可使整窗 PNG 哈希不同，证据见[保存失败回滚](docs/evidence/font-settings/run1/03-save-failed-readonly-rollback.png)、[Courier New 已保存](docs/evidence/font-settings/run1/05-settings-font-courier-new.png)、[应用后的终端](docs/evidence/font-settings/run1/06-applied-courier-new-terminal.png)与[重启后的字体面板](docs/evidence/font-settings/run1/08-restarted-settings-font-persisted.png)。方法与边界见[测试与性能记录](docs/testing.md) 2.20；证据只覆盖本机这三种实际应用的字体设置、一个标签、默认块光标和 100% DPI，不保证清单中每个名称的字形完整性、等宽外观、CJK/后备字体覆盖、多标签同步或 GPU 内存压力。

运行中配色预设也在最终 release（桌面 SHA-256 `B5AE364FD5C03C374EE60AC1C0D2DDE28F9B0D9D7FAB0CA9953F7EFDECE44F71`，9,016,320 字节）上连续两轮通过 **43/43** 项检查。隔离配置只启动一个受控真实 `pwsh` 样例，输出两行文字和红、绿、黄、蓝、紫、青六段 ANSI 38/48 色，随后保持运行；脚本用真实系统键盘打开九项设置、移到“配色”并切换，用 `PrintWindow` 截屏和精确 RGB 像素计数核对真实终端画面，而不是只检查配置字段。第一进程在默认暗色后真实 `→` 保存亮色并 `Esc` 查看，重开再保存高对比度并查看，再保存暗色并查看其恢复到初始像素；设置暗色时真实 `←` 回绕到高对比度，`Esc` 后原生确认框正常退出。第二进程从同一配置启动即显示高对比度，重开后在亮色与高对比度间保存切换，最终磁盘值为高对比度并正常确认退出。每轮磁盘与 trace 为第一进程 `light → contrast → dark → contrast`、第二进程 `light → contrast`，两应用进程及各自受控样例全部回收、退出码 0、无强制结束、无预期外 stderr、 stdout 为空。实际终端客户区像素：暗色背景 `#000000` 775,230 像素，语义文字/色块中可见 `#e06c75` 4,320、`#e5c07b` 4,300；亮色背景 `#f7f4ed` 754,438，暗底红色消失并出现亮底红色 `#a32638` 4,320；高对比度黑底上的亮红 `#ff6b6b` 4,320、亮黄 `#ffff55` 4,560，白色前景/数字可见；重启后的高对比度画面有同样的关键颜色计数。两轮各保留十二张 PNG，抽查设置和终端画面确认九行、当前预设、已保存状态、六色色块与文字可读；两轮并非所有 PNG 字节相同，故以同轮恢复后的像素关系、磁盘值、事件与计数为准，未声称每项设置截图均已逐个目视。两轮起点为 `2026-12-19T09:35:48.3756465+08:00` / `09:37:32.9734155+08:00`（Asia/Shanghai），[run1 结果](docs/evidence/theme-presets/run1/result.json) SHA-256 `F9C3D5108428802F83A646EE097ACAC329E37FB7855EDF20D2E48334C0F64BC7`，[run2 结果](docs/evidence/theme-presets/run2/result.json) `A16E6B471C09078648B3EB74DA01B9CABFAD0A4115D62DA19C57CE3C05A0DCEC`。关键截图：[亮色设置及重着色终端](docs/evidence/theme-presets/run1/04-light-terminal.png)、[高对比度终端](docs/evidence/theme-presets/run2/06-contrast-terminal.png) 与[重启后高对比度已保存面板](docs/evidence/theme-presets/run1/12-restarted-contrast-final-settings.png)。方法与边界见[测试与性能记录](docs/testing.md) 2.21；证据只覆盖三种内置预设、该样例的主要前景/背景及六段色块；默认块光标见证真实终端渲染，未单独逐值核对光标或选择色，也不外推自定义主题、全部 256/truecolor、多标签/备用屏、高 DPI 或 GPU 资源压力。

固定容量标签栏在最终 release（桌面 SHA-256 `EE69256B761038DC2FB1784F19CFDD3CA4132B001A0C5953E337482F4129F752`，9,019,392 字节；原始探针 `9FA18DC26221833A15260BA19EB478474D2B7E7E5CD103EACD7E9336FB7AF9A7`，223,232 字节）上连续两轮通过 **32/32** 项检查。脚本只启动隔离配置中的真实 `tab-label` 原始控制台探针，每个进程写出带自身 PID 的标签与报告，由真实 `Ctrl+Shift+T` 扩到七个独立会话；窗口客户区实测 `1,120` 逻辑像素，稳定容量为五个固定宽度槽位。追加到第七项后活动项自动平移可见，画面只剩左箭头；真实点击左箭头激活紧邻的隐藏探针，窗口右移且两箭头同时出现，`Ctrl+F12` 只到达该新活动原始探针，收到七字节 `1b5b32343b357e`，退出提示和原标签保留。右箭头切回隐藏的第七项；`Ctrl+Tab` 从第七项首尾循环到第一项时窗口回到最左端并只显示右箭头；真实点击可见槽位按窗口到模型映射激活对应探针；连续 `Ctrl+Tab` 到第三项后向右平移一槽，`Alt+1` 又回到隐藏首项并左对齐；对已退出且非活动的第二项中键关闭无需确认，活动探针与顺序保持，窗口右端到界后只显示左箭头。随后真实拖动第七项两槽，诊断依次为 `id=7 from=5 to=4`、`from=4 to=3`，模型顺序成为 `[1,3,4,7,5,6]`；点击重排后的第四槽命中原始探针第五项。每轮应用与全部子进程正常退出并回收、退出码 `0`、未强制关闭、无预期外 stderr、stdout 为空。两轮均检查左/右箭头底色各 `836` 像素或隐藏时为 `0`、活动窗口标题/真实 PID、原始报告、模型重排诊断与十张截图；run1/run2 起点为 `2026-12-19T10:06:54.7261720+08:00` / `10:07:54.1768182+08:00`，原始结果见[运行 1](docs/evidence/tab-overflow/run1/result.json)（SHA-256 `22F0962FB72F2E8F9FA041554AFE2241D748BC1AD2714ABB8B88701C582CEB9B`）与[运行 2](docs/evidence/tab-overflow/run2/result.json)（`EA5F440A1AEC8BBC898ED89302D386D1E3D083B5460D41555B6CBA8D50376801`），视觉抽查见[两端箭头](docs/evidence/tab-overflow/run1/02-after-previous-arrow-both.png)、[隐藏子项原始报告](docs/evidence/tab-overflow/run1/03-activated-hidden-child-received-sentinel.png)、[回绕到首位](docs/evidence/tab-overflow/run1/05-ctrl-tab-wrapped-to-first.png)、[拖拽重排后点击](docs/evidence/tab-overflow/run2/10-after-drag-and-slot-four-click.png)；方法与边界见[测试与性能记录](docs/testing.md) 2.22。证据只覆盖受控英文 PID 标签、单个同类型探针、七个标签与一次关闭/拖拽、`100%` DPI 的短时交互；不外推连续像素滚动、标签自动缩窄、高频后台输出资源压力或完整 FR-02。

本地清空回溯在最终 release（桌面 SHA-256 `54C0BAE0CC506C43C0AFD70E8AFC3BE85E062B797477FAB15A58EB86A5E69B08`，9,020,416 字节；原始探针 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`，223,232 字节）上连续两轮通过 **13/13** 项检查。`scripts/smoke-clear-scrollback.ps1` 在隔离配置中运行真实 release 和无鼠标上报的原始 `scrollkeys` 探针，以真实系统 `SendInput` 发送 `Ctrl+Shift+Home`、`Ctrl+Shift+K`，再粘贴 `q` 并发送 `Enter`。第一轮先到历史顶部（偏移 `130`、历史 `130`），清空后偏移 `0`、历史 `0`，再次清空 `changed=false`；第二轮对应为 `129 → 0` 与第二次无操作。清空及重复无操作后，探针仍在运行，直到真正粘贴 `q` 并按 `Enter` 才写出原始报告 `SCROLLKEYS_OK bytes=1 … hex=71`。历史为空时再次按 `Ctrl+Shift+Home` 仍留在实时底部，清空后、重复清空后和空历史顶部三帧与本轮初始实时画面逐字节相同；外部退出的是受控探针，桌面进程以正常输入退出、退出码 0，未强制终止，stderr 无意外输出。方法、两轮时间、原始报告与截图 SHA 见[测试与性能记录](docs/testing.md) 2.23；归档在[第一轮结果](docs/evidence/clear-scrollback/run1/clear-scrollback-result.json)与[第二轮结果](docs/evidence/clear-scrollback/run2/clear-scrollback-result.json)，另有各六张 PNG、配置、stdout/stderr 和探针报告。证据边界是无鼠标上报的普通屏、单标签、短时受控输出、100% DPI；备用屏无副作用由核心单测核对，真实鼠标选择界面、模态组合和内存回收量化未在本轮 GUI 矩阵中验证。

可选右键粘贴在最终 release（桌面 SHA-256 `9D6D55B3D858969DE2A95022496B767F3EC883233D4ED55BE66BABE2E169918B`，9,021,440 字节；原始括号粘贴探针 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`，223,232 字节）上连续两轮通过 **23/23** 项检查。`scripts/smoke-right-click-paste.ps1` 在隔离配置中启动真实 release 与原始 `bracketed` ConPTY 探针，用真实系统右键、键盘和剪贴板输入核对默认关闭与显式开启。剪贴板样例是两行含中文、空格、数字和 `✓` 的文本 `右键粘贴 RustShell-右击 0123456789\r\nsecond ✓ line END`；探针收到的规范化为 CR 换行、UTF-8 共 `60` 字节，原始报告的 FNV-1a 为 `b1e3b6ee735e1411`。第一启动默认配置 `right_click_paste=false` 且 `copy_on_select=false`：真实右键后没有报告、没有向子进程发送粘贴、探针仍在运行；真实 `Ctrl+,` 打开十项设置，`End` 定位到“右键粘贴”，截图显示关闭，`Enter` 保存为开启且没有向探针发送任何字节，`Esc` 返回终端后一次右键使探针写出 `PROBE_OK_BRACKETED 60 b1e3b6ee735e1411`。应用诊断确认每轮首次与重启后都只有一次发送，正文由 `ESC[200~` 与 `ESC[201~` 包围。保存后的配置为 `right_click_paste=true`、`copy_on_select=false`、`cursor_blink=false`；第一应用正常确认退出、子探针已回收、退出码 `0`、未强制关闭、stdout 为空、无预期外 stderr。第二启动在没有任何输入前已加载保存值且发送数为零，真实右键直接经原始探针得到相同的 60 字节与 FNV 值，最后再次正常退出。两轮四个报告的 `elapsed_ms` 分别为 `0.131 / 0.166` 与 `0.134 / 0.131`，这是测试探针计时字段；`100%` DPI 实测为 `96`。run1/run2 起点为 `2026-12-19T10:42:35.5056522+08:00` / `10:42:54.2581366+08:00`（Asia/Shanghai），各保留九张 PNG 和隔离配置、stderr 与原始探针报告；[run1 结果](docs/evidence/right-click-paste/run1/right-click-paste-result.json) SHA-256 `E389A46202DCCB24B4315DA6D456FC6FBE6F9AEA72B9832538696DF53104EAB8`，[run2 结果](docs/evidence/right-click-paste/run2/right-click-paste-result.json) `FD5BB4DC01A45FA3677D814E0B0EA014BB8CFFB069F4B8B98A4A07B93656C95B`。可核对[十项设置与关闭状态](docs/evidence/right-click-paste/run1/03-settings-ten-rows-right-paste-off.png)、[保存开启](docs/evidence/right-click-paste/run1/05-settings-right-paste-on-saved.png)、[第一次真实右键后的原始报告与退出提示](docs/evidence/right-click-paste/run1/07-first-right-click-pasted.png)、[重启后右键报告](docs/evidence/right-click-paste/run2/09-restarted-right-click-pasted.png)；方法、截图哈希与边界见[测试与性能记录](docs/testing.md) 2.24。该切片只验证开启/关闭与保存重启、普通活动终端中一次文本右键及括号字节核对；不声称在真实 GUI 逐项覆盖应用鼠标上报时的右键归属、Shift 旁路、其它鼠标键、备用屏、模态或超大剪贴板。完整 M0 验收仍未完成，目标继续保持进行中。

键盘字号缩放在最终 release（桌面 SHA-256 `4B45F541E4B9975322C3D927A146108849299ADA4E5AF441913F9D414156D2D4`，9,022,976 字节；原始 `keys` 探针 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`）的逐字节相同隔离副本上，由 `scripts/smoke-font-zoom.ps1` 连续两轮验证。每轮 **34/34** 项检查为真，窗口 DPI 实测 `96`；两轮各用两个真实 RustShell 与两个真实 ConPTY 原始探针，全部正常退出并回收，未强制关闭、stdout 为空、无预期外 stderr。第一进程从默认 `15 pt` 起步：先让配置只读，真实 `Ctrl+=` 请求 `16 pt` 保存失败，诊断 `saved=false`、字号仍 `15.00`、单元仍 `13.469 × 20.000`，配置字节与初始一致；恢复可写后，真实 `Ctrl+=` 依次保存并应用 `16 / 17 pt`，测得单元 `14.367 × 21.000 / 15.265 × 23.000`。真实 `Ctrl+-` 回到 `16 pt`；带 `Shift` 的 `Ctrl+Shift+=` 再增至 `17 pt`；`Ctrl+0` 恢复默认 `15 pt` 并回到 `13.469 × 20.000`；再逐步增至最终保存的 `18 pt`，单元 `16.163 × 24.000`。这些是 GPU 字体重建后实际布局度量，客户区截图像素外接框随字号增大；同轮 `02/04`、`03/05` 整图像素相同，`01/06` 与 `07/09` 的客户区（标题栏以下）像素相同，run2 的两对更是全图各自相同。测试随后以真实 `Ctrl+F12` 让原始探针正常结束，其完整报告只有七字节 `hex=1b5b32343b357e`，证明缩放键没有进入子进程。第二进程无需输入，启动即报告保存的 `18.00 pt` 与 `16.163 × 24.000`，零条新缩放事件；真实 `Ctrl+,` 打开十项面板，截图显示字号 `18 pt` 且该普通按键不触发缩放。两轮各有十张 PNG；每轮的 `01/06` 均为默认 15 pt 客户区，`02/04` 均为 16 pt，`03/05` 均为 17 pt，`07/09` 均为重启前后的 18 pt 客户区，因此不声称所有整窗 PNG 跨轮逐字节相同。run1/run2 起点为 `2026-12-19T11:07:48.4289658+08:00` / `11:08:08.8449075+08:00`（Asia/Shanghai）；[run1 结果](docs/evidence/font-zoom/run1/result.json) SHA-256 `3E6FE3CCF8AA16A8E08DC35E8372FFA651AB97675CAD84D1616CBD40FEED743F`，[run2 结果](docs/evidence/font-zoom/run2/result.json) `429A141A27D0B2CA4FC5FDF27926D1849F6F47D5806B019879B83249151B97A1`。可核对[默认 15 pt](docs/evidence/font-zoom/run1/01-startup-default-15.png)、[保存后的 18 pt](docs/evidence/font-zoom/run1/07-final-increased-18.png)、[原始探针正常退出报告](docs/evidence/font-zoom/run1/08-first-raw-child-exited.png)与[重启后面板读回](docs/evidence/font-zoom/run2/10-restarted-settings-18pt.png)；方法、逐图哈希与边界见[测试与性能记录](docs/testing.md) 2.25。证据只覆盖隔离单标签、普通屏幕、默认块光标与字体、`100%` DPI 短时运行；未逐项真机覆盖多标签/停放恢复、高 DPI/多显示器、按键长按、GPU 重建失败注入、持续压力或其它字体与备用屏。整体 M0 验收仍未完成，目标继续保持进行中。

Windows Terminal 图形导入在最终 release（桌面 SHA-256 `0018E912094C9C18DED7923C7E84686B34361AEB1374FC1CDFBC826635482019`，9,154,048 字节；原始 `tab-label` 探针 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`）的逐字节相同隔离副本上，由 `scripts/smoke-wt-import.ps1` 用只含静态项的受控 JSONC 源连续两轮验证。每轮 **40/40** 项检查为真、`status=ok`、两次桌面退出码均为 `0`；两个真实 RustShell 进程及三个受控子进程正常退出并回收，stdout 为空、两次 stderr 均无预期外记录。结果未单独记录窗口 DPI 或强制关闭标志，不外推缩放比例。第一进程先看到暗色本地样例真实渲染，打开十项设置后在“导入 WT 配置”按 `Enter`：预览报告已导入 8 项、未支持 8 项、注意 3 项，来源与分组列表可滚动（`PageDown` 达到底部、`Home/End` 返回顶底），`Esc` 取消后截图回到原始终端且磁盘配置字节不变。第二次预览后 `Enter` 原子保存候选；当前运行中的样例仍是暗底旧配色，原始 Windows Terminal 源文件前后字节相同；设置面板报告已保存并提示重启后生效，RustShell 自身配置磁盘字节与保存候选一致。候选把默认配置切到导入项，内部配置包含 `Consolas 16 pt`、下划线光标、打开选中即复制、保留十项设置、映射的红绿黄蓝紫青调色板（例如终端底色 `#102030`、前景 `#e0d0c0`、红 `#e01020`）。新标签选择器列出本地样例和两个导入配置，确认新建的导入终端仍保持旧运行渲染；正常关闭并重启后，无需任何新导入事件，导入终端即呈深蓝背景、暖色文字与映射后的六段色块，十项设置面板（字号 `16 pt`、行高 `1.34 ×`、内边距 `10 px`、下划线、选中即复制开、`10000` 行、`Consolas`、自定义配色、右键粘贴关）读回持久化设置值，新会话面板状态为“更改即时保存”。两轮结果中重启终端实测底色 `#102030` 762,381 像素、前景 `#e0d0c0` 584 像素，六段主色各 2,940–2,961 像素，旧暗色预设七色为 0；重启前旧暗色仍存在且新底色为 0。两轮各有 13 张 PNG，来源路径的临时目录和计时文本不同，不声称跨轮逐字节相同；同轮取消画面与原始终端相同，保存前面的原始终端仍保持旧画面。方法与逐图哈希见[测试与性能记录](docs/testing.md) 2.26；可核对[预览顶部](docs/evidence/wt-import/run1/03-preview-top.png)、[预览底部及保存提示](docs/evidence/wt-import/run1/05-preview-bottom.png)、[保存后的新导入标签仍按旧渲染运行](docs/evidence/wt-import/run1/11-new-imported-tab-current-render-still-dark.png)及[重启后的导入主题与真实色块](docs/evidence/wt-import/run2/12-restarted-imported-theme-terminal.png)。证据只覆盖隔离的受控静态 JSONC、一个桌面环境、单窗口，以及终端底色/前景/六段主色的像素计数；没有覆盖任意 WT schema、动态 `source` 执行、全部 16 色与光标/选择色的逐值真机核对、同时启动所有导入配置、图形写入失败回滚、损坏源错误界面、自动迁移键位或运行中热切换。整体 M0 验收仍未完成，目标继续保持进行中。

自定义调色板编辑器在最终 release（桌面 SHA-256 `EE5D771F7060AF9F481C7FAF2027F15307147205225D473ED2895DF2E1532B6C`，9,169,920 字节）上，由 `scripts/smoke-theme-editor.ps1` 连续两轮验证；脚本启动受控真实 `pwsh` 多色样例，不启动原始 VT 探针。每轮 **32/32** 项检查为真，`status=ok`、`passed=true`，两次桌面及受控 shell 均正常退出并回收，退出码均为 `0`，stdout 为空，stderr 无预期外记录。脚本生成隔离配置及受控真实 `pwsh` 样例，后者保留默认前景文字与六段 ANSI 背景色块；真实 `Ctrl+,` 打开十二行面板，`End` 到新增的“自定义颜色”行，`Enter` 打开 20 角色配色编辑器。真实方向键将前景 R 从 `0xF0` 加 `0x10` 为 `#fff0fa`，再向下选 ANSI 1、`Tab` 切到 G 后减 `0x10` 把 `#e06c75` 改为 `#e05c75`，最后到 ANSI 2、`Tab` 切到 R 后把 `#98c379` 改为 `#a8c379`。三次有效修改各对应一次原子磁盘保存、一次 `theme editor adjust … saved=true` 与一次活动终端 `theme applied`；背景、光标、选区、其它调色板项与主题内部名称保持原值，设置面板因完整颜色不再等于预设而显示“配色：自定义”。`Enter` 从编辑器返回仍打开的设置，`Esc` 后回到终端。最终 release 的实测截图中，初始/编辑后/重启后全窗尺寸均为 `1136 × 739`：初始前景色 `#fff0fa` 为 0 像素，三次保存后为 279；ANSI 1 的 `#e06c75` 从 4,320 变为 0、`#e05c75` 从 0 变为 4,320；ANSI 2 的 `#98c379` 从 4,320 变为 0、`#a8c379` 从 0 变为 4,320；底色仍为 `#000000`。计数与保存后的活动终端重着色事件共同证明现有样例按新主题显示，未作逐像素位置映射。重启后的新 RustShell 无需输入、无新增 `theme applied` 事件，实际终端像素计数与编辑后相同，真实重开编辑器读取到 `#fff0fa` 与 `#e05c75`，磁盘字节在重启期间保持。两轮各有 12 张 PNG 与 19 个归档文件；[run1 结果](docs/evidence/theme-editor/run1/result.json) SHA-256 `4BA3FE0D0D6CA4A9835048EEE2150FC37E8FE88A95BC963FC2A4E112BC6857FD`，[run2 结果](docs/evidence/theme-editor/run2/result.json) `A34604DC871CF6948CB6C4A776342F5FBAF9A2012401DAF780800AFC4628ED41`。可核对[编辑器显示前景 R 通道](docs/evidence/theme-editor/run1/04-editor-foreground-red.png)、[ANSI 2 改色后的编辑器](docs/evidence/theme-editor/run1/07-editor-ansi-two-red-adjusted.png)、[返回设置显示自定义配色](docs/evidence/theme-editor/run1/08-settings-now-custom.png)与[重启后实际自定义色块](docs/evidence/theme-editor/run2/10-restarted-custom-terminal.png)；完整动作、字段、逐图哈希与视觉边界见[测试与性能记录](docs/testing.md) 2.27。证据限于受控单标签/单窗口真实样例、默认暗色为起点、实际修改一个默认前景和两个 ANSI 项；未真机逐项核对另外 17 个角色的呈现、光标/选择色或全部 256/truecolor 组合，未注入保存失败、未测试多标签/停放真机同步、高 DPI、长按连续调整或长时压力；不表示完整配色工作流或 M0 验收通过。

十六进制直接录入在最终 release（桌面 SHA-256 `ADFB856DC4189C4A426CEC5AF1433BD3A718965D3645C29949BB32D1D31929F3`，9,179,136 字节）的逐字节相同隔离副本上，由 `scripts/smoke-theme-hex.ps1` 用真实系统键盘和受控真实 `pwsh` 多色样例连续两轮验证。每轮 **43/43** 项检查为真、`status=ok`、`passed=true`；两个真实 RustShell 及各自的真实样例子进程均正常退出并回收，两次退出码均为 `0`，stdout 为空，预期外 stderr 都为空。第一进程从暗色样例打开原有 20 角色编辑器，在浏览态按 `E` 打开前景草稿并键入大写 `20C0D0`：逐键草稿为规范化前的小写，尚未保存、未产生主题应用事件；`Enter` 把前景从 `#f0f0fa` 原子上存为 `#20c0d0`，现有终端即时重着色，背景、光标、其它角色与内部主题名保持。再次打开并键入等价的 `20C0D0` 提交得到规范化 `#20c0d0` 的“无变化”，不写盘、不重着色并清空草稿。随后选 ANSI 1，`F2` 打开空草稿：键入 `#12` 后非法字符 `G` 被拒绝，草稿保留并显示红字“仅可输入 0–9、a–f 或开头的 #”；`Enter` 又因位数不足显示“请输入 3 或 6 位十六进制色值”，无保存。清空后键入缩写 `3A6`，提交展开并保存为 `#33aa66`。在 ANSI 2 录入 `abcdef` 时真实按 `→` 与 `Tab` 都不改变选择或通道、不提交，继续键入后 `Enter` 保存为 `#abcdef`。再在 ANSI 3 打开草稿键入 `#ab` 后按 `Esc`：只取消草稿回到浏览态，旧色 `#e5c07b` 和磁盘值不变。应用诊断逐轮确认 5 次打开草稿、30 次合法草稿编辑、1 次非法字符拒绝、1 次提交拒绝、3 次有效保存各对应一次现有终端 `theme applied`、1 次等价提交无写入及 1 次取消；第二次启动零条录入或主题应用事件。两轮实测颜色计数相同：编辑前旧前景 `#f0f0fa` 为 540 像素、新前景 `#20c0d0` 为 0；三值录入后及重启后旧前景为 260、新前景为 280、旧红 `#e06c75` 为 0、新 ANSI 1 `#33aa66` 为 4,320、旧绿 `#98c379` 为 0、新 ANSI 2 `#abcdef` 为 4,320，未改黄 `#e5c07b` 仍为 4,300，背景仍 `#000000` 为 774,941。重启无需输入即以最终前景和两个 ANSI 色显示，重新进入编辑器读回这三值。run1/run2 起点为 `2026-12-19T12:43:23.7213723+08:00` / `12:44:40.9673069+08:00`（Asia/Shanghai），各归档 23 张 PNG、隔离配置、真实样例与 stdout/stderr 等 30 个文件；[run1 结果](docs/evidence/theme-hex/run1/result.json) SHA-256 `782CA64DD7D2B59F243C125345D027D05CADA989B4516ADBA7EF163DB186916F`，[run2 结果](docs/evidence/theme-hex/run2/result.json) `5DA7E09A42DBC39C27F14EEE67B8905A1E5B2E8A27478290F496BD35B7BF17AA`。可核对[大写六位草稿](docs/evidence/theme-hex/run1/06-hex-six-digit-draft.png)、[非法字符错误](docs/evidence/theme-hex/run1/10-hex-rejected-character-error.png)、[缩写已应用](docs/evidence/theme-hex/run1/12-hex-shorthand-draft.png)、[录入中导航不改选项](docs/evidence/theme-hex/run1/14-draft-navigation-blocked.png)、[现有终端即时改色](docs/evidence/theme-hex/run1/19-terminal-after-typed-color-edits.png)与[重启后编辑器读回](docs/evidence/theme-hex/run1/21-restarted-editor-typed-foreground.png)。方法与逐轮哈希见[测试与性能记录](docs/testing.md) 2.28。证据限于受控单标签/单窗口、默认暗色起点的前景与两个 ANSI 项，未注入真实 GUI 保存失败、GPU 失败，未覆盖全部 20 角色/通道组合、粘贴整串输入、鼠标选择或颜色拾取、长按/IME、多标签或停放真机同步、高 DPI 与压力测试；两轮 PNG 与事件计数相同，不声称全部截图跨轮逐字节相同。整体 M0 验收仍未完成，目标继续保持进行中。

按角色还原入口快照在最终 release（桌面 SHA-256 `BA73AED5B47FF257D650372583AB2ADB39D31143170DF0B906496E0AF2DD7551`，9,182,208 字节）上，由 `scripts/smoke-theme-reset.ps1` 用真实系统键盘和受控真实 PowerShell 多色样例连续两轮验证；每轮 **37/37** 项检查为真、`status=ok`、`passed=true`，两个真实 RustShell 和各自的真实样例子进程均正常退出并回收，退出码均为 `0`，stdout 为空，预期外 stderr 都为空。演练从已持久化的暗色样例进入原有 20 角色编辑器，保存了入口快照。浏览态把前景从 `#f0f0fa` 调到 `#fff0fa` 后按 `R`，诊断记录 `reset index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=true`，前景回到入口色；再次按 `R` 为 `unchanged … saved=false written=false`，不写盘、不重着色。随后在 ANSI 1 的 G 通道减至 `#e05c75`，ANSI 2 的 G 通道经真实 `F2` 草稿键入并提交 `123456` 保存为 `#123456`；还原 ANSI 1 后其绿值回到入口 `#e06c75`，而 ANSI 2 仍是 `#123456` 并保留预设不再识别。再还原 ANSI 2 的 G 通道为 `#98c379`，配置快照与最终磁盘规范化值（1,334 字节）一致，全部角色回到入口值并重新识别内置暗色预设；两轮各 6 次有效主题变化对应 6 条现有终端 `theme applied` 事件，重复还原和各角色编辑的原子保存/重着色与磁盘中间快照相核对。打开 ANSI 3 的十六进制草稿后，真实按 `R` 被当作普通待校验字符拒绝（界面显示“仅可输入 0–9、a–f 或开头的 #”并保留草稿），不修改角色、不保存；`Esc` 只取消草稿，再在浏览态按 `R` 得到 ANSI 3 的 `unchanged … written=false`。正常退出重启后第二个应用零条主题应用事件、配置文件字节不变；重新打开编辑器对着持久化的入口色按 ANSI 1 的 `R`，再次记录 `unchanged … written=false`，未写盘。两轮最终屏幕和重启后采样都回到入口的 `#000000` 背景 774,893 像素、`#f0f0fa` 前景 568 像素及原有红/绿/黄/蓝/紫/青六色块，中间新色未被该结果文件采样；实时修改、还原与等价无写入的证据是该轮原子配置哈希、诊断事件及最终截图，不把它声称为中间色 RGB 或 18 个角色的逐项真机矩阵。两轮各归档 18 张 PNG、隔离设置、真实样例与 stdout/stderr 等 25 个文件；所有 18 张 PNG 在两轮逐字节相同，其中[暗色基线](docs/evidence/theme-reset/run1/01-dark-terminal-baseline.png) SHA-256 `42CDB7483BBD2C5B9BB5ED964D00BFA9C2509882C08FB038B8137700396DEFF1`、[前景已调色](docs/evidence/theme-reset/run1/05-editor-foreground-adjusted.png) `4557F49C8C21E004D56CB9BF74F2C30DD5B130C9AF912D22BD0C3CE61C9A1123`、[ANSI 2 已用十六进制改色](docs/evidence/theme-reset/run1/09-editor-ansi2-hex-applied.png) `9F1C2FE773E6D4820DD0006E7BAEBFE15B58A38DCBFAD35B95280790A3B28526`、[R 在草稿中被拒绝](docs/evidence/theme-reset/run1/12-editor-draft-r-key-rejected.png) `A4420BEB23B01895596514631C7BB2B3CBA19B5580A30244F8946A6CE1633E76`、[全部角色还原后的编辑器](docs/evidence/theme-reset/run1/11-editor-ansi2-reset-all-baseline.png) `66C122CC1807DA6228686DAFE516192634A70B9970B4204768F66EB7495CD410`；[run1 结果](docs/evidence/theme-reset/run1/result.json) SHA-256 `9A3FD480C327F1DADDBCB2D4E20CF05829524D4F73C56B21A495A4F3099A6E38`，[run2 结果](docs/evidence/theme-reset/run2/result.json) `2DDADE54B8C707ACCC0E1A2B88EE90313EA7BB539137C1D7010362B0F4D123D2`。方法与完整哈希见[测试与性能记录](docs/testing.md) 2.29。证据限于受控单窗口/单标签、未单独记录 DPI 的桌面环境的暗色入口，实机仅前景及两个 ANSI 角色的 G 通道，其他 17 个角色、未捕获/畸形基线、以及失败回滚由模型/共用提交路径和单测核对；没有 GUI 注入保存或 GPU 重建失败、整主题一次性事务或重做历史，也没有多标签/停放同步、高 DPI、草稿内连续 `R` 或长时压力测试。整体 M0 验收仍未完成，目标继续保持进行中。

整主题多级撤销/重做在最终 release（桌面 SHA-256 `A1597982FD6D5F06F158034DB5AEA8C6B620275F87E8137E545FEA36CC982E48`，9,190,400 字节）上，由 `scripts/smoke-theme-history.ps1` 用真实系统键盘和受控真实 `pwsh` 多色样例连续两轮验证。每轮 **40/40** 项检查为真、`status=ok`、`passed=true`；两个真实 RustShell 和各自的真实样例子进程均正常退出并回收，两次桌面退出码为 `0`，stdout 为空，预期外 stderr 都为空。面板进入第十二行“自定义颜色”后，20 角色编辑器顶部显示撤销/重做深度。真实步进把前景 `#f0f0fa` 调为 `#fff0fa`、背景 `#000000` 调为 `#001000`、ANSI 1 的绿通道把 `#e06c75` 调为 `#e07c75`，三次成功提交后计数为撤 3 / 重 0；每次成功变化整份主题原子上存并即时重着色。第一次 `Ctrl+Z` 将完整主题退回上一步：前景和背景仍是已编辑的 `#fff0fa` / `#001000`，但 ANSI 1 回到 `#e06c75`，磁盘字节等于该步之前、计数撤 2 / 重 1。把配置置为只读后第二次撤销被拒绝：界面显示“拒绝访问 (os error 5)”，主题、磁盘字节与计数保持，未发出新的 `theme applied`；恢复写权限后继续撤销回到背景仍黑的早先状态、`Ctrl+Y` 重做、`Ctrl+Shift+Z` 重做到已编辑背景和中间 ANSI 色的最新状态。到顶继续重做无操作；撤销一步后把 ANSI 1 另改为 `#e05c75` 形成新分支，旧分支被丢弃且重做无动作，随后撤销并用 `Ctrl+Y` 重做的是新分支。按 `F2` 在 ANSI 1 草稿中键入 `12` 后按 `Ctrl+Z`，草稿仍是 `12` 且主题、计数、磁盘均不变；继续键入 `3456` 并 `Enter` 提交为 `#123456`，再撤销回到 `#e05c75`、重做回到 `#123456`。关闭并重开编辑器或重启进程后保留最终持久化主题但历史计数为 0，`Ctrl+Z` / `Ctrl+Y` 均无写盘且不重着色。两轮全窗 `1136 × 739`，最终实际终端行中底色 `#001000` 为 754,072 像素、前景 `#fff0fa` 为 308 像素、新 ANSI 1 `#123456` 为 4,320 像素，原红与两个被丢弃的中间红为 0，未改绿/黄/蓝/紫/青与基线同为 4,320 / 4,300 / 4,320 / 4,300 / 4,320；重启后两轮计数完全相同且重启进程在输入前无主题历史或应用事件。精确 `#000000` 仍出现 20,821 像素，来自窗口边框/抗锯齿等 chrome，不能把全窗纯黑像素当作终端底色；撤销及失败时的截图中绿色调底、已恢复的旧红和编辑器覆盖层也由像素计数交叉核对。两轮各归档 20 张 PNG、隔离最终配置、样例及 stdout/stderr 等 27 个文件；[run1 结果](docs/evidence/theme-history/run1/result.json) SHA-256 `A70E130E2E5B5773E847B5FD6D7A9877698F92A55EEE0DE9DF680892597BE54C`，[run2 结果](docs/evidence/theme-history/run2/result.json) `E69C5F2EEE92FB2D92CDF4EEB9B1F8070C37DE0091633AEBB2D76BD35C5073E9`。可核对[三次编辑后的撤销/重做计数与完整主题](docs/evidence/theme-history/run1/07-editor-three-edits.png)、[撤销保存失败的可见错误](docs/evidence/theme-history/run1/09-editor-undo-save-failed.png)、[新分支提交](docs/evidence/theme-history/run1/13-editor-branch-new-edit.png)、[草稿输入时历史组合被忽略](docs/evidence/theme-history/run1/14-editor-draft-ignores-history-chord.png)、[重开后历史从零](docs/evidence/theme-history/run2/16-editor-reopened-fresh-zero-history.png)与[重启后最终主题的实际终端](docs/evidence/theme-history/run2/18-restarted-final-terminal.png)。脚本与正式归档的逐图哈希、字段和边界见[测试与性能记录](docs/testing.md) 2.30；真机只覆盖单窗口/单标签、默认暗色规范起点、步进与十六进制提交、五次成功提交形成的新旧分支及一次只读撤销失败，32 步上限由模型单测核对，未逐项实机覆盖 `R` 作为历史步骤、多标签/停放、并发编辑、GPU 失败、所有修饰键、高 DPI 或长时压力；历史不持久化、不代替外部配置冲突解决，整体 M0 验收仍未完成，目标继续保持进行中。

## 已知限制与下一阶段

- ConPTY 的 16 MiB 原始输入已验证排队不阻塞调用方、字节完整到达；发布版从真实剪贴板按 `Ctrl+V` 到括号粘贴探针的整链路、传输期 UI 消息泵响应与 1 秒内存观测已通过。PowerShell 7、Windows PowerShell、CMD 与 Git Bash 的小载荷交互式多行中英文粘贴已通过最终脚本矩阵各 3 次；交互式 shell 对超大括号载荷、粘贴到外部应用和多轮大粘贴后的内存回收仍待验收。CPU 侧输入/输出交付分布、2 小时进程资源趋势与 5 分钟静止窗口空闲 CPU/零新增呈现已有基线，但直接 GPU 利用率/显存计数、实际显示扫描输出、掉帧与 VSync、8 小时耐久、快速开关/异常退出后的资源回收和崩溃恢复尚未完成验收；当前微基准只测终端核心，不代表端到端交互帧率。
- 查找当前只覆盖单个活动会话的字面量文本，未提供正则、大小写显式开关、全词匹配、跨标签汇总搜索或独立搜索面板；图形协议（Sixel、Kitty graphics、iTerm2 inline images）、链接、shell integration、命令面板与标签分组/重命名仍未接入。
- 多标签已支持同一窗口内的基本会话管理、可见槽位间的鼠标拖拽重排，以及用 `Ctrl+Shift+←/→` 移动活动标签；标签栏仍是固定宽度的单行布局；窄条时已用固定容量滑动窗口、按需出现的左右箭头、隐藏标签精确路由和活动项自动最小平移访问溢出会话，尚无连续像素滚动、鼠标滚轮翻页、自动缩窄、拖到窗口外成新窗口、分离、分屏或持久化布局，也不含键盘重命名或布局记忆。大量标签、任意窄窗口与连续实时缩放、后台标签持续高频输出与资源上限，以及后台进程异常退出的通知仍待专项验证。重排 smoke 覆盖 3 个固定宽度标签的鼠标拖动与键盘相邻移动；固定容量窗口 smoke 覆盖由 7 个受控探针形成的溢出、两端箭头、活动平移、中键关闭与拖拽后点击绑定，不把烟测外推为完整 FR-02 验收。
- 新标签终端配置选择器当前只提供键盘驱动的已有配置选择：列出启动时加载的配置并预选活动标签实际使用的配置，`Enter` 启动新标签、`Esc` 取消，后续 `Ctrl+Shift+T` 继承该标签的配置。尚无搜索/筛选、鼠标选择、配置新增/编辑/删除/排序、最近使用记录、热重载或图形化导入；未覆盖空配置/无可用配置、启动失败后的恢复、超长列表、多行标签、宽字符、高 DPI、长按重复和其他键盘布局。真机矩阵是三项短名称、从单标签到三标签的发布版切片，实际窗口 DPI 为 96（100% 缩放），不外推其他缩放档位；Alpha 按测试步骤由结束标记正常退出，随后验证其标签仍保留且可切回，并非验证它持续运行到应用关闭。Gamma CMD 仅显示在被选项列表中，未实际启动。该切片不等同于完整 FR-02 或设置管理验收。
- GPUI 主线的更新 helper 是随当前 exe 自带的进程内功能，不是带卸载、快捷方式和系统集成的独立安装器；发布二进制仍未做 Authenticode 签名，Windows SmartScreen 可能提示未知发布者。旧 legacy 壳不参与更新；没有默认终端注册、崩溃上报或整机安装/回滚事务。
- 键盘字号缩放是按 `1 pt` 步进的离散调整，仅匹配主键盘 `=`/`-`/`0` 与小键盘 `+`/`-`/`0` 对应的物理键，不提供连续缩放、Ctrl+滚轮、各标签独立字号或每显示器 DPI 策略。真实 GUI 证据只覆盖隔离单标签、`100%` DPI、默认字体族与块光标、整数字号 `15–18 pt` 及只读配置导致的保存失败；未逐项实测整数之外的小数步进、`6/96 pt` 极值、小键盘或组合的每个物理键、长按重复、多标签/停放恢复、备用屏、高 DPI、GPU 重建失败、显存回收或长时打字/缩放混合压力。失败回滚经真实只读保存路径与最终布局/字节核对，没有独立注入 GPU 重建失败；单测也不等同于完整应用事件状态机覆盖。
- 新主线 GPUI 自绘标题栏的拖动、从最大化标题栏拖动恢复及双击最大化已通过上述两轮真实输入切片；证据不等于完整 Windows 非客户区语义，未覆盖 Aero Snap 贴靠分屏、多显示器/混合 DPI、Esc 中途取消拖动、标题栏右键菜单、触控/触控笔、长按或高负载，也未重新在该轮逐项测试自绘最小化/关闭按钮与所有拖动热区。旧 `smoke-gpui-spacex.ps1` 的哈希、截图与按钮回归属于早期构建 `152E2B…560B4`；拖动专用脚本属于后续构建 `E2ABF6…75B6`；alpha.5 空格修复构建为 `0729d6…34acd8`；前一公开 alpha.6 标题栏精简本机构建为 `0290b3…62135`（公开 CI 下载资产为 `99a810…f98c8cd`）；已发布 alpha.7 多窗格构建为 `d77d7f…519e13`；已发布 alpha.8 Starship 构建为 `8476f462…0d18`，各阶段保留独立证据，不把旧记录当作当前构建证据。
- 当前 GPUI 设置面板是十项两列布局，仅字体族、配色和光标样式提供面板内下拉菜单；选择菜单时背景保持压暗、footer 固定可见，菜单按空间上翻/下翻。真实回归仅点选 `Consolas`、`rustshell-contrast`、细线/下划线与若干开关/数值，未逐项验证全部已安装字体、全部菜单项及其极端高度/高 DPI；字体与菜单布局新增测试不等于真实鼠标逐项验收。编辑式重设计的颜色、层级与截图观察是本机一轮产品改进证据，不是跨环境主观审美或完整无障碍认证。
- 设置面板现有十二项：字号、行高、内边距、光标样式、选中即复制、光标闪烁、回滚缓冲上限、字体族、配色预设、默认关闭的右键粘贴、导入 WT 配置预览与自定义颜色编辑入口；尚无终端配置管理、字形后备自定义、配置热重载与键位自定义。GPUI 主线的窗格分屏已落地为独立 PTY 的真实切片：背景颜色/字体与设置共用，快捷键固定、每窗格独立终端与 PTY，最多 8 个，尚不支持自定义键位/布局保存恢复、拖出成独立窗口或窗格标签栏；多窗口及高 DPI/长时资源边界见 §2.41。右键粘贴只把文本剪贴板送入活动 shell，未做右键菜单、剪贴板历史、HTML/图片粘贴或 Shift+右键本地扩展选择；真实 GUI 证据只覆盖默认关闭时忽略、不开启选中即复制、通过设置开启、保存后一次右键与重启再次右键，并未在真机矩阵逐一覆盖应用鼠标上报开启时右键仍归应用、按住 `Shift` 旁路、备用屏、其它鼠标键、模态/标签区域、空/不可读剪贴板、超大粘贴或不同 shell。核心与桌面测试核对的是鼠标按钮判定和设置兼容，不把该切片当作所有终端粘贴语义的验收。配色项可循环三种内置预设，也可用键盘编辑器逐通道修改四个特殊色与 16 个 ANSI 项，或在当前角色以单个字符键入十六进制文本（`E`/`F2` 开始，可选开头 `#` 加 3 或 6 位数字与 `a–f`，`Backspace` 编辑、`Enter` 提交、`Esc` 取消）；尚无颜色拾取器、独立主题文件导入/导出、草稿内撤销或整串粘贴输入；整主题撤销/重做是当前编辑器会话内的有界内存历史，最多保留 32 步撤销及对应重做分支，不是持久化版本控制，不跨关闭或重启、不合并配置外部修改，也不提供命名快照或导出。浏览态 `R` 只把当前角色还原到本次打开编辑器的入口色，不撤销其它角色或整个主题。按角色还原的真机证据覆盖受控单窗口/单标签的暗色前景与 ANSI 1、ANSI 2 的 G 通道：真实步进、直接录入、分别还原、保留其它已提交角色、草稿内 `R` 被拒绝、等价无写盘及重启只读复核（两轮各 37/37，见 2.29）；没有 GUI 注入保存或 GPU 失败、整主题事务、其它角色、未捕获/坏基线实机、高 DPI、多标签或长时压力。逐通道真机证据覆盖受控单标签默认暗色的前景及两个 ANSI 项（两轮各 32/32，见 2.27）；直接录入真机证据另覆盖同一起点的前景、两个 ANSI 项、等价提交不写盘、非法字符及位数错误、缩写与混合大小写、草稿内导航隔离和取消（两轮各 43/43，见 2.28）。其余角色/通道与边界主要由模型和浮层测试核对；前述 2.27–2.29 各自的编辑切片未注入保存失败；整主题历史另在 2.30 用只读配置实测撤销保存失败保留主题、磁盘字节与游标，只覆盖单窗口/单标签、受控暗色样例、步进与十六进制提交，未真机逐项覆盖 32 步淘汰、`R` 入栈、GPU 重建失败、多标签/停放、IME 或长时压力。此前预设真机证据覆盖受控样例的普通文字、主要前景/背景及六段 48 色块，默认块光标见证真实渲染但未逐值核对光标/选择色，也未逐项验证完整 16 色表、256/truecolor 全部组合、备用屏、多标签/parked 真机同步、高 DPI、窄窗口、保存失败注入或 GPU 资源上限。字体项来自本机字体库标为等宽的族名，未验证每个候选的真实等宽/字形覆盖或全部可用字体；只注入过只读配置导致的保存失败，未单独注入 GPU 字体或着色重建失败，也未实测字体切换时的 GPU 资源上限、多标签同步、高 DPI、非拉丁字体或长时稳定性。回滚缓冲的真实 GUI 证据只到单标签、普通屏幕、100% DPI 的短时调低后裁剪、调高后新输出填充、再次裁剪和重启读回；提高上限不会恢复已丢弃行，多标签/parked 上限真机、搜索实际重建、备用屏实机、宽字符或超长自动折行历史、极端上限与 GPU/CPU 压力仍待验证，不能用该项外推完整 FR-08。
- 键盘回溯是正常屏幕的本地视口导航，尚无搜索式滚动标记、平滑滚动、鼠标抓取拖动或可配置键位；真机脚本覆盖无鼠标上报的专用探针、默认 100% DPI 单标签与九次导航快捷键动作，并只以真实粘贴的 `q` 核对输入自动回底。`Ctrl+Shift+K` 的本地清空另有最终 release 两轮 13/13：保留实时屏幕和配置上限、返回底部并清除选择状态，重复执行无操作，真实 `q` 只在 Enter 后抵达原始探针；核心单测覆盖普通屏清空后的新输出与容量保持、仅清除选择也报告变化，以及备用屏无操作并保留普通屏历史/选择。GUI 证据只核对可见实时屏幕、导航状态与原始输入，没有通过真实鼠标建立选择再清空，也未真机验证应用开启鼠标上报、备用屏、分页边界、原生备用屏行为、只读/退出后浏览、与设置面板/查找/IME 的组合、并发输出下清空或长时内存回收量化；本地键仍受设置面板与查找输入路由优先级的约束，不把该切片当作完整 FR-08 验收。快捷键与既有桌面快捷键冲突时，交互页和测试记录列出的本地组合优先于 raw 透传，例如 `Ctrl+Shift+Home/End` 不再透传为 `CSI 1;6H/F`。
- 光标闪烁使用固定约 530 ms 半周期，不提供速度、平滑淡入淡出或各光标样式的独立策略；被遮挡/离开实时视口时的暂停与恢复由代码条件控制，设置面板短时暂停另有真机检查；真机仅验证聚焦的单标签默认块光标场景，尚未实测失焦/最小化/被遮挡/多显示器、滚动回溯与查找/IME 期间的行为、其他光标样式、不同负载或长时 CPU/GPU 影响。默认关闭路径的短时无声称保持零新帧，不是 8 小时耐久或直接 GPU 测量。
- 焦点事件已实现 xterm 模式 `1004` 的前台会话状态上报，并在 release 中验证单会话窗口切换和三个独立探针的标签切换、后台静默、补发 `in` 与关闭后相邻标签接管；尚未在真机覆盖设置面板、原生确认框、IME 或其他模态组合、窗口最小化/恢复及全部应用状态，不将这一基础切片当作完整 FR-04 验收。
- PowerShell 7、Windows PowerShell 与 CMD 已通过 release 版逐键回显、`Ctrl+C`、300 行输出和 `exit` 的脚本驱动验证；窗口缩放已通过发布版真实 GUI 的缩小/放大、最大化/还原与系统鼠标拖动右下角烟测。常用修饰键命名键已自动核对到原始 VT 字节（13 组、两轮一致），但不同键盘布局/AltGr 实机输入、长按重复、具体 shell 的完整快捷键语义仍须确认；高 DPI/多显示器、实体鼠标手感与选区对齐、颜色、异常恢复以及 WSL 仍需要逐项验证，多驱动矩阵也尚未完成。交互粘贴矩阵的 Git Bash 截图中提示符装饰/路径部分字符被视觉识别为方框，命令、中文与 shell 报告可读且一致；该局部显示现象尚待区分字体回退、终端编码或提示符样式。
- 终端客户端的转义序列行为由 VTE 兼容层提供，不等同于对 Windows Terminal 行为差异的完整兼容性证明。
- Windows Terminal 导入有命令行离线预览/写入，以及内联设置下方的图形只读预览、取消和显式保存候选；两者共享静态映射子集，未覆盖全部 WT schema。图形证据只使用受控静态样例、一个未单独记录 DPI 的桌面环境、单窗口与终端主色像素计数，未在真机覆盖任意已装 WT 源、全部 16 色/光标/选择色、动态 `source` 终端、动作/键位/主题自动迁移、损坏 JSONC 或保存失败时的预览错误界面、再次导入同一 ID 的图形路径、同时启动全部导入配置、自动从 WT 接管会话或运行中热切换；当前已保存的终端/外观仍需重启后应用，新导入配置由选择器按名称/ID 手动选择。动态配置等未支持项会被逐项列出并跳过，不执行或猜测其行为。

下一阶段先补齐 M0 的其余可量化验收（直接 GPU/显存计数、显示扫描输出时延与帧稳定性、跨 shell/DPI/异常路径），并继续长时间耐久观察；同时继续验证大量标签与高频后台会话的资源边界，同时验证多窗格与高频后台会话的资源边界，继续完善设置面板（颜色拾取器/主题导入导出、终端配置管理，以及更广的 Windows Terminal 导入兼容与热加载），再考虑多标签与窗格布局持久化。单会话查找、本地鼠标选择、滚轮回溯、本地键盘回溯与输入自动回底、普通屏本地清空回溯、应用鼠标上报、显式启用的焦点上报（含多标签前台状态同步）、分标签页、新标签终端配置选择器与配置继承、固定容量标签窗口与隐藏标签路由、十二项基础内联设置（含字体族切换与保存回滚、键盘字号缩放与失败回滚、内置配色预设实时重着色、可选右键文本粘贴）、Windows Terminal 图形导入预览与隔离保存候选、自定义调色板逐通道编辑与即时重着色、键盘十六进制直接录入与规范化保存、按角色还原编辑器入口快照、会话内有界整主题多级撤销/重做与保存失败保留游标、运行中回滚缓冲上限与可选光标闪烁、可选 CPU 侧时延与进程空闲门禁、脚本化真实 GUI 烟测已作为工程增量落地；GPUI 另新增独立 PTY 多窗格分屏（§2.41）。其中进程空闲指标仍不等同于直接 GPU 计数器或显示扫描输出验收，其余功能也不计入 M0 退出证据。
