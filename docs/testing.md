# 测试与性能记录

最近更新：2026-12-24。记录的是当时机器上的观察值，不是产品 SLA 或跨机器保证。当前已有发布版 CPU 侧输入/输出交付时延分布、一次完整的 2 小时混合负载资源记录，以及一次 5 分钟静止窗口的空闲 CPU/重绘门禁；显示扫描输出（scanout）、真实光子到光子时延、直接 GPU 利用率/显存计数与更长时间尺度的稳定性仍待测量。

## 1. 环境

| 项目 | 值 |
| --- | --- |
| 系统 | Microsoft Windows 11 企业版 Insider Preview，10.0.26320 |
| CPU | 12th Gen Intel Core i5-12400，6 核 / 12 逻辑处理器 |
| 显卡（系统枚举） | NVIDIA GeForce GT 730，驱动 27.21.14.5671 |
| Rust / Cargo | 1.100.0（`0ef1bc386`，2026-11-09）；Cargo 1.100.0 |

当前只在这一台环境验证。其他 Windows 版本、显卡、DPI、输入法与 shell 组合没有数据。

## 2. 自动化测试

**公开预发布 `v0.1.0-alpha.11`：右上角六个按钮共用圆形描边，最小化恢复无残留。** 2026-12-24 对最终发布源执行质量门：**178 项默认单测通过、0 失败、1 ignored**：desktop 62、desktop config_cli 4、GPUI **48**、pty 7、独立 pty-tests 2、settings **32**、term-core 23；ignored 仍为 pty 资源压力测试。`cargo fmt --all -- --check`、全工作区全目标 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、上述测试与锁定离线 release 构建均以退出码 0 完成；Clippy 日志保留第三方依赖 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示，不把它写成第三方依赖已零提示。隔离 release **11,505,152 字节**、SHA-256 `639FB9E90074D745876306BE4B7138B3A37C0018549A82D919DA515ADD8A0E20`，`--version` 退出 0 输出 `RustShell GPUI 0.1.0-alpha.11`。发布 exe 取自该验证件，两份独立真实桌面报告各 **52/52**、各 9 张 PNG，另有最终 release 六入口的默认/悬停/按下、最大化/还原与最小化恢复实拍。上一版 alpha.10 的命令库身份（178 项默认测试、两轮各 47/47 及原归档）保留于 §2.44；更早 alpha.9 的 168 项和 69/69 配置烟测保留于 §2.43。本版证据见 §2.45、[发布说明](releases/v0.1.0-alpha.11.md)与[验证审计](evidence/command-library-alpha11/audit.json)。

```powershell
cargo test --workspace --offline
```

`v0.1.0-alpha.9` 的归档结果：**168 项默认测试通过、0 失败**；另有 1 项显式资源压力测试默认标记为 ignored。GPUI 贡献 43 项模型/视图/设计令牌/更新器、键盘编码、内嵌品牌资源、窗格布局与 Starship 启动计划测试；设置模型 27 项包含中文初始 TOML 说明、字段注释、严格校验、热加载、兼容迁移与手写往返；其余 98 项为 desktop（含 config CLI）、独立 Pty 集成与终端核心测试。`cargo fmt --all -- --check` 与全工作区全目标 Clippy `-D warnings` 同时通过；最终 release 在独立 target 目录中构建，详见 §2.43。公开 `alpha.8` 的历史身份为 **167 项默认通过**（GPUI 49 项含旧弹窗交互、settings 20 项），其归档保留在 §2.42；更早 alpha.7 的 160 项记录见 §2.41，alpha.6 的 149 项见 §2.40。历史小节中的计数、资产路径和弹窗行为不代表 alpha.9。

| 套件 | 数量 | 覆盖内容 |
| --- | --- | --- |
| `rustshell-term-core` | 23 | ASCII/光标、resize 保留内容、CJK 宽单元与组合字符、选择转文本、truecolor/256 色/反显、标题与备用屏幕事件、跨块 UTF-8/转义序列、回溯与视口快照；字面量查找的顺序/正则元字符转义/智能大小写、跨行与宽字符高亮、历史命中自动滚动；鼠标 SGR 编码、模式启停/互斥、`1007` 备用屏滚轮与本地 Shift 旁路；模式 `1004` 默认关闭、显式启停、焦点入/出编码与鼠标模式互不干扰；回溯页步进、顶/底与负向越界的钳位；运行中调整历史上限的缩小裁剪、扩大不造历史、零上限、备用屏幕、选择锚点及缓存失效；内置暗色/亮色/高对比度预设的默认前景、背景、光标及语义色表，替换主题后已有快照中的默认前景/背景、语义红/亮红/蓝背景随新色表解析，原文字与显式 truecolor 前景保持不变；普通屏清空回溯保持完整可见快照、清零历史和视口、清除选择、无变化时返回 false，后续输出遵守原上限；备用屏清空不改变备用屏或选择并保留普通屏历史 |
| `rustshell-pty-windows` | 9 + 1 ignored | 真实 `cmd` 进程输出收集、交互输入抵达 shell、100 次含 resize 的会话生命周期、非法尺寸/缺失程序拒绝、配置环境变量覆盖抵达子进程、环境块大小写覆盖与隐藏 `=C:` 条目保留；显式压力项验证 16 MiB 真实 ConPTY 输入 |
| `rustshell-settings` | 20 | 默认值合法与往返、非法值校验、损坏或未来版本文件拒绝且不覆盖、未知字段容忍、文件系统配置发现、首次创建、原子替换且无临时文件残留；Starship 预设缺字段默认 Off、四档合法语义（含旧本地草稿别名迁移）、保存加载后仍保持所选档且不改其它默认值；旧 `appearance` 缺少 `line_height` 时默认 `1.34` 并保留其他字段；Windows Terminal JSONC 注释/尾逗号、静态终端与默认项映射、字体与配色、重复导入幂等、保存后重新加载、无效字段回退、非法文档拒绝、含奇偶反斜杠的 Windows 命令行拆分、目录和颜色边界；三个内置预设合法且互异、转成终端主题后暗色等于核心默认值、亮色背景与高对比度光标值正确；改色或改名的自定义主题不被误认成内置预设；可选右键粘贴缺字段默认关闭、旧配置往返不改其它默认值、开启保存后重新加载仍开启 |
| `rustshell-desktop` | 62 | 时延标记的输入/输出/提交分解、输出突发合并、无输出帧的渲染耗时、未配对输入不会泄漏到后续帧；鼠标连击计数/中断、备用屏滚轮方向键、退出通知状态转换；标签页相邻/循环选择、数字键映射、状态切换与退出提示、shell 标题到标签名的路径化简；标签栏文字宽度预算与截断；设置面板选择移动/循环切换/量化步进与回滚缓冲上限的 `1000` 行步进/`0…1000000` 钳位、覆盖层渲染/长错误尾部/窄网格/不修改终端模型；前台焦点状态机随模式、窗口焦点、标签切换和退出而转换且重复状态不重报；拖拽元数据左右移动、两端夹紧及缺失/同槽/单标签不变，活动标签键盘相邻移动、两端保持原顺序与活动 id；未修饰命名键与 DECCKM、Shift+Tab、Ctrl/Alt+Backspace、AltGr 字符/空格保留文本路径，以及修饰游标/功能键的 xterm 参数编码；十二项设置面板的离散项切换、光标闪烁半周期定时/活动重置/停止恢复与实际呈现状态去重；键盘视图导航动作的修饰键/Shift 别名/负向过滤作用域；新标签配置选择器的预选/当前配置缺失回退、上下循环/首尾跳转/空列表拒绝/关闭重开，以及覆盖层标识、选择样式、ID 列、预留八行长列表滚动与窄网格；字体族默认值、等宽字体清单的取模循环、空清单保持原值、离散项不误调字体与补充字体行的覆盖层布局；配色项从默认暗色按正/负方向切换与回绕、零方向无操作、Enter 从亮色推进到高对比度、主题循环不改字体，以及改名/改色的自定义主题显示“自定义”并从相应边界回到内置预设；字体行与补入配色后的面板高度/底部背景/选中行/窄网格/错误尾部渲染，并随第十项右键粘贴更新完整面板与紧凑布局；固定容量标签窗口的完整页、追加、活动项右侧保留、最小平移、负方向不倒退及空/收缩分页，收缩后活动项夹紧、箭头按方向路由、无隐藏项不绘制，以及窗口缩放重算容量并同步夹紧；可选右键粘贴默认关闭，开启后仅 `Right` 按钮返回真，`Left/Middle/Back/Forward/Other` 均不触发；`Ctrl+Shift+K` 清空回溯组合的物理键判定，缺少 Ctrl/Shift 或带 Alt 不触发、其他键不误触；字号缩放模型单点步进、上限/下限钳位、默认重置不动其它外观项，保留 `15.5→16.5 pt` 小数增量、重置只改字号；主键盘/小键盘增、减、重置的物理键作用域、增档接受 `Shift` 而减档/重置须不带 `Shift`、缺 Ctrl/Shift、Alt/AltGr 与其它键隔离；Windows Terminal 图形导入预览保留候选及报告计数而不改动候选、限定十行的滚动夹紧、空报告仍有来源与解释行、加载器读取 JSONC 候选并拒绝同路径/缺失/非法源，以及导入预览浮层的滚动/保存/失败/窄网格和设置列表下方导入入口的布局；自定义调色板编辑器另有 20 个角色与 3 个通道的循环/首尾/全角色标签覆盖、单通道 `±16` 边界钳位/规范化小写 `#rrggbb`/仅改所选颜色/回到原值恢复预设识别、三或六位及畸形十六进制处理；其十行滚动浮层单测核对标题通道/选中十六进制、前景到 ANSI 15 的窗口切片、错误尾部、紧凑网格和原始终端不变；另有 2 项按角色还原测试：浏览态 `R` 仅把当前角色改回打开编辑器时的入口颜色，保留其他已经提交的角色修改、主题内部名称和预设识别规则，重复还原已匹配的规范色无操作且不写盘，逐项还原全部角色可恢复原预设识别，自定义起点也可还原且仍是自定义；未捕获入口、越界角色或不可解析的入口/当前色均不修改主题。另有 2 项十六进制文本录入测试：浏览态不写入、草稿仅接受开头 `#` 与大小写数字/字母、重复 `#`/非十六进制/超长输入拒绝且保持草稿、Backspace 可清除空草稿错误并删除最后字符、取消不改选中角色与通道；无草稿提交、两位草稿与缺字符均拒绝且主题不变，合法三/六位值展开并规范化为小写、仅改当前角色并保持主题名及其它字段、等价规范色返回无变化、输回原色重新识别内置预设，以及最终 Settings 校验通过。应用层 Enter 的原子提交/回滚和 Esc 取消由 2.28 的真实 GUI 轨迹核对，没有独立应用事件状态机测试。另有 3 项整主题历史测试：`history_shortcuts_require_the_editor_chord_and_preserve_altgr_boundaries` 核对仅浏览态接受 Ctrl+Z、Ctrl+Y、Ctrl+Shift+Z 的完整键判定，AltGr、草稿、缺 Ctrl 或额外修饰不误触发；`whole_theme_history_undoes_redoes_branches_and_restores_every_field` 核对一次记一步、撤销恢复完整上一份主题（含名称、全部颜色与其它已提交角色）、重做恢复另一侧、新提交切断旧重做分支、空栈无目标、零深度不发明历史、入口基线不随编辑或淘汰改变；`history_keeps_the_newest_entries_at_its_limit_and_does_not_replace_the_baseline` 连续记录超过 32 次，核对只保留最新区间且基线仍可独立用于 `R`。这些是模型测试，不等同于实机逐项触发全部快捷键或 32 步写盘。 |
| `rustshell-gpui` | 49 | `terminal_view` 8 项、`settings_dialog` 7 项、`design` 3 项、`main` 3 项、`cursor` 3 项、`updater` 9 项、`panes` 11 项、`starship` 5 项。Starship 测试覆盖 PATH 目录查询顺序、只对受支持 PowerShell 注入环境变量、异常参数不被追加 bootstrap、内嵌 Night/Mono/SpaceX 各自配色/斜切平行四边形/合法引号与超时、受管文件原子更新且不改外部文件；设置对话框测试覆盖四档顺序、SpaceX 选择、保存和重开读回。panes 保留递归二轴分割、独立编号、几何方向聚焦、临时缩放、按方向扩大、比例钳位、全树均分、关闭折叠/邻格激活、8 格上限与 AltGr 文本保护、全部窗格快捷键修饰边界。其余保留真实键位编码、设置原子保存/失败回滚、更新器安全和标题栏品牌几何；纯逻辑单测不执行 GPU 绘制。 |
| `rustshell-desktop` 的 `config_cli` 集成测试 | 4 | 预览无副作用、显式写入保留无关配置且重导幂等、源与目标同路径被拒绝且不修改、损坏源或无效参数不破坏已有目标、深路径父目录创建、导入后的默认项与终端清单 |

新版 GPUI 的 SpaceX 黑白视觉重构另见 §2.33：沿用真实 GPUI 绘制与原生输入，两轮各 34/34 项检查通过；该轮之后的自绘标题栏拖动修复由 §2.34 在更新的发布构建上两轮各 26/26 核对。旧版彩色界面截图属于此前阶段，不能作为当前皮肤或新构建的证据。GUI 的输入法、完整剪贴板矩阵等仍没有完整的自动化断言套件。配置导入的 JSONC 解析、映射和隔离写回由单元测试与真实子进程集成测试覆盖，另对本机安装的真实 Windows Terminal 配置和导入后的 GUI 启动做了观察（见 2.9）。其余真机结果属于人工/脚本辅助验证；其中时延脚本会驱动真实 release 窗口与真实 shell，但只记录 RustShell 进程内的 CPU 侧时间戳；窗口缩放另有真实 GUI 脚本核对 ConPTY 尺寸事件、窗口截图与退出状态，回溯滚轮另有真实输入脚本核对本地视口、Shift 旁路与子进程收到的鼠标字节，多标签另有真实键盘/鼠标脚本核对独立 shell PID、后台输出、原生确认框与最终退出，内联设置面板另有真实键盘脚本核对即时保存、原 shell 存活与重启后的磁盘值和界面值（见 2.10）；修饰键协议另有真实键盘脚本逐字节核对专用探针的原始 VT 输入（见 2.11）；焦点上报另有真实前台切换脚本核对模式 `1004` 的原始入/出字节和应用退出（见 2.12）；多标签焦点另有三个独立探针和真实键盘切换，逐进程核对模式 `1004` 的原始报告（见 2.13）；多标签鼠标重排另有真实拖动脚本核对槽位顺序、活动/后台会话 PID 与新槽位点击路由（见 2.14）；键盘重排另有真实系统修饰方向键，核对原始按键送达、顺序、原 shell PID、边界不环绕与点击路由（见 2.15）；可选光标闪烁另有默认关闭、设置开关与磁盘值、重启后按实际提交帧测周期、输入恢复可见、模态暂停和关闭后静止的真实 GUI 脚本证据（见 2.16）；本地键盘回溯另有真实系统按键、隔离原始探针、视口状态与截图像素核对（见 2.17）；运行中回滚缓冲上限另有真实设置面板调低/调高、磁盘值、活动历史实时裁剪及后续输出填充、输入回底与重启读回（见 2.18）；新标签终端配置选择器另有真实键盘导航、模态输入隔离、取消无副作用、确认启动真实不同进程及 `Ctrl+Shift+T` 继承配置的证据（见 2.19）；字体族设置另有真实系统键盘的等宽字体清单/循环、GPU 重建后布局度量、只读保存失败回滚及重启读回证据（见 2.20）；运行中配色预设另有真实九项设置切换、磁盘与 trace、现有单元格重着色后精确 RGB 计数、保存恢复和重启读回证据（见 2.21）；固定容量标签窗口另有七个独立真实原始探针、真实两端箭头点击、隐藏标签与可见槽位路由、活动项自动平移、退出标签保留/中键关闭、拖拽重排后点击及窗口 DPI/箭头像素核对（见 2.22）；普通屏本地清空回溯另有真实 `Ctrl+Shift+Home/K`、隔离原始探针、历史/偏移诊断、重复无操作、实时画面哈希及真实 `q`/Enter 输入隔离证据（见 2.23）；可选右键文本粘贴另有最终 release 的默认关闭、十项面板保存开启、真实右键原始括号探针载荷与重启再次右键证据（见 2.24）；键盘字号缩放另有真实 `Ctrl+=/-/0`、只读保存失败回滚、GPU 重排度量、原始探针仅收到结束标记与重启读回证据（见 2.25）；Windows Terminal 图形导入另有真实设置入口、受控 JSONC 只读预览与滚动/取消、两次预览的隔离保存、源字节不变、候选中默认项与调色板/字体、新标签选择器和重启后真实导入配色/字形/十项读回的两轮证据（见 2.26）；自定义调色板编辑器另有真实键盘逐通道改前景/两个 ANSI 角色、三次原子保存与即时重着色、返回设置与重启读回的两轮证据（见 2.27）；十六进制直接录入另有真实键盘的单字符/大写/非法字符、等价提交不写盘、三/六位规范保存、草稿内导航隔离、取消与重启读回的两轮证据（见 2.28）；按角色还原另有真实键盘逐项恢复前景及 ANSI 1/2 的 G 通道、保留其它已提交角色、等价还原不写盘、草稿内 `R` 被拒绝、取消后还原无操作与重启只读复核的两轮证据（见 2.29）；整主题多级撤销/重做另在最终 release 上以真实步进、十六进制提交、有限分支、只读撤销失败与重启复核连续两轮各 `40/40`（见 2.30）。

### 2.1 16 MiB ConPTY 输入压力

```powershell
cargo test --offline -p rustshell-pty-windows --test large_input -- --ignored --nocapture
```

日期：2026-12-17；测试 profile 为本仓默认 `opt-level = 1`、依赖 `opt-level = 2`。测试启动 `rustshell-pty-probe`（同一 crate 的辅助二进制），把 ConPTY 输入缓冲切到 raw 模式，传入 16 MiB 可打印 ASCII 模式并核对长度及 FNV-1a 指纹。结果：

| 指标 | 实测值 | 说明 |
| --- | ---: | --- |
| 调用方 `PtySession::write(16 MiB)` 返回耗时 | 12.906 ms | 包含分块与复制到 64 MiB 上限的有界队列；不等待 shell 消费 |
| 从开始排队到探针确认收到全部字节 | 38.110 s | 经过真实 ConPTY/conhost；本机这一路径吞吐约 0.44 MiB/s |
| 完整性与长度 | 通过 | 16,777,216 字节，FNV-1a `3f6760def77a2325` |

意义与边界：

- 修复前 `write` 直接在 UI 线程循环 `WriteFile`，大粘贴会在子进程消费前卡住窗口事件循环。现在写线程独占阻塞 I/O，调用方只做有界排队；输入错误会把窗口标题改为可读提示。
- 38.1 秒是本地 ConPTY 路径的实测吞吐，不是可移植的保证，也不代表最终提示符已经处理完整个 bracketed paste。
- 这是库层 raw-mode 探针的结果，不等同于完整 GUI 剪贴板路径；后者的实测见下节。

### 2.2 发布版 GUI：真实剪贴板 → `Ctrl+V` → 括号粘贴探针

复现命令（先构建 release 桌面程序、debug 探针和 16 MiB 夹具）：

```powershell
cargo build --release --offline -p rustshell-desktop
cargo build --offline -p rustshell-pty-windows --bin rustshell-pty-probe
python scripts/make-bracketed-fixture.py
./scripts/smoke-bracketed-paste.ps1 -Fixture target/bracketed-16mib.bin -TimeoutMs 120000 -ResultDirectory target/bracketed-16mib-run1
```

脚本把 UTF-8 夹具文本写到真实 Windows 剪贴板，启动带专用探针配置的 release 窗口；探针开启 `ENABLE_VIRTUAL_TERMINAL_INPUT`、`ENABLE_PROCESSED_INPUT` 与 UTF-8 控制台代码页，设置模式 `2004h` 后写就绪文件。脚本等待就绪并留 300 ms 给输出泵解析，再用系统 `SendInput` 发 `Ctrl+V`。应用走真实的 `WM_PASTE → 剪贴板读取 → 换行归一化 → 括号包装 → 写队列 → ConPTY` 路径；探针只接受 `ESC[200~` + 精确字节数载荷 + `ESC[201~` 并校验 FNV-1a，从不伪造终端输入。日期：2026-12-17。结果：

| 夹具 | 剪贴板文本 → 归一化载荷 | 校验 | `dispatch_to_report` | 探针首字节→报告完成 |
| --- | ---: | --- | ---: | ---: |
| 短中英文两行 | 25 B | 一致，FNV-1a `ea7b9278097c5c93` | 61.923 ms | 0.454 ms |
| 中文/ASCII/符号/CRLF 混合 | 198,000 B → 189,000 B | 一致，FNV-1a `daf2c732d969164d` | 373.806 ms | 334.381 ms |
| 混合中英文 16 MiB × 3 次 | 17,052,252 B → 16,777,216 B | 三次长度与 FNV-1a `38828c76e319b1b9` 全部一致 | 28.32 / 28.44 / 28.64 s | 28.20 / 28.31 / 28.47 s |

`dispatch_to_report` 从发送 `Ctrl+V` 开始，包含消息派发、剪贴板读取/换行转换、括号包装、队列与 ConPTY 阻塞 I/O、探针接收和 20 ms 轮询；探针计时从首次成功 `ReadFile` 到尾部标记收齐，不包含脚本的 300 ms 同步余量。它们都是本机用户态墙钟观测，不含显示扫描输出。

同一组 16 MiB 运行中，脚本每 250 ms 向 RustShell 主窗口发送一次带 250 ms 超时的 `WM_NULL`（`SendMessageTimeout`）确认 UI 消息泵持续处理消息：三次分别为 111 / 110 / 110 次，失败 0 次，单次最大往返 0.97 / 0.60 / 0.67 ms。它证明传输期间窗口消息泵未被 `WriteFile` 长时间卡住；不等同于帧率或视觉流畅度测量。

内存观测（WorkingSet）：16 MiB 三次粘贴前 144.6 / 146.4 / 144.6 MiB，探针报告时 178.4 / 177.2 / 177.9 MiB，再空闲 1 秒后 178.4 / 178.7 / 178.3 MiB，进程峰值 253.7 / 256.9 / 253.7 MiB。释放回收仍未由 1 秒样本证明；它说明峰值有界且窗口仍响应，不能替代 2 小时混合负载的资源趋势。

边界：探针是非交互专用程序，因此证明的是 GUI 剪贴板输入整链路与括号协议，不是 PowerShell/CMD 对 16 MiB 括号载荷的命令处理；真实交互式 shell 的小载荷另见 2.4，仍未覆盖把 RustShell 复制结果粘贴到外部记事本、非 `Ctrl+V` 的菜单/Shift+Insert 粘贴或交互式 shell 的 16 MiB 括号载荷。单次脚本运行的原始 JSON（含小/中/大样本）保存在 [bracketed-paste 证据目录](evidence/bracketed-paste/)，夹具字节生成规则见 [make-bracketed-fixture.py](../scripts/make-bracketed-fixture.py)。

### 2.3 发布版 GUI：鼠标拖选 → `Ctrl+C` 复制 → 再次 `Ctrl+C` 透传

脚本：[smoke-selection-copy.ps1](../scripts/smoke-selection-copy.ps1)，夹具：[selection-fixture.ps1](../scripts/selection-fixture.ps1)。复现：

```powershell
./scripts/smoke-selection-copy.ps1 -ResultDirectory target/selection-smoke
```

脚本启动独立 release 窗口，子进程用真实 PowerShell 7 输出四行固定文本，其中前两行分别为 36/37 个单元，第三行 38 个单元且含中文。先把系统剪贴板设为随机哨兵；聚焦窗口后用 `SetCursorPos` + `mouse_event` 从第一行首字符拖到第三行末尾并释放。脚本立即读取剪贴板，必须仍是哨兵，证明默认 `copy_on_select=false` 没有在松开鼠标时暗自复制；随后用系统 `SendInput` 按一次 `Ctrl+C`，必须在 3 秒内读到恰好三行预期文本（含中文，统一换行后逐字符相等），并产生选择清除后的画面。接着在无选择状态再按一次 `Ctrl+C`；真实 PowerShell 夹具正在 `Start-Sleep`，收到透传的 ETX（`0x03`）后退出，窗口标题必须变为 `终端已退出 — RustShell` 且 stderr 为空。脚本最后关闭窗口并恢复原剪贴板。它会打断该夹具并对桌面发送真实输入，运行期间应保持桌面空闲，不与其它 GUI 烟测并行。

2026-12-17 连续两次结果均为 `status=ok`：`copy_on_select_stayed_off=true`、`selection_copied=true`、`ctrl_c_reached_shell=true`，拖动坐标与 DPI 也随结果记录。它验证了 RustShell 的选择高亮、剪贴板写出、一次 `Ctrl+C` 优先复制并清除选择、第二次 `Ctrl+C` 作为控制字符抵达子进程；不能替代把结果实际粘贴进记事本/编辑器的外部应用验收，也没有用该脚本验证 `Ctrl+Shift+C`、`Ctrl+Insert` 或 CMD/PowerShell 对多行粘贴的解析。选择前截图（窗口标题栏与三行灰色高亮可见）及原始结果：

| 运行 | 原始结果 | 画面 |
| --- | --- | --- |
| 16:48:48 | [run1.json](evidence/selection-copy/run1.json) | [run1.png](evidence/selection-copy/run1.png) |
| 16:49:00 | [run2.json](evidence/selection-copy/run2.json) | [run2.png](evidence/selection-copy/run2.png) |

### 2.3.1 发布版 GUI：双击选词、三击选行与再次复制

同一脚本随后用真实鼠标双击第二行单词 `BRAVO` 并 `Ctrl+C`，要求系统剪贴板恰好等于 `BRAVO`；再真实三击第三行并 `Ctrl+C`，要求得到 `SELECTION CHARLIE 9876543210 third row`。最终在无选择状态下第三次 `Ctrl+C`，必须仍能透传 ETX 让真实 PowerShell 夹具退出。该回归同时检查拖选、双击、三击和选择清除后的键盘路由，不把三击后的尾随空格计作单词值；中文行的实际粘贴另见 2.4。

2026-12-17 release 运行 `status=ok`：`selection_copied`、`word_double_click_copied`、`line_triple_click_copied` 与 `ctrl_c_reached_shell` 全为 `true`。原始结果与截图：[run3-multiclick/selection-result.json](evidence/selection-copy/run3-multiclick/selection-result.json)、[run3-multiclick/selected.png](evidence/selection-copy/run3-multiclick/selected.png)。本机没有覆盖不同 `GetDoubleClickTime`、刷新率或触控板手势的输入时序差异。

### 2.3.2 发布版 GUI：应用鼠标上报的 SGR 字节核对

脚本：[smoke-mouse-reporting.ps1](../scripts/smoke-mouse-reporting.ps1)。真实 release 窗口的子进程是 `rustshell-pty-probe mouse REPORT_PATH`：探针开启 `1000/1002/1003/1006`，用原始控制台输入读取并记录收到的每个字节；脚本用真实 `SetCursorPos`、`mouse_event`、`keybd_event` 依次施加左键、右键、中键、一次跨单元格拖动和上/下滚轮，再发送 `Enter` 结束。断言端把十六进制记录解析为 SGR，核对三类按键均有按下/松开、拖动期间有 motion 且释放坐标跟随最后拖动点、滚轮码 `64/65`、所有字节都落在 SGR 鼠标协议内，最后核对真实 shell 退出与空 stderr。

2026-12-17 连续两次通过：run2 记录 **26 个 SGR 事件、269 个协议字节、12 个拖动事件**；run1 多一个窗口出现时的 pointer motion，共 **27 个事件、281 字节、12 个拖动事件**。原始结果与画面：

| 运行 | 原始结果 | 画面 |
| --- | --- | --- |
| run1 | [mouse-result.json](evidence/mouse-reporting/run1/mouse-result.json) | [mouse-after-input.png](evidence/mouse-reporting/run1/mouse-after-input.png) |
| run2 | [mouse-result.json](evidence/mouse-reporting/run2/mouse-result.json) | [mouse-after-input.png](evidence/mouse-reporting/run2/mouse-after-input.png) |

这项证据验证 RustShell 自身的模式跟踪、byte 编码与真实输入路由到 PTY；探针不是 xterm.js、tmux 或 vim，所以不把它当作第三方应用的兼容性矩阵。`Shift` 本地旁路、备用屏幕 `1007` 滚轮方向键与回溯滚轮目前由核心/桌面单测覆盖，尚无同等强度的发布版真实输入烟测。

### 2.4 发布版 GUI：系统剪贴板 → 交互式 PowerShell、CMD 与 Git Bash 多行粘贴

脚本：[smoke-interactive-paste.ps1](../scripts/smoke-interactive-paste.ps1)。复现：

```powershell
./scripts/smoke-interactive-paste.ps1 -ShellKind pwsh -ResultDirectory target/interactive-paste
./scripts/smoke-interactive-paste.ps1 -ShellKind powershell -ResultDirectory target/interactive-paste-powershell
./scripts/smoke-interactive-paste.ps1 -ShellKind cmd -ResultDirectory target/interactive-paste-cmd
./scripts/smoke-interactive-paste.ps1 -ShellKind bash -ResultDirectory target/interactive-paste-bash
```

脚本把三条 shell 命令写入真实系统剪贴板：前两条分别把 ASCII 与中文（`PASTE_OK_LINE_1`、`你好 PASTE_CJK_2`）写入由测试配置传到子进程的报告文件，第三条设置一个可观察的窗口标题标记。`pwsh` 与 Windows PowerShell 使用 `Add-Content ... -Encoding utf8` 写报告，最后设置 `PASTE_OK_INTERACTIVE` / `PASTE_OK_WINDOWS_POWERSHELL` 并 `Start-Sleep -Seconds 5` 让标题保持可观察；CMD 先 `chcp 65001>nul`，再用 `>>"%RUSTSHELL_PASTE_REPORT%" echo ...` 追加两行，最后单独执行 `title PASTE_OK_CMD`；`bash` 使用 `printf` 追加报告，最后设置 `PROMPT_COMMAND`，在后续提示符持续发出 `PASTE_OK_GIT_BASH` 的 OSC 0 标题。脚本在 release RustShell 中启动真正的交互式 `pwsh -NoLogo -NoProfile`、Windows PowerShell 的同类参数、`cmd.exe /D /Q` 或 `D:\Git\bin\bash.exe --login -i`。它等待提示符标题、预热，以顶层窗口置前、前台句柄核对和真实标题栏点击确保目标窗口获得输入，发送系统 `Ctrl+V`，等待 900 ms 同时记录报告是否已存在、当前标题是否含标记，再重新确认前台并发送系统 `Enter`。通过的是 shell 自己写出的两行报告、标题标记相继出现、非强制退出码 0 与空 stderr，不是只检查屏幕回显；脚本不向终端发送文本，只通过真实剪贴板和键盘输入驱动。

2026-12-18 最终脚本矩阵实测（每种 shell 连续 3 次，共 12 次；release SHA-256 `F35BE324695E67FCE2001109F29E63D959AA0B49021938B2CA4F14C0CCF2EA1C`）：

| shell / 入口 | Enter 前已有报告 | Enter 前标题已有标记 | shell 写出的报告字节 | 最终结果 |
| --- | --- | --- | --- | --- |
| PowerShell 7.7.1 / `pwsh`，PSReadLine 2.4.5 | 是（3/3） | 否 | 37 B，UTF-8 无 BOM，CRLF | 3/3 `status=ok`，标题 `PASTE_OK_INTERACTIVE — RustShell` |
| Windows PowerShell 5.1.26100.10270 / `powershell`，PSReadLine 2.0.0 | 是（3/3） | 否 | 40 B，UTF-8 BOM，CRLF | 3/3 `status=ok`，标题 `PASTE_OK_WINDOWS_POWERSHELL — RustShell` |
| Windows CMD / `cmd.exe /D /Q` | 是（3/3） | 否 | 37 B，UTF-8 无 BOM，CRLF | 3/3 `status=ok`，标题 `PASTE_OK_CMD — RustShell` |
| Git Bash 5.3.20 / `D:\Git\bin\bash.exe --login -i` | 否（3/3） | 否 | 35 B，UTF-8 无 BOM，LF | 3/3 `status=ok`，标题 `PASTE_OK_GIT_BASH — RustShell` |

12 次运行的 `shell_report_matches=true`、`title_marker_seen=true`、`graceful_shell_exit_seen=true`、`forced_close=false`、退出码 0、stderr 空；每轮均保存关闭前截图。四次结果按平台自有编码解码后均为 `PASTE_OK_LINE_1` 与 `你好 PASTE_CJK_2` 两行，字节差异来自 PowerShell/CMD 的换行与 Windows PowerShell 的 BOM，不是内容差异。逐次状态、标题前后布尔值、报告长度和 SHA-256 汇总在 [矩阵摘要](evidence/interactive-paste-matrix/matrix-summary.json)，原始 `interactive-paste-result.json`、配置、报告与截图位于 [interactive-paste-matrix](evidence/interactive-paste-matrix/)，例如 [CMD 第 1 轮截图](evidence/interactive-paste-matrix/cmd-run1/after-paste.png) 与 [Windows PowerShell 第 1 轮截图](evidence/interactive-paste-matrix/powershell-run1/after-paste.png)。旧版脚本 2026-12-17 的 [PowerShell 7](evidence/interactive-paste/) 与 [Git Bash 跟踪](evidence/git-bash-bracketed-paste/) 保留作历史依据，不替代本次最终脚本的 12 轮结果。

解释与边界：PowerShell 7、Windows PowerShell 与 CMD 的标题标记都在 Enter 前为假、Enter 后为真，而报告在 Enter 前已经由 shell 自己写出；这表明前两条命令在粘贴时已由实际 shell 执行，最后一条设置标题的命令仍待 Enter，三者走的是原始 CR 多行输入路径。本机 `PSReadLine 2.4.5` 元数据中未找到 `2004` 模式字符串；新矩阵不把这三项当作交互式括号模式证据。Git Bash 的旧输入跟踪（`RUSTSHELL_TRACE_INPUT=1`，该次因预期调试行不满足空 stderr 而单独保留）显示 `Ctrl+V` 产生以 `ESC[200~` 开始、`ESC[201~` 结束的一条 `send`，随后独立 Enter；[输入跟踪](evidence/git-bash-bracketed-paste/input-trace.txt) 与 [trace 结果](evidence/git-bash-bracketed-paste/trace-result.json) 证明该版本的括号包装路径，本次最终脚本只以行为与报告/标题前后状态复验，没有再次采样字节跟踪。视觉核对：PowerShell 7、Windows PowerShell 与 CMD 的截图可读到相应标题、含中文的粘贴命令及正常自动折行，未见乱码、重叠或异常遮挡；PowerShell 正在 `Start-Sleep` 时无新提示符是预期行为。Git Bash 截图中命令、中文与标题清楚，但提示符里的部分装饰/路径字符被视觉识别为方框，未在本轮定位为输入、编码还是字体回退问题，不以“画面全部正常”表述该项。该矩阵仍是本机小载荷交互式粘贴，不覆盖 16 MiB 括号载荷被真实交互式 shell 处理、WSL、其他 shell/版本或粘贴到外部应用；专用探针的 16 MiB 协议证据见 2.2，大粘贴回收仍见已知限制。

### 2.5 发布版 GUI：真实窗口缩放 → ConPTY 尺寸事件

`scripts/smoke-resize.ps1` 启动 release `rustshell-desktop.exe`，配置子会话为专用 `rustshell-pty-probe.exe resize REPORT_PATH`。完整脚本先在恢复态用 Win32 `MoveWindow` 把真实顶层窗口从约 `1136×739` 缩到 `936×599`，等尺寸事件稳定并截屏，再放到 `1256×819`；随后最大化、还原，并用系统鼠标输入拖动右下角边框。最后用真实回车结束探针。探针通过 `GetConsoleScreenBufferInfo` 读取 shell 宿主可见的网格尺寸，用 `ReadConsoleInputW` 接收 `WINDOW_BUFFER_SIZE_EVENT`，把事件写入报告，同时在终端画面打印 `RESIZED seq=… cols=… rows=…`。脚本要求列与行都改变、同时出现缩小与增大、最终尺寸事件与探针退出标记一致、应用正常退出且 stderr 为空。

下面的 run1/run2 是初版只执行缩小/放大两段时保留的连续两轮证据。2026-12-17 在 1920×1080、100% 缩放的 release 构建上两轮均 `status=ok`，每轮都观察到 6 个唯一网格尺寸；run1 记录 6 个尺寸事件，run2 记录 5 个：

| 运行 | 探针初始尺寸 | 记录的尺寸变化 | 最终尺寸 | 证据 |
| --- | --- | --- | --- | --- |
| run1 | `81×34` | `102×35 → 81×35 → 81×34 → 66×34 → 66×27 → 90×38` | `90×38` | [结果](evidence/resize/run1/resize-result.json)、[缩小截图](evidence/resize/run1/resize-small.png)、[放大截图](evidence/resize/run1/resize-large.png)、[探针报告](evidence/resize/run1/probe-resize-report.txt) |
| run2 | `102×35` | `81×35 → 81×34 → 66×34 → 66×27 → 90×38` | `90×38` | [结果](evidence/resize/run2/resize-result.json)、[缩小截图](evidence/resize/run2/resize-small.png)、[放大截图](evidence/resize/run2/resize-large.png)、[探针报告](evidence/resize/run2/probe-resize-report.txt) |

两轮在收敛到缩小窗口后都稳定到 `66×27`，放大后稳定到 `90×38`；启动阶段出现过 `102×35 → 81×35 → 81×34` 的中间尺寸事件，因此脚本等待事件稳定后再移动下一次，而不是假设一次窗口操作只产生一个事件。对更新后的 release 窗口截图做视觉核对：缩小图显示 `RESIZE_READY` 与 `RESIZED seq=1` 至 `seq=4`，放大图继续显示 `seq=5 cols=90 rows=38`；文字清楚、顺序连续，无大片异常遮挡、截断或重叠。实测结果与窗口显示一致。

这条链路覆盖 `窗口客户区变化 → 桌面 after_resize → 网格与 GPU 表面更新 → ConPTY resize → shell 内尺寸事件 → shell 输出再渲染`。最大化、还原与真实鼠标拖角由下一节记录；跨多 DPI 移动窗口、不同字体或第三方应用重排仍未验收。

### 2.6 发布版 GUI：最大化 → 还原 → 真实鼠标拖动右下角

最终版 `scripts/smoke-resize.ps1` 在上一节的缩小/放大之后继续：

1. 调用 `ShowWindow(SW_MAXIMIZE)`，用 `IsZoomed` 确认窗口进入最大化状态，等待 ConPTY 事件稳定并保存 `resize-maximized.png`。
2. 调用 `ShowWindow(SW_RESTORE)`，用 `IsZoomed == false` 确认已退出最大化，等待事件稳定并保存 `resize-restored.png`；要求最终网格恢复到最大化前的 `90×38`。
3. 将真实系统指针定位到窗口右下角边框，按下左键、分 16 步向内拖动，再释放；窗口实际从 `1256×819` 变为 `1106×735`，探针每收到一帧驱动后的尺寸变化就更新报告和终端画面，最终保存 `resize-dragged.png`。
4. 用真实回车结束探针，核对 `RESIZE_OK` 的次数、最终尺寸、正常退出和空 stderr。脚本用 `GetDpiForWindow` 记录实际窗口 DPI，而不是写死比例。

2026-12-17 在 1920×1080、窗口 DPI 96（100%）的 release 构建上连续两轮 `status=ok`，原始结果、报告与四张截图归档于 [lifecycle-run1](evidence/resize/lifecycle-run1/resize-result.json) 和 [lifecycle-run2](evidence/resize/lifecycle-run2/resize-result.json)：

| 运行 | 缩小 / 放大窗口 | 最大化窗口（`IsZoomed=true`） | 还原窗口 | 鼠标拖角后窗口 | 事件数 / 最终网格 |
| --- | --- | --- | --- | --- | --- |
| lifecycle-run1 | `936×599` → `1256×819` | `1904×1072` | `1256×819` | `1106×735` | 24 / `79×33` |
| lifecycle-run2 | `936×599` → `1256×819` | `1904×1072` | `1256×819` | `1106×735` | 24 / `79×33` |

两轮记录到的 ConPTY 尺寸序列完全一致，探针初始为 `102×35`，各阶段稳定尺寸为：

| 阶段 | ConPTY / shell 宿主可见网格 | 证据说明 |
| --- | --- | --- |
| 初始 | `102×35` | 窗口完成首次展示后仍有启动收敛事件，脚本等待稳定 |
| 缩到 `936×599` | `66×34 → 66×27` | 宽先变，随后高变 |
| 放到 `1256×819` | `90×38` | 放大稳定 |
| 最大化 | `138×50` | 最大化事件 `seq=6`；`cols` 与 `rows` 均增大 |
| 还原 | `90×50 → 90×38` | 高先回到原值，随后宽回到原值 |
| 鼠标拖角 | `89×38 → … → 79×33` | 连续 16 次逐步缩小，事件 `seq=9…24`；最终与 `RESIZE_OK` 一致 |

对 `lifecycle-run1` 的三张最终窗口截图做视觉核对：最大化图显示 `RESIZED seq=1…6`，最后一行 `cols=138 rows=50`；还原图显示 `seq=1…8`，最后一行 `cols=90 rows=38`；拖角图显示 `seq=1…24`，最后一行 `cols=79 rows=33`。三张图文字清楚、序列连续，无截断、重叠或大片异常遮挡。原始截图：[最大化](evidence/resize/lifecycle-run1/resize-maximized.png)、[还原](evidence/resize/lifecycle-run1/resize-restored.png)、[鼠标拖角](evidence/resize/lifecycle-run1/resize-dragged.png)。

这一步验证了最大化/还原状态转换以及 Windows 非客户区命中测试驱动的真实鼠标缩放；后者不是对应用客户区的模拟拖动，也没有直接向 RustShell 注入 `WM_SIZE`。它仍只覆盖单一 100% DPI 显示器；多 DPI、跨显示器移动、自定义标题栏拖拽区以及 GPU 设备丢失恢复不在本轮结论内。

### 2.7 发布版 GUI：滚轮回溯、Shift 本地旁路与鼠标上报的互斥

脚本：[smoke-scrollback.ps1](../scripts/smoke-scrollback.ps1)。它在两个独立的 release 会话中，用真实系统指针输入（`SetCursorPos` + `mouse_event` 滚轮）驱动 RustShell，并仅在本次烟测给桌面进程启用以 `RUSTSHELL_TRACE_INPUT=1` 为门槛的诊断日志，逐事件核对实际视口偏移与路由。

阶段一让真实 `pwsh` 运行 [scroll-fixture.ps1](../scripts/scroll-fixture.ps1)：短间隔输出 160 行带编号的 `SCROLL_LINE_001 … 160`，每行含 ASCII 希腊字母名称；该程序未启用任何鼠标协议。脚本先用滚轮向上输入，直到诊断确认视口达到历史顶部；截图后再向下直到回到实时底部。共享桌面上观察到非脚本产生的零散滚轮输入，因此脚本按实际视口状态闭环驱动而非假定每个请求的 notch 都只作用于 RustShell；每次仍使用真实指针滚轮消息，不调用终端的滚动 API。两轮 `status=ok` 的测量结果：

| 运行 | 画面上滚请求 / 正向事件 / 正向行数 | 下滚请求 / 负向事件 / 负向行数 | 历史行数 / 最大偏移 / 最终偏移 | 本地事件数 | 证据 |
| --- | --- | --- | --- | ---: | --- |
| run1 | 130 / 113 / +130 | 130 / 128 / −130 | 129 / 129 / 0 | 241 | [scroll-result.json](evidence/scrollback/run1/scroll-result.json) |
| run2 | 130 / 117 / +130 | 150 / 133 / −137 | 129 / 129 / 0 | 250 | [scroll-result.json](evidence/scrollback/run2/scroll-result.json) |

上表的负向行数包含到达顶端/底端后继续滚动时终端夹紧在边界的请求，故可超过在视口中实际移动的行数；正向行数也含到达顶端后的夹紧。两轮常规本地滚轮事件都满足 `alternate=false`、`shift=false`，历史最高偏移达到 `history=129` 且终点回到 `offset=0`；随后才正常关窗。进程退出码为 0，诊断 stderr 仅含 `[rustshell:input]` 跟踪行。

阶段二的子进程换成 release `rustshell-pty-probe.exe scroll REPORT_PATH`：同样打印 160 行 `SCROLL_LINE_…`，随后启用 `1000/1002/1003/1006` 鼠标跟踪并准备读取控制台原始输入。脚本先发送 2 个未修饰的向上 notch，要求视口保持底部且探针收到 SGR 滚轮上报；接着按住 `Shift` 用真实滚轮向上到达历史顶部，再向下回到实时底部，最后发送独立 Enter 结束探针。诊断与子进程原始字节的交叉断言给出：

| 运行 | 探针原始报告 | 未修饰向上 notch 到达子进程 | 未修饰滚轮导致本地滚动 | Shift 本地事件（上/下） | Shift 期间转发给子进程的滚轮 | Shift 最大偏移 / 最终偏移 |
| --- | --- | ---: | ---: | --- | ---: | --- |
| run1 | 48 字节、4 个 SGR 事件 | 2 | 0 | 123 / 130（总 253） | 0 | 130 / 0 |
| run2 | 48 字节、4 个 SGR 事件 | 2 | 0 | 123 / 130（总 253） | 0 | 130 / 0 |

两次探针报告都以 `SCROLL_OK` 结束：原始字节全部属于完整 SGR 鼠标报告，包含 2 个普通移动/定位事件（button code 35）和恰好 2 个 `code=64, final=M` 的向上滚轮事件；没有按键或其他按钮事件。普通的 2 个滚轮经 RustShell 编码并抵达子进程，而视口偏移没有变化。全部 Shift 滚轮事件都在本地滚动且 `alternate=false`，没有额外滚轮码泄漏到子进程，两端均回到偏移 0。两轮探针的 `MOUSE` 原始载荷均为 48 字节；坐标随真实指针位置变化，不以固定坐标硬编码断言。此阶段是 `Shift` 按住时的本地旁路，不覆盖 Alt/Ctrl 等其它修饰键组合或 Windows Terminal 的完整键位映射。

对 run1 的 `PrintWindow` 截图做了视觉核对：[普通会话历史顶部](evidence/scrollback/run1/local-history-top.png) 的标题是真实 `pwsh` 可执行路径，黑色客户区从 `SCROLL_LINE_001` 排到 `032`；[鼠标上报会话历史顶部](evidence/scrollback/run1/shift-history-top.png) 显示探针子会话同样从 `SCROLL_LINE_001` 排到 `032`；[回到实时底部](evidence/scrollback/run1/shift-returned-bottom.png) 显示 `SCROLL_LINE_129 … 160`、`SCROLL_READY lines=160 sgr=1006` 与底部块光标。文字清晰、行号顺序连续，无异常遮挡或重叠，与诊断偏移及探针报告一致。原始截图与完整 JSON（含跟踪行和原始探针 hex）归档在 [scrollback/run1](evidence/scrollback/run1/) 与 [scrollback/run2](evidence/scrollback/run2/)。

这项证据覆盖 `真实滚轮输入 → RustShell 本地回溯/回底`、`鼠标协议捕获滚轮 → SGR 编码 → 子进程` 与 `Shift 临时旁路但不上报` 的发布版闭环。探针是专用控制台程序，不是 vim、tmux 等第三方应用；测试还依赖共享桌面的前台焦点，未覆盖 GPU 输入耗尽、全部鼠标模式组合或跨显示器滚轮。

### 2.8 发布版 GUI：多标签的新建、切换、后台输出与关闭确认

脚本：[smoke-tabs.ps1](../scripts/smoke-tabs.ps1)。它用隔离配置启动 release `rustshell-desktop.exe`，每个标签运行真实的交互式 `pwsh -NoLogo -NoProfile`，并通过配置中的环境变量指定一个 shell 自己追加的报告文件。驱动使用真实系统输入：标题栏点击和安全置于前台的 `Ctrl+Shift+T/W`、`Ctrl+Tab`、`Ctrl+Shift+Tab`、`Alt+1/2`、逐字符文本输入，以及 `SetCursorPos` + `mouse_event` 点击标签栏或中键单击标签；原生确认框按窗口进程 ID 定位，再用 `WM_COMMAND` 选择“是”或“否”。每次切换后让当时活动的 PowerShell 把带自身 `$PID` 的标记追加到报告，脚本以 PID 对照确认命令确实到达了预期进程，而不是只凭标题或截图判断。

两轮运行都由脚本启动、退出并归档，`status=ok`、20 项检查全为 `true`、`desktop_exit_code=0`、stderr 为空；三轮新建的标签分别获得三个不同的进程 ID：

| 运行 | 标签 1 / 标签 2 / 重开的标签 3 PID | 结果与截图 |
| --- | --- | --- |
| run1 | `15344` / `12804` / `15240` | [tabs-result.json](evidence/tabs/run1/tabs-result.json)、[双标签初始画面](evidence/tabs/run1/two-tabs-initial.png)、[标签 2 更新标题](evidence/tabs/run1/two-tabs-active.png)、[关闭确认框](evidence/tabs/run1/close-confirm.png)、[中键关闭后](evidence/tabs/run1/after-parked-close.png) |
| run2 | `6100` / `17296` / `15752` | [tabs-result.json](evidence/tabs/run2/tabs-result.json)、[双标签初始画面](evidence/tabs/run2/two-tabs-initial.png)、[标签 2 更新标题](evidence/tabs/run2/two-tabs-active.png)、[关闭确认框](evidence/tabs/run2/close-confirm.png)、[中键关闭后](evidence/tabs/run2/after-parked-close.png) |

各阶段由 shell 自己写出的报告、进程表与截图闭环确认：

1. **并发会话与后台输出**：标签 1 启动一个延时完成的后台作业；真实 `Ctrl+Shift+T` 创建标签 2 后两者 PID 不同。标签 2 活动期间，报告出现了标签 1 的 `background-done`，随后仍能切换到标签 1 并读到它自己的状态；标签 2 发出的标题标记也显示在活动标签及窗口标题中。这验证了非活动会话的消息泵继续工作，而不是冻结的截图副本。
2. **键盘、鼠标与独立状态**：`Ctrl+Tab`、`Ctrl+Shift+Tab`、`Alt+2`、`Alt+1` 以及真实左键点击标签栏，分别选中了预期 PID；命令均由当前活动会话执行。取消关闭后切回标签 2 仍读到同一 PID。
3. **运行中关闭的确认与取消**：对仍在运行的标签 2 发送 `Ctrl+Shift+W`，窗口出现标题为“关闭标签页”的原生确认框，提示将终止该标签中的进程及其子进程。选择“否”后确认框消失、标签 2 的进程与报告仍存活；再次关闭并选择“是”后进程退出、相邻的标签 1 自动成为活动标签。报告在该时点的快照中没有确认关闭后来自标签 2 的新记录，标签 1 随后继续写入。
4. **重开、中键关闭与最终退出**：再次新建得到与旧标签都不同的 PID。对非活动但仍在运行的标签 1 中键单击，同样先显示确认框；选择“是”后标签 1 进程退出，活动标签 3 保持不变并继续执行报告命令。标签 3 最后执行 `exit` 后按 Enter，应用以退出码 0 关闭，stderr 为空。

对 run1 的发布版截图做了视觉核对：[双标签初始画面](evidence/tabs/run1/two-tabs-initial.png) 顶部两个标签都显示 `pwsh`，第二个为活动标签；[切换后的画面](evidence/tabs/run1/two-tabs-active.png) 中窗口标题为 `TAB2_SMOKE_MARK — RustShell`，标签栏第一个仍为 `pwsh`、第二个随 shell 标题更新为加粗带下划线的活动标签，黑色终端内容与 PowerShell 自动换行正常，块光标位于底部。关闭标签 2 和关闭后台标签 1 后，[单标签画面](evidence/tabs/run1/single-after-close.png) 与[最终画面](evidence/tabs/run1/after-parked-close.png) 都不再显示标签栏，只剩正常终端内容和光标，无残留高亮、文字截断或重叠。确认框截图的标题、两行说明及“是/否”按钮清晰可辨。

这项证据覆盖 `真实键盘/鼠标输入 → 窗口级标签路由 → 每标签独立 ConPTY 与终端状态 → 标签栏/标题更新 → 原生确认与进程回收 → 正常退出` 的发布版闭环。它只验证同一窗口内的 3 个顺序标签、单个 100% DPI 显示器；不是完整 FR-02 验收；本节未覆盖标签拖拽重排，窗内可见槽位间的真实鼠标重排已由 2.14 单列验证。拖出成新窗口、分屏、多窗口、标签栏溢出/滚动、大量标签、长时间高频后台输出、关闭时的崩溃隔离，以及 WSL/非 PowerShell 配置下的标签矩阵仍未覆盖。关闭运行中的标签以原生对话框确认，不声称是系统托盘通知或无干扰关闭。

### 2.9 Windows Terminal JSONC 导入：隔离预览、显式写入与导入终端的真实启动

`rustshell-config.exe` 是独立控制台程序，默认预览不写入，只有显式 `--write` 才把候选写入 RustShell 的独立配置。`crates/settings/src/wt_import.rs` 的 8 项单元测试和 `apps/rustshell-desktop/tests/config_cli.rs` 的 4 项集成测试覆盖了 JSONC、字段映射、动态配置跳过、无效值提示、幂等重导、已有终端保留、恶意/同路径/损坏源保护与原子保存；映射的合成测试夹具包含静态终端、字体、颜色、游标、目录和启动参数，不代表真实配置包含全部字段。

2026-12-18 午间又在最终 release 上验证本机实际安装的 Windows Terminal 配置（包目录 `Microsoft.WindowsTerminal_8wekyb3d8bbwe`）：源文件 2,932 字节，SHA-256 为 `dd7897ad686707b86ea8e6f1817de2e2c144e06da68ffd2d12b06cd53b48d56a`。目标为独立 `target/wt-import-release/candidate.json`，不触碰真实配置文件。

| 检查 | 观察结果 | 原始记录 |
| --- | --- | --- |
| 预览无副作用 | release CLI 退出码 0，源 SHA-256 前后相同，指定的预览目标未创建；输出逐项报告导入与未支持项 | [real-preview.txt](evidence/wt-import/real-preview.txt) |
| 显式写入 | release CLI `--write` 退出码 0，源 SHA-256 前后不变；候选写入的 SHA-256 为 `c1f2d931405e863d2aef83bdb56e6b890e17e19ff812fe97ca5bf61865d82b34`；报告结果 6 个终端配置（原有自动发现 4 个 + 导入 2 个）、未支持 13 项、注意 7 项 | [real-write.txt](evidence/wt-import/real-write.txt) |
| 导入结果与默认项 | 保留自动发现的 `pwsh`（默认）、`powershell`、`cmd`、`wsl`，并加入带 WT GUID 的 Windows PowerShell 与“命令提示符”静态终端；`list-profiles` 确认星标仍为 `pwsh` | [real-candidate-profiles.txt](evidence/wt-import/real-candidate-profiles.txt) |
| 动态配置与不支持项 | 实际配置中 6 个无静态 `commandline`、依赖动态 `source` 的终端均被跳过并说明原因；`$help`、`actions`、`copyFormatting`、`keybindings`、`newTabMenu`、`themes` 等 13 项明确报告未支持。没有把源文件中的“默认终端”名强行当作可启动命令，也没有声称映射了动作或键位 | [real-preview.txt](evidence/wt-import/real-preview.txt) |
| 启动导入的 CMD 并执行真实命令 | 最终 release 使用 `--config` 指向候选、`--profile wt-0caa0dad-35be-5f56-a8ff-afceeeaa6101` 启动，标题为 `C:\WINDOWS\System32\cmd.exe — RustShell`；真实系统键入 `echo RUSTSHELL_IMPORTED_PROFILE_OK` 后，截图显示命令、同名输出和新提示符。随后键入 `exit`，标题变为 `终端已退出 — RustShell`，再按 Enter 正常关闭，退出码 0、stderr 为空、WorkingSet 约 150.1 MiB | [gui-run.json](evidence/wt-import/gui-run.json)、[imported-cmd.png](evidence/wt-import/imported-cmd.png) |

`gui-run.json` 记录最终桌面二进制 SHA-256 为 `cca8b01a9efe12ebafafc43fa592bac559b13cd579bf8a5fee1985598cfd0511`，配置 CLI 为 `186f6fda417917a80790ecb6f836794c6a4e7f94f4f711a66f6a9652d399d1eb`。导入后的安装/选择终端未涉及注册表、默认终端接管或自动切换用户配置；跨版本/大型 WT schema、真实配置中自定义配色渲染、以及其他 locale/动态源仍属于兼容性边界，不能由这两项静态导入结果外推为 FR-10 完整验收。

### 2.10 发布版 GUI：内联设置面板、即时应用、原子保存与重载终端

`scripts/smoke-settings-panel.ps1` 使用最终 release 桌面程序，SHA-256 为 `A45D6496A2352F56A059D47274EDE7ABB19B6632706791B8DE6E4DB1D67FAFC5`，以 `--config` 指向隔离的 `target/settings-panel-smoke/settings.json`；不会读写真实的 `%APPDATA%\RustShell\settings.json`。脚本以真实鼠标点击标题栏使窗口获得前台，再用原生 `SendInput` 发送真实键盘事件；读取磁盘 JSON 与窗口 `PrintWindow` 截图交叉验证。面板为 `apps/rustshell-desktop/src/settings_ui.rs` 与 `render.rs` 中的 Rust/wgpu 覆盖层，不依赖外部设置窗口。

1. 首次启动使用独立配置并确认初值 `font_size=15.0`、`line_height=1.34`、`cursor_style=block`、`copy_on_select=false`。发送系统 `Ctrl+,`，截图可见底部 `RustShell 设置 / 更改即时保存`、五项值、当前行指示与键盘提示；面板打开时脚本另发送的普通文字没有出现在关闭后的提示符上。
2. 选中字号，按真实 `→`，等待磁盘中的 `appearance.font_size` 从 `15.0` 变为 `16.0`，截图确认界面即时显示 `16 pt`。移到行高按 `→`，等待 `appearance.line_height` 从 `1.34` 变为 `1.39`。
3. 移到光标样式按 `←`，等待 `terminal.cursor_style` 从 `block` 变为 `beam`；移到“选中即复制”按 `Enter`，等待 `terminal.copy_on_select` 从 `false` 变为 `true`。每次等待都以磁盘上读到该次变更后的完整文档为条件，最终截图显示全部新值、`已保存` 与当前行指示。
4. 发送 `Esc` 关闭面板后对同一窗口再次聚焦，把真实系统剪贴板设置为一条 PowerShell 命令并按真实 `Ctrl+V`、`Enter`。由**原有** `pwsh` 进程将 `SETTINGS_SHELL_OK` 写入 `shell-alive.txt`，脚本逐字符核对标记并截图确认命令、提示符及退出提示正常。随后以真实粘贴 `exit`、`Enter` 让 shell 和 RustShell 正常退出，首轮进程退出码为 0。
5. 在磁盘上重新读取首轮保存的完整文档，检查最终四项值。用同一配置文件重新启动第二个 release 进程，重新读取 `reopened_settings` 与磁盘值，截图保留新终端外观；再次按 `Ctrl+,` 打开面板，截图显示字号 `16 pt`、行高 `1.39 ×`、光标样式 `细线`、选中即复制 `开`。关闭面板、正常退出，第二轮退出码为 0，两轮 stderr 均为空。

日期 2026-12-18，最终脚本连续两次 `status=ok`，结果与截图分别保存在 [run1](evidence/settings-panel/run1/result.json) 和 [run2](evidence/settings-panel/run2/result.json)；各目录同时包含 [首次打开](evidence/settings-panel/run2/02-settings-open.png)、[调整后](evidence/settings-panel/run2/05-settings-adjusted.png)、[关闭后原 shell 执行命令](evidence/settings-panel/run2/07-shell-alive.png)、[重启后重新打开](evidence/settings-panel/run2/09-reopened-values.png) 与独立配置快照。两次都验证了 `shell_marker=SETTINGS_SHELL_OK`、`shell_alive=true`、重启读取值 `16.0 / 1.39 / beam / true`。颜色、字体族、padding、配置文件格式与旧版兼容、非法配置边界、原子替换无残留等由 `settings` 17 项测试覆盖，设置面板的状态/量化步进/上下限/离散切换与覆盖层渲染由 `desktop` 17 项中的单测覆盖；本轮 GUI 烟测实际调整的是字号、行高、光标样式与选中即复制，没有通过图形面板调整字号下限/上限、行高边界、内边距、颜色或字体族。

边界：证据覆盖单个 `pwsh` 标签、单显示器 100% DPI、短时间两次启动；未强制注入磁盘写入失败或 GPU 字体重建失败，保存失败回滚与提示只由实现/单测审查，未作为本轮真机故障注入证据。脚本关闭面板后使用真实剪贴板粘贴验证原进程仍存活，这与 `smoke-interactive-paste.ps1` 相同依赖 PSReadLine 的原始 CR 输入路径；设置面板本身不改变粘贴实现。未覆盖面板开放期间的长时间高频输出、所有键盘布局的 `Ctrl+,`、Windows PowerShell/CMD/Git Bash 上的图形设置全矩阵、配置热重载或外部应用同步编辑。

### 2.11 发布版 GUI：修饰键命名键的原始 VT 字节协议

`scripts/smoke-keyboard-protocol.ps1` 使用由当前源码构建的 release `rustshell-desktop.exe`（SHA-256 `F35BE324695E67FCE2001109F29E63D959AA0B49021938B2CA4F14C0CCF2EA1C`）和 `rustshell-pty-probe.exe`（SHA-256 `5D1C5EFABC2A447C009783811F5F5148DA5277B3A337B0CC43BA942EC0C91C04`），通过隔离配置启动 `keys` 模式探针。探针关闭行/回显转换、用原始控制台输入读取 ConPTY 交付的字节，打印 `KEYS_READY` 并写就绪文件；脚本以真实系统 `SendInput` 依次发送按下与释放事件，方向/编辑导航键带扩展标志，修饰键按 Shift/Ctrl/Alt 组合依次按下并逆序释放。探针收到 `Ctrl+F12` 的字节 `1b5b32343b357e` 后停止读取，写出 `KEYS_OK bytes=… elapsed_ms=… hex=…`；脚本核对探针报告、截图，再发送真实 `Enter` 让应用在退出提示处正常关闭。截图与 JSON 中 `window_title_at_report` 为 `终端已退出 — RustShell`，是因为结束标记使探针先退出，应用当时仍在运行并等待 `Enter`；这不是提前关闭或失败。

| 真实按键 | 应用送出的期望字节（十六进制） | 含义 |
| --- | --- | --- |
| `Ctrl+Right` / `Ctrl+Left` / `Ctrl+Up` / `Ctrl+Down` | `1b5b313b3543` / `1b5b313b3544` / `1b5b313b3541` / `1b5b313b3542` | 四个方向键保留 Ctrl 参数 5 |
| `Shift+Up` | `1b5b313b3241` | 参数 2 |
| `Ctrl+Shift+End` | `1b5b313b3646` | Ctrl+Shift 参数 6 |
| `Ctrl+Home` | `1b5b313b3548` | Home 的 Ctrl 参数 5 |
| `Ctrl+Delete` / `Shift+Delete` | `1b5b333b357e` / `1b5b333b327e` | CSI 3;mod~ 编码 |
| `Ctrl+PageUp` / `Alt+PageDown` | `1b5b353b357e` / `1b5b363b337e` | PageUp 参数 5、PageDown 的 Alt 参数 3 |
| `Shift+F1` / `Ctrl+F5` | `1b5b313b3250` / `1b5b31353b357e` | 功能键区两种参数形式 |
| `Ctrl+F12` | `1b5b32343b357e` | 报告结束标记，也被完整计入校验 |

日期 2026-12-18，连续两轮 `status=ok`：run1 于 13:03:00 开始，探针 5,408.835 ms 收到 86 字节；run2 于 13:03:13 开始，5,392.998 ms 收到 86 字节。两轮的 172 个十六进制字符均与期望完全一致，`matches_expected_bytes=true`；探针原始报告、应用实际输出与独立拼接的期望一致。两轮 `app_exit_code=0`、`forced_close=false`、stderr 为空。`PrintWindow` 截图核对显示探针标题与 `KEYS_READY`、`KEYS_OK bytes=86`、完整十六进制串及正常退出提示，只有自动换行，没有乱码、错位或额外普通文字。原始结果、探针报告、配置与截图见 [run1](evidence/keyboard-protocol/run1/keys-result.json)、[run1 截图](evidence/keyboard-protocol/run1/keys-probe.png)、[run2](evidence/keyboard-protocol/run2/keys-result.json)、[run2 截图](evidence/keyboard-protocol/run2/keys-probe.png)。

边界：这是 `真实系统按键 → winit 修饰状态/命名键 → RustShell 编码 → ConPTY → 原始探针` 的字节级测试，不是交互式 shell、编辑器或 TUI 对这些键的功能兼容性验收。真机覆盖上表 13 组与结束标记，主要验证普通光标模式；DECCKM 开/关的未修饰箭头/Home/End、Shift+Tab、Ctrl/Alt+Backspace、Ctrl/Alt+Space、AltGr 对空格与字符的保留，以及部分其他修饰键编码由 `desktop` 的 3 组单测覆盖。未逐一实测全部修饰键组合、不同键盘布局/AltGr 实机字符、按键重复/长按、全部 Windows Terminal 行为差异或 WSL/Git Bash。终端的 `Ctrl+Shift+C/V/F`、窗口标签快捷键与其他游戏/应用快捷键优先级仍属于更高层路由，不由该探针覆盖。

### 2.12 发布版 GUI：xterm 焦点上报（模式 1004）

`scripts/smoke-focus-reporting.ps1` 使用当前源码构建的 release 桌面程序（SHA-256 `E614C4E410159372220D079756F77022FE4B919694C7429D39E3AA5ED1FDE340`）和 `rustshell-pty-probe.exe`（SHA-256 `F86D3FFA7276B9545381F5CC2CC0C7256091DC1E21F062AA6D68E9596EA3F6CC`）。独立配置用 `focus REPORT_PATH` 启动探针；探针清屏、提示切换窗口焦点并写入 `ESC[?1004h`，以原始控制台输入读取 ConPTY 交付的字节。应用的窗口事件处理只在焦点状态实际变化时转发终端报告；终端的 `report_focus_event` 仅在子进程启用 `1004` 时返回 `CSI I`（获得焦点）或 `CSI O`（失去焦点），不自行开启该模式，也不凭焦点变化请求重绘。

脚本在同一个 PowerShell 进程以 STA 模式启动独立 WinForms 测试窗口，临时开启 `RUSTSHELL_TRACE_INPUT=1` 后以 release 桌面程序运行探针。真实系统输入先将 RustShell 置前，再依次把焦点切到独立窗口、切回 RustShell、切到独立窗口、切回 RustShell；每一步核对实际前台窗口句柄，避免把单纯发送按键当成焦点切换成功。探针就绪文件出现并确认应用主窗口句柄可用后，再等待 350 ms 开始第一次切换；每次切换完成后等待 320 ms，全部结束后截取窗口，再发送真实 `Enter`。第一枚 Enter 由原始控制台探针消费，探针写出报告并退出；RustShell 按设计显示 `终端已退出 — RustShell`，脚本看到退出提示才发送第二枚真实 Enter，使应用正常关闭。测试不需要修改用户真实配置，结束时恢复诊断环境变量并清理测试窗口。

2026-12-18 连续两轮 `status=ok`：run1 于 13:25:29 开始，探针在 4,158.433 ms 后报告；run2 于 13:25:52 开始，探针在 4,144.295 ms 后报告。两轮探针均收到 `FOCUS_OK bytes=12`，完整十六进制均为 `1b5b4f1b5b491b5b4f1b5b49`，即失去焦点 `ESC [ O`、获得焦点 `ESC [ I`、失去、获得；和应用开启的诊断逐项一致：`[rustshell:input] focus out bytes=[27, 91, 79]` 与 `focus in bytes=[27, 91, 73]` 共四条、顺序为 out、in、out、in。五处前台窗口判定（初始置前及四次切换）两轮均匹配；两轮桌面与测试窗口退出码均为 0，均未强制结束，诊断外没有预期外的 stderr 行。原始结果、配置、诊断文本与截图见 [run1](evidence/focus-reporting/run1/focus-result.json)、[run1 截图](evidence/focus-reporting/run1/focus-probe.png)、[run2](evidence/focus-reporting/run2/focus-result.json)、[run2 截图](evidence/focus-reporting/run2/focus-probe.png)。视觉核对 run1 截图：标题为探针可执行文件与 RustShell，首行提示 `RUSTSHELL FOCUS PROBE: switch window focus, then press Enter`，下一行 `FOCUS_READY`，白色块光标位于其后，其余终端区域纯黑，无文字重叠、裁切或乱码。

边界：这是 `真实系统焦点切换 → winit 窗口事件 → RustShell 活动会话 → ConPTY → 原始探针` 的端到端字节验证，针对单会话、100% DPI 与模式 `1004`；2.13 另行覆盖多标签的独立探针、键盘切换和关闭交接，本项未覆盖设置面板、IME/模态对话框和所有窗口状态组合，也没有覆盖其他终端焦点协议或终端应用的实际 UI 行为。核心单测另检查模式默认关闭、开启后方向正确及关闭后停止上报；这些结果属于 FR-04 的早期增量，不构成完整验收。

### 2.13 发布版 GUI：多标签前台焦点与逐进程报告

`scripts/smoke-tabs-focus.ps1` 使用当前源码构建的 release 桌面程序（SHA-256 `B408007A2DFEDC8ED0AB5311B9D60C92B794078FD615322039C0014F4FA1AEE7`）和 `rustshell-pty-probe.exe`（SHA-256 `B3D22E9F02C5E046B03E868135043508C1A8DC544F90F72A9E6FCC880DA70F4F`）。隔离配置以 `focus-tabs REPORT_DIRECTORY` 启动第一个探针，每个探针进程按 PID 写自己的就绪文件和报告；探针启用模式 `1004` 后以原始控制台输入收集字节。脚本用真实系统键盘和同一个 WinForms 独立窗口驱动窗口失焦/回焦、`Ctrl+Shift+T` 新建、`Ctrl+Tab`/`Ctrl+Shift+Tab`/`Alt+1…3` 切换及逐个关闭。桌面程序开启 `RUSTSHELL_TRACE_INPUT=1`；结果保留应用焦点事件、各探针原始报告、前台判定、退出状态与截图，不修改真实用户配置，结束时恢复诊断环境变量和剪贴板。

实现上，应用跟踪“当前前台子进程是否已收到 `in`”，而不把每次窗口事件直接广播给终端：`park_active` 在取走前台 PTY 前撤销上报，恢复标签后仅窗口聚焦时同步，`pump_pty` 在批次末尾同步以覆盖新进程稍后启用模式的情况，`Focused` 只在状态变化时同步。模式关闭或 PTY 已退出时清除状态而不伪造 `out`；后台、失焦不重复发 `in`，同一状态在后续输出中不重报。桌面单测 `focus_reports_follow_mode_window_and_tab_foreground_state` 覆盖这些转换。

2026-12-18 连续两轮 `status=ok`：run1 于 13:35:37、run2 于 13:36:07 记录结果。每轮三个探针 PID 不同（run1 `2308/12016/19132`，run2 `1860/22280/11180`）；依次报告激活 A、切独立窗口、回 RustShell、新建 B、新建 C、切回 A、切到 B、切到 C、切回 B、切到 A，最后逐个关闭。每轮应用 `focus` 诊断恰 19 条，顺序为 `in, out, in, out, in, out, in, out, in, out, in, out, in, out, in, out, in, in, in`；关闭 A 激活 B、关闭 B 激活 C，只给新的前台探针补 `in`，最后关闭 C 后第二枚 Enter 正常退出。A、B 各收到 21 字节 `1b5b491b5b4f1b5b491b5b4f1b5b491b5b4f1b5b49`（`I O I O I O I`），C 收到 15 字节 `1b5b491b5b4f1b5b491b5b4f1b5b49`（`I O I O I`）；三份报告均与各探针实际前台阶段一致，应用退出码 0、未强制关闭、诊断外无预期 stderr。原始记录、诊断文本和截图见 [run1](evidence/tabs-focus/run1/tabs-focus-result.json)、[run1 三标签截图](evidence/tabs-focus/run1/03-three-tabs-new-tab-focused.png)、[run2](evidence/tabs-focus/run2/tabs-focus-result.json)、[run2 三标签截图](evidence/tabs-focus/run2/03-three-tabs-new-tab-focused.png)。视觉核对 run1：顶部三个标签，第三项高亮；活动窗格显示探针提示 `RUSTSHELL FOCUS PROBE`、`FOCUS_READY` 与白色块光标，其余区域纯黑，无重叠或裁切；窄标签名按设计截断为 `rustshell-pty-p…`。

边界：这是 `真实键盘/窗口焦点 → winit → 前台会话状态机 → ConPTY → 独立原始探针` 的字节验证，覆盖 100% DPI、普通屏幕、无模态层的三探针场景；未真机覆盖设置浮层/确认框/IME 组合、窗口最小化恢复、更多标签、嵌套应用或 WSL。它验证 xterm `1004` 基础入/出与多标签隔离，不对应完整 FR-04，也不表示全部窗口状态或崩溃恢复已验证。

### 2.14 发布版 GUI：真实鼠标拖拽标签重排与点击路由

`scripts/smoke-tabs-reorder.ps1`（本节为默认 `-InputMode Mouse`）的该次实测使用当时源码构建的 release `rustshell-desktop.exe`（SHA-256 `4EA402206C5272D47BC79C607AB8402159CBA11357D9F31E78E5E57F2076098A`），在隔离配置下启动三个真实交互式 `pwsh`。脚本通过系统剪贴板粘贴带 `$PID` 的标题/追加命令，为三个会话分别写 `TAB` 报告，以真实 `SendInput` 的 `Ctrl+Shift+T` 新建标签，并用 `SetCursorPos` 与系统鼠标输入按下、分步移动、释放，横跨标签栏 196 逻辑像素宽的不同槽位；不是直接调用应用的移动函数或修改标签向量。桌面程序开启 `RUSTSHELL_TRACE_INPUT=1`，只读取 `[rustshell:input] ` 诊断并恢复环境变量与原系统剪贴板；每个会话均保持运行，不触碰用户配置。

实现采用 `TabDrag{id}` 跟踪一次左键拖动，`move_tab_to_slot(tabs,id,slot)` 仅重排 `TabMeta`，目标槽夹紧到最后一个实际标签；`tab_slot_at_x` 把屏幕物理 x 坐标换算到可见槽位。这不会重建 PTY、替换 `active_tab_id` 或移动到 `parked`；重排后的标题、输入与终端内容仍属于原会话。键盘切换与活动前台身份另见 2.13；鼠标路径在拖动中更新顺序，不实现跨窗口拖出；键盘重排由 2.15 单独验证，后续 release 沿用同一脚本并保留 `-InputMode Mouse` 回归。

2026-12-18 在最终 release 上连续两轮 `status=ok`：run1 完成于 13:51:00，三个 shell PID 为 `11972 / 5996 / 10500`；run2 完成于 13:51:26，PID 为 `8336 / 7256 / 5532`。起点槽位 0/1/2 为 ALPHA/BRAVO/CHARLIE，应用创建标识依次为 1/2/3（注意应用标识与 shell PID 是不同编号空间）。两轮轨迹完全一致：

| 真实操作 | 应用诊断的变更 | 操作后的槽位顺序 |
| --- | --- | --- |
| 左键拖动活动标签 ALPHA，从槽 0 移到槽 2 | `id=1 from=0 to=1` → `id=1 from=1 to=2` | BRAVO、CHARLIE、ALPHA |
| 左键拖动原在后台的 CHARLIE，从槽 1 移到槽 0 | `id=3 from=1 to=0` | CHARLIE、BRAVO、ALPHA |

第一轮拖动后窗口标题与实际写入 `ACTIVE=ALPHA pid=…` 的报告仍来自 ALPHA 原 PID；第二轮拖动后新左槽立即显示 CHARLIE 且写入 `ACTIVE=CHARLIE pid=…` 的报告也来自 CHARLIE 原 PID。随后对重排后的中槽、右槽分别做真实点击与报告命令，分别激活 BRAVO 原 PID、ALPHA 原 PID 并产生 `CLICK=BRAVO`、`CLICK=ALPHA`；每个槽位都经实际 shell 报告验证。两轮分别保存 7 条 shell 报告，额外点击未产生新的 reorder 诊断，诊断恰为 3 次（主动拖拽跨两槽产生两次相邻移动，后台拖拽一次）。每轮 14 项布尔检查均为 `true`、退出码 0、`forced_close=false`、三个 shell 子进程均已回收、没有预期外 stderr；关窗通过运行中确认框的正常确认路径完成。

证据：[run1 结果](evidence/tabs-reorder/run1/tabs-reorder-result.json)、[run2 结果](evidence/tabs-reorder/run2/tabs-reorder-result.json)，两轮各自的配置、原始诊断、shell 报告和四张截图保存在对应目录。已查看 run1 的 `02-after-drag-A-to-end.png`：标签栏显示 BRAVO、CHARLIE、ALPHA，标题与高亮均指向移至最右的 ALPHA，终端仍显示其原命令与提示符；`03-after-drag-C-to-front.png`：显示 CHARLIE、BRAVO、ALPHA，标题与活动窗格切回被拖到最左的原 CHARLIE 会话；`04-reordered-final.png`：点击右槽后标题回到 ALPHA、最终顺序仍为 CHARLIE、BRAVO、ALPHA，只显示活动 ALPHA 的命令与提示符，长命令自动折行，未见标签重叠、遮挡或错位。

边界：这验证 100% DPI、1920×1080 单屏、同窗口三个固定宽度标签的可见槽位间拖拽、活动与后台会话连续性、点击路由和正常关闭；未覆盖高 DPI/缩放、极窄窗口、标签溢出/滚动、超过三个或大量标签、拖出成新窗口/重新挂接、拖拽中失焦或进程退出、IME/模态层与持久化布局。单测独立验证了重排边界和缺失 id；该真机结果属于 FR-02 的早期增量，不声称完成完整多标签拖拽、单实例或 M0。

### 2.15 发布版 GUI：键盘移动活动标签、边界不环绕与原会话连续性

`scripts/smoke-tabs-reorder.ps1 -InputMode Keyboard` 使用当前源码构建的 release `rustshell-desktop.exe`（SHA-256 `D57B1725F91742D1000616D4742B0274E8FF3503B62388C44F53526B2868B831`），在隔离配置与 `RUSTSHELL_TRACE_INPUT=1` 下启动三个真实交互式 `pwsh`，通过真实系统剪贴板和 `Ctrl+Shift+V` 发出带 `$PID` 的报告命令，并用系统 `SendInput` 的 `Ctrl+Shift+←/→`、`Ctrl+Tab` 与真实鼠标点击核对结果。脚本恢复原剪贴板与环境变量，不修改用户配置。C# 测试端的扩展方向键必须带 extended 标志与 `MapVirtualKey` 扫描码，winit 才把真实主键盘方向键识别为 `ArrowLeft` / `ArrowRight`；这不改变应用快捷键或把小键盘输入当作标签移动。

实现中 `move_tab_to_slot` 只改变 `tabs` 的展示顺序，`reorder_active_tab` 用 `adjacent_tab_slot` 求相邻槽位；已在边缘时返回 `None`，保持顺序与活动 id，不切到另一个会话。移动前后 `active_tab_id` 和 ConPTY 归属不变，标签栏和标题随新位置重绘。桌面单测覆盖左右相邻移动、范围夹紧、缺失 id 和单标签不变；下列两轮记录进一步验证真实键盘交付、shell 连续性与点击路由。

2026-12-18 在最终 release 上连续两轮 `status=ok`：run1 完成于 14:07:04，三个独立 shell PID 为 `3448 / 8040 / 19820`（ALPHA / BRAVO / CHARLIE）；run2 完成于 14:07:32，PID 为 `22024 / 21268 / 7636`。两轮均从槽位 0/1/2 的 ALPHA/BRAVO/CHARLIE 开始，CHARLIE 为活动标签；实际输入与结果一致：

| 阶段 | 真实输入 | 观察结果 |
| --- | --- | --- |
| 向左移动两次 | 活动 CHARLIE 上按 `Ctrl+Shift+←` 两次 | 顺序依次为 CHARLIE、ALPHA、BRAVO，再到 CHARLIE、BRAVO、ALPHA；两次相邻移动为 `id=3 from=2 to=1`、`id=3 from=1 to=0`，活动仍是原 CHARLIE shell |
| 左端边界 | CHARLIE 已在槽 0 时再按一次 `Ctrl+Shift+←` | 窗口仍为活动 CHARLIE，顺序不变，原始输入诊断实际收到第三次修饰 `ArrowLeft`；没有第四次移动、没有环绕到末尾 |
| 按新顺序切换并右移 | `Ctrl+Tab` 选中新槽位的 ALPHA，再在其上按一次 `Ctrl+Shift+→` | ALPHA 从槽 1 移到槽 2，仍活动并继续使用原 ALPHA shell；顺序为 CHARLIE、BRAVO、ALPHA；记录 `id=1 from=1 to=2` |
| 右端边界 | ALPHA 已在末槽时再按一次 `Ctrl+Shift+→` | 窗口仍为活动 ALPHA，顺序及 3 条重排诊断不变；原始输入诊断实际收到第二次修饰 `ArrowRight`，确认是送达后的无操作，不是丢键 |
| 槽位路由与关闭 | 真实点击中槽、右槽并发出带 PID 的 shell 命令，再用原生确认关窗 | 中槽 BRAVO、右槽 ALPHA 分别由各自原 shell 报告；额外点击未产生重排；三个 shell 均已回收，退出码 0、未强制关闭、无预期外 stderr |

每轮都有 17 项布尔检查为真：原始诊断中恰为 3 次修饰 `ArrowLeft`、2 次修饰 `ArrowRight`、3 条键盘重排；`keymove` 与 `reorder` 轨迹一致，最终顺序及活动归属正确，两个边界键实际送达却不改变状态。证据见[键盘 run1 结果](evidence/tabs-keyboard-reorder/run1/tabs-reorder-result.json)、[run1 移动后截图](evidence/tabs-keyboard-reorder/run1/03-after-keyboard-reorder.png)、[run1 最终截图](evidence/tabs-keyboard-reorder/run1/04-reordered-final.png)、[键盘 run2 结果](evidence/tabs-keyboard-reorder/run2/tabs-reorder-result.json)、[run2 移动后截图](evidence/tabs-keyboard-reorder/run2/03-after-keyboard-reorder.png)、[run2 最终截图](evidence/tabs-keyboard-reorder/run2/04-reordered-final.png)；每轮配置、原始 stdout/stderr、shell 报告和其余过程截图同目录归档。视觉核对两轮各四图：初始活动底线在 CHARLIE，先变为顺序 CHARLIE、ALPHA、BRAVO 仍选 CHARLIE，再变为 CHARLIE、BRAVO、ALPHA 选 ALPHA，最后点击后顺序与活动一致；标题、提示符与自动折行命令清楚，无标签重叠、遮挡或明显错位。

边界：这是同一窗口三个固定宽度标签、100% DPI、单屏上主键盘扩展方向键的真实输入验证，覆盖活动标签相邻移动、两端不环绕、原 shell 连续性和点击路由。未覆盖高 DPI、更多标签/标签栏溢出、拖出成新窗口、布局持久化、重命名、拖动中同时使用键盘及其他键位布局，也未实测设置浮层、查找、IME 预编辑、原生对话框或最小化后的组合；属于 FR-02 的早期增量，不当作完整多标签验收或 M0 退出证据。

### 2.16 发布版 GUI：可选光标闪烁、实际呈现状态与静止门禁

`scripts/smoke-cursor-blink.ps1` 使用当前源码构建的 release `rustshell-desktop.exe`（SHA-256 `0108B58C5991DC32214B44F2DF426EBBCE1D1E158726EFEAEEC1E9CAD33A12A8`），在隔离配置中启动真实 `pwsh`，以系统 `SendInput`、真实剪贴板和 `PrintWindow` 驱动窗口；打开 `RUSTSHELL_TRACE_EVENTS=1` 与 `RUSTSHELL_TRACE_LATENCY=1` 采集提交侧诊断，并在结束后恢复剪贴板和环境。两轮分别新建独立结果目录、应用进程与 shell PID；不读写用户配置。

脚本先以全新配置启动：设置面板显示“光标闪烁 关”，等初始提示符稳定后采样 1.8 s，要求帧计数及闪烁呈现事件均不新增。随后以真实 `Ctrl+,`、`End`、`Enter` 打开第六项，核对原子保存后的磁盘配置、设置面板“已保存”和开启状态，再以真实粘贴的 `exit` 正常结束。第二个进程读取同一隔离配置：重启后已开启，在稳定采样窗口从实际提交的 `snapshot.cursor` 读出显示/隐藏切换；截取隐藏帧，等下一次隐藏后发送真实 `Shift`（无文本或输出）恢复可见，核对紧邻提交帧的状态和下一次隐藏的间隔；再打开设置面板检查闪烁暂停及状态，关闭面板后以面板开关禁用，最后正常退出。两轮均为 `status=ok`、19 项检查全真、两个进程退出码均为 0、无预期外 stderr；脚本与窗口测试夹具均退出，无残留进程。

实现将半周期固定为 530 ms 的 `CursorBlink` 状态机与渲染分离：默认关闭时事件循环保持 `ControlFlow::Wait`，不设截止时间，也不发起重绘；开启后仅在窗口存在、处于实时滚动视口、PTY 未退出、窗口已聚焦且未被遮挡、没有设置面板/查找/IME 预编辑时启用 `WaitUntil(deadline)` 并切换绘制形状。键盘/鼠标活动、发送输入和新 PTY 输出会唤醒计时器；若光标原来隐藏则立即请求重绘恢复可见并重置周期。模态、失焦、遮挡或离屏使计时器停用并恢复显示；`about_to_wait` 同时驱动 PTY 输出和闪烁，因此一个截止时间错过后不会补画多帧。桌面单元测试覆盖唤醒/重置、半周期翻转、停止与迟到唤醒；真实提交次数和时长由下表的 GUI 运行核对。

诊断中的 `cursor_blink visible/hidden` 是定时器或活动处理前的原始状态，不能单独证明某一帧已经提交。脚本因此在 `Presented` 后按该帧实际提交的 `snapshot.cursor` 记录 `[rustshell:event] cursor_blink presented=...`；等初始重绘和截图造成的可见帧稳定后，只统计稳态内按标签去重后的**状态转换**，并用相邻呈现的单调时间差测周期。输入的恢复可见以唤醒后的下一提交帧为准，再测下一隐藏帧。这样既不会把一次唤醒引出的额外可见呈现误当一次翻转，也不以定时器日志代替真实帧证据。

| 核对项 | run1 | run2 |
| --- | --- | --- |
| 默认关闭静止 | 1800 ms 内帧 `2 → 2`，闪烁呈现事件仍为 0 | 同为 `2 → 2`，事件 0 |
| 重启后稳态 | 3 次实际状态转换，记录的可见标签依次为 `true / false / true`；间隔 `530.440 / 531.314 ms` | 4 次，记录的可见标签依次为 `true / false / true / false`；间隔 `529.567 / 530.043 / 531.336 ms` |
| 隐藏态真实 Shift 唤醒 | 原始活动后的下一提交帧为可见；下一次隐藏比活动晚 `531.502 ms` | 下一提交帧为可见；下一次隐藏比活动晚 `529.333 ms` |
| 截图像素核对 | 隐藏帧 SHA-256 不同于可见帧；活动恢复后的可见帧哈希与可见帧完全相同 | 隐藏/可见不同；活动恢复后的可见帧与可见帧完全相同 |
| 设置面板打开 1.5 s | 帧 `23 → 23`，闪烁呈现计数 `20 → 20` | 同为 `23 → 23`、`20 → 20` |
| 面板关闭但闪烁禁用 1.5 s | 帧 `26 → 26`，闪烁呈现计数 `20 → 20` | 同为 `26 → 26`、`20 → 20` |
| 两进程退出 | 均退出码 0，无预期外 stderr | 均退出码 0，无预期外 stderr |

两轮时间分别为 2026-12-18 14:38:49 与 14:39:20（Asia/Shanghai）。完整字段、帧时间和逐项布尔值见[闪烁 run1 结果](evidence/cursor-blink/run1/result.json)与[run2 结果](evidence/cursor-blink/run2/result.json)。像素核对的具体哈希及截图为：run1 隐藏帧 `39043AAA2C3243B99C137B5C6A217A354E8F4776DADB137437DADD6FB1415EB3`、可见帧 `3EE64032608B32E00A10EA50C97C096E9FB00E97C4A81BF19534DE3C7D8244A2`；run2 [隐藏帧](evidence/cursor-blink/run2/03-blink-hidden.png) `625513C12A589FA35338C875B5AAC81A8EF37732AC06659F407D63965A6CDD41`、[可见帧](evidence/cursor-blink/run2/04-blink-visible.png) `65D80C1CEFDF59FDDB25AFAA6549A29F5C1109488F2A047C59701ECB2911E19C`。两轮的活动截图像素也与各自可见帧一致；原始诊断、隔离配置及各阶段面板/终端截图一并归档。视觉核对确认六行设置项可读且选中与开关状态对应，隐藏帧无白色块光标，可见帧及输入恢复后的帧有块光标；面板值与磁盘值由脚本读取核对，不依赖 OCR。另以同一最终 release 跑[旧设置面板脚本](../scripts/smoke-settings-panel.ps1)回归，`status=ok`、`SETTINGS_SHELL_OK`、两轮退出码 0、stderr 空，证明扩大为六行后面板仍能即时修改旧项且不扰动原 shell；该次回归目录在 `target/settings-panel-regression-r20`，不替换 2.10 的历史证据。

边界：这是短时、100% DPI、单标签聚焦的默认块光标真实 GUI 证据。固定约 530 ms 的半周期不承诺 VSync/光子时延精度；计时与提交间隔已测，没有直接测量 GPU、合成器或不同负载。未在真机逐项验证 beam/underline 光标、自定义速度、最小化/被其他窗口遮挡、滚动回溯/查找/IME 预编辑期间的暂停恢复、多显示器或多标签并发闪烁，也未测长时 CPU/GPU 开销。此前 300 s 静止样本属于旧二进制的默认静态实现；本轮的新配置 1.8 s 与模态/禁用后各 1.5 s 只证明这些短时路径的新帧静止，不当作 8 小时耐久或完整 FR-04/FR-10 验收。

### 2.17 发布版 GUI：本地键盘回溯、原始输入隔离与输入自动回底

`scripts/smoke-viewport-keys.ps1` 使用当前源码构建的 release `rustshell-desktop.exe`（SHA-256 `3CA2C68A3F2F109A4A2DC3AE864003DA9755FEA5F0C4F4D1F9B37C1A3F098DCC`）和 `rustshell-pty-probe.exe`（SHA-256 `32F3C93830334444A50E4F51975B16A810AFB00CED5A5C46D4D110EEDD9CB4A3`）。隔离配置以探针的 `scrollkeys REPORT_PATH` 模式启动：探针清屏后输出 160 个带 `SCROLLKEY_LINE_nnn` 与 ASCII 词标的编号行和 `SCROLLKEYS_READY`，以原始控制台输入等待 Ctrl+C 或回车结束；报告输出实际收到的数据字节数和十六进制。探针没有开启鼠标上报，桌面应用开启 `RUSTSHELL_TRACE_INPUT=1`，脚本只接受 `[rustshell:input] ` 前缀诊断，结束后恢复环境变量和用户的原始剪贴板。

脚本用系统 `SendInput` 向真实前台 release 窗口依次送出九次本地快捷键动作：`Ctrl+Shift+PageUp`、`Ctrl+Shift+PageDown`、`Ctrl+Shift+Home`、`Ctrl+Shift+↓`、`Ctrl+Shift+↑`、`Ctrl+Shift+End`，再发送不带 `Ctrl` 的 `Shift+PageUp`、`Shift+PageDown`，最后在底部再次发送 `Ctrl+Shift+PageUp`。方向键与导航键使用扩展键标志及扫描码，避免被识别成小键盘键。每次动作等待应用新增一条本地 `viewport` 诊断并确认窗口标题/探针报告没有把它作为输入交付；在关键画面调用 `PrintWindow`。随后保存剪贴板，把内容设为单个 `q`，通过真实 `Ctrl+V` 粘贴进入已离开底部的回溯视口，等待应用新增 `input-return` 并实际呈现底部。桌面 `trace_input` 不记录剪贴板正文；子进程的原始报告是数据交付证据。真实 `Enter` 只作为探针读取终止符，不计入其 `bytes`/`hex`。探针退出后应用显示正常退出通知，脚本再发送用于关闭窗口的真实 `Enter`。

实现中正常屏幕的 `Shift+PageUp/PageDown`（`Ctrl+Shift+PageUp/PageDown` 也接受）调用终端核心上下翻一页，`Ctrl+Shift+↑/↓` 上/下移动一行，`Ctrl+Shift+Home/End` 跳到历史顶部/实时底部。`alacritty_terminal` 的显示偏移由其 `Grid::scroll_display` 钳位；核心另有页步进、顶/底和负向越界测试。应用在把本地导航键交给命名键编码或 PTY 之前截获它们，设置面板和已打开的查找面板仍先处理自己的输入；IME 预编辑存在时保留组合输入路径。备用屏幕仍消费这些快捷键但不移动本地历史。用户输入写入路径（文本、键盘控制字节、粘贴等）在发往 PTY 前调用 `return_to_live_viewport`，只在偏移非零时归零并请求重绘；终端主动输出、鼠标上报与焦点报告不经过该返回函数。此实现不改变普通未加 `Shift` 的分页键或保留的原始命名键修饰编码。

两轮均为 `status=ok`、18/18 项检查通过、`app_exit_code=0`、`forced_close=false`、原始 stdout 为空、无预期外 stderr 或残留进程。脚本记录的应用动作与偏移如下（上/下/顶/底均以该轮自己的 `history_size` 为准）：

| 真实动作 | 轮次与实测偏移变化 | 结果 |
| --- | --- | --- |
| `Ctrl+Shift+PageUp` → `Ctrl+Shift+PageDown` | 两轮均为 `0 → 34 → 0` | 一页为本机 34 行网格；上下翻页符合方向与实时边界 |
| `Ctrl+Shift+Home` → `Ctrl+Shift+↓` → `Ctrl+Shift+↑` → `Ctrl+Shift+End` | run1 `0 → 129 → 128 → 129 → 0`；run2 `0 → 130 → 129 → 130 → 0` | 顶部等于各自历史大小，向下朝实时移动一行，向上回顶，End 回底 |
| 不带 `Ctrl` 的 `Shift+PageUp` → `Shift+PageDown` | 两轮均为 `0 → 34 → 0` | Shift 别名独立可用 |
| 底部再次 `Ctrl+Shift+PageUp`，随后真实粘贴 `q` | run1 `0 → 34 → 0`；run2 同为 `0 → 34 → 0` | 第九次动作在应用内生效；第一份真实输入使非零偏移自动归零，而非键被吞或漏送 |
| 原始探针报告 | run1 `SCROLLKEYS_OK bytes=1 elapsed_ms=8339.046 hex=71`；run2 `SCROLLKEYS_OK bytes=1 elapsed_ms=8509.337 hex=71` | 唯一收到的数据字节为 `q`；九次本地导航动作没有泄漏到 PTY；随后真实 Enter 终止读取并由应用正常退出 |

两轮时间分别为 2026-12-18 15:18:03 与 15:18:20（Asia/Shanghai）。完整字段、状态转换和逐项布尔值见[键盘回溯 run1 结果](evidence/viewport-keys/run1/viewport-keys-result.json)与[run2 结果](evidence/viewport-keys/run2/viewport-keys-result.json)。两轮的运行环境、窗口和字体相同，独立启动后应用报告 `history_size` 分别为 129 与 130，顶部截图可见的编号行数相应为 33 与 32；原始探针启动输出保留了 1 / 2 个前导空行，顶部按完整网格对齐历史，故两种 `display_offset` 均为各自最大值，并不表示同一次运行中历史行丢失或应用跳到了错误编号。编号中的数字字形、前导数字宽度与词标差异使两张顶部截图的原始哈希不同，状态是否正确的依据是各自完整视野及偏移记录，不以跨轮哈希相等作断言。

对截图做像素带检查：在 100% DPI、`1136×739` 窗口中，编号字形的非背景像素沿 20 px 行距逐行出现；run1 顶部为一个空行加 `001…033`，run2 为两个空行加 `001…032`，没有单行内重影、错列或乱码式重复。底部实时画面、翻页后按 End 回到底部及粘贴 `q` 自动回底后的三张截图 SHA-256 在各轮内部完全相同（两轮该稳定状态均为 `12F6B15CA923A421947C999FD3FEC3254A4B13002110DC4BF7910105B58A2CA8`）；翻页后尚未回底的画面与第一次 PageUp 的截图相同（`A11D8C35FB7DC65FFC8484D0F41823A1C71F87D5DE956EA2F10512C960B368AA`），说明回底由用户输入而非截图/按键自身完成。视觉读取确认底部编号为 `129…160`、顶部编号范围、布局清晰，退出后实时底部可见 `SCROLLKEYS_OK bytes=1 … hex=71` 与 `[RustShell] 终端进程已退出（退出代码 0）` 通知。归档含每轮结果、配置、stdout/stderr、探针报告及七张阶段截图，例如 [run1 底部](evidence/viewport-keys/run1/01-live-bottom.png)、[run2 历史顶部](evidence/viewport-keys/run2/03-history-top.png)、[run1 输入自动回底](evidence/viewport-keys/run1/06-after-q-auto-return.png)与[run1 探针正常退出](evidence/viewport-keys/run1/07-probe-exited-at-bottom.png)。

边界：真机证据是单标签、普通屏幕、未启用鼠标上报、默认 100% DPI 和单块光标策略下的专用探针；应用主动输出期间被推送离开底部、终端处于备用屏幕、保留历史达到配置上限后的裁剪、鼠标上报与这些键并存、设置/查找/IME 组合、原生命令行编辑器或全屏 TUI 对这些组合的期望，均未纳入本轮真机矩阵。桌面视图动作作用域和核心页边界有单元测试，不能替代这些交互。`Ctrl+Shift+Home/End` 及带 Shift 的 PageUp/PageDown 从此按本地视图快捷键优先；2.11 的历史归档对应加入该功能前的 release 与其原始透传语义。当前的 [原始键盘协议脚本](../scripts/smoke-keyboard-protocol.ps1)已将原来的 `Ctrl+Shift+End` 用例替换为仍应透传的 `Ctrl+Shift+F1`，避免把当前正确截获当作原始协议回归；该历史表与两轮归档保持原样。此项是 FR-08 的回溯导航增量，未将 M0 或完整 FR-08 标为完成。

### 2.18 发布版 GUI：运行中调整回滚缓冲上限、真实历史裁剪与重启读回

`scripts/smoke-scrollback-limit.ps1` 在最终 release 上以隔离配置启动 `rustshell-pty-probe.exe scrollback REPORT_PATH BATCH_LINES`，先观察 1500 行历史并让专用探针等待原始输入，再通过实际桌面窗口的键盘操作修改面板，随后粘贴单字母 `m` 让探针写出第二批 1200 行并退出，最后重启同一配置再次调整并退出。桌面 `rustshell-desktop.exe` SHA-256 为 `28069490F14A91C2CABC435DA88C3FAC3997DF32D68CE8FDFBF2633ED759F4EF`（8,975,872 字节），探针为 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`。脚本用真实 `SendInput` 打开设置、移动选项与确认/关闭面板，保存并恢复剪贴板和追踪环境变量；不直接写产品配置文件或用内部 API 调小上限。磁盘结果、应用本地偏移轨迹、探针原始字节和 `PrintWindow` 截图交叉验证。

实现上，`terminal.scrollback` 仍表示保留的历史行上限：配置接受不超过 `1000000` 的非负整数，默认 `10000`；内联设置是第七项“回滚缓冲”，`←/→` 每步调整 1000 行并在范围边界钳位，显示带千位分隔的值。保存成功后，活动终端与后台已停放终端调用核心的 `set_scrollback(limit)`；降低上限立即裁剪最旧历史并把显示偏移、选择锚点等夹到仍有效的网格。已到顶部的视图在裁剪后仍对着新的有效范围，实时底部保持偏移 0。提高上限只增加后续输出可用的保留容量，没有历史可凭空恢复，所以当前行数不变；新输出到来时，历史只在新的上限内增长。核心同时处理零上限、备用屏幕中调整普通屏幕网格，以及搜索／缓存对历史行号的依赖；应用清理受影响的本地选择和后台缓存。保存或字体重建失败的回滚路径在成功应用前退出，不提前裁剪用户历史。核心新增 `runtime_scrollback_shrinks_history_and_grows_with_new_output` 与 `runtime_scrollback_updates_the_normal_grid_while_alternate_is_active` 等覆盖，桌面既有设置项测试扩展至七项与上限步进，合计 20 项 term-core、27 项 desktop。

真机脚本的 18 项检查在两个独立进程中全部通过，下面数值均来自实际窗口动作、提交后的视口轨迹或隔离配置回读，而非直接调用核心函数：

| 阶段 | 真实动作与实测状态 | 结论 |
| --- | --- | --- |
| 基线浏览 | 全新配置 `scrollback=1500` 的探针写满历史；真实 `Ctrl+Shift+Home` 到顶 `offset=1500, history=1500`，`Ctrl+Shift+End` 回底 `offset=0` | 操作的是真实已有 1500 行历史，不是空模型或伪造计数 |
| 调低并立即裁剪 | 打开七项面板，从 `1500` 真实按一次 `←` 到 `500`→保存/确认；磁盘与面板为 `500`，应用调整后 `history=500`；离开实时后再导航可到 `offset=500` | 新上限即时作用于现有会话；保存后才裁剪，顶端仍可浏览且不越界 |
| 调高但不恢复丢弃行 | 再次打开面板，从 `500` 按一次 `→` 到 `1500`→保存/确认，再按一次 `→` 到 `2500`→保存/确认；磁盘上限提高、`active_history` 保持 `500` | 丢弃行没有复活或被伪造，增加的是容量 |
| 新输出在容量内增长 | 通过真实剪贴板和 `Ctrl+V` 送入 `m`；探针发出第二批 1200 行并出现退出通知；应用轨迹 `before=500→offset=0, history=1701` | 用户输入自动回底；随后真实输出使历史从 `500` 增至 `1701`（增加 `1201`，含第二批 1200 行与回显/提交行），并未超过新上限或回到旧 1500 |
| 浏览新历史后再次裁剪 | 到新历史顶 `offset=1701`；打开面板把上限降到 `1500`（保存后实际历史即为 `1500`），再降到 `500`（实际历史即为 `500`），在有效区内仍可到顶 | 对有内容的历史也即时重新裁剪，顶/底/偏移重新夹紧 |
| 重启恢复与再次提高 | 第一探针与应用正常退出；同一隔离配置重启第二探针，首屏实际历史仅 `500`，可到 `offset=500`；真实面板再从 `500` 增到 `2500`，磁盘 `2500` 而本进程仍只有重新接纳的 `500` 行；真实 Enter 结束探针并正常关闭 | 上限持久化、重启遵守上限，提高仍只影响未来输出 |

原始探针回执：run1 `SCROLLBACK_OK bytes=2 emitted=true elapsed_ms=15570.152 hex=6d0d`，run2 `bytes=2 emitted=true elapsed_ms=15670.818 hex=6d0d`；退出前的第二探针回执 run1 `SCROLLBACK_OK bytes=1 emitted=false elapsed_ms=6857.645 hex=0d`、run2 `elapsed_ms=7856.391 hex=0d`。第一探针只实际收到粘贴的 `m`（`0x6d`）和真实换行为终止读取发送的 Enter（`0x0d`），面板调整、本地浏览和两次关闭所用的按键没有泄漏成终端输入；退出后的第二探针只收到终止 Enter。两轮分别开始于 2026-12-18 15:58:45 与 15:59:20（Asia/Shanghai），各 18/18 项为真、两进程退出码 0、未强制关闭、无预期外 stderr 或残留进程。

完整字段和逐项检查见[回滚上限 run1](evidence/scrollback-limit/run1/scrollback-limit-result.json)与[run2](evidence/scrollback-limit/run2/scrollback-limit-result.json)。两轮各有十张原始窗口截图，覆盖 [1500 行基线顶部](evidence/scrollback-limit/run1/01-baseline-top-1500.png)、[调低到 500 的已保存面板](evidence/scrollback-limit/run1/03-panel-decreased-500.png)、[调低后顶部](evidence/scrollback-limit/run1/04-top-after-decrease-500.png)、[提高到 2500 的已保存面板](evidence/scrollback-limit/run1/05-panel-raised-2500.png)、[第二批新输出后的 1701 行底部](evidence/scrollback-limit/run1/06-after-new-output-1701.png)、[降回并裁剪后的 1500 行顶部](evidence/scrollback-limit/run1/08-top-after-trimming-filled.png)、[重启后的 500 行顶部](evidence/scrollback-limit/run1/09-restarted-top-500.png)和[再次提高后的面板](evidence/scrollback-limit/run1/10-panel-after-raise-2500.png)。视觉读取确认顶部/底部编号、面板七项与最终 `2,500 行` 已保存状态可读，未观察到裁切、重叠或乱码；逐项判定仍依据脚本读取的结构化状态和原始字节，而非 OCR。

边界：这项是 100% DPI、单标签、普通屏幕、默认块光标下约 27–28 秒一进程的专用探针证据。核心测试覆盖备屏、零上限、选择与缓存失效，但不等于图形下实际备屏、多标签/parked 同步、查找重建、宽字符/组合字符/超长自动折行的真实历史截断矩阵；配置直接编辑仍只在重启后生效，脚本验证的是经设置面板保存后的运行中路径。未测量极大缓冲/长时间压力、实际 GPU 内存回收、持久化失败注入或 Windows Terminal 导入后立即热应用；这是 FR-08 与设置可用性的增量，不将完整 FR-08 或 M0 标为完成。

### 2.19 发布版 GUI：新标签终端配置选择器、模态隔离与配置继承

脚本：[smoke-profile-picker.ps1](../scripts/smoke-profile-picker.ps1)。隔离配置通过 `--config` 传入，设置 `auto_discover_profiles=false`，只列三个显式配置：Alpha（`alpha`，名称 `Alpha probe`）为 release `rustshell-pty-probe.exe keys RESULT/alpha-keys.txt`，启动后显示 `KEYS_READY`、写出同路径 `.ready`，以 `Ctrl+F12` 为结束标记记录完整原始 VT 输入并退出；Beta（`beta`，`Beta probe`）为 release `rustshell-pty-probe.exe focus-tabs RESULT/reports`，向本次结果目录的私有子目录写入带 PID 的就绪文件并等待前台焦点切换；Gamma（`gamma`，`Gamma cmd`）是系统 `ComSpec /D /Q`，仅用于显示第三个已有配置，矩阵中从未确认它。默认配置为 Alpha。桌面最终实测 SHA-256 为 `AC4A4F3FC8E4304EF56AB353DBEB3036A394DEB5FDFB0F356AE628368C9F1778`（8,988,160 字节），探针为 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`；未改动此轮产品源码。

脚本开启 `RUSTSHELL_TRACE_EVENTS=1` 与 `RUSTSHELL_TRACE_INPUT=1`，保存并恢复原环境变量；结束时核验应用和每个真实子进程。输入来自 C# 测试端的系统 `SendInput`：主键盘方向键带扩展标志与扫描码，修饰键和字母键按序按下、逆序释放，`Ctrl+F12` 用 CTRL 加扩展 F12 发出。窗口标题栏点击只用于取得实际前台，原生确认框按窗口 PID 定位后选择“是”。**不读写剪贴板，也不向交互式 shell 粘贴测试命令**；Alpha/Beta 各自以自身探针文件确认路由，避免焦点抖动重试导致重复粘贴。主窗口存活时立即通过 `GetDpiForWindow` 采样，两轮均为 `96`；旧记录的 `dpi=0` 系窗口关闭后读取导致的无效采样，不沿用。

脚本从全新隔离配置开始，只启动默认 Alpha；此时没有新标签选择器或额外 Beta 进程。以真实 `Ctrl+Shift+N` 打开底部面板，读取应用的 `[rustshell:event] profile_picker` 诊断，并核对真实探针、报告和窗口截图：

| 真实动作 | 应用状态与外部可观察结果 |
| --- | --- |
| 初始 Alpha → `Ctrl+Shift+N` | 实际子进程仅一个 Alpha 探针且写出 `.ready`；面板 `1/3 > Alpha probe`，预选当前标签实际使用的 `alpha`；此前无 Beta 焦点探针或原始按键报告 |
| `↓` × 3 | 选中索引 `0 → 1 → 2 → 0`，到末项后再回到首项；面板显示 Beta / Gamma / Alpha |
| `End` → `Home` → `↑` | `0 → 2 → 0 → 2`，到末项、回首项后从首项向上回绕到 Gamma |
| 真实 `X` → `Esc` | 应用 raw 键盘诊断收到 `KeyX`（字符 `x`），但选择器事件和已启动进程不变；`Esc` 记为取消、不确认、不产生 Beta，画面回到原 Alpha 的 `KEYS_READY` |
| 对取消后的窗口发 `Ctrl+F12` | 该结束标记送达原 Alpha 原始探针；`alpha-keys.txt` 完整内容形如 `KEYS_OK bytes=7 elapsed_ms=… hex=1b5b32343b357e`，7 字节仅为结束标记，不含 `78`（小写 `x`）。探针正常退出，窗口显示“终端已退出”，原 Alpha 标签仍保留 |
| 再次 `Ctrl+Shift+N` → `↓` → `Enter` | 打开时仍预选原 Alpha（索引 0），随后真实确认 Beta；出现 Beta 的真实探针进程、独立 PID 就绪文件和 `FOCUS_READY` 画面，顶部两标签保留原 Alpha 并激活新 Beta；Alpha 的原始报告文件保持原内容 |
| 在 Beta 上再次打开选择器 → `Esc` | 面板预选当前 Beta（`2/3`，索引 1），不是默认 Alpha；取消后仍只有同一个存活 Beta 探针，无新增就绪文件 |
| 从 Beta `Ctrl+Shift+T` | 新建的是另一个独立真实 Beta 探针 PID，不是 Alpha；两个 Beta 进程仍存活，各自有唯一就绪文件；不额外触发选择器事件 |
| `Alt+1` 回原 Alpha | 真实快捷键返回第一个标签，标题“终端已退出 — RustShell”，画面保留 `KEYS_READY`、`KEYS_OK` 原始报告与退出提示；证明多次取消/确认/复制未移除或替换该标签。此退出是上一步主动发送探针结束标记后的预期行为，不声称 Alpha 仍存活 |
| 原生关闭 | 应用退出码 0、未强制关闭；两个仍运行的 Beta 子进程已回收。Alpha 已在前一步由结束标记正常退出（退出码 0），也在回收核对集合内 |

两轮均为 `status=ok`、**26/26** 项检查为真、预期事件与实际各 13 条且逐条一致、应用退出码 0、强制关闭为假、`unexpected_stderr=[]`、`children_reaped=true`、应用 stdout 为空，窗口 DPI 实测 `96`。run1 的记录起点为 `2026-12-18T16:52:27.8383722+08:00`，Alpha/Beta1/Beta2 PID 为 `21296 / 13136 / 2748`，Alpha 原始报告 `KEYS_OK bytes=7 elapsed_ms=7579.202 hex=1b5b32343b357e`，结果 SHA-256 `5506D9BD8B101398327AF5F2129685F4D54BEDCCF9657589BEF3381F48F18D11`；run2 起点为 `2026-12-18T16:52:44.9706583+08:00`，PID `21016 / 8096 / 2280`，报告 `KEYS_OK bytes=7 elapsed_ms=8634.589 hex=1b5b32343b357e`，结果 SHA-256 `6E82BE1D2C1D4A58D1EFB1A58D5B8B0CB749144B8CAA3383A1E62737921B7CC5`。每轮两个 Beta 的带 PID 文件名就绪标记各自唯一且内容均为 `ready`（6 字节含换行），运行中的真实进程路径与 release 探针一致；Alpha 的 `.ready` 和原始报告均在归档。两轮各 16 个文件（8 PNG、结果 JSON、隔离配置、stdout/stderr、Alpha 原始报告与 ready、Beta `reports/` 下两个 ready）。原始记录见[选择器 run1](evidence/profile-picker/run1/profile-picker-result.json)、[run2](evidence/profile-picker/run2/profile-picker-result.json)。

每轮八张 `PrintWindow` 截图保存在相应归档目录：三种配置的初始高亮、Beta/Gamma 选择、取消后原探针、Beta 确认、Beta 上重开预选、继承后的三标签以及切回保留的原 Alpha。已逐张视觉核对 [三项选择器](evidence/profile-picker/run1/01-picker-open-alpha.png)、[Beta 高亮](evidence/profile-picker/run1/02-picker-beta-selected.png)、[Gamma 高亮](evidence/profile-picker/run1/03-picker-gamma-selected.png)、[取消后的原始探针](evidence/profile-picker/run1/04-after-cancel-alpha-recovered.png)、[确认 Beta 新标签](evidence/profile-picker/run1/05-beta-confirmed-new-tab.png)、[从 Beta 重开预选](evidence/profile-picker/run1/06-picker-prefers-current-beta.png)、[继承后的三标签](evidence/profile-picker/run1/07-duplicated-beta-independent-tab.png)与[保留的原 Alpha 标签及原始报告](evidence/profile-picker/run1/08-alpha-original-tab-preserved.png)：底部标题“新建标签”，名称/右侧 ID、计数、高亮与页脚可辨；取消后无残留字母，画面为 `KEYS_READY` 与默认白块光标；Beta 确认及继承后第一标签退出提示与后续两只读探针活动状态可辨，`FOCUS_READY` 清楚。最终报告截图可见两轮各自 `elapsed_ms`、7 字节十六进制报告和退出提示，无旧脚本的 PowerShell 报错文本或重复命令。两轮 `02`–`07` 六张 PNG 内容哈希相同；`01`（25,880 / 25,863 字节）与 `08`（28,928 / 29,013 字节）哈希不同，分别以原始字节为准，未声称十六张逐字节相同。渲染/文字核对不把 OCR 的字符间距估计当作像素事实。

实现上，`Ctrl+Shift+N` 只在活动终端上下文可用，设置面板的键盘路由优先；普通 `Ctrl+Shift+T` 保留无面板的默认路径。打开选择器时从当前配置的 `profiles` 取列表，起始高亮是活动标签真实的 `profile_id`（不是全局默认项）。上下移动首尾循环，`Home/End` 跳至边界；其他键不写入 shell。确认取当前快照中选中的已验证终端配置，再在当前窗口创建该配置的独立 PTY 与标签并令其活动；取消、重复快捷键或失焦清理不改变当前选择，不重启原终端，也不写入配置文件。新标签记录所选终端 ID，后续 `Ctrl+Shift+T` 复制该标签的终端配置；默认启动仍使用原有 `--profile` / `default_profile` 路径。2.19 交付时桌面 32 项的单测中，3 项覆盖选择器状态/恢复，2 项覆盖渲染选择样式/ID/长列表滚动与窄网格；配置继承、重复从 Beta 新建与各自原始探针的独立性由上面的真实 GUI 矩阵核对，未声称存在完整应用的继承单测。新标签创建失败属于原有启动错误通知路径，未纳入本次 GUI 矩阵。

边界：真机只覆盖最终 release、三项短名称、单行从一标签到三标签、默认块光标、窗口实测 DPI 96（100% 缩放）；A/B 为同一 release 探针程序的不同参数，Gamma CMD 仅列在选择器中，从未确认启动。因此此矩阵证明当前非默认配置被选中后确实按所选参数启动独立进程、取消隔离和继承，不单独证明另一程序类型或不同 shell 的启动语义。Alpha 在取消后由测试发送的 `Ctrl+F12` 正常退出并保留标签，Beta 取消时同一探针继续运行，是两条不同的可观察路径。未实测空配置/单配置、重复 ID 或损坏配置、配置新增/删除/编辑/排序、鼠标点击选择、长按重复、文字搜索、超过可见行滚动、宽字符、高 DPI、其他键盘布局、启动失败恢复、配置热重载或导入后立即重选。它是配置文件选择与继承的早期增量，不等同于完整 FR-02/FR-10 或设置管理验收，也不将 M0 标为完成。

### 2.20 发布版 GUI：字体族切换、真实字体重建、保存失败回滚与重启读回

最终发布版桌面 SHA-256 `BFE5F260C89C546778823CB45BF4743BE7870095C4267DF2B3314823CFDE7601`（9,008,128 字节），原始探针 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`。运行隔离配置的现有 `scripts/smoke-font-settings.ps1`：用真实系统 `SendInput` 打开和操作设置、让真实 ConPTY 原始探针输出 70 行供字体度量与截图、让隔离配置暂时只读以触发真实保存失败，成功保存后从磁盘读回；关闭原进程并以同一配置重启新探针。应用窗口实测 DPI `96`；证据只涉及一个普通屏标签、默认块光标及三种实际应用字体，不将系统清单中每个族名都当作已单独排版验收。

| 实际动作 | 原始观测与判定 |
|---|---|
| 默认启动、读取字体库 | 配置指定 `Cascadia Mono`，真实探针已输出；运行时 `fontdb` 清单按序数排序去重后为 13 个标记等宽的本机族名。默认名不在清单中，仍经系统后备排版，实测 `cell_width=13.469`、`cell_height=20.0`；没有把该后备保证扩展为完整 CJK/字形覆盖 |
| `Ctrl+,` → `End` → 只读配置上真实 `→` | 实际打开八行面板，末行“字体”显示配置值；保存报真实 `os error 5`，面板显示错误并回滚所选字体。原配置字节哈希与初始一致，布局记录 `rollback family="Cascadia Mono" cell_width=13.469 cell_height=20.0 restored=true`，原探针输出保留 |
| 恢复可写后再真实 `→` | 按系统等宽族名清单循环选中 `Consolas`；真实重建后输出 `saved family="Consolas" cell_width=8.247 cell_height=20.0 installed=13`，原子落盘可从配置读回，面板显示已保存 |
| 再按真实 `→` | 选中并重建为 `Courier New`，实测 `cell_width=9.001`、行高仍 `20.0`；保存到磁盘。`Esc` 后终端画面可见对应字形变化；在字体行按 `Enter` 不触发保存或重建，磁盘字节保持 |
| 正常关闭并用同一配置重启 | 新应用、新真实探针 PID；尚未输入前启动排版记录即 `family="Courier New" cell_width=9.001 cell_height=20.0 installed=13`。重开面板仍有八行、字体为保存值；应用与探针正常退出并回收 |

两轮均 `status=ok`、**25/25** 项检查为真、应用退出码 0、未强制关闭、探针退出并回收、两个原生关闭确认已应答、应用 stdout 为空；唯一非运行轨迹 stderr 为预期只读失败诊断。run1 起点 `2026-12-18T17:25:36.5980923+08:00`，应用/探针 PID `13212 / 10688`，重启 `8352 / 18656`；[原始结果](evidence/font-settings/run1/font-settings-result.json) 5,660 字节，SHA-256 `730403E46761CE2D1409212AEAF2F473D4559AD9CF2BC2005FC8E5F0DAC00E23`。run2 起点 `2026-12-18T17:26:10.3458862+08:00`，[原始结果](evidence/font-settings/run2/font-settings-result.json) 5,660 字节，SHA-256 `BA5982840A922CCE8B44726A006E1570DDC8B4901B05EE8D09CC49344A330CA1`。两轮结果均记录最终字体 `Courier New`、`executable_sha256` / `probe_sha256` 与上述发布产物一致、初始/最终配置哈希和八个截图各自的字节数与哈希；每轮 16 个归档文件，包括结果、隔离配置初始副本/运行配置、两进程 stdout/stderr、探针就绪、八张 PNG。

八张每轮截图均保留，已视觉核对[默认终端](evidence/font-settings/run1/01-baseline-default-terminal.png)、[字体行默认值](evidence/font-settings/run1/02-settings-font-row-default.png)、[只读保存失败与回滚](evidence/font-settings/run1/03-save-failed-readonly-rollback.png)、[选中 Consolas](evidence/font-settings/run1/04-settings-font-consolas.png)、[Courier New 已保存](evidence/font-settings/run1/05-settings-font-courier-new.png)、[应用后的终端](evidence/font-settings/run1/06-applied-courier-new-terminal.png)、[重启后新终端](evidence/font-settings/run1/07-restarted-courier-new-terminal.png)和[重启后的字体设置](evidence/font-settings/run1/08-restarted-settings-font-persisted.png)。实际错误、八项行、所选字体名、已保存状态与终端字形可辨；字体变化由实际宽度值、面板保存值、磁盘/重启值和画面共同支持，不从 OCR 的字符间距估计反推度量。应用后与重启的终端客户区逐像素相同；整窗 PNG 含会变化的时间/原生标题栏抗锯齿，因此用结果中的逐图哈希陈述，未声称两轮全部逐字节一致。

实现上，`SettingsPanel` 将“字体”追加为第八行（索引 7），离散切换项仍只为 3–5；`Enter/Space` 在字体行不是确认动作。`adjust_font_family(settings, installed, direction)` 对非空且去重的运行时族名清单按当前名位置取模循环，缺省/清单外名称从可预测边界回退；空清单或只有一个可选族时保持配置和控件状态。`Renderer` 从 `fontdb` 的等宽 face 取得可用族名，选择变更后重建 text-layout/font 资源并报告实际 `cell_width`、`cell_height`；失败保留旧 GPU 资源供回滚。提交路径先判断外观是否更新，再尝试原子保存；保存失败恢复旧 `Settings` 并重建旧字体，成功后才应用撤销时机和释放旧资源。桌面 33 项单测中新增的字体相关断言覆盖默认值、循环/空与单元素清单、配置缺失名回退以及字体行的离散输入边界；完整保存失败/重启由上面的真实 GUI 与真实只读文件系统响应核对，不声称单元测试模拟了 GPU 驱动崩溃。

边界：仅验证该机 `Cascadia Mono → Consolas → Courier New` 三种实际字体、一个等宽清单、100% DPI、一个标签与短时运行。字体后备不保证所有候选等宽显示、所有 Unicode/CJK/颜色 emoji 完整、其他字体软件/GPU 驱动安全；未测鼠标点选、长按、多标签外观同步、隐藏/备用屏、非常规 DPI/多显示器、并发 GPU 故障、字体卸载或大量字体压力，也不将结果外推到主题配色、字体搜索、配置热编辑或完整 FR-10。此增量不将 M0 或整体 v1 标为完成。

### 2.21 发布版 GUI：九项设置、内置配色预设与已有终端重着色

`scripts/smoke-theme-settings.ps1` 在隔离配置中只启动一个受控的真实 `pwsh` 样例，运行归档内的 `theme-sample.ps1`：输出两行终端文字和红、绿、黄、蓝、紫、青六段 ANSI 背景色块，然后保持运行等待应用退出。样例不修改产品配置或调用应用内部接口。脚本通过真实系统 `SendInput` 打开设置、移动选择和左右切换，以 `PrintWindow` 留存原始窗口画面，并统计 PNG 中精确 RGB 的出现次数；通过应用 stderr 中明确的事件记录核对何时应用、作用到几个会话，最后原子读回 `settings.json`。原生关闭确认由脚本应答，等待两个 RustShell 进程及其样例子进程全部回收；脚本不写入真实用户配置，结束时恢复环境变量。最终实测桌面 `rustshell-desktop.exe` SHA-256 为 `B5AE364FD5C03C374EE60AC1C0D2DDE28F9B0D9D7FAB0CA9953F7EFDECE44F71`（9,016,320 字节）；原始探针未参与本项，其已有 SHA-256 为 `DB10DF4E2FCA9944BDE5BF8AA6DD872C4A347BD7D12041F4FB1403091BF3E3C7`。

| 实际动作 | 原始观测与判定 |
|---|---|
| 首次启动与打开面板 | 默认磁盘主题为 `dark`，真实终端黑底及六色块可见；真实 `Ctrl+,` 打开九项面板，`End` 到“配色”，`→` 保存 `light` 后 `Esc`。应用及时把现有终端从暗色改为亮色；不是只改设置值或新建标签后才生效 |
| 重开切换 `contrast` 与恢复 `dark` | 再次 `Ctrl+,`、`End`、`→` 保存 `contrast`，`Esc` 见黑底白前景及高亮色块；重开同样操作保存 `dark`，`Esc` 后终端恢复初始暗色的实际像素；每次均由一次主题应用事件与活动会话数核对 |
| 反向回绕及第一进程退出 | `dark` 行上真实 `←` 回绕并保存到 `contrast`，面板显示已保存；`Esc` 后受控样例仍在，原生确认框出现，脚本应答确认并回收第一应用与样例。第一进程共 4 次应用事件：`light → contrast → dark → contrast` |
| 同配置重启与再次切换 | 第二进程未重新选择前已显示保存的高对比度；开面板仍为九项、当前高对比度。真实 `←` 保存亮色、`Esc` 见浅底；重开真实 `→` 保存回高对比度，最终磁盘也是高对比度。第二进程 2 次应用事件：`light → contrast` |
| 退出、回收和原始值 | 两应用退出码 0、未强制结束、两轮全部子进程已回收、应用 stdout 为空、无预期外 stderr；每轮主题事件均 `active=1 parked=0`。检查配置、面板和画面值一致；核心单测另覆盖已停放终端和备用屏路径，不将此单标签矩阵冒充真机多标签验证 |

关键颜色（每轮终端客户区 PNG 的精确 RGB 计数一致）：默认暗色 `background=#000000` 为 775,230 像素，默认前景 `#f0f0fa` 507 像素，色块可见 `#e06c75` 4,320、`#e5c07b` 4,300；保存并离开面板后的亮色 `background=#f7f4ed` 754,438 像素，深色前景可见，暗底红/黄消失并出现亮底红 `#a32638` 4,320；高对比度黑底 775,230 像素、白色前景 `#ffffff` 247 像素，亮红 `#ff6b6b` 4,320、亮黄 `#ffff55` 4,560，原暗底红/黄消失。未声称把十六色表、光标或选择色中的每个值都逐一独立计数。run2 重启后的高对比度客户区 PNG 与同轮离开面板后的高对比度 PNG 字节哈希相同；run1 对应两图为同一关键颜色统计但不同哈希，不声称跨轮全部 PNG 字节一致。

每轮归档 19 个文件：结果、隔离配置、样例脚本、两进程 stdout/stderr 与十二张 PNG。两轮均 `status=ok`、**43/43** 项检查为真、预期主题事件 6 条（第一进程 4、第二 2）。run1 起点 `2026-12-19T09:35:48.3756465+08:00`，应用/样例 PID 为 `3388/3344`，第二进程 `1184/10432`；[原始结果](evidence/theme-presets/run1/result.json) SHA-256 `F9C3D5108428802F83A646EE097ACAC329E37FB7855EDF20D2E48334C0F64BC7`，最终配置 SHA-256 `BDCDB180C9B5236DE0D6D3D660FDF53F02951EA3741CB61A9EC4EBCBA8E1389B`。run2 起点 `2026-12-19T09:37:32.9734155+08:00`，PID `6968/9520`，第二进程 `18040/22392`；[原始结果](evidence/theme-presets/run2/result.json) SHA-256 `A16E6B471C09078648B3EB74DA01B9CABFAD0A4115D62DA19C57CE3C05A0DCEC`，最终配置 SHA-256 `CD703D11D364EB741B1A005B4EB0D4B4B5017CC33816DBADC268C21684A39097`。证据：[暗色终端](evidence/theme-presets/run1/01-dark-terminal.png)、[亮色面板](evidence/theme-presets/run1/03-light-settings.png)、[亮色终端](evidence/theme-presets/run1/04-light-terminal.png)、[高对比度面板](evidence/theme-presets/run2/05-contrast-settings.png)、[高对比度终端](evidence/theme-presets/run2/06-contrast-terminal.png)、[回到暗色终端](evidence/theme-presets/run1/08-dark-again-terminal.png)、[重启后高对比度终端](evidence/theme-presets/run1/09-restarted-contrast-terminal.png)与[最终高对比度面板](evidence/theme-presets/run1/12-restarted-contrast-final-settings.png)。已直接视觉抽查两轮亮色/高对比度设置及终端：九行及“已保存”可读，前景/六色块清楚，无观察到的重叠乱码；其余以全量精确 RGB 检查和原始记录为准。

实现上，核心 `Terminal` 保存带前景、背景、光标、选择色和 16 色 ANSI 表的 `TerminalTheme`，`set_theme` 替换主题后，后续快照按新表解析单元格的语义颜色；单测确认默认与语义前景/背景及显式 truecolor 的处理、文本未改写。应用仅在原子保存成功后，通过 `apply_theme_to_sessions` 将解析后的主题应用到活动会话及每个已停放会话，并发出 `active`/`parked` 数量事件；保存失败时恢复旧设置并走错误通知，不调用主题应用。桌面 `SETTINGS_ROW_COUNT=9`、索引 8 为“配色”，`adjust_theme_preset` 按方向循环完整内置预设，Enter 也推进；它按完整内容识别自定义主题，从相应一端进入内置循环，环形回到原值时不报告变化，且不改字体。渲染的完整面板高 12 行、底部对齐，窄网格仍保留可操作的选中项，面板使用相应背景并显示当前预设/保存状态。配色预设交付时 **86 项默认通过 + 1 ignored**：term-core 21、settings 18、desktop 34；其后固定容量标签窗口增量增至 94 项、可选右键粘贴增量增至 98 项、键盘字号缩放及其模型/快捷键单测增量增至当前 **100 项**（term-core 23、settings 19、desktop 45，其余见本文件开头；最新证据另见 2.24 与 2.25）。核心新测只覆盖上述已有快照/语义颜色/truecolor 路径，未直接单测备屏、活动与 parked 的完整应用状态机或失败注入；应用同步逻辑由代码路径及上述单标签真实 GUI 事件佐证，不声称已有真机多标签主题证据。边界：真机为单标签、一个受控样例、两次进程启动、默认块光标、普通屏幕短时；只验证三套完整内置预设通过真实 GUI 可达，以及该样例主要前景/背景与六段 48 色的像素和持久化。没有逐色编辑界面或任意自定义主题 GUI 验证，不承诺全部 256/truecolor/反显/选择/光标组合逐像素；未测后台标签真实画面、备用屏、高 DPI、窄窗口实际布局、极速连续切换、保存失败注入、GPU 失败或长时显存回收。它是外观与设置可用性的增量，不是完整 FR-10，也不把 M0 或整体 v1 标为完成。

### 2.22 发布版 GUI：固定容量标签窗口、隐藏标签路由、边缘箭头、中键关闭与拖拽重排

脚本：[smoke-tab-overflow.ps1](../scripts/smoke-tab-overflow.ps1)，标准输出写入隔离结果目录。它使用 release 桌面程序与 release 原始控制台探针（桌面 SHA-256 `EE69256B761038DC2FB1784F19CFDD3CA4132B001A0C5953E337482F4129F752`，9,019,392 字节；探针 `9FA18DC26221833A15260BA19EB478474D2B7E7E5CD103EACD7E9336FB7AF9A7`，223,232 字节），配置指定探针的 `tab-label REPORT_DIRECTORY` 模式且只启动这一种程序。每个探针用自己的 PID 作为标签标题（`TAB-<PID>`），清屏输出就绪提示，并在指定目录写带自身 PID 的 `.ready` 文件；脚本用真实 `Ctrl+Shift+T`、`Ctrl+Tab`、`Ctrl+Shift+Tab`、`Alt+1` 和 `Ctrl+F12`，以及系统鼠标点击、中键、按下/分步移动/释放驱动发布版窗口。`RUSTSHELL_TRACE_EVENTS=1` 与 `RUSTSHELL_TRACE_INPUT=1` 仅用于读取真实分页、活动标题与重排诊断，不改模型。箭头通过截图像素核对，原始报告来自实际活动探针，未调用应用内部方法设置标签窗口。

脚本先把窗口客户区调到 `1,120` 逻辑像素、运行中 `GetDpiForWindow` 为 `96`；启动早期的短时布局事件容量可能不同，稳定交互从 `capacity=5` 开始。七次新建得到七个不同 PID 顺序的探针标签；模型完整顺序始终保持，窗口按固定宽度槽位只显示其中连续五项。每轮 `status=ok`、**32/32** 检查为真，`desktop_exit_code=0`、`forced_close=false`、全部子进程回收、stdout 为空且无预期外 stderr。实际操作链与真实观察如下（run1/run2 的窗口内容及 PID 不同，但动作与结果一致）：

| 阶段 | 真实输入与窗口/模型观察 |
|---|---|
| 追加到第七项 | 初始七个独立就绪 PID；每新建一项，模型顺序追加新 PID。第七项活动后窗口从最左平移到覆盖第三至第七项，只显示左箭头 |
| 点击左箭头 | 活动切到紧邻原窗口之前的第二项（仍在模型顺序中原位）；窗口平移到第二至第六项，两端箭头都显示 |
| `Ctrl+F12` 隐藏的新活动项 | 只有第二项的原始探针收到标记并写 `TAB_OK ... bytes=7 ... hex=1b5b32343b357e`；它正常退出，活动标题成为“终端已退出 — RustShell”，原标签仍保留。其余六个探针不报告 |
| 点击右箭头 | 重新激活紧邻当前窗口之后的第七项，窗口回到第三至第七项并只显示左箭头 |
| `Ctrl+Tab` 从第七项回绕 | 模型首项第一项成为活动标签，窗口回到最左端，只显示右箭头；首尾键盘切换使用完整模型而不是仅在五个可见项中循环 |
| 点击可见槽位与继续 `Ctrl+Tab` | 真实点击窗口第二槽激活模型第三项；随后从第三项连续 `Ctrl+Tab` 到第六项时，窗口只向右移动最小一步到第二至第六项，两端箭头显示；模型顺序与所有探针保持 |
| `Alt+1` 与中键关闭 | 从第六项跳回隐藏的模型首项，窗口回最左端并只显示右箭头。对已退出且非活动的第二项中键关闭无需确认，后台项从模型移除（七项成六项）、首项仍活动，其余探针与顺序保留，右端到界后只显示左箭头 |
| 真实拖动并点击 | 当前可见的模型第七项从窗口第四槽向左拖过两槽；真实重排诊断依次 `id=7 from=5 to=4 order=[1,3,4,5,7,6]`、`id=7 from=4 to=3 order=[1,3,4,7,5,6]`。随后点击重排后的可见第四槽，活动标题与就绪 PID 表明命中模型第五项，最终模型顺序正确、所有剩余探针回收 |

`PrintWindow` 每轮保存十张 PNG，精确检查箭头区域底色：可见的 `836` 像素、隐藏的 `0` 像素。run1 各图左/右计数为 `01:836/0`、`02:836/836`、`04:836/0`、`05:0/836`、`07:836/836`、`08:0/836`、`09:836/0`；run2 相同。对应[溢出时仅左箭头](evidence/tab-overflow/run1/01-overflow-at-newest.png)、[点击后双箭头](evidence/tab-overflow/run1/02-after-previous-arrow-both.png)、[隐藏子项原始报告](evidence/tab-overflow/run1/03-activated-hidden-child-received-sentinel.png)、[回绕首位仅右箭头](evidence/tab-overflow/run1/05-ctrl-tab-wrapped-to-first.png)、[拖拽并点击后的窗口](evidence/tab-overflow/run2/10-after-drag-and-slot-four-click.png)等已用视觉模型抽查：标签标题、箭头、退出提示和原始报告都可读，无旧输入错误或遮挡；OCR 对个别高亮/位序有不稳定，以原始活动标题、PID、拖拽诊断和像素计数为准。同轮 `05` 与 `08` 客户区 PNG 哈希相同，跨轮 PNG 会因 PID/计时或细微像素差异而不同，不宣称两轮所有截图字节相同。

隔离目录最终保存 result、settings、stdout、stderr 和十张 PNG 共 14 文件。run1 起点 `2026-12-19T10:06:54.7261720+08:00`，顺序 PID `20436/11480/11868/21720/10988/21568/9692`，被激活的隐藏第二项为 `TAB-11480`，`TAB_OK ... elapsed_ms=15052.628`，[结果](evidence/tab-overflow/run1/result.json) 8,775 字节、SHA-256 `22F0962FB72F2E8F9FA041554AFE2241D748BC1AD2714ABB8B88701C582CEB9B`；run2 起点 `10:07:54.1768182+08:00`，PID `14628/5096/1552/20080/19732/22068/19672`，隐藏第二项 `TAB-5096`，`elapsed_ms=14478.373`，[结果](evidence/tab-overflow/run2/result.json) 8,772 字节、SHA-256 `EA5F440A1AEC8BBC898ED89302D386D1E3D083B5460D41555B6CBA8D50376801`。两轮实际标签窗口范围、最小平移、隐藏路由与退出回收以各自原始事件为准。

边界：模型单测覆盖完整页、追加、当前活动项右侧保留、最小平移、低端夹紧、收缩后的活动项、无隐藏项不绘制与重算；发布版两轮只实测同一控制台探针的一个程序、ASCII/PID 短标签、从一项到七项再六项、固定 `1,120` 客户端宽度/实测 `96` DPI、一次中键关闭和一次两槽拖动。未验证任意窗口尺寸连续缩放、其他 DPI/多显示器、连续像素滚动或自动缩窄、拖出成新窗口/分离/布局持久化/重命名、后台持续高频输出下的资源边界，也未把窄标签显示当作自定义标题功能。本轮是 FR-02 的工程增量，不构成完整 FR-02 或 M0 退出验收。

### 2.23 发布版 GUI：普通屏本地清空回溯、重复无操作与原始输入隔离

`scripts/smoke-clear-scrollback.ps1` 在独立配置目录启动最终 release，默认会话是原始 `scrollkeys` ConPTY 探针（不开启鼠标上报）。脚本记录运行诊断，以真实系统 `SendInput` 向聚焦窗口发送 `Ctrl+Shift+Home`、`Ctrl+Shift+K`，以真实剪贴板粘贴 `q`、`Enter`，再用 `PrintWindow` 保存六张图。最终 release 桌面可执行文件 9,020,416 字节，SHA-256 `54C0BAE0CC506C43C0AFD70E8AFC3BE85E062B797477FAB15A58EB86A5E69B08`；同一 workspace 的原始探针 223,232 字节，SHA-256 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`。每轮 result 记录的实际二进制哈希与以上一致。

| 动作（真实窗口与输入） | 观察与判据 |
| --- | --- |
| 启动隔离会话和原始探针，等待 `SCROLLKEYS_READY` 后留在实时底部 | 开始时没有视口/清空动作；保存实时基线图 `01-live-bottom.png`，此时探针未写结束报告 |
| 真实 `Ctrl+Shift+Home` | 新增本地 `top` 诊断，`before=0`、`offset=history`、`alternate=false`；run1 为 `130`，run2 为 `129`。保存 `02-history-top.png`，显示历史较旧行 |
| 真实 `Ctrl+Shift+K` | 新增 `clear-scrollback previous_history=… changed=true before=… offset=0 history=0 alternate=false`；run1 的 `previous_history/before` 为 `130/130`，run2 为 `129/129`。截图 `03-cleared-at-live.png` 同该轮实时基线；探针仍活且无结束报告 |
| 再次真实 `Ctrl+Shift+K` | 新事件 `previous_history=0 changed=false before=0 offset=0 history=0 alternate=false`；截图 `04-second-clear-noop.png` 仍同该轮实时基线 |
| 历史为空时再次真实 `Ctrl+Shift+Home` | 第二条 `top` 为 `before=0 offset=0 history=0 alternate=false`，不产生负偏移；截图 `05-top-with-empty-history.png` 仍同该轮实时基线 |
| 真实粘贴 `q` | 等待后探针报告仍不存在，核对了本地快捷键不会误把按键字节透传给子进程，输入仍交付原会话 |
| 真实 `Enter`，随后以 `Enter` 正常关闭桌面 | 探针随后写出 `SCROLLKEYS_OK bytes=1 elapsed_ms=… hex=71`，报告原始字节只有 `q`；窗口标题变为“终端已退出 — RustShell”。第一 `Enter` 后截图 `06-probe-exited-after-clear.png` 可见报告和退出提示；第二 `Enter` 退出 release，退出码 `0`。未强制终止，两个 stdout 为空，无预期外 stderr |

两轮各 **13/13** 项为真、`status=ok`、`error` 为空、`forced_close=false`、`unexpected_stderr=[]`；检查包含探针就绪、初始实时底部、导航至非空历史、首次清空归零且返回实时、清空后子进程仍运行、重复清空无操作、空历史顶部不越界、Enter 前无结束报告、真实 `q` 只在本地快捷键后交付探针、三帧像素相同、干净 stdout/stderr 和桌面正常退出。诊断从 RustShell 的 `[rustshell:event]`/`[rustshell:input]` 原始 stderr 提取；报告是真实探针写到隔离目录的文本，不把终端截图 OCR 当作输入字节证据。

逐文件 SHA-256 核对：run1 的 `01/03/04/05` 四张 PNG 均为 152,206 字节、SHA-256 `12F6B15CA923A421947C999FD3FEC3254A4B13002110DC4BF7910105B58A2CA8`；`02-history-top.png` 为 150,757 字节、`F8A8EB3D782638641BDCFCC908290E80E4B69CB7736142DB75F302A220A64354`；`06-probe-exited-after-clear.png` 为 145,923 字节、`37CB5283AA9B93A5251ACF309AE37E40730EB80CC083891F5DE7E0C1A7A7D469`。run2 的 `01/03/04/05` 均为 152,241 字节、`F847D117D620F861417CB0594633D26D5A73BB46DEE722C6088051C382CD4691`；`02` 为 155,130 字节、`C077CF1BC5DEDEF6A1E892DB9D03898051991AF14052A4F7C4DC2D272F0E9B5A`；`06` 为 145,973 字节、`E3652FFCA4CCDF470518AAB2082D783EB301BB15916F3522432D67D04023D7D1`。受控试跑的视觉抽查确认底部显示 `129…160` 行及探针的 `SCROLLKEYS_READY lines=160` 提示、顶部显示 `001…033`，清空/重复/空顶部与初始实时布局一致，最终退出标题和 `SCROLLKEYS_OK` 报告清楚且无旧脚本错误或重叠；两轮正式归档图另以全量哈希核对上述同轮相等关系。run1 与 run2 历史/偏移不同是受控 ConPTY 启动前导空行及首屏行数差异，不宣称跨轮 PNG 字节相同。

原始归档在[第一轮结果](evidence/clear-scrollback/run1/clear-scrollback-result.json)与[第二轮结果](evidence/clear-scrollback/run2/clear-scrollback-result.json)，每轮共 12 个文件：六张 PNG、结果、配置、桌面 stdout/stderr、原始探针报告及就绪标记。run1 从 `2026-12-19T10:25:54.7013228+08:00` 到 `10:26:03.8984404+08:00`，结果为 2,875 字节、SHA-256 `53B482F088F78CCD2810930E6E481EE8E3357EF26A6342D19E510DF6058F61EC`，报告 `elapsed_ms=7048.916`；run2 从 `10:26:10.4113883+08:00` 到 `10:26:19.5923675+08:00`，结果同为 2,875 字节、SHA-256 `9E7486430E8E127C87485FCBDD283990AB057488580089A2C46772BAB6003776`，报告 `elapsed_ms=7037.849`。两轮各自的 stdout 都是空文件，退出与回收状态以结果 JSON 为准。

实现与边界：核心新增[普通屏清空与备用屏无操作测试](../crates/term-core/src/lib.rs)，核对既有快照可见内容不变、普通历史清零和偏移归零、清除选择、重复返回 `false`、后续输出不改变配置上限；备用屏返回 `false` 并保留普通历史与选择。桌面内嵌于既有键盘快捷键测试的断言核对物理键 `K` 与 Ctrl/Shift/Alt 条件；GUI 证据直接覆盖的是正常屏幕单标签、普通文本受控探针、无鼠标上报、本机当前默认缩放和短时交互。真实鼠标建立选区后清空、备用屏 GUI、搜索/设置/选择器/IME 模态组合、应用鼠标上报、并发持续输出下清空、不同 DPI/多显示器与长时内存回收量化不在这一轮矩阵中，不将本切片当作完整 FR-08 或 M0 验收。

### 2.24 发布版 GUI：默认关闭的可选右键粘贴、十项设置保存与重启读回

`scripts/smoke-right-click-paste.ps1` 在隔离配置中启动最终 release 和原始 `bracketed` ConPTY 探针，剪贴板样例为 `右键粘贴 RustShell-右击 0123456789\r\nsecond ✓ line END`。应用把 CRLF 规范化为 CR、按 UTF-8 编码为 60 字节；探针在括号模式下剥离包装并报告正文长度与 FNV-1a `b1e3b6ee735e1411`。脚本用真实系统鼠标右键、键盘 `Ctrl+,`/`End`/`Enter`/`Esc`、共享剪贴板和 `PrintWindow`，核对默认关闭不改变子进程输入，再通过内联设置开启、退出、重启复核。真实发送与报告由应用诊断、隔离探针文件核对，不用截图 OCR 替代字节证据。

最终 release 桌面可执行文件 9,021,440 字节，SHA-256 `9D6D55B3D858969DE2A95022496B767F3EC883233D4ED55BE66BABE2E169918B`；同 workspace 原始探针 223,232 字节，SHA-256 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`。两轮结果记录的实际二进制哈希与以上一致。

| 动作（真实窗口、鼠标、键盘和剪贴板） | 观察与判据 |
| --- | --- |
| 第一进程以隔离的默认配置启动；等待探针就绪后真实右键终端网格 | 初始配置无右键粘贴开启值，设置默认关闭且 `copy_on_select=false`；截图 `01-default-ready.png` 与 `02-default-right-click-ignored.png` 同字节。没有原始结束报告，没有粘贴发送行，剪贴板保持原样例，第一子进程仍活 |
| 真实 `Ctrl+,`，再 `End`、`Enter` | 运行诊断为 `settings open rows=10 selected=0`；`03` 展示十项与关闭值，`04` 选中最后一项；确认后磁盘 `terminal.right_click_paste=true`、`copy_on_select=false`，没有向探针发送字节，`05` 展示开启已保存 |
| 真实 `Esc` 回到终端，再对活动网格右键一次 | 探针写出 `PROBE_OK_BRACKETED 60 b1e3b6ee735e1411`；应用仅一条粘贴发送，包含 `ESC[200~` 与 `ESC[201~`；`07-first-right-click-pasted.png` 可见真实终端输出与原始探针报告 |
| 正常确认退出第一进程，保留配置并启动新进程 | 原生退出确认后退出码 0、未强制结束、探针已回收；stderr 只有允许的 RustShell trace、stdout 为空。第二进程无需新输入即从磁盘载入开启值，右键前发送数为零，等待原始探针重新就绪 |
| 对重启后的活动网格真实右键一次 | 再次恰有一条括号粘贴发送，原始报告同样为 60 字节与 FNV `b1e3b6ee735e1411`；`09-restarted-right-click-pasted.png` 可见新终端输出/报告。正常确认退出码 0、探针回收、无强制、stdout 空、无预期外 stderr |

两轮均 **23/23** 项检查为真，`status=ok`、`error` 为空、`forced_close=false`、`unexpected_stderr_first/second=[]`、`desktop_exit_code_first/second=0`，实际 DPI 为 `96`。应用四个发送阶段前均核对原始探针尚未收到输入；默认关闭时的实际右键没有生成发送行，不是只查询配置默认值。

- **run1**：从 `2026-12-19T10:42:35.5056522+08:00` 到 `10:42:47.5503668+08:00`；桌面 PID `21768 / 18964`；首次和重启后的原始报告 `elapsed_ms=0.131 / 0.166`，两次分别为 57 / 56 字节文本（含末尾报告格式），对应[第一进程报告](evidence/right-click-paste/run1/probe-report-first.txt)与[重启后报告](evidence/right-click-paste/run1/probe-report.txt)。[结果 JSON](evidence/right-click-paste/run1/right-click-paste-result.json) 3,432 字节、SHA-256 `E389A46202DCCB24B4315DA6D456FC6FBE6F9AEA72B9832538696DF53104EAB8`；最终[配置](evidence/right-click-paste/run1/settings.json) 1,229 字节、`ED9BED3BE8DD72C2B0604E5E5944E03790FAA96F309A2AE76BA6F18F2DE4AFD7`。
- **run2**：从 `2026-12-19T10:42:54.2581366+08:00` 到 `10:43:07.4706730+08:00`；桌面 PID `14348 / 20760`；首次和重启后 `elapsed_ms=0.134 / 0.131`。[结果 JSON](evidence/right-click-paste/run2/right-click-paste-result.json) 3,432 字节、SHA-256 `FD5BB4DC01A45FA3677D814E0B0EA014BB8CFFB069F4B8B98A4A07B93656C95B`；最终[配置](evidence/right-click-paste/run2/settings.json) 1,229 字节、`55254FF4322C026661D76EC9535FEED1B82A8C0516CED382BFF01D9A6A860EAA`。

每轮归档 19 个文件：九张 PNG、结果、两份配置、两次桌面 stdout/stderr、首次与重启的原始报告及就绪标记。stdout 四个空文件 SHA-256 同为 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`；就绪文件 6 字节，内容为 `ready\n`。同轮 PNG 关系及字节数/SHA-256：

| 图 | run1 | run2 |
| --- | --- | --- |
| `01-default-ready.png`、`02-default-right-click-ignored.png` | 均 10,657 字节、`D1100DE5B629FB447AC6893EB015B0D7B0E0B8416748ABBFDC7B23D79E9D59A9` | 均 10,702 字节、`80A9A43D6A7BC747251A0C3DC8244B1B7FCA63FCC7142D66C6496FE5ABE29EDE` |
| `03-settings-ten-rows-right-paste-off.png` | 35,395 字节、`4C8CCEAC809243D7B9680BA38108EFF2FF08BD6B067A6DE021AA773E72DADC33` | 35,435 字节、`E5D11D46E09D3BC636C4DA8751D0D3FA79F1ED797B99D80E7653279EF89E6A18` |
| `04-settings-right-paste-row-selected.png` | 35,381 字节、`4EA52180661C954AB831F6B6F8AC14A7CA7754584480540C87F04E0FF798B2FF` | 35,421 字节、`845C2699594AD21E78BF77FE208008DD31A788CABC01AB5707292BF1114BF136` |
| `05-settings-right-paste-on-saved.png` | 34,443 字节、`D5D35A0ED6ED88BB3D8E17524777E774DC5A379ED6E8E6CB3F26B83EF1D30F66` | 34,483 字节、`F223F0688C9F6D942B2908DC8510BC0183C9F2CA7C94E6719CD169FAB9A30194` |
| `06-enabled-before-first-right-click.png` | 10,657 字节，与该轮 `01` 相同 | 10,702 字节，与该轮 `01` 相同 |
| `07-first-right-click-pasted.png` | 23,156 字节、`E2A875B8D6BE3EF74A88A932E841D99894C1A3CCB761D5F296C0EECFF6EEC4A8` | 23,226 字节、`C0F9720C2C1C68C733E6B9680FBA1B49801B88366ACDC2B39894F90B49858590` |
| `08-restarted-enabled-ready.png` | 10,657 字节，与该轮 `01` 相同 | 10,938 字节、`CE3013E386741D192934CB301AD7031B7046F7E26492F1A0E0006432DAACBDB8` |
| `09-restarted-right-click-pasted.png` | 23,230 字节、`F46C6FEEA61CA4B9338700BDEDCD24A7AD29E04B4744FDA9A84213667F9673A2` | 23,430 字节、`32CA890155B2448E0A8C648F52CEF3AC45AC65C1768EC75A8B805D71C8793E48` |

run1 的 `01/02/06/08` 同字节；run2 的 `01/02/06` 同字节，但重启后 `08` 与启动初始图不同，因此不声称跨轮或每张图逐字节相同。原始归档与三处关键画面：[run1 十项设置关闭](evidence/right-click-paste/run1/03-settings-ten-rows-right-paste-off.png)、[开启已保存](evidence/right-click-paste/run1/05-settings-right-paste-on-saved.png)、[第一次右键报告](evidence/right-click-paste/run2/07-first-right-click-pasted.png)、[重启后右键报告](evidence/right-click-paste/run1/09-restarted-right-click-pasted.png)。

实现与边界：`TerminalSettings` 经 serde 默认值新增 `right_click_paste=false`，旧配置缺字段加载保持关闭且不改写其它值；设置核心新测验证旧配置兼容、开启后 JSON 原子保存及重载，桌面新测验证默认关闭、开启仅 `Right` 返回真而 `Left/Middle/Back/Forward/Other(7)` 一律不触发；既有面板调整与渲染测试更新为十项。运行时只对保存后的活动设置作按钮判定：在终端网格、PTY 未退出且非查找/设置/选择器模态时，仅该右键不被应用送往终端鼠标上报且开关已开，就清掉本地按下的鼠标状态并调用与 `Ctrl+V` 相同的读取文本剪贴板、CRLF/LF→CR、去 ESC 并加括号包装的路径。鼠标上报启用时普通右键仍归应用；按住 `Shift` 旁路时或未启用上报时属于本地路径。核心右键粘贴仅右按钮的检查是事件入口前的纯函数测试，本轮没有单独的应用事件状态机单测。真实 GUI 证据只覆盖隔离配置、原始括号探针、单标签、默认 `100%` DPI、一个含中文/非 ASCII 符号的 60 字节样例，以及默认关闭忽略、保存开启、首次和重启各一次右键；未在实机逐项验证鼠标上报开启/Shift 旁路、备用屏、模态与标签区域、其它鼠标按钮、空或不可读剪贴板、超长粘贴、关闭后再禁用或不同 shell。它不提供右键菜单、非文本剪贴板、选词或完整的用户终端粘贴矩阵，也不将 M0 标为完成。

### 2.25 发布版 GUI：键盘字号缩放、保存失败回滚与重启读回

脚本：[smoke-font-zoom.ps1](../scripts/smoke-font-zoom.ps1)。使用同一最终 release（桌面 SHA-256 `4B45F541E4B9975322C3D927A146108849299ADA4E5AF441913F9D414156D2D4`，9,022,976 字节）及原始 `keys` 探针（`A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`）。每轮准备隔离配置和一个只写原始按键报告的受控 ConPTY 探针，再用真实 `SendInput` 操作窗口。首轮配置先设为只读；恢复可写后执行缩放；两次真实窗口分别退出。检查全部退出码、探针回收、意外诊断及截图；`Ctrl+=/-/0` 为本地窗口动作，不向子进程发送。

| 阶段 | 真实动作与磁盘/布局观察 |
| --- | --- |
| 启动 | 默认字体族 `Cascadia Mono`（系统回退），字号 `15 pt`，GPU 布局 `13.469 × 20.000` 逻辑像素，运行时字体清单 13 项；初始配置只读。 |
| 保存失败 | `Ctrl+=` 请求 `16 pt`，`[rustshell:event] font zoom` 记录 `saved=false`、最终仍 `15.00 pt`，单元仍 `13.469 × 20.000`；失败前后配置 SHA-256 相同，画面与默认客户区一致，探针仍存活。 |
| 连续增量 | 恢复可写后，两次真实 `Ctrl+=` 逐项保存并重建：`16 pt → 14.367 × 21.000`，`17 pt → 15.265 × 23.000`；每次客户区像素文字外接框比默认增大。 |
| 减档、Shift 别名、重置 | `Ctrl+-` 回到 `16 pt`（公共日志见 `14.367 × 21.000`）；`Ctrl+Shift+=` 增至 `17 pt`；`Ctrl+0` 重置至默认 `15 pt` 和 `13.469 × 20.000`。对应客户区分别与前面同字号画面像素一致。 |
| 最终保存与探针退出 | 再以 `Ctrl+=` 增至并保存 `18 pt`，单元 `16.163 × 24.000`、外接框继续增大；真实 `Ctrl+F12` 后探针正常结束，报告 `KEYS_OK bytes=7 elapsed_ms=… hex=1b5b32343b357e`，只有结束标记，没有缩放键字节。 |
| 新进程与设置互操作 | 第二桌面进程从磁盘启动即报告 `18.00 pt`、`16.163 × 24.000`、零条 `font zoom` 事件；真实 `Ctrl+,` 只打开十项设置，显示字号 `18 pt`，未触发缩放。 |

两轮均 `status=ok`、**34/34** 项为真、窗口 DPI 实测 `96`、无 `unexpected_stderr`、stdout 均为空；四个进程均正常退出（桌面及探针退出码 0），`forced_close=false`、所有受控子进程已回收。run1/run2 起点为 `2026-12-19T11:07:48.4289658+08:00` / `2026-12-19T11:08:08.8449075+08:00`；探针报告 `elapsed_ms` 分别 `9294.002` / `8124.680`。两轮各归档 20 文件，包含十张 PNG、最终/初始配置、四个桌面 stdout/stderr、探针原始读取报告、就绪标记与结果。结果 SHA-256：[run1](evidence/font-zoom/run1/result.json) `3E6FE3CCF8AA16A8E08DC35E8372FFA651AB97675CAD84D1616CBD40FEED743F`，[run2](evidence/font-zoom/run2/result.json) `429A141A27D0B2CA4FC5FDF27926D1849F6F47D5806B019879B83249151B97A1`。

图像核对：[默认 15 pt](evidence/font-zoom/run1/01-startup-default-15.png)、[16 pt](evidence/font-zoom/run1/02-first-increase-16.png)、[17 pt](evidence/font-zoom/run1/03-second-increase-17.png)、[最终 18 pt](evidence/font-zoom/run1/07-final-increased-18.png)、[原始报告与正常退出](evidence/font-zoom/run1/08-first-raw-child-exited.png)、[重启后面板显示 18 pt](evidence/font-zoom/run2/10-restarted-settings-18pt.png)。SHA-256 相同的图像为单位/客户区像素稳定证据：run1 的 `02=04`、`03=05`，`01↔06` 与 `07↔09` 的标题栏以下相同而整图因标题栏像素不同；run2 的 `01=06`、`02=04`、`03=05`、`07=09` 全图相同。跨轮哈希不要求相同（PID 与计时文本可异），不把两个 run 的 PNG 当逐字节复制。

实现与边界：`settings_ui::zoom_font` 以 `FontZoom::{Increase,Decrease,Reset}` 调用既有字号步进/默认重置，保留其它外观字段，桌面单测核对默认、`15.5→16.5 pt` 小数步进、`6/96 pt` 边界及重置只改字号；`font_zoom_action` 区分主键盘和小键盘的物理键与 Ctrl/Shift/Alt，缺 Ctrl、带 Alt/AltGr 或其它键不匹配。应用在无 IME 预编辑且未被更高优先级窗口快捷键/查找/设置/选择器模态消费时，走与设置面板相同的 `commit_settings_change`，即先保存并重建字体、成功后才更新布局/持久化，失败回滚并保留原文档和渲染器；最终成功才发出 `[rustshell:event] font zoom` 诊断。上述小数与极值是模型单测，GUI 只验证整数字号 `15–18 pt` 的常用路径，未逐一实发全部小键盘/别名组合。真实证据为隔离单标签、普通屏、默认字体族与块光标、`100%` DPI 的短时两进程；没有单独注入 GPU 重建失败，也不声称多标签/停放恢复、备用屏、高 DPI/多显示器、长按重复、混合持续输出、极端字号或显存回收已经真机验收。

### 2.26 发布版 GUI：Windows Terminal 图形导入预览、隔离持久化、默认项切换与重启加载

脚本：`scripts/smoke-wt-import.ps1`。两轮使用相同的最终 release：桌面可执行文件 9,154,048 字节，SHA-256 `0018E912094C9C18DED7923C7E84686B34361AEB1374FC1CDFBC826635482019`；原始 `tab-label` 探针 223,232 字节，SHA-256 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`。每轮把两组配置都隔离在结果目录：RustShell 配置引用受控 `wt-sample.ps1`（启动向真实终端输出带语义色的本地样例，然后保持运行等待退出确认），Windows Terminal 配置是受控静态 JSONC fixture。它定义两个静态 profile，并由 `profiles.defaults` 设置字体 `face`/`size`、`cursorShape`、`colorScheme`，另有全局 `copyOnSelect`；同时放入 `initialCols`/`initialRows`、空 `themes`/`actions`/`keybindings`、字重、第二项图标与配色内未知 `camp` 键等未支持或需注意的字段。动态 `source` 与图形错误界面不在本轮 fixture 内。源与 RustShell 目标分属独立路径，两轮均核对源文件前后字节不变，不使用或改写用户真实 Windows Terminal 设置。真实系统 `SendInput` 驱动键盘、PrintWindow 取 PNG；`Ctrl+F12` 只作为原始探针的独立结束标记，不参与导入界面。

| 动作 | 两轮核对的实际结果 |
| --- | --- |
| 启动本地 ANSI 样例 | 单个 `WT-LOCAL SAMPLE — RustShell` 窗口，基线为默认暗色终端、真实受控 PowerShell 子进程；十项设置下可见“导入 WT 配置”入口 |
| `Ctrl+,` → `End` → `Enter` | 打开只读预览浮层而非立即写配置；来源路径及“已导入 8 · 未支持 8 · 注意 3”等报告可见，已导入与未支持/注意逐项列出原因；无候选文件写入 |
| 预览内 `PageDown`、`End`、`PageUp`、`Home` | 内容按受控十行窗口滚动至底部再回到顶/底；诊断预览滚动事件与界面/截图一致 |
| 预览内 `Esc` | 关闭浮层回到原始终端，RustShell 配置磁盘字节保持初始；`WT-LOCAL SAMPLE` 仍在 |
| 再次 `Enter` 预览，再 `Enter` 保存 | 第二次预览重新读取源；仅此 `Enter` 写入候选并显示“已保存；重启后应用外观与会话设置，Esc关闭”；源仍只读，运行中样例仍是旧暗色画面，已保存候选与重启加载的磁盘值一致 |
| 新标签选择器 | 已保存候选列出三个配置/标签：本地样例、`WT-Imported ANSI sample` 与第二个导入配置；`Ctrl+Shift+N` 选择导入样例，`Enter` 建立真实新标签，活动原始探针标题显示 `WT-IMPORTED SAMPLE — RustShell`；当前运行的新标签仍用旧运行参数渲染，不热切换 |
| 原生确认关闭并重启 | 两个 RustShell 进程及三个受控 shell 均正常回收；第二进程标题直接由导入样例的 OSC 0 设置为 `WT-IMPORTED SAMPLE — RustShell`，没有新的 WT 导入事件，终端已经使用保存的深蓝背景、暖色前景与红/绿/黄/蓝/紫/青六色块；真实 `Ctrl+,` 读回持久化的十项设置值，新会话显示默认状态“更改即时保存” |

保存候选的实测字段：默认配置切换为 `wt-61c54bbd-c2c6-5271-96e7-009a87ff44bf`；`appearance.font_family = "Consolas"`、`font_size = 16.0`、`line_height = 1.34`、`padding = 10.0`；自定义主题名 `WT Fixture Palette`，前景 `#e0d0c0`、背景 `#102030`、光标 `#ff8800`、选择 `#334455`，调色板为 `#101418,#e01020,#10a020,#dfb020,#2070e0,#b040c0,#20b0c0,#d0d8e0,#506070,#ff5566,#66ff77,#ffee66,#6699ff,#dd88ff,#66e0e8,#ffffff`；`terminal.cursor_style = "underline"`、`cursor_blink = false`、`copy_on_select = true`、`right_click_paste = false`、`scrollback = 10000`。终端列表保留本地项，并依次加入导入默认项与第二个导入项；未支持的 `actions`/键位/主题/动态 source 等不执行。字段、源前后字节、候选与最终磁盘读回均由脚本逐项解析核对，不是只凭截图推断。

两轮各自 **40/40** 项检查为真、`status = "ok"`、`passed = true`；`first_exit_code` 与 `second_exit_code` 均为 `0`，`first_unexpected_stderr` 与 `second_unexpected_stderr` 均为空数组，受控进程均已正常退出并回收，stdout 均为空，结束后无 `rustshell*` 残留。该结果模式未单独记录窗口 DPI 或强制关闭标志，不外推缩放比例或未注入的关闭失败。

| 原始记录 | run1 | run2 |
| --- | --- | --- |
| 起点（Asia/Shanghai） | `2026-12-19T11:50:28.0410880+08:00` | `2026-12-19T11:51:29.7331618+08:00` |
| 桌面进程 PID（首次启动 / 重启） | 5164 / 11496 | 18636 / 22440 |
| 受控 shell PID（本地样例 / 首次导入新标签 / 重启导入样例） | 4592 / 23060 / 9924 | 6180 / 21764 / 8704 |
| 结果文件 | [run1/result.json](evidence/wt-import/run1/result.json)，10,760 字节，SHA-256 `FEFEA3007EAC5779E43D41588FA622AC14FF1B068A83430A2BFB13EE96BC4FCB` | [run2/result.json](evidence/wt-import/run2/result.json)，10,761 字节，SHA-256 `9D9C81D2372F98E4E8A8E3827CCC16232BCA92BBEBB3DE15F4A3955952172F5C` |
| 最终 RustShell 配置 | 2,168 字节，`6D58EA069A7DBB929BF71D17E28362EFFFE734D02FFB5B8AF16FB336BAFF47EA` | 2,168 字节，`587CB75654618EBCBB98D073441F5039D55B431347CA2E7FD2EB7AA349E52EDC` |
| 初始配置 / fixture 源（前后一致） | `BD23534CCD7C69F40A56E87347A3629426E6F691BF1D24DA9C4464E9BCE21A1A` / `9E88AF06B4F3671A1BB85B4B4CB59004AB8A989ECA103F9CD11DC00D07F9F833` | `F59A82708DCFCDBACF854456C7333F12287AD718FF35C5FCF60B9CABF47B29FC` / `F6F85008656AF39CDFB38D2F29AF7CA5034DBEDC4FB766B786DEFEC52ADAFF48` |

每轮各归档 22 个文件：13 张 PNG、结果 JSON、最终 RustShell 配置、受控 shell 脚本、源 JSONC 副本、隔离目录内的 Windows Terminal fixture，以及两次启动的 stdout/stderr；归档与脚本输出目录逐文件哈希一致。两轮轨迹各有 10 条 WT 导入事件：两次预览的 `applied=8, unsupported=8, warnings=3, profiles=3, lines=11`，滚动页 `max=10` 且顶/底/取消后回到原位置的偏移逐项记录；第一次取消 `saved=false`，第二次保存 `saved=true, restart_required=true`，关闭保存预览后没有再次写盘。新标签确认事件与候选的默认 profile ID、导入标签标题及选中 PID 对应。

截图逐文件哈希（PNG 字节 SHA-256；不同轮标题栏激活/抗锯齿、PID、路径与计时文字可不同）：

| 文件 | run1 | run2 |
| --- | --- | --- |
| [01-local-dark-terminal.png](evidence/wt-import/run1/01-local-dark-terminal.png) | 17,296 B `3D29AA3D79DF4B475919ABA03A8B1DDDE732F76199469B079986000F8873ABA7` | 同左 |
| [02-settings-import-action.png](evidence/wt-import/run1/02-settings-import-action.png) | 44,302 B `03BB9CE671D6532956776E20313AA85BE5560AB243B2F7B6B5A11B3055E19F11` | 同左 |
| [03-preview-top.png](evidence/wt-import/run1/03-preview-top.png) | 77,440 B `BEDDE0A98F9CC4BF98BBAB76B46C4F143B051A5121465852A521D2DA6A236802` | 77,482 B `FD82C7DDB0F22D4AA7008F49C043D583C67DAFD81BAE4D58562703E1950CFDD6` |
| [04-preview-one-line-down.png](evidence/wt-import/run1/04-preview-one-line-down.png) | 77,182 B `50CD5B853F59F62B0716CEB64CC2C323FB5386723DAC446CE4719BFCCF3F9758` | 同左 |
| [05-preview-bottom.png](evidence/wt-import/run1/05-preview-bottom.png) | 94,320 B `D968691615FDE3152BC276760FCAAE5E9A6FDBD08577C19A91F2F4DB52D95054` | 同左 |
| [06-cancelled-back-to-terminal.png](evidence/wt-import/run1/06-cancelled-back-to-terminal.png) | 17,296 B `3D29AA3D79DF4B475919ABA03A8B1DDDE732F76199469B079986000F8873ABA7` | 同左 |
| [07-preview-page-down.png](evidence/wt-import/run1/07-preview-page-down.png) | 94,320 B `D968691615FDE3152BC276760FCAAE5E9A6FDBD08577C19A91F2F4DB52D95054` | 同左 |
| [08-preview-saved-restart-required.png](evidence/wt-import/run1/08-preview-saved-restart-required.png) | 94,194 B `349C0411563F4B5DB536E5794A0BF2CE59B91E67D2FA91F314A2E6B4DFC556C0` | 同左 |
| [09-after-save-existing-terminal-unchanged.png](evidence/wt-import/run1/09-after-save-existing-terminal-unchanged.png) | 17,163 B `2B183768761F021B29EE93CE22F214A2DB4E10AE7D9E60A67300FD1796706682` | 同左 |
| [10-picker-from-saved-candidate.png](evidence/wt-import/run1/10-picker-from-saved-candidate.png) | 37,773 B `47F50E24EB6485CCCD237D6913400001A74C34CBEBA5384D18AF48C0689D0276` | 同左 |
| [11-new-imported-tab-current-render-still-dark.png](evidence/wt-import/run1/11-new-imported-tab-current-render-still-dark.png) | 21,982 B `7D9670528FFC1A7F832D70CD42050C3E0A623E747D9AECE9C9BA600FC29593ED` | 同左 |
| [12-restarted-imported-theme-terminal.png](evidence/wt-import/run2/12-restarted-imported-theme-terminal.png) | 19,763 B `D5DF472353B3C1AE1FACC4B19CFC3411AC3C9D4611E78D1CF28C6912DE07874B` | 19,801 B `D2CEDC78FAB5A8C738171721B011CA031B92AFA55DCA4005FB8F535DDB4D5D9E` |
| [13-restarted-settings-imported-values.png](evidence/wt-import/run2/13-restarted-settings-imported-values.png) | 47,207 B `33784FAA54A8B77C015B57B670B034D88CA85EE51A103F1AA636C44BC75FEE86` | 47,243 B `AEB31317FF3ACB5C799A5B8949ED4CAAE96A5CF658A065BD57AE4D02E8C279D3` |

两轮图 01–02、04–07、09–11 分别字节相同；06 的哈希等于同轮 01，07 等于同轮 05，表现为取消/翻回后画面恢复。08 的保存成功状态与顶部/底部文字不同；12/13 的导入标题栏、动态终端计时/PID 文字可不同，不把整窗字节相同当作终端重着色的必要条件。脚本检查每轮终端主要颜色：保存后尚未重启时新底色 `#102030` 和六段新主色均为 0，旧暗色仍存在；重启终端底色 `#102030` 为 762,381 像素、暖色前景 `#e0d0c0` 为 584 像素，映射红/绿/黄/蓝/紫/青分别约 2,940–2,961 像素，旧暗色预设七色均为 0。没有逐值核对全部调色板暗色、光标/选择色、全部 256/truecolor 或像素级对比度；全窗深色标题栏/抗锯齿中的黑色不能当作终端底色。

视觉抽查正式 run1/run2 图 12/13 及同一代码的 trial 预览/选择器/终端图：浮层标题、来源与分类计数、长列表换行与底部按键提示可读，保存状态明确，重启后的深蓝终端与多色块、界面十项设置值没有明显重叠、截断到不可辨乱码或异常覆盖。其余图以存档全量哈希、脚本真实键盘事件、配置字节与颜色统计核对；不声称对每张正式 PNG 做了逐字符人工 OCR。边界：受控静态 fixture 不是本机真实 Windows Terminal 默认配置或完整 schema；GUI 只覆盖一个未单独记录 DPI 的桌面环境、单窗口、一个活动样例，不覆盖写入失败/损坏源的图形错误界面、所有导入 profile 同时启动、重复导入同 ID 的鼠标/键盘完整矩阵、二进制有效但极端长的来源、热切换、键位/动态 source/主题导入或多标签高频后台。

### 2.27 发布版 GUI：自定义调色板逐通道编辑、三次原子保存、即时重着色与重启读回

脚本：`scripts/smoke-theme-editor.ps1`（28,777 字节，SHA-256 `FFC191BC51585016393F3B106CC236990B1A279E6D61A5B01644E5A0BE0D3F91`）。最终 release 桌面可执行文件 9,169,920 字节，SHA-256 `EE5D771F7060AF9F481C7FAF2027F15307147205225D473ED2895DF2E1532B6C`；本矩阵不启动原始 VT 探针。每轮使用独立结果目录与隔离配置，启动受控真实 PowerShell 7 样例：打印两行默认前景文本、实心红绿黄蓝紫青六段 ANSI 背景色块并保持运行。真实系统 `SendInput` 驱动键盘，PrintWindow 保存整个真实窗口。脚本不读取或改写用户配置、不调用真实显示器截屏服务；测试完成后归档配置与受控样例供复核。

| 真实动作 | 两轮一致的观察 |
| --- | --- |
| `Ctrl+,` → `End` → `Enter` | 打开十二行面板，末尾新增“自定义颜色 / Enter 编辑”；进入后显示“RustShell 自定义配色”、`R 通道`、选中前景高亮及 `#f0f0fa` 等十行窗口，底部提示 `↑↓ 颜色  Tab 通道  ←→ ±16  Enter/Esc 返回`。初始配置此时仍无 `appearance` 落盘字段，打开及只移动选择不写盘 |
| 前景 R `→` | `#f0f0fa` 的 R `0xF0` 加 16 钳制为 `0xFF`，前景成为 `#fff0fa`。一次原子配置保存、`theme applied name=rustshell-dark background=#000000 foreground=#fff0fa cursor=#f0f0fa active=1 parked=0`、`theme editor adjust index=0 label="前景" channel=R direction=1 requested=#fff0fa color=#fff0fa saved=true`；其它字段保持 |
| `↓` 五次 → `Tab` → `←` | 依次选中背景、光标、选区、ANSI 0、ANSI 1；`Tab` 把 R 切到 G，保留选中颜色 `#e06c75`。左移把 G `0x6C` 减 16 到 `0x5C`，仅 ANSI 1 变 `#e05c75`；原子保存、第二条 `theme applied`、`adjust index=5 label="ANSI 1" channel=G direction=-1 requested=#e05c75 color=#e05c75 saved=true`。前景 `#fff0fa`、背景 `#000000`、ANSI 0 `#17171b`、ANSI 2 `#98c379` 和 ANSI 15 `#ffffff` 不变 |
| `↓` → `Tab` → `Tab` → `→` | 到 ANSI 2 时仍为 G；两次 `Tab` 经 B 回到 R。右移把 R `0x98` 加 16 到 `0xA8`，仅 ANSI 2 从 `#98c379` 改 `#a8c379`；第三条 `theme applied`、`adjust index=6 label="ANSI 2" channel=R direction=1 requested=#a8c379 color=#a8c379 saved=true`。全量配置核对其它角色与光标/选区未改 |
| `Enter` → `Esc` | `Enter` 只返回仍打开的设置面板，显示“配色：自定义”，右上“已保存”；再 `Esc` 关闭设置回到实时终端，受控 shell 与 GUI 仍运行 |
| 正常关闭并重启 | 第一桌面和应用子进程退出并回收；第二进程从同一写入后的配置启动，未输入前零条 `theme applied`，真实终端像素与编辑后相同；真实打开编辑器显示保存的前景 `#fff0fa`，`↓` 五次后显示 ANSI 1 `#e05c75`。离开两层浮层并关闭，第二进程与子进程退出回收；重启读操作不改写配置字节 |

两轮各 **32/32** 项检查为真、`status=ok`、`passed=true`、两个桌面进程退出码均 `0`，各桌面唯一受控 `pwsh` 子进程退出后已回收。每轮 `first_unexpected_stderr`、`second_unexpected_stderr` 均为空数组；stdout 文件均 0 字节（SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`）。结果模式没有单独记录窗口 DPI 或强制关闭标志；脚本只通过 `WM_CLOSE` 与原生确认关闭受控窗口。结束后没有 `rustshell*` 残留。

| 原始记录 | run1 | run2 |
| --- | --- | --- |
| 起点（Asia/Shanghai） | `2026-12-19T12:20:14.7642020+08:00` | `2026-12-19T12:21:05.7805163+08:00` |
| 结束 | `12:20:59.2090636+08:00` | `12:21:50.1821973+08:00` |
| PID（第一 RustShell / 其样例；重启 RustShell / 其样例） | 15600 / 14360；14944 / 14756 | 13916 / 20204；17820 / 7652 |
| [result.json](evidence/theme-editor/run1/result.json) | 5,757 B，SHA-256 `4BA3FE0D0D6CA4A9835048EEE2150FC37E8FE88A95BC963FC2A4E112BC6857FD` | 5,756 B，SHA-256 `A34604DC871CF6948CB6C4A776342F5FBAF9A2012401DAF780800AFC4628ED41` |
| 最终 `settings.json` | 1,336 B，`8D8BD635870B240C3D752C203F0C091DD095AD26B884A70779F0BBD185A5207D` | 1,336 B，`AED760BE6E12467960E28B9430108EAE5CBC9CF6E3A665E46458D9EF0CF29770` |
| 第一桌面 stderr | 4,745 B，`A36330BDFD69496C553A241E6FFB18FEBB1F6F121C1446F7C51FB0C30209EDC7` | 同左 |
| 重启桌面 stderr | 2,938 B，`D3C0EDD081935B745CC1CBC63E42D51F6DD9B18C119EB13307FE67B4CA019257` | 同左 |

每轮 19 个归档文件：12 张 PNG、结果、最终配置、受控样例、两个 stdout、两个 stderr；归档与脚本原始输出逐文件哈希一致。第一进程各记录了 1 条 settings open（rows=12）、1 条 editor open（colors=20、visible=10）、9 条 editor select、3 条 adjust 与 3 条 theme applied、1 条 editor close；第二进程的导入不重放：无 `theme applied`，6 条编辑器事件只来自打开、五次下移及一次颜色选择。最终配置的 `appearance.theme`：内部 `name` 仍为 `rustshell-dark`，`foreground="#fff0fa"`、`background="#000000"`、`cursor="#f0f0fa"`、`selection="#34343c"`，调色板仅 ANSI 1 `palette[1]` 从 `#e06c75` 改 `#e05c75`、ANSI 2 `palette[2]` 从 `#98c379` 改 `#a8c379`；其余 14 项保持暗色预设原值。因为完整颜色/名称与暗色预设不再相等，设置界面识别为“自定义”。

真实窗口 PNG（每轮整窗 `1136 × 739`，字节数与 SHA-256；两轮使用不同隔离目录和独立进程，路径、计时或其他环境差异未逐像素归因，不声称全部 PNG 跨轮同字节）：

| PNG | run1 | run2 |
| --- | --- | --- |
| 01-dark-terminal | 18,983 B `15370B575876B3D9EC24646A8AC84259DB762A8529EDB103C2144C6828105108` | 19,719 B `4BB2CFACB048BE747AEB5A37342340687E6743B650A8AE58F647D1D56A4FAFE1` |
| 02-settings-with-custom-color-row | 48,716 B `649219027643E86B93AA254BEB27A532E9E315697A179BC27351720F141574D6` | 49,414 B `57C9B073B5BFF3BF535D199D1BEFDFE4C8302D632CC016D58663E292B9492746` |
| 03-settings-custom-color-row-selected | 48,600 B `19E4C78BCC120E65DECEA405E442AD2DB1428C3C6CD8B77BC8CA998C7D948744` | 49,297 B `8C8C94BAB6915712505B3AEE366031034D637B88A76FFBC764B3DD05CC7D2BAB` |
| 04-editor-foreground-red | 44,514 B `58374F2A60CF979980C9CFAD2D71F4697668F5D08DAE9818E40CE622B451EE36` | 45,238 B `6D23D630492CF97C13CCACB7E85C8E351DCDBBCD9082E7DCF2CB70839DCDA856` |
| 05-editor-foreground-adjusted | 44,727 B `3FC8AD31D3451836BBEBD517C4FB4A0901FEEEE38261440BC81E1FF34CCF79E7` | 45,449 B `32B62D48FC2E09430489D3091EB79A432264F4F3BA5B99BF65F36D52485FB794` |
| 06-editor-ansi-one-green-adjusted | 44,841 B `C0658F19F3B67888DA7061E3BE8F6B7AB17415635CC1DFDE4B7D00A2B9C2EF5D` | 45,568 B `8C1BDAA8AA0EF2B157DDF5CD3355D74CEADEC532B8624E76A8D20891C207F3FE` |
| 07-editor-ansi-two-red-adjusted | 44,847 B `3220853109868EBA4AFAC5532E77EE3EC9FB1D7875E326D5624A47A8414E519A` | 45,568 B `7964EDDCC5F086DF774DBB0C88870DE2FF8AE4336783AD588E1CBB10AA236605` |
| 08-settings-now-custom | 48,190 B `86CBCA43BEC14144A0AC6B6A4554915FE9BC0AD0EF96FA5C44561247F946EE2B` | 48,889 B `F806FFC543324912215B2BECE9350034E574823CE50106819BD035875C2C6CC9` |
| 09-terminal-after-custom-edits | 19,082 B `0C062716A7D60D6136EA44A5D5263725572CE7DD20FF21B06FE3E948DE46426F` | 19,814 B `0113B06D5B42980736190C266C6171F66A737F8537003353A29E2C609972A078` |
| 10-restarted-custom-terminal | 19,122 B `76FFA7541F75EF8DC2A8ADA3D1DB0A78B756F6F2BA8754C4DD4AB8DDA52A4778` | 19,082 B `0C062716A7D60D6136EA44A5D5263725572CE7DD20FF21B06FE3E948DE46426F` |
| 11-restarted-editor-saved-foreground | 44,673 B `5F50B7E17C2252EC4ED6D7025A11BE8A702AF23832333F0F87F3EF6A844BF30D` | 44,634 B `76B6923AD7010F038B42CE48176B1CAF21BE738D00170E69EA7D0FD600E43E90` |
| 12-restarted-editor-saved-ansi-one | 44,814 B `FE9B6E9AC5177498BB249D48209B770667DEEDCEF754EC6E1BB65F460F7B2DD4` | 44,774 B `2BDF29F592F9455DEDFEC992AEB62A15FCA07BD72DDCD1FE3B39479C766868DC` |

每轮实际 RGB 像素计数（含标题栏/抗锯齿，不以纯前景色代表全部文字）：

| 颜色 | 初始暗色 | 三次编辑后实时终端 | 新进程重启终端 |
| --- | ---: | ---: | ---: |
| `#000000` 背景 | 774,990 | 775,020 | 775,020 |
| `#f0f0fa` 原前景/光标色 | 539 | 260 | 260 |
| `#fff0fa` 编辑后的前景 | 0 | 279 | 279 |
| `#e06c75` 原 ANSI 1 | 4,320 | 0 | 0 |
| `#e05c75` 编辑后的 ANSI 1 | 0 | 4,320 | 4,320 |
| `#98c379` 原 ANSI 2 | 4,320 | 0 | 0 |
| `#a8c379` 编辑后的 ANSI 2 | 0 | 4,320 | 4,320 |

两轮各阶段计数逐值相同。`#f0f0fa` 编辑后仍计 260 像素，与未修改的光标色一致；本轮未单独隔离其光标贡献，因此核对该颜色下降而不是归零。新前景 `#fff0fa` 在旧画面为 0、保存后出现 279 像素。两个被修改的 ANSI 角色是样例 SGR 41/42 的背景；旧色计数归零、新色计数出现，配合活动终端的重着色事件、原样例仍运行与截图，核对现有样例按新主题显示，未作逐像素位置映射，也未重建 shell 或新建标签。视觉抽查 trial 与正式归档中逐字节相同的关键图：07 显示 R 通道/选中 ANSI 2/新 `#a8c379` 且可见前景 `#fff0fa`、ANSI 1 `#e05c75`；08 显示“配色：自定义”、右上“已保存”及选中“自定义颜色”；10–12 显示重启后真实多色终端及另开编辑器读到 `#fff0fa`、`#e05c75`，无明显重叠或乱码。其余正式图以全量哈希、像素统计、真实输入 trace 和配置字段核对，不声称逐张人工 OCR。OCR 对颜色块的色名/个别非关键字段排序不可靠，颜色结论取真实 RGB 计数与配置字节；没有对照片或人眼显示做色彩测量。

边界：本增量只验证默认暗色起点的单标签真实样例上一次前景与两个 ANSI 色修改，覆盖 `→` 加、`←` 减、`Tab` 向前、`↓` 选择及重启读回；反向 `Shift+Tab`/`↑`/`Home`/`End` 全角色与通道循环、步进钳制、缩写与非法值由桌面单测核对。其它 17 个角色的实际显示、自定义光标/选区色、256/truecolor 全组合、别的预设/导入主题起点、保存失败/只读配置回滚（复用资产事务的代码路径，本轮未做真实 GUI 失败注入）、多标签/parked 真机同步、高 DPI、长按重复、拾色器、主题文件导入导出或长时压力仍待专项验收。不把该增量当作完整 FR-12 或 M0 完成。

### 2.28 发布版 GUI：自定义颜色十六进制直接录入、规范化与无变化提交、非法草稿取消和重启读回

脚本：`scripts/smoke-theme-hex.ps1`（39,397 字节，SHA-256 `4A813D4D50A04FFF3DF31D06C2D3C137BED0420CDFA89D6D6A9F739914C5E6C6`）。最终 release 桌面 9,179,136 字节，SHA-256 `ADFB856DC4189C4A426CEC5AF1433BD3A718965D3645C29949BB32D1D31929F3`；正式两轮在该文件的逐字节相同隔离副本上执行，原始 release 文件保留。本矩阵不启动原始 VT 探针。受控真实 `pwsh` 样例 387 字节，SHA-256 `583DF6DBEC258C32234ADB933BC895E6A96C268F753F4B70DED276616BE576A2`，输出两行默认前景文本、SGR 41–46 的六段实心色块并保持运行；真实系统 `SendInput` 逐键输入数字、字母、大写及符号，PrintWindow 保存真实窗口。脚本只写自己的隔离目录，不读取或改写用户配置或真实 WT 配置。

| 真实动作（所有保存仅发生在明确列出的 Enter 后） | 两轮一致的观察 |
| --- | --- |
| `Ctrl+,` → `End` → `Enter` → `E` → 逐键 `20C0D0` | 十二行面板的“自定义颜色”进入 20 角色编辑器；浏览态 `E` 打开前景空白草稿，大写实际按键逐键形成小写数字/字母草稿，未保存且零条 `theme applied`。草稿内 `←`/`→`/`Tab` 等编辑键不提交；此处先验证完整六位串 |
| `Enter` | `20C0D0` 规范化为 `#20c0d0`，一次原子保存；`hex applied index=0 label="前景" requested=#20c0d0 color=#20c0d0 saved=true` 与一次活动终端 `theme applied … background=#000000 foreground=#20c0d0 cursor=#f0f0fa active=1 parked=0`；其它颜色及内部名 `rustshell-dark` 保持，草稿/错误清空 |
| 再 `E` → 输入等价大写 `20C0D0` → `Enter` | 提交分类为 `Unchanged`，trace `hex unchanged index=0 label="前景" requested=#20c0d0 color=#20c0d0 saved=false written=false`；配置不写、无新 `theme applied`、草稿清空 |
| `↓` 五次到 ANSI 1 → `F2` → 输入 `#12` → 非法字符 `G` | `F2` 是打开草稿的另一真实路径；一次字符拒绝保留草稿 `#12` 并记录“仅可输入 0–9、a–f 或开头的 #”，无主题改动或写入 |
| `Enter` → `Backspace` 三次 → `3A6` → `Enter` | 两位草稿提交产生位数错误“请输入 3 或 6 位十六进制色值”，保持原 ANSI 1 且无写入；清空后重新录入三位缩写，大写按小写处理；提交为规范 `#33aa66`，仅 ANSI 1 改色并原子保存，出现第二条 `theme applied` |
| `↓` 到 ANSI 2 → `E` → 输入 `abcde` → `→` → `Tab` → `f` → `Enter` | 草稿中方向键与 `Tab` 不切角色/通道、不提交；补成六位 `abcdef` 后提交保存 `#abcdef`，仅 ANSI 2 改色并出现第三条 `theme applied` |
| `↓` 到 ANSI 3 → `E` → 输入 `#ab` → `Esc` | 取消录入返回浏览态，`hex cancel index=7 label="ANSI 3" draft=None error=None`；该次取消不写盘、不产生主题应用，ANSI 3 保持 `#e5c07b`；再 `Enter`/`Esc` 返回设置并关闭浮层，受控样例仍显示新色 |
| 正常关闭并重启 | 第一桌面及样例正常退出并回收；第二进程从同一最终配置启动，无需输入即显示三处新色、零条十六进制录入或 `theme applied` 事件。真实重开编辑器逐项读取 `#20c0d0`、`#33aa66`、`#abcdef`；退出后回读最终磁盘值，重启不重写。脚本最终对等价保存、磁盘变化前后与图片/字段关系共 43 项检查全部为真 |

两轮各 **43/43** 项为真、`status=ok`、`passed=true`，第一、第二桌面退出码均 `0`；每轮两个真实桌面及其唯一受控真实样例均正常退出并回收，`first_unexpected_stderr` / `second_unexpected_stderr` 均为空数组，stdout 四个文件均 0 字节（SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`）。结果模式没有单独记录 DPI 或强制关闭标志；脚本用正常关闭路径，不将缺少专用字段表述为显式 `forced_close=false`。每轮第一进程 stderr 10,165 字节，SHA-256 `6FCC2BD7777A95FCEBE6C96EF086FAB1E12B0EC6EF5FECE0003067BD5AF2D1D6`；第二进程 3,105 字节，SHA-256 `8F5619F48A374541A9EAD517E2BC1EB2B067C4E54B54D5878DF21B5A2599F7C8`。第一进程各有 161 行诊断，其中十六进制事件 open 5、draft 30、非法字符 reject 1、提交 rejected 1、applied 3、unchanged 1、cancel 1，`theme applied` 3、`theme editor adjust` 0；第二进程没有录入/应用主题事件。运行结束没有 `rustshell*` 残留。

| 原始记录 | run1 | run2 |
| --- | --- | --- |
| 起点（Asia/Shanghai） | `2026-12-19T12:43:23.7213723+08:00` | `2026-12-19T12:44:40.9673069+08:00` |
| 结束 | `12:44:32.4405290+08:00` | `12:45:49.8575496+08:00` |
| PID（第一 RustShell / 其样例；重启 RustShell / 其样例） | 12944 / 7836；21016 / 22280 | 19980 / 18648；18728 / 17528 |
| 初始隔离配置 SHA-256 | `D89600B07868ADEF930EC9B2406423EF8C517664654C2F65A188E685FD717753` | `2E042BB09CF3D677FE45D1BD507BA386302099D0B0A811E4F7C5E289D574E770` |
| [result.json](evidence/theme-hex/run1/result.json) / [run2](evidence/theme-hex/run2/result.json) | 8,888 B，SHA-256 `782CA64DD7D2B59F243C125345D027D05CADA989B4516ADBA7EF163DB186916F` | 8,889 B，SHA-256 `5DA7E09A42DBC39C27F14EEE67B8905A1E5B2E8A27478290F496BD35B7BF17AA` |
| 最终 `settings.json` | 1,330 B，`27ACC727EF8F280AC009E96D4725AB1F6666F03F3F3C5B52CEDD0AC074E4A404` | 1,330 B，`3EBACE5E75868150C84406A7E610B2E9BBE6054ADBEF69181F11CBFDD36FBA2C` |

每轮 30 个归档文件：23 张 PNG、结果、最终配置、真实样例、两个 stdout、两个 stderr；与脚本原始结果逐文件哈希一致。最终配置中 `appearance.theme.name` 保持 `rustshell-dark`，前景 `#20c0d0`、ANSI 1（`palette[1]`）`#33aa66`、ANSI 2（`palette[2]`）`#abcdef`；背景 `#000000`、光标 `#f0f0fa`、选区与其它 14 个调色板席位保持。完整逐图字节数/SHA-256 存在各轮结果，本表只列独立原始记录，关键可复核图像为[大写六位草稿](evidence/theme-hex/run1/06-hex-six-digit-draft.png)、[ANSI 1 非法字符错误](evidence/theme-hex/run1/10-hex-rejected-character-error.png)、[缩写草稿](evidence/theme-hex/run1/12-hex-shorthand-draft.png)、[草稿中方向键不改选择](evidence/theme-hex/run1/14-draft-navigation-blocked.png)、[取消待录入草稿](evidence/theme-hex/run1/16-cancel-pending-draft.png)、[录完三值的实时终端](evidence/theme-hex/run1/19-terminal-after-typed-color-edits.png)、[重启终端](evidence/theme-hex/run1/20-restarted-typed-colors-terminal.png)及[重启编辑器读回 ANSI 1](evidence/theme-hex/run1/22-restarted-editor-typed-ansi-one.png)。

每轮实际精确 RGB 像素计数（含标题、文字抗锯齿；不把单一 RGB 计数当作整屏全部可见文字）：

| 颜色 | 初始暗色 | 三次文本录入保存后的实时终端 | 新进程重启终端 |
| --- | ---: | ---: | ---: |
| `#000000` 背景 | 774,941 | 774,941 | 774,941 |
| `#f0f0fa` 原前景与未改光标色 | 540 | 260 | 260 |
| `#20c0d0` 新前景 | 0 | 280 | 280 |
| `#e06c75` 原 ANSI 1 | 4,320 | 0 | 0 |
| `#33aa66` 新 ANSI 1 | 0 | 4,320 | 4,320 |
| `#98c379` 原 ANSI 2 | 4,320 | 0 | 0 |
| `#abcdef` 新 ANSI 2 | 0 | 4,320 | 4,320 |
| `#e5c07b` 未改 ANSI 3 | 4,300 | 4,300 | 4,300 |

两轮以上计数逐值相同；保存在前景 `#20c0d0` 后未再次改前景，编辑后与重启的旧 `#f0f0fa` 为未改光标角色，不能声称旧前景像素全部归零。旧/新 ANSI 1、ANSI 2 的实心块计数互换，旧前景降低且新前景出现，配合恰在三次有效保存时的 `theme applied` 与实际 shell 保持运行，核对实时重着色和重启持久化；没有做逐像素位置映射。run1 的 `19-terminal-after-typed-color-edits.png` 与 `20-restarted-typed-colors-terminal.png` 逐字节相同（SHA-256 `F3D52FE13286C4C12693CF4831B3C0E815FF68CC288A0C9AB8BA3840807D80C6`）；run2 两张 PNG 哈希不同，但精确计数、事件和配置一致，不声称两轮全部图片跨轮同字节。视觉抽查 trial 及归档关键布局（同最终可执行文件、非 46 张逐张人工目视）：输入态标题右侧显示通道与草稿，06 为 `输入 #20c0d0_` 及底部输入帮助，10/11 反馈非法字符/位数红字可读，12 显示缩写草稿，14 仍选中 ANSI 2 而非被 Right/Tab 切走，16 显示 `#ab` 草稿，重启编辑器读出三个已保存色值不重叠。OCR 对色块颜色/排列细节不作判据，颜色结论取真实 RGB 计数和配置；没有照片或测量显示设备。

边界：实机只验证隔离单窗口/单标签、默认暗色起点的前景及两个 ANSI 角色，输入的是脚本逐键 ASCII（数字、大小写 A–F 的部分代表键、`#`、非法大写 `G`）；未逐个真机覆盖其余数字/字母、全部 20 角色或通道组合、截断别的预设/导入主题、整串粘贴/鼠标拾取/输入法、修饰键和弦、长按重复、小数或非 ASCII、更大草稿、高 DPI、多标签或停放真机同步。真实 GUI 已核对非法字符与位数错误不写盘、等价提交不写盘、Esc 只取消草稿；未在 GUI 注入磁盘只读/写入失败或 GPU 重建失败，事务回滚与设置合法性来自共用提交路径和单测，不把本轮当作故障注入证据。应用层键盘路由由真实 GUI 覆盖，没有单独完整 App 状态机单元测试；不把该增量当作完整 FR-12 或 M0 验收完成。

### 2.29 发布版 GUI：按角色还原编辑器入口快照、保留其它修改、草稿 `R` 字符拒绝与重启只读复核

最终 release 桌面 `target\release\rustshell-desktop.exe` 为 **9,182,208 字节**，SHA-256 `BA73AED5B47FF257D650372583AB2ADB39D31143170DF0B906496E0AF2DD7551`；原始探针 `target\release\rustshell-pty-probe.exe` 为 223,232 字节，SHA-256 `A82BAA45B8620012B447889307BD3CB651ED4C461171B9B9692CA0CD69C7092A`（本轮未重编译探针）。`scripts\smoke-theme-reset.ps1`（39,439 字节，SHA-256 `32AB6BA280EF45D709D3D844D5E562BF0A7F59352C217290FEDDE4DD5E99EBBC`）以隔离的 RustShell 配置、真实系统键盘、受控真实 PowerShell 多色样例、整窗 PNG、应用诊断、磁盘快照和两进程短时运行验证。它直接针对最终 release 启动，不替换原位同名进程；两轮由脚本创建的真实桌面和样例子进程均正常退出并回收。

每轮新建隔离配置后首次正常保存形成暗色入口（最小输入配置与规范化写回不要求初始字节相同）。真实 `Ctrl+,` 打开十二行设置、选中第十二行进入已有 20 角色/十可见行编辑器，此时捕获入口颜色快照。两轮均记录以下轨迹：

1. **角色加值、还原、重复无操作**：浏览态按 `→` 在前景 R 通道加 16，`#f0f0fa → #fff0fa`，原子保存并重着色，活动会话 `theme applied` 计数 1；按浏览态 `R` 得 `reset index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=true` 和新的 `theme applied`，前景回到入口值。再按 `R` 得 `unchanged index=0 label="前景" requested=#f0f0fa color=#f0f0fa saved=false written=false`，不写盘、不重着色。
2. **两个其它角色分别修改、只还原当前角色**：导航到 ANSI 1，`Tab` 切 G，`←` 把 `#e06c75` 减到 `#e05c75` 并保存；导航到 ANSI 2，`F2` 开空十六进制草稿，逐键输入 `123456`，`Enter` 规范化为 `#123456` 保存并重着色。随后在 ANSI 1 的 G 通道按 `R`，只把绿值恢复为 `#e06c75`，磁盘快照中 ANSI 2 仍为 `#123456`；再在 ANSI 2 的 G 通道按 `R`，绿值恢复 `#98c379`。最终规范化配置文件为 1,334 字节，全部角色回到入口快照值，重新识别内置暗色预设。两轮各 6 次有效主题变更（前景加值、前景还原、ANSI 1 通道减、ANSI 2 直接录入、ANSI 1 还原、ANSI 2 还原）对应 6 条现有终端 `theme applied`；后台 parked 会话重着色、未捕获/畸形基线拒绝与回滚由共用原子提交路径和模型单测核对，真机采样是单标签。
3. **草稿内 `R` 不触达还原**：选 ANSI 3 的 G 通道按 `E` 打开十六进制草稿，输入 `12` 后真实按 `R`：日志为 `theme editor hex reject index=7 label="ANSI 3" draft=Some("12") error=Some("仅可输入 0–9、a–f 或开头的 #")`，界面红字提示并保留原先草稿，未修改角色、未保存。`Esc` 输出取消事件回到浏览态，随后再按 `R` 得 `unchanged index=7 label="ANSI 3" requested=#e5c07b color=#e5c07b saved=false written=false`，说明取消的输入没有成为还原指令。
4. **关闭、正常退出与重启只读**：`Esc` 关编辑器与设置，正常退出第一个应用。第二个应用读取最终持久化值，无需输入即显示原暗色前景与六色块；该进程没有任何新的十六进制提交、通道修改或 `theme applied`。真实再次进入编辑器，选中 ANSI 1 的 G 通道按 `R`，记录 `unchanged index=5 label="ANSI 1" requested=#e06c75 color=#e06c75 saved=false written=false`，配置哈希仍保持最终值；随后正常退出。

两轮结果均为 `status=ok`、`passed=true`、**37/37** 项检查为真，字段为 `timestamp, method, executable, executable_sha256, isolated_config, screenshots, checks, pixel_counts, first_exit_code, second_exit_code, first_unexpected_stderr, second_unexpected_stderr, initial_config_sha256, sample_pids_first, baseline_after_foreground_reset_sha256, foreground_reset_noop_config_sha256, after_two_role_edits_sha256, after_ansi1_reset_sha256, all_roles_restored_config_sha256, applied_theme_traces_first, final_config_sha256, sample_pids_second, status, completed_at, passed, screenshot_hashes`。结果没有单独的 DPI 或强制关闭字段，不据此声称特定缩放比例或强制关闭路径。两份桌面 stdout 与两份样例 stdout 均 0 字节（SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`），两次桌面退出码均 `0`，`first_unexpected_stderr` 与 `second_unexpected_stderr` 均为空字符串。样本进程组两轮分别记录 `[22636, 14764]` / `[12384, 22000]` 与 `[7880, 10220]` / `[21596, 12060]`；它们来自各自隔离运行，不是长期驻留服务。

| 逐轮核验项 | run1 | run2 |
| --- | --- | --- |
| 起点（Asia/Shanghai） | `2026-12-19T13:03:17.8348506+08:00` | `2026-12-19T13:04:15.6471769+08:00` |
| 完成 | `2026-12-19T13:04:15.4590454+08:00` | `2026-12-19T13:05:12.6781134+08:00` |
| `result.json` 字节 / SHA-256 | 9,519 / `9A3FD480C327F1DADDBCB2D4E20CF05829524D4F73C56B21A495A4F3099A6E38` | 9,518 / `2DDADE54B8C707ACCC0E1A2B88EE90313EA7BB539137C1D7010362B0F4D123D2` |
| 隔离初始配置 SHA-256 | `71F3D95309AF9033B37338E942424313896709E7451D0C4A3E2FE570851EA47C` | `4737D6C2B8A3DC181EF59FB11975C133E1B134A059D050D048B07ACC3C04D56E` |
| 前景首次还原后、重复无操作时、全部还原后与最终配置 SHA-256（同一轮相同） | `9BFABB40763ABDF4AA74B1D3B627B2B5413A6D91371E07483850D4753A3D7A82` | `911D99AE8B646324DD407341F7951CE275241DB033B24190ED9EF9F155D64760` |
| 前景已还原、ANSI 1/2 仍自定义时 SHA-256 | `16801E457DD10504900B6E2D6587A2DC45F553B11BF9681A07AB08A30387A3AD` | `3D22FFE94234410651FDB8BDF0CAEB845132DBE81C15B48835E6A8196419BDFB` |
| 再还原 ANSI 1、仅 ANSI 2 仍为 `#123456` 时 SHA-256 | `3A396E0D93D0BA326184F7FC8982DB53EE532D1AC97974ABECF7FAE2ADB474D0` | `385CD0AE0776FA2312A678CD136736D84BACD1C7D0687DFF0C10D8BE7C67ED1A` |
| 第一次 `stderr` 字节 / SHA-256 | 8,064 / `4F38CDD6D3133B9521B76DBBF4B9AD278518F559134EEE26C8EF3695984B4064` | 8,200 / `2186FBB636D1E52FF48EEEBC0D8554ACE1C6688696C0E9BE0B8C96F7FB41449F` |
| 第二次 `stderr` 字节 / SHA-256 | 3,107 / `1C6CB9D961A5AA0CA374762DC6CE36132C5952B37A4DCAEA3AA364196D5C95B1` | 同 run1 |

两轮 `pixel_counts` 三个采样时刻（基线、全部还原后的活动会话、重启后会话）逐值一致：窗口客户截图宽 1136、高 739；`#000000` 774,893 像素、`#f0f0fa` 568 像素、`#e06c75`/`#98c379`/`#61afef`/`#56b6c2` 各 4,320 像素、`#e5c07b`/`#c678dd` 各 4,300 像素，中间色 `#fff0fa`、`#e05c75`、`#123456` 在该三组采样均为 0。它核对最终画面恢复原配色；中间两次自定义有 `saved=true`、`theme applied` 和逐阶段配置哈希，没有单独记录中间新色 RGB 计数。两轮归档逐字节一致的 18 张 PNG，文件名、字节数和 SHA-256（两轮相同）如下：

| 截图 | 字节 | SHA-256 |
| --- | ---: | --- |
| `01-dark-terminal-baseline.png` | 18,898 | `42CDB7483BBD2C5B9BB5ED964D00BFA9C2509882C08FB038B8137700396DEFF1` |
| `02-settings-twelve-rows.png` | 48,642 | `E2201A619BADEB9B8985F549ADD8EEBEC1148061549AF692D9B6514A4B2BDD57` |
| `03-settings-custom-colors-row-selected.png` | 48,526 | `299AC9C4FDE5CC9C86E3AA467735B017A57B362571FEA60B2651C5E394CBC765` |
| `04-editor-open-baseline-foreground.png` | 46,015 | `26058E8A36689EF982F9214A2A58F12D9C3722F7B2D89642CB48C42FB28CECC3` |
| `05-editor-foreground-adjusted.png` | 46,231 | `4557F49C8C21E004D56CB9BF74F2C30DD5B130C9AF912D22BD0C3CE61C9A1123` |
| `06-editor-foreground-reset.png` | 46,015 | 同 04 |
| `07-editor-foreground-repeat-reset-noop.png` | 46,015 | 同 04 |
| `08-editor-ansi1-green-adjusted.png` | 46,175 | `86636C95A77E8B91AE0AF92655AADC1D58DB0428DEB95FD4C6609989783D1A9D` |
| `09-editor-ansi2-hex-applied.png` | 45,891 | `9F1C2FE773E6D4820DD0006E7BAEBFE15B58A38DCBFAD35B95280790A3B28526` |
| `10-editor-ansi1-reset-keeps-ansi2.png` | 46,076 | `473BB0BF805781BA2F133D5325F6AE3C61798D5BC694688C660243F4470AD288` |
| `11-editor-ansi2-reset-all-baseline.png` | 46,319 | `66C122CC1807DA6228686DAFE516192634A70B9970B4204768F66EB7495CD410` |
| `12-editor-draft-r-key-rejected.png` | 44,321 | `A4420BEB23B01895596514631C7BB2B3CBA19B5580A30244F8946A6CE1633E76` |
| `13-editor-draft-cancelled.png` | 46,217 | `6F9F1082BC97351521A53C110087EB61E76E243D35C0EDB288794826A88B2DD9` |
| `14-settings-after-role-resets.png` | 47,734 | `F2C0BC14B220D4DE21E2C68CDC8CD6C3FA35E03A667EF2475A7D5C6F2C725F14` |
| `15-terminal-live-restored-baseline.png` | 18,898 | 同 01 |
| `16-restarted-baseline-terminal.png` | 18,898 | 同 01 |
| `17-restarted-editor-baseline-open.png` | 46,015 | 同 04 |
| `18-restarted-editor-ansi1-noop-reset.png` | 46,213 | `C6C118D87844F4AA3F447E3D9BA5D30884C087643DFF9194E04911F214DE3768` |

`04=06=07=17` 与 `01=15=16` 支持重新打开显示原选择、重复无操作与关闭后实时/重启回到入口布局；`11` 虽也全部回到入口色但选中/滚动状态不同，不把它说成与 `04` 相同字节。每轮归档 `docs\evidence\theme-reset\run1|run2` 25 个文件，和原运行目录逐文件一致；其中 18 张是上述 PNG，另有结果、设置、受控样例脚本、四次 stdout、四次 stderr，样例脚本 SHA-256 `18F06395A6252BD459CF0BDBA399996A578319664F04BBD9E31F73220C7501E7`。全量核验为自动字段/哈希/配置与像素计数，视觉抽查编辑器和终端若干关键截图（同最终可执行文件、非两轮 36 张逐张人工目视）。

范围：这是输入驱动的单窗口/单标签、默认暗色入口、短时验证，结果未单独记录 DPI；实机还原只覆盖前景和 ANSI 1、2 的 G 通道，未逐角色覆盖其余 17 项或全部通道，未真机注入磁盘只读、GPU 重建失败或多标签/parked 同步，也不把 `R` 说成整主题一次性事务、跨关闭持久撤销栈、鼠标点击、长按或历史重做。边界测试由模型单测核对保存前未捕获/畸形基线与非法索引，真实 GUI 核对三或六位规则下 `R` 在草稿中的拒绝与取消后的浏览态还原；完整应用失败注入和全面色彩兼容性仍待后续，M0 保持进行中。

| 发布构建：整主题多级撤销/重做、保存失败保留与重启清空历史 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `A1597982FD6D5F06F158034DB5AEA8C6B620275F87E8137E545FEA36CC982E48`，9,190,400 字节 | 两轮各 `40/40`、`status=ok`、`passed=true`；两 RustShell 与两受控真实 `pwsh` 样例均退出码 0 并回收，stdout 空、两进程预期外 stderr 均空。真实步进改前景/背景/ANSI 1 后计数撤 3 / 重 0；第一次撤销只回退整份上一主题（ANSI 1 红回 `#e06c75`，前景/背景保持已编辑的 `#fff0fa` / `#001000`）。只读配置上撤销显示 `拒绝访问。 (os error 5)`，主题、配置 SHA 与计数保持；恢复写权限后继续撤销、重做和重做至顶。另编新分支清除旧重做；草稿 `#12` 中 `Ctrl+Z` 被忽略，完成 `#123456` 提交后可撤销/重做。重开与重启显示撤 0 / 重 0，组合键不写盘、不重着色，最终持久化色仍生效。每轮 20 PNG、配置、样例、日志、结果共 27 文件，详见 2.30 | 已观察；真实键盘、受控多色样例、整窗精确像素与 SHA，单窗口/单标签、默认暗色规范化起点、有限分支与一次保存失败；未实机逐项 32 步/全角色/高 DPI |

### 2.30 发布版 GUI：整主题多级撤销/重做、只读保存失败保留当前主题与游标、新分支和重启清空历史

这次增量把主题插件的 `R` 入口基线保留为独立参照，并加入编辑器会话内的整主题撤销/重做。`ThemeColorEditor` 保存两份已提交 `ThemeConfig` 快照栈（撤销与重做各至多 32 项）；浏览态 `Ctrl+Z` 取撤销栈上一快照，`Ctrl+Y` 或 `Ctrl+Shift+Z` 取重做栈目标。应用通过既有的 `commit_settings_change(previous, false)` 原子保存并按新主题重着色，只有成功后移动游标：撤销/重做方向栈弹出后另一侧入栈；成功的新步进、已捕获入口的 `R` 实际还原和有效十六进制提交记录变更前的整份主题并清空重做分支；等价/空栈/只读失败不移动游标。入口基线单独保留，不随编辑、撤销或上限淘汰丢弃。历史只在打开的子编辑器存活，关闭/重开或进程重启从零开始，不增加配置字段。

验证环境为 2026-12-19 的同一 Windows 11/GT 730 机器、100% 桌面工作区的实际发布窗口（本轮结果未单列 DPI 数值）。正式构建直接运行 `target\release\rustshell-desktop.exe`，SHA-256 `A1597982FD6D5F06F158034DB5AEA8C6B620275F87E8137E545FEA36CC982E48`、9,190,400 字节；驱动脚本 `scripts\smoke-theme-history.ps1` SHA-256 `110B7E39FC67B2B93D3BDF1D14C46404703B1464969E74B831D11D1CAFA5581D`。脚本使用真实 Win32 `SendInput` 键盘/鼠标与一个由 `pwsh` 执行的受控多色样例，真实应用 ConPTY 字显示，读取整窗 `PrintWindow` PNG、隔离的 `settings.json`、事件日志与子进程退出/回收。不启动本轮未使用的原始探针；两份设置均为最小隔离起点，经应用首次规范化保存后作为后续比较基线，以下“上一步”比较的是应用提交字节，非声称初始文件已经是保存后的规范形式。

| 真实动作 | 主题/历史/落盘断言 |
| --- | --- |
| `Ctrl+,` 到最后一行“自定义颜色”按 `Enter` | 仅一个 `theme editor open` 事件：前景 `#f0f0fa`、通道 R、20 角色/可见 10、历史撤 0 / 重 0；终端仍为旧暗色 |
| 选中前景 `→`；下移选背景 `→`；再下移选 ANSI 1 并 `Tab` 到 G、`→` | 三次有效步进各自仅改所选角色/通道：前景 `#f0f0fa→#fff0fa`、背景 `#000000→#001000`、ANSI 1 `#e06c75→#e07c75`。每次 `theme applied`，有效保存后撤/重计数依次 `1/0、2/0、3/0`；另外 17 个角色值、名称、其它设置不作无关改写 |
| 第一次 `Ctrl+Z` | `saved=true written=true undo=2 redo=1`；整份主题回到步进 2 后：前景仍 `#fff0fa`、背景仍 `#001000`，ANSI 1 回 `#e06c75`；磁盘 SHA 精确等于该步之前，现有终端重新着色 |
| 配置设为只读后第二次 `Ctrl+Z` | `saved=false written=false undo=2 redo=1`，界面底部显示含 `拒绝访问。 (os error 5)` 的保存错误；全盘字节哈希与上一步完全相同、主题颜色和栈游标不变，无新增 `theme applied` |
| 恢复可写后第三次 `Ctrl+Z`、一次 `Ctrl+Y`、一次 `Ctrl+Shift+Z` | 分别 `saved=true written=true`：再撤销得到 `1/2`、背景回 `#000000`、ANSI 1 `#e06c75`；Ctrl+Y 到 `2/1` 背景 `#001000`；Ctrl+Shift+Z 到 `3/0` `#e07c75`。再次 Ctrl+Y 发出 `redo unchanged=true saved=false written=false undo=3 redo=0`，无新写盘/重着色 |
| 再撤销一步到 `2/1`，在 ANSI 1 浏览态改变通道并步进形成另一条颜色分支 | 实际改为 `#e05c75`；`history record source=adjust undo=3 redo=0`，旧重做项 `#e07c75` 被清除；随后 Ctrl+Y 为 `redo unchanged`，不再恢复旧分支；再撤销得到 `2/1` ANSI 1 `#e06c75`，Ctrl+Y 回到 `3/0` 新分支 `#e05c75` |
| ANSI 1 浏览态 `F2` 开草稿，键入 `12` 后按 `Ctrl+Z` | 草稿仍 `12`；无新增历史/应用/磁盘变化，撤/重保持 `3/0`，主题仍 `#e05c75`；历史键在草稿输入态未当作撤销 |
| 继续键入 `3456` 再 `Enter` | 合法 `#123456` 经十六进制提交保存；`history record source=hex undo=4 redo=0`，`theme applied`；随后 Ctrl+Z `saved=true undo=3 redo=1` 回到 `#e05c75`，Ctrl+Y `saved=true undo=4 redo=0` 回 `#123456` |
| `Esc` 离编辑器、正常退出、同配置重启后再开编辑器 | 最终背景 `#001000`、前景 `#fff0fa`、ANSI 1 `#123456` 落盘并在重启后实际呈现；重开与重启都显示撤 0 / 重 0。重启对两个历史键分别记录 `unchanged=true saved=false written=false undo=0 redo=0`，最终配置哈希未变且未发出主题应用事件 |

两轮正式启动与进程：run1 自 `2026-12-19T13:45:22.6316791+08:00` 到 `13:46:51.9122830+08:00`，实际 RustShell/样例 PID 首进程 `3852/22020`、重启 `22492/20164`；run2 自 `13:47:01.5686422+08:00` 到 `13:48:30.9690046+08:00`，PID `18328/4720` 与 `6996/6528`。两轮均 `passed=true`、`status=ok`、`first_exit_code=0`、`second_exit_code=0`，两个桌面 stdout 各 0 字节（SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`），`first_unexpected_stderr=[]`、`second_unexpected_stderr=[]` 且脚本确认所有受控子进程回收。结果中 `history_event_lines_first` 18 条，包含三次初始步进、首次及后续成功撤销/重做、分支、十六进制提交、只读保存失败、到顶及零栈；`record_event_lines_first=5`（三次初始步进、一次分支步进、一次十六进制提交）；`applied_theme_traces_first` 14 份主题应用快照（初始三次步进加后续有效操作），成功写盘不计只读失败与 `unchanged`。`history_event_lines_second=2` 为重启后 Ctrl+Y、Ctrl+Z 的两条 `unchanged`，第二次 stderr 无其他应用或保存事件。结果字段实际名为 `history_event_lines_first/second`、`record_event_lines_first`、`applied_theme_traces_first`；JSON 的 `timestamp`/`completed_at` 解析为本地时间对象，上列时间取自同一事件的精确 ISO 记录。

各阶段隔离设置 SHA-256 证明完整快照与失败不写入：

| 阶段 | run1 | run2 |
| --- | --- | --- |
| 初始最小配置首次规范化 | `9D555A3425DA92DC80A811286CAA909434D14BDB8539080354B08E9C0D9A74B6` | `4FAEB09FD2B39F24D731B43402DFFADB9E1A1ECD974EE81997908F985C2228C8` |
| 第 1 步前景 | `C34DDC16B7DAB24A4C268ADB0A322F0E1878C9C7A1B703F0E145CAFC469EE948` | `215B68CB40F7F90AB5C985D2826DD7AD9B5706C789B79678BDE58BAADA158B34` |
| 第 2 步背景 | `BFD59C3CF35953471CDA4FC0285480EA150B53902C4F4A5EF29CEA6AE7D98C93` | `30BDEDF5458C8FF4A00C6441219809A2D6567462BCCA1BB1F883DCAF9F7A70F5` |
| 第 3 步 ANSI 1 | `2E4CBA5A942A5075674882F161A391B5ED71A92DFB2E6907F8F2C5E00A50E6C4` | `D7D926789D05932FC7D4431B4D034E277C0F80CC160B91453C9121B75A8AF4A8` |
| 第一次撤销 | 等于第 2 步 | 等于第 2 步 |
| 只读失败撤销 | 等于第 2 步 | 等于第 2 步 |
| 继续撤销 | 等于第 1 步 | 等于第 1 步 |
| 分支步进 `#e05c75` | `D6E9C3A950315F54731A9BBA4E987A494376B816652DF93FEABC29C22C9A71D2` | `76092F5A5EE7E0F923DB69BA6D9B328710DDF3EB1EB3CA5129D4647B72F6564C` |
| 十六进制提交/最终配置 | `F8F2F17329A354B161081EBFCE243621536D9DD051116DCA9A3613384FE192EF` | `6C289D4A54466D8650EE66E8FDEB7A57A68697405078A7BE63CAED254652ED9A` |

两轮最终配置均 1,338 字节；重启没有重放历史，盘上主题值仍等于表单在运行中输入的最后主题。只读写入拒绝经应用现有保存路径报告，脚本恢复属性后继续，未改用户配置或其它进程。

截图取证为 1136 × 739 全窗口，共每轮 20 张。脚本精确扫描 RGB，覆盖层存在时同时统计其新配色，因此以下是像素交叉核对而非用全窗黑色误判终端底色：初始终端深色显示底色 `#000000` 774,893、旧前景 `#f0f0fa` 568、旧 ANSI 红 `#e06c75` 绿 `#98c379` 黄 `#e5c07b` 蓝 `#61afef` 紫 `#c678dd` 青 `#56b6c2` 分别 4,320/4,320/4,300/4,320/4,300/4,320。第一次成功撤销后及只读失败撤销后的编辑器覆盖层下，`#000000` 只有窗口边框/抗锯齿等 chrome 的 20,821；`#f0f0fa` 为 0，中间绿色调底 `#001000` 470,670，已恢复的旧 ANSI 红 `#e06c75` 4,320，被丢弃的中间红 `#e07c75`、`#e05c75` 与新色 `#123456` 都为 0；编辑后的前景 `#fff0fa` 在覆盖层可见 308。草稿 `#12` 忽略历史键未提交时，ANSI 1 显示新分支 `#e05c75` 4,320、`#e07c75` 0、`#123456` 0、旧全前景 `#f0f0fa` 0，其余未改色块计数不变。提交并退出编辑器后的实时终端及同配置重启后的终端，两轮各关键计数相同：chrome `#000000` 20,821（比基线的全窗统计小，不表示终端底色一直黑；终端底色由具体绿底精确值判断）、旧全前景 `#f0f0fa` 260（chrome/抗锯齿）、旧 ANSI 红/中间红 `#e06c75/#e07c75/#e05c75` 均 0，新 ANSI 红 `#123456` 4,320；背景 `#001000` 754,072、新前景 `#fff0fa` 308；未改绿/黄/蓝/紫/青仍 4,320/4,300/4,320/4,300/4,320；新背景/前景与旧等其它角色未误替换。最终真实终端图在 run1 实时与重启甚至全图字节相同，run2 虽关键计数相同而 PNG 字节不同；不声称跨轮或两轮全部图片字节一致。

每轮归档 20 PNG、`result.json`、`settings.json`、`theme-sample.ps1`、两进程 `desktop-stdout-1/2.txt` 与 `desktop-stderr-1/2.txt` 共 27 文件，在 `docs/evidence/theme-history/run1` 与 `run2`；均与 `target/theme-history-final-1/2` 的正式原件逐文件哈希一致。run1 `result.json` 17,853 字节，SHA-256 `A70E130E2E5B5773E847B5FD6D7A9877698F92A55EEE0DE9DF680892597BE54C`；run2 17,851 字节，SHA-256 `E69C5F2EEE92FB2D92CDF4EEB9B1F8070C37DE0091633AEBB2D76BD35C5073E9`。每轮 `settings.json`、样例脚本与 PNG 的哈希分别保存在结果 `final_config_sha256`、`screenshot_hashes` 等字段；20 张图依动作命名为 `01-dark-terminal-baseline.png` 到 `20-restarted-editor-redo-noop.png`，含 `08-editor-first-undo.png`、`09-editor-undo-save-failed.png`、`11-editor-redo-ctrl-y.png`、`12-editor-redo-ctrl-shift-z.png`、`13-editor-branch-new-edit.png`、`14-editor-draft-ignores-history-chord.png`、`15-editor-draft-hex-submitted.png`、`16-editor-reopened-fresh-zero-history.png`、`17-terminal-live-final.png`、`18-restarted-final-terminal.png`、`19-restarted-editor-fresh-zero-history.png`、`20-restarted-editor-redo-noop.png`。例如 run1 的 `09-editor-undo-save-failed.png` 为 51,205 字节、SHA-256 `EBD327197F85A56662858DB2C293E404FF5A4489ED70F134E1D42136E2268E2C`，run2 为 51,255 字节、`F59715F07262D504752795CAAA42B8A7E9345495F3D7FBB6B512ADF09AF06582`；run1 的 17/18 均 22,089 字节同 SHA-256 `18EB20BC5B8CE0A81EC7CBC4E1A7ECC8BE2880FC86AF17ED286C780BACE2455D`，run2 的 18 为 22,125 字节 `1A99ACA76263539D0A3ECA7A86AD1E2D27BB3C83175A8F7B3F76A7F23E3F2F6E`，其余精确哈希见各轮结果。

视觉抽查使用 qwen3.6-flash 的 `vision-understand` 桥接：trial 的关键图确认编辑器和错误行清楚；正式 run1 抽查 `07/09`、run2 抽查 `16/18`。07 可见标题 RustShell 自定义配色、撤 3 / 重 0、选中 ANSI 1 `#e07c75` 与底部快捷键提示；09 可见顶部仍有错误信息且选中行已恢复旧红、底部错误尾部含隔离 `theme-history-final-1\settings.json: 拒绝访问。 (os error 5)`；run2 16 显示 pwsh.exe 标题、撤 0 / 重 0 与编辑提示；run2 18 可辨样例的多色块和文字，但视觉模型把很深的绿底口头称为 black 并漏报红色块，颜色判断以精确像素统计为准。OCR 对个别字符/路径也有误读，未将识别文本当作输入/磁盘真相；未做 40 × 2 张的逐图人工全检，全部轮次有哈希、像素和结构断言，视觉为抽查，未发现明确布局重叠/乱码证据。

自动测试覆盖上述历史模型与快捷键边界；真实 GUI 两轮验证的是常用 Ctrl+Z/Ctrl+Y/CtrlShiftZ、资源保存前后与实机恢复，不代表全部语言布局、小键盘、`R` 或每个角色都已逐项真机测试。已知边界：有界每方向 32 步只在模型测试中构造长链，GUI 仅五次成功记录、一次只读失败和有限分支；历史是当前编辑器会话内存，不跨关闭或重启、不合并外部磁盘写入、不支持命名快照/持久化版本回退/整配置批量事务；只读失败保留主题和游标，用户恢复可写后需重新发起撤销/重做；多标签/停放、备用屏、GPU 重建失败、高 DPI、IME 或压力仍属未覆盖的真实组合。M0 保持进行中。

### 2.31 GPUI 发布版新前端：真实 PowerShell、模态设置弹窗与重启持久化

本节只针对 **`rustshell-gpui`**。§2.1–§2.30 的旧 `rustshell-desktop`、winit/wgpu 记录保留为 legacy 证据，不用于宣称新前端已达到同等功能或性能。

#### 产物与复现

| 项目 | 值 |
| --- | --- |
| 最终 release | `target/release/rustshell-gpui.exe`，7,609,856 字节，SHA-256 `620B46571AD5028C3B6E26EE4AE44CD92DAF556CE71616CECFEBC6463A7D8BDA`，2026-12-19T14:38:39.8775294+08:00 |
| GUI 依赖 | 官方 `gpui = "=0.2.2"`，`default-features = false`，特性 `windows-manifest`；首次解析更新锁文件，最终离线构建和测试通过 |
| 烟测脚本 | `scripts/smoke-gpui.ps1`，20,426 字节，SHA-256 `D3F7EE939BCDD9E42EEB3F24D87C719F87FF5568B31CCBCBD2193BC649ED0A9C` |
| 回收验证 | 原 release 真实 Subsystem Windows 窗口，不是测试替身；每轮两代进程及其各一个真实 `pwsh.exe` 子进程都由 Windows 消息正常关闭，退出码均 0、无期望外 stderr、stdout 两个文件均 0 字节 |
| 复现 | `.\scripts\smoke-gpui.ps1 -ResultDirectory target\gpui-final-1`；脚本只驱它自己启动的 PID、只写隔离的 `gpui-settings.json` 与输出目录，不修改日常 `%APPDATA%` 配置 |
| 测试环境 | 沿用 §1；未单独记录本轮 DPI、帧耗时、GPU 占用或 8 小时稳定性，不把窗口截图像素当同步显示扫描测量 |

脚本为隔离配置指定真实 PowerShell 7（解析到系统 `pwsh.exe`）和 `gpui-sample.ps1` fixture。样例先输出 ASCII 标题/字母数字及 ANSI 41–46 六段基础颜色，再用真实 `[Console]::ReadLine()` 等待输入。原生 `SendInput` 将小写 `gpuipass` 加 Enter 发到前台 GPUI 窗口；shell 将实际读到的字符串写入 `gpui-input-ack.txt` 并继续输出一行。脚本核对回读与确认文件，故不只是找标题或看一张静态图。鼠标代码是焦点辅助路径；本节实际验收的是键盘路由、弹窗控件逻辑与截图，不是全面鼠标交互。

#### 动作与观测

1. 启动最终 release，窗口标题为 `GPUI Fixture — RustShell GPUI`；初始普通终端截图，真实输入 `gpuipass`，确认 shell 回显/确认文件。日志给出 `size=80x24`，随后按文本度量算出 `cols=125 rows=32 cell_width=8.789 line_height=20.100`。
2. 原生键盘 `Ctrl+,` 打开设置。截图可辨居中的圆角卡片、十行设置与底部状态；背景文字和色块被半透明遮罩压暗。日志 `settings open rows=10`。
3. 初始选中字号；真实按 `Down` 到行高，按 `Right`，行高 `1.34→1.39`，保存成功时立即重新度量并显示 `已保存`：网格 `125×31`、`line_height=20.850`。`Enter` 不用于该数值行。
4. 仍指向行高时按 `Enter`，因为行高不是离散项，没有修改；随后到光标样式行按 `Enter`，从块切到细线 `beam` 并成功写盘。关弹窗后终端截图颜色恢复；`Ctrl+,` 重开设置、`Home` 回字号再 `Right`，字号 `15→16 pt` 成功。日志 `settings adjust row=0 label=字号 value=16 pt saved=true`；重新度量 `cols=117 rows=29 cell_width=9.375 line_height=22.240`。
5. 正常关闭窗口，核对 desktop 与 shell 两个进程退出并回收。重新启动同一个 release 和同一隔离配置，无需再次输入，终端按保存后的字号/行高/光标状态重绘；再次打开设置核对三行显示 `16 pt`、`1.39 ×`、`细线`，最后再正常关闭。

两轮结果文件均 `status=ok`、`passed=true`、13 项检查全真、`input_ack=gpuipass`、最终回读 `font_size_after_right=16`、`line_height_after_right=1.39`、`cursor_style_after_enter=beam`。

#### 两轮正式记录

时间取结果原始 ISO 字符串，格式 `2026-12-19T…+08:00`。

| 项 | 第一轮 | 第二轮 |
| --- | --- | --- |
| 输出目录（归档同源） | `target/gpui-final-1` → `docs/evidence/gpui/run1` | `target/gpui-final-2` → `docs/evidence/gpui/run2` |
| 开始 | 14:43:49.1424978 | 14:44:39.0891472 |
| 完成 | 14:44:39.0234170 | 14:45:28.0273052 |
| 首进程 desktop / 样例 shell PID | 18284 / 21544 | 18992 / 15132 |
| 重启 desktop / 样例 shell PID | 4836 / 22296 | 7036 / 21800 |
| `result.json` | 6,729 字节，`69F959A01187C9B18D679BF8D5D7367931E1CD49CAC841C0839E5B01AA166EBE` | 6,729 字节，`B0D359A9F8BC69B51BEB3015E8CC57E855D403350DF7323491DDE8DB2777402C` |
| 最终隔离 `settings.json` | 1,316 字节，`F1FF4DE1F0F793559A291B3A286CD00106C74489A0ACA5B818060D78BA8AE2AE` | 1,316 字节，`26DD336135BE9E3E2D2B4BF677994EEF4F25FF9765A16365A28AF3D30B898601` |
| 首代 stderr | 790 字节，`23A9BA742F877435E88B21D7A6096F5708FC69E4B4CF63668E461859DF69665F` | 790 字节，`5647F9E30D16160A3A4E81386C0D9F2CD464BA52D398EA7A17F47286F6D71AA8` |
| 重启 stderr | 337 字节，`2EDFD26359647EDF262BC0C35B59469879FF928F686C65A107BDC2D5BED2A00A` | 337 字节，`19E6F0EA16A0C03BA4923AD9FA1C5818CF6146B8A32A1C0CB2879BD6A0917349` |

每轮归档 17 个文件：9 张 PNG、`result.json`、最终 `settings.json`、一份 `gpui-sample.ps1`、`gpui-input-ack.txt`、首代/重启 stdout 与 stderr 各两份。首轮输入确认文件 8 字节 SHA-256 `91D4E99279ACC3A040D1FA8E23F3A184049D676D009E5DC757E65FCCE12A35BA`；样例 494 字节 `30DE5F71A9C986D1F543AE136E4609F0160675044E3EC66F6E356DE28EBB1FC2`。四份 stdout 均 0 字节（空 SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`），退出码字段分别 `0/0`。脚本记录的首代日志依次为启动、初始度量、`settings open rows=10`、行高 `saved=true`、行高后度量、光标 `activate row=3 … saved=true`、`settings close`、再次打开、字号 `saved=true`、字号后度量；重启日志为启动与最终度量、打开/关闭弹窗，没有旧字号的额外重建。

#### 截图哈希与真实像素

每轮整窗 PNG 为 1136×759。文件字节与 SHA-256 见结果内的 `screenshot_hashes`；其中两轮不同的图像不能仅靠关键色计数相同就宣称逐字节一致。

| 文件 | 第一轮字节 / SHA-256 | 第二轮字节 / SHA-256 |
| --- | --- | --- |
| `01-terminal-baseline.png` | 14815 / `487EC9373517FF7A16005E1A03F926A8A73214C8BFF372C8889241E2F47E5C31` | 14709 / `AD141A94BCA1730866DE35BE45E5190C7E8C49AF4FD6402E3B29B0B43F1EB28A` |
| `01b-terminal-after-typed-input.png` | 15397 / `E44D25643B97BA81CA71F258A2BF84D4FA5C5174390FB8440ECFB71193EBE778` | 15397 / `E44D25643B97BA81CA71F258A2BF84D4FA5C5174390FB8440ECFB71193EBE778` |
| `02-settings-modal-open.png` | 39765 / `D8E764C5EC96B3D265A33FAF30AC82311EFC693CE0433FEBEC37879FA0D8806F` | 39676 / `25B8882FB22DF61C2F155D72C78ECE1E49A8917E90127290355DA69422E4C4A0` |
| `03-settings-line-height-adjusted.png` | 39546 / `2564D490D314299F7205EC6E78356C58334EAF3AE9B85612E83CE1B9A2EAE701` | 39546 / `2564D490D314299F7205EC6E78356C58334EAF3AE9B85612E83CE1B9A2EAE701` |
| `04-settings-cursor-style-activated.png` | 39673 / `994EAAA8370372E89ECAD5EA42926C535FC5AEEBFF1F56F8B40032185A81F145` | 39673 / `994EAAA8370372E89ECAD5EA42926C535FC5AEEBFF1F56F8B40032185A81F145` |
| `05-terminal-live-settings-applied.png` | 15393 / `006D75B906EF9E379FAB924105E4A5492EE7D5AFC46F01CE126E6FFED5D6D83A` | 15393 / `006D75B906EF9E379FAB924105E4A5492EE7D5AFC46F01CE126E6FFED5D6D83A` |
| `06-settings-font-size-adjusted.png` | 39830 / `908E9DB4B304672477986702D7092AFF12CA0AE63F7CD006F73A32B8C2686067` | 39830 / `C6BEB49FCC190485FBDA9603C65FA40B584251C6DF257B412CB9837451572234` |
| `07-restarted-terminal.png` | 15160 / `2A9F96AB04721187197A7EE9E58AC1D1C58A22EC2752F8B20C2E46EE4610B505` | 15005 / `4C8D33351DB04B8F8622B6EC9B441B3E1FFFC44AF7DFE1ACE941D344F13F1FCC` |
| `08-restarted-settings-modal.png` | 39663 / `CBD12F78F7671A23F4B21F69867CC68E1026F2E89B4F252ECCAE719FFB4EE6AD` | 39404 / `79A7B7AB828A3DE0A9ECA7E38FF0421C9D16D91834CA63F5647668366D34C073` |

精确 RGB 计数（只列比较用关键色；未列的过渡色可能来自字形抗锯齿、阴影或光标，不把它们当成新的语义主题色）：

- `pixels_baseline`：第一轮 `#000000=770712`、`#f0f0fa=955`；第二轮 `#000000=770533`、`#f0f0fa=955`。两轮六个色块 `#e06c75/#98c379/#e5c07b/#61afef/#c678dd` 各 1400、`#56b6c2=1420`。
- `pixels_modal`：两轮 `#101720=100655`、`#141d28=187057`、`#1b2c3e=20882`、`#050913=0`；精确 `#000000` 从约 77 万降至 20,787（首轮）/20,608（次轮）。加上真实画面可见遮罩和居中卡片，说明终端不是只被同名按钮盖住；不根据固定颜色计数反推遮罩 alpha 或逐像素几何。
- `pixels_after_close`：两轮完全相同，`#000000=770328`、`#f0f0fa=1055`，六色块仍为五组 1400 与 `#56b6c2=1420`；关闭后未继续压暗。
- `pixels_restarted`：首轮 `#000000=768595`、`#f0f0fa=1130`；次轮 `#000000=768876`、`#f0f0fa=1101`；两轮六色块各 `#e06c75/#98c379/#e5c07b/#61afef/#c678dd` 1650、`#56b6c2=1650`。真进程重启后颜色和布局真实重塑，计数与初始字号不同；具体灰阶字缘差异不宣称跨轮完全像素等同。

#### 核验范围

单测执行于最终源码，`cargo fmt --all -- --check`、`cargo clippy --quiet --workspace --all-targets --offline -- -D warnings` 与 `cargo test --workspace --offline --quiet` 通过。发布构建早于上述校验且未再改产品源码；脚本自身由 PowerShell Parser 检查为 0 错误。视觉抽查使用同一最终二进制的试运行关键帧：真实终端文字/六色块、输入后回显、遮罩弹窗十行、行高 `1.39×`、字号 `16 pt`、光标 `细线`、关闭恢复以及重启读回均清晰可辨，未见重叠或乱码；颜色、写盘与事件结论以最终两轮正式归档计数/哈希/日志为准，不声称逐张 OCR 或跨轮每个 PNG 字节相同。

这个切片只验证单个 GPUI 主窗、一个真实 PowerShell 会话、字号/行高/光标三类设置的往返，以及弹窗的键盘与保存路径；不覆盖多标签、完整键位矩阵、IME、鼠标拖选/应用上报、全字体族/主题/回滚上限显式修改、只读配置失败的真机注入、其他 DPI 或高负载。后台模型测试的失败回滚不冒充真机验收。

### 2.32 发布版 GPUI：无浅色 caption、客户区窗口控制、设置快捷键与鼠标入口回归

用户报告旧一轮的 GPUI release 顶部有一条浅色系统标题栏，设置快捷键打不开、点击设置也无响应。改进保留 GPUI 原生可调整大小的边框、任务栏与窗口动画，但将标题与三个窗口动作真正收归应用：`TitlebarOptions { appears_transparent: true }` 不作为一条可见的浅色 caption；GPUI 根布局第一行就是深色 `#111821` 应用栏。设置入口和最小化、最大化/还原、关闭均用 GPUI 元素自身的鼠标处理器，三个窗口按钮不再挂 `WindowControlArea::{Minimize,Maximize,Close}`，保留空白栏的 `Drag` 区。按钮点击先停止向根传递，再调用 `Window::minimize_window`、`Window::remove_window` 或窗口辅助函数。最大化/还原经 `raw-window-handle` 读取本窗 HWND，在 `was_maximized` 上选择 `SW_MAXIMIZE` 或 `SW_RESTORE`，由 `ShowWindowAsync` 排队，避免在 GPUI 鼠标派发中同步重入窗口过程；后续 `WM_SIZE` 由 GPUI 处理并发出新布局。仅替换了按钮点击路径，不声称完整原生标题栏拖动/贴靠矩阵已覆盖。

键盘路由从依赖内容节点焦点改为 `App::intercept_keystrokes` 的应用级拦截器。窗口创建后注册根实体，拦截器把键盘事件交给 `Root::on_keystroke`，成功处理时停止继续传播；因此首次呈现前或标题栏点击后不必先点中终端才有 `Ctrl+,`。修饰键判定排除 Alt/Super，识别逗号/`<` 的键名及主键盘对应字符。设置打开后由既有模态键盘与鼠标路由处理；根点击不再因终端内容未聚焦而丢失。旧 GPUI 脚本及 `cargo test -p rustshell-gpui` 覆盖模型；本轮没有为所有输入路径增加新的纯状态机测试。

#### 证据文件与复现

| 项目 | 最终值 |
| --- | --- |
| 最终 release | `target/release/rustshell-gpui.exe`，7,672,832 字节，SHA-256 `6F6CFAD3270F78E1B8CFEB8377FBA8F20F6207F570B7ECE3AB4333A3F4AC9C54` |
| 直接依赖 | 除已锁定的官方 `gpui = "=0.2.2"` 外，新增直接使用已存在于依赖图的 `raw-window-handle = "0.6.2"` 读取 HWND；仅 Windows 路径调用异步窗口状态 API |
| 新烟测 | `scripts/smoke-gpui-chrome.ps1`，27,475 字节，SHA-256 `8E5B8182EA193D62F40D9351E19E55C4E3576E9F9567FEE4CB21449B012D4995` |
| 运行 | `.\scripts\smoke-gpui-chrome.ps1 -ResultDirectory target\gpui-chrome-final-1`，随后独立目录 `target\gpui-chrome-final-2`；脚本只驱动其自启 PID，配置使用隔离目录，不写日常 `%APPDATA%` |
| 归档 | `target/gpui-chrome-final-1|2` → [证据 run1](evidence/gpui-chrome/run1/result.json)、[证据 run2](evidence/gpui-chrome/run2/result.json)；每轮 29 文件（22 PNG、结果、配置、样例脚本、两份 stdout 与两份 stderr），共 58 文件 |

两轮外部运行均 `status=ok`、`passed=true`，顶层 `checks` 的 32 项逐项为真。每轮都另启动两个独立桌面会话（下表 r1/r2），所以总计四次真实窗口启动、四次受控 `pwsh` 子进程、四次通过鼠标关闭并正常回收；每轮两个桌面退出码均 0、`child_gone=true`、`stdout_bytes=0`、设置打开/关闭各 3 次。记录没有独立 DPI 字段；屏幕坐标和边界来自实际 Win32 查询，不据此推断其他缩放。

| 正式外轮 | 原始时间（Asia/Shanghai） | r1 桌面 / 子进程 PID | r2 桌面 / 子进程 PID | `result.json` |
| --- | --- | --- | --- | --- |
| run1 | 起点 `2026-12-19T15:38:26.9665199+08:00`，完成 `15:39:30.9435937+08:00` | 16600 / 21316 | 1336 / 18204 | 22,007 字节，SHA-256 `0711A92DFDBC5CF8BB13ACC1A62E27D4A9AAA8F173055D0196D7E9E23501ADB6` |
| run2 | 起点 `2026-12-19T15:39:47.9137536+08:00`，完成 `15:40:51.0856384+08:00` | 23236 / 18900 | 12688 / 6692 | 22,373 字节，SHA-256 `08E6B65790464748A75F37C1D428D24246D1C59D254E62B0ED2C14C3BD2FFBE0` |

四份 `gpui-stdout-*.txt` 均为空，SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`。样例脚本 494 字节，两轮 SHA-256 `30DE5F71A9C986D1F543AE136E4609F0160675044E3EC66F6E356DE28EBB1FC2`。预期启动/布局/事件跟踪在 stderr，不含程序错误；run1 两份 1,122 字节，SHA-256 `B132C842EDB34A98A7051A60F22A3190268636D23A21C4927D81356124486CD1` / `7AEEC0C4C205F1770E0829CCF66779D815F0709AF1A058E70012AFB066588CC9`；run2 1,286 / 1,121 字节，SHA-256 `C153AE5E3E0EBC4B5E82B3CD8B3448BEAD9E90A7A12A21E1A498B6AF9CF67A67` / `D276C63EC6FA41833AFC4EEA6ECA4CABD0015DFB18B60D35B8CEDD01EE773F7F`。最终设置 run1 1,331 字节 `65DB5EEE113E745FDF579643B66A618F46EDB0D4A3B176CC1D407E20C87188F2`、run2 1,326 字节 `44688783E4763CAC157E0D21D440A39592B22C6709559AB27DC6C8DF8661ED41`。

#### 每轮中的真实动作与观测

两个内部 round 使用同一最终 release 和隔离样例。以下流程在 r1、r2 各执行一遍：

1. 启动真实 PowerShell 样例，保留彩色文字与六色色块。实际窗口普通边界为 `(392,200) 1136×729`。画面同时以 `PrintWindow` 与实际屏幕副本核对；屏幕取样 `y=0` 为深灰 `#2f2f2f` 顶部细线，`y=4/20/38` 为深色 `#111821` 栏，`y=40` 为 `#223041` 分隔线，`y=41` 已是终端黑色 `#000000`。没有旧白色 caption 带。`PrintWindow` 基线包含大块 `#111821` 与 `#223041` 和终端底色/多色块；最终以屏幕取样、实际截图与控件命中的数据一起判断。
2. 未先点击终端内容，真实键盘 `Ctrl+,` 打开窗口内模态；记录 `settings open rows=10`，`Esc` 关闭。再由真实鼠标坐标点击自绘右上设置按钮，模态再次打开、收到真实键盘操作、`Esc` 关闭并继续正常进入窗口动作。run1 两次内部 round 分别在鼠标打开的弹窗把字号调为 16、17 pt，最终度量从 `8.789/20.100`（125×32）变为 `9.375/21.440`（117×30）或 `9.961/22.780`（110×28）。run2 r1 持久化字号 16 pt 并真实将字体切到 `Consolas`（保存后 125×30、单元宽 8.797、行高 21.440），r2 调为 17 pt 后 117×28、单元宽 9.347、高 22.780。因此两轮实际像素并不要求逐文件同哈希；保留这些真实设置差异而不是重置配置改写结果。
3. 鼠标点最大化：真实窗 `IsZoomed=true` 且边界 `(-8,16) 1904×1072`，客户区 `(0,24) 1888×1056`；日志 `window control=toggle-maximize action=maximize was_maximized=false native_queued=true`。GPUI 发出重排：run1 r1/r2 分别 `199×46`、`212×46`；run2 r1/r2 分别 `199×43`、`187×43`。实屏副本显示新尺寸下真正铺满并重绘，未停留在旧尺寸布局。再次按最大化后的同一标题栏坐标 (1819,45) 点击还原；该点真实 `HitTest=0`（客户区，非系统按钮）且点击后边界恢复 `(392,200) 1136×729`，日志 `action=restore was_maximized=true native_queued=true`，度量回到 `117×30`、`125×30`、`110×28`、`117×28` 各自尺寸。
4. 鼠标点最小化，实际窗 `IsIconic=true`、日志 `window control=minimize`。脚本用 `ShowWindow(SW_RESTORE)` 模拟从任务栏恢复后检查窗口再次绘制深色栏、终端内容与六色。随后鼠标点标题栏设置仍能打开模态（说明窗口状态切换后入口与路由未失效），`Esc` 关闭，最后点击右上关闭；记录 `window control=close`、应用退出码 0、样例子进程已不存在。未观察到强制杀进程；恢复最小化调用 Win32 恢复而非应用按钮，不声称测试了任务栏真实点击。

像素核对：run1 的 PrintWindow 基线精确计数 `#000000=770533`、`#f0f0fa=955`、六段色为 `#e06c75/#98c379/#e5c07b/#61afef/#c678dd=1400`、`#56b6c2=1420`、`#111821=39638`、`#223041=1120`；恢复最小化后的同一尺寸画面含 `#111821=37856`、五主色各 1650、`#56b6c2=1650`。这只核对实际可见绘制和颜色存在，不将抗锯齿颜色或差异推断成逐像素几何一致。

归档 `result.json` 的 `screenshot_hashes` 给出每轮内部 r1/r2 的全部 22 个 PNG 名称、字节数、SHA-256，归档 58 文件逐文件与 target 同源。关键图例如 run1 `r1-01a-terminal-onscreen.png` 17,559 字节 `02ED23C0988AA88A4B7475AC6B46AC76E1B43A8CA2F30E5938417B44CF6647F4`、`r1-05a-maximized-onscreen.png` 40,546 字节 `26560372A564A84FAF16709544FC5C136CEBDF8B586FF95EE7BB864211F41F61`；run2 `r1-06-window-restored-from-maximize.png` 14,313 字节 `1F4FF6CF23F0D457F587141A717B4CFE35E5F8A55EAB8D7685384783D1F69F5D`。用 qwen3.6-flash 视觉抽查了 run1 的初始实屏、鼠标打开设置、最大化实屏，以及 run2 的还原后画面：读出直接深色标题/会话名、右侧控件、十项模态清晰且显示正常终端文字和色块，无明显重叠乱码。未逐张人工 OCR 全部 44 个正式 PNG；颜色/边界/退出以精确记录为准。

范围：本轮证明当前 Windows 机器、此字体和窗口尺寸组合下的自绘按钮、无浅色 caption、启动即用 `Ctrl+,`、鼠标打开设置、最大化/还原/最小化恢复/关闭的真实路径。未测其它 DPI/多显示器、原生拖动贴靠与双击标题栏、长按连发、原生焦点抢占或所有键盘布局；未声称把旧壳的多标签、主题编辑器、IME、完整鼠标等迁移到 GPUI，也未标记 M0 或整个产品完成。
### 2.33 发布版 GPUI：SpaceX 启发的黑白视觉重构、真实输入与弹出设置回归

日期：2026-12-19。目标是重构新的 `rustshell-gpui` 主线界面，不修改旧 `rustshell-desktop` 主线，也不把重命名依赖当作框架迁移。界面依据提供的 `DESIGN-spacex.md` 采用黑白编辑式方向：纯黑大画布、白色冷白文字、发丝级分隔线、重量级几何字标、描边胶囊操作与平面黑白设置弹层。D-DIN 未作为可用字体随包提供，因此据 brief 的替代建议内嵌 Inter（字标）与 JetBrains Mono（终端），并保留 OFL 文本。终端正文继续由用户选择的终端主题与 ANSI 调色板着色；彩色样例中的六块颜色是终端输出，不是外壳装饰色。

| 项 | 最终实测 |
| --- | --- |
| 产品 | `target\release\rustshell-gpui.exe`，8,779,264 字节，SHA-256 `152E2BF1F69FBF171568607A1D212871DFA13C73EDE37FCD8262FB8DF86560B4` |
| 管线 | 官方 `gpui = "=0.2.2"`，关闭默认特性、启用 `windows-manifest`；GPUI 负责窗口、布局、字体 shaping、客户区绘制与事件，`term-core` 负责 VT 状态，`pty-windows`/ConPTY 运行真实子进程 |
| 资产 | 主壳内嵌 Inter 876,576 字节与 JetBrains Mono 187,208 字节，配套 SIL OFL 文本；未注册未采用的 Cormorant Garamond 下载件并已移除该两个未引用文件 |
| 真机烟测 | `scripts\smoke-gpui-spacex.ps1`，33,096 字节、649 行，SHA-256 `3C05F400EBDB2E44A4F915E53959AC651B4B7E85A29B9536B9FEEC905D3CAD1F` |
| 正式运行 | `target\spacex-final-1`、`target\spacex-final-2` 两次独立调用；归档 `docs\evidence\gpui-spacex\run1`、`run2` 各 31 个文件，逐文件 SHA-256 与原始目录一致 |
| 结果 | 每轮各 2 个独立 GPUI 应用实例、各 24 张 PNG、共 34 项检查全为 true；`status=ok`、`passed=true`，四实例均退出码 0，四个受控真实 `pwsh` 子进程均已回收，四份 stdout 均为 0 字节 |

**真实动作。** 每轮由脚本启动两个全新隔离配置的应用实例。每个实例启动真实的受控 PowerShell 样例，输出两行文字与 ANSI 41–46 的六色实心块，并等待标准输入。先核对默认状态的实际屏幕顶端像素、GPUI 完整窗口截图及子进程；随后**不先点击终端正文**直接发送原生 `Ctrl+,`，应出现居中设置弹层（`settings open rows=10`），实际检查到单色弹层像素，再按真实右箭头将第 1 行字号步进并原子保存到隔离配置；同一轮第一实例保存为 16 pt，第二实例保存为 17 pt，最终磁盘配置与重新绘制后的终端网格匹配。`Esc` 关闭后，以真实鼠标点击标题栏的描边设置入口再次打开，再 `Esc` 关闭。随后真实点击自绘最大化按钮，窗口应最大化且终端网格重新排布；再点同一自绘还原按钮，应回到原正常边界。点击自绘最小化按钮使窗口实际最小化，脚本用 Win32 `ShowWindow(SW_RESTORE)` 模拟任务栏恢复，恢复后自绘标题栏与终端继续重绘，且标题栏设置入口仍可打开弹层；最后点击最右自绘关闭按钮，应用退出码 0、真实 shell 子回收。测试不声称点是物理人工，而是原生 SendInput/鼠标/键盘与实际可见窗口；最小化恢复使用系统 API。

**过程、状态与日志。** 每实例 `[rustshell:gpui]` 日志包含启动 profile、真实 shell PID 与初始 80×24，GPUI 测得 `cols=125 rows=31 cell_width=8.789 line_height=20.100`；字号步进后 `cols=117 rows=29 cell_width=9.375 line_height=21.440`；最大化后 `cols=199 rows=45`。每次字号变化日志为 `[rustshell:gpui:event] settings adjust row=0 label=字号 value=… pt saved=true`，设置开/关、`window control=maximize/restore/minimize/close` 与真实状态独立核对；例如恢复调用记录 `native_queued=true`，最大化与最小化的最终状态分别由 `IsZoomed`/`IsIconic` 核验。原生鼠标命中点在操作前为 `HTCLIENT=1`，未把状态转换后的旧坐标命中结果当成断言。正式两轮均有每实例 4 条布局记录、3 次设置开启/关闭、1 次成功字号调整与正常关闭；两轮 24 图全部打印窗口/屏幕截图。

| 正式原始产物 | run1 | run2 |
| --- | --- | --- |
| `result.json` | 20,694 字节，`917826C85A2D04FF4C9D9851C4609A24A5840A5CF6D9E362E37300F9D7E98872` | 20,696 字节，`1591ADC568FB083F3CEEC12D8EA85F84B5F60875BD7B7224CDB599FFCDD22AD7` |
| 起止（本地 +08:00） | 16:38:06 → 16:39:03 | 16:39:15 → 16:40:13 |
| 桌面 / 真样例 PID（第一实例，后为第二实例） | 8008 / 21744，4224 / 21668 | 18448 / 23256，19268 / 10068 |
| 最终 `settings.json`（1,321 字节，字号 17 pt） | `0BD8DCDB03E4F89C74AC5FBA78C529365FFAEFE98573C7E10A8DC13828EA3D9A` | `69DB002D84989AB7144B803FC60710BFB867FC080D66F89110C357D4EAAE92B5` |
| 首实例 stderr（1,122 字节） | `5729AA694E59DDB41CDA915010725924ED9D790783B9A47597D54FEF93BAD2D3` | `3A6D266C8CFF1BC2C5DAEFA9C0CEF2FFE47E87445C2583D6BFEB8E3F8DA59FB4` |
| 次实例 stderr（1,122 字节） | `2C11726C93051B47591B284C7033291AE3D2F04276108DFAA5303096440B70BD` | `932245769DC9ECE3B2200212C29DDC4F9E36290D2A8D94BF80A2B8CDD539917` |
| stdout 两份 | 各 0 字节，空内容 SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855` | 同左 |

`result.json` 保存时间、方法、可执行文件 SHA-256、隔离配置、各实例真实边界/进程/退出码/日志、截图路径、全部检查与 PNG 字节数及 SHA-256。它的 schema 没有独立 DPI、强制关闭标志或整轮 unexpected-stderr 字段；stderr 只核对为预期诊断且结果没有失败。两轮各有 10 张 PNG 的字节与另一轮不同（屏幕光标/合成与部分窗口图像），同一轮原始格式与归档逐文件相同；不声称两轮所有图逐字节相同。

**精确颜色与布局证据。** 以下为 1136×729 实际输出图（含窄透明边）的整窗或区域 RGB 计数，颜色以真实像素为准。

| 图像时刻 | 实测精确色计数 |
| --- | --- |
| run1 第一实例启动整窗 | `#000000=808200`、`#0a0a0a=24`、`#3a3a3f=1196`、`#ffffff=2072`、`#f0f0fa=1274`；ANSI 红绿黄蓝紫各 1400，青 `#56b6c2=1420`；旧冷蓝 `#111821/#223041/#101720/#6cc7ff` 均为 0 |
| run1 第二实例启动整窗（字体 16 pt） | `#000000=806382`、`#0a0a0a=24`、`#3a3a3f=1196`、`#ffffff=2072`、`#f0f0fa=1425`；六段 ANSI 色各 1650；旧冷蓝均为 0 |
| run1 第一实例 `Ctrl+,` 后整窗 | 黑 `#000000=313241`、近黑 `#0a0a0a=438681`、冷白 `#f0f0fa=33751`、白 `#ffffff=8321`、发丝 `#3a3a3f=10658`；旧模态蓝 `#101720/#141d28/#1b2c3e` 均为 0 |
| 最小化后恢复的标题栏顶部区域 | run1 第一实例 `#000000=64828`、`#0a0a0a=16`、`#3a3a3f=60`、`#ffffff=2072`、`#f0f0fa=324`、旧深蓝 `#111821=0`；两轮均有恢复后重绘记录 |

实际屏幕采样也核对纯黑区域不是旧蓝灰壳，软件完整窗口图中的精确黑不一概等同于实屏每个像素。run1 在窗口启动后的屏幕取样中，顶部外沿首行可能是深灰或抗锯齿；代表性纵向采样为 `(x=500)`：`y=0` 深灰（观察到 `#2f2f2f`），`y=4/20/38/60/62/63` 为黑色，`y=64` 为 `#3a3a3f` 发丝线，`y=72` 为纯黑。这里只陈述观测，不把首行颜色归因为某个已独立隔离的 Win32 绘制机制。屏幕合成图与 `PrintWindow` 图可因透明边、抗锯齿、光标或捕获方式而不同。

**关键画面与视觉抽查。** 归档 `result.json` 的 `screenshot_hashes` 列出全部 48 张 PNG 的字节数与 SHA-256；已逐张核对文件长度/SHA 与记录一致。代表图（run1）：`r1-01-terminal-black-editorial-chrome.png` 17,556 字节 `842D1EBF…`、`r1-02-settings-open-by-hotkey.png` 46,175 字节 `FD5BE36F…`、`r1-03-settings-open-by-mouse.png` 46,127 字节 `6375C805…`、`r1-05-window-maximized.png` 24,182 字节 `72A56AB5…`。视觉辅助抽查了调试试跑及正式 run1 的黑白标题栏/弹层与保存状态、run2 最大化后的标题栏和终端重绘：纯黑/近黑标题区、白色几何字标、发丝线与描边设置/窗口按钮可见，十行设置弹层位于暗色遮罩上方，数值与“已保存”清晰；最大化后黑底终端仍可见六色块与文本，无浅色标题条或布局叠字。视觉模型 OCR 会把个别 `GPUI` 字符误读为 `GPU1`，颜色或字体细节只作辅助；未对全部 48 张正式截图逐张 OCR，也未以视觉猜测代替上面的原始像素计数。部分实屏 `*-onscreen.png` 的底部中央叠着 Windows 任务栏弹出的窗口缩略预览（深色浮卡，含任务标题/状态文字），它属于操作系统截图叠加，并非 RustShell 的 GPUI 弹层或布局；完整窗口 `PrintWindow` 图没有该浮卡，可清晰查看模态十行、页脚和快捷键。没有隐藏或修改这些实屏原图。

**范围与局限。** 已验证 Windows 本机、此默认窗口尺寸/系统缩放组合下的真实 GPUI 绘制、自绘最大化/还原/最小化恢复/关闭、启动即用 `Ctrl+,`、自然鼠标点击设置入口、键盘步进字号以及原子持久化。新黑白外壳适用于 GPUI 主线；旧桌面壳/其历史彩色证据不随之重绘。未验证其它 DPI、多显示器、高对比模式、连续拖拽贴靠、双击标题栏、按钮长按连发、完整键盘/IME 导航、其它字体族/行高/内边距逐项视觉效果、所有主题下模态对比、保存失败注入或长时性能；设计测试的对比度是常量级 WCAG 计算，并不等于全部实屏硬件/抗锯齿条件通过。没有把 GPUI 旧版功能矩阵或 M0 整体标成完成。


### 2.34 发布版 GPUI：自绘标题栏原生拖动、最大化拖动恢复、双击最大化与拖动后的设置/输入回归

**被测物与隔离。** 直接运行最终 `E:\RustShell\target\release\rustshell-gpui.exe`（8,784,384 字节，SHA-256 `E2ABF6034AA80FF43194E24411C03E38828956DF3A8229BE13FB0DD6640875B6`），不替换路径上的执行文件。脚本为 `scripts\smoke-gpui-drag.ps1`（32,943 字节、574 行，SHA-256 `34C564021F3FC083C943333A6C1B759C82CF64A65B97F7CD59CBBAE2705E894D`），PowerShell Parser 错误 0。每轮使用独立配置目录启动两个全新 GPUI 进程；配置只含一个受控真实 `pwsh` 样例，打印两行文字与六色块，读取 `gpuipass` 后写出 `gpui-input-ack.txt`。原生输入由 `SendInput`、渐进指针移动和 Win32 查询/截图组成；窗口正常关闭由 `WM_CLOSE` 驱动，只清理脚本本轮启动的进程。旧 GPUI 烟测脚本、产品源与前轮证据不改写。

**两轮真实输入。** 两轮均执行以下相同步骤，几何、事件、退出码和截图字节一致：

| 阶段 | 真实动作 | 观察 |
| --- | --- | --- |
| 基线 | 启动全新进程并等样例就绪 | 正常窗口 `LTRB=(392,200,1528,929)`，`1136 × 729`；工作区 `(0,24,1888,1080)` |
| 拖动普通窗口 | 在客户区标题栏留白屏幕坐标 `(820,233)` 左键按下，分 12 步移动后释放，共请求 `(+88,+64)` | 原生 `WM_SYSCOMMAND/SC_MOVE` 路径实际移动至 `(480,264,1616,993)`，实测增量 `(+88,+64)`、尺寸保持；诊断 `window control=drag native_queued=true` |
| 拖动后的设置入口 | 真实 `Ctrl+,` 打开/`Esc` 关闭；再真实鼠标点击屏幕坐标 `(1352,297)`（客户区宽 `1120`）的 `SETTINGS` 后关闭 | 日志依次 `settings open rows=10`、`settings close`，鼠标再开合相同；模态仍为十行 |
| 拖动后的终端输入 | 聚焦真实窗口，真实键入 `gpuipass` 和 Enter | 同轮唯一受控样例写出 8 字节确认文件 `gpuipass`，进程继续正常运行 |
| 反向拖动 | 从移动后标题栏留白反向拖动 12 步，请求 `(-88,-64)` | 窗口精确回到初始 `(392,200,1528,929)` |
| 双击标题栏 | 在客户区留白真实双击 | 窗口最大化至 `(-8,16,1896,1088)`，即 `1904 × 1072`；观察最大化诊断 |
| 最大化标题栏拖动 | 再从左键按下标题栏留白分步拖动 | Windows 经原生恢复回路将窗口还原为 `1136 × 729`，验收位置 `(45,104,1181,833)`；随后正常关闭 |

每轮包含两个独立应用进程和两个对应的真实 shell，共四个应用、四个 shell 全部以 `0` 退出并回收。每轮 `exit_code=0`、`stdout_bytes=0`，stdout 文件 0 字节；stderr 文件只承载预期运行诊断，无未解释错误。`rounds` 对象键为 `1`、`2`，每轮记录真实窗口句柄、起止时间、基线/移动后/返回/最大化/最大化拖动恢复的矩形、请求与实际位移、诊断行、子进程退出码和输出字节。正常拖动阶段 `drag_trace_count_before_close=2`；最大化拖动后累计 `4`，额外条目来自 Windows 最大化窗口的原生恢复/移动消息序列，不据条数推断多次用户操作。脚本没有注入保存失败或 GPU 故障，结果不含独立 DPI 或强制关闭标志；不外推未记录的 DPI 数值。

**正式两轮与元数据。** 结果为 `status=ok`、`passed=true`、每轮 `26/26` 项检查为真。两轮结果均逐文件归档于 [第一轮](evidence/gpui-drag/run1/result.json) 与 [第二轮](evidence/gpui-drag/run2/result.json)，各 22 文件且与 `target/gpui-drag-final-1|2` 逐字节相同（共 44 文件）。最终结果使用的 `executable_sha256` 均为上述新 release；本轮不启动原始 VT 探针。

| 项目 | 第一轮 | 第二轮 |
| --- | --- | --- |
| 原始结果起止时间（+08:00） | `2026-12-19T17:11:31.9127667+08:00` → `17:12:02.6003621+08:00` | `2026-12-19T17:12:21.3177729+08:00` → `17:12:52.0062622+08:00` |
| `result.json` | 11,383 字节，SHA-256 `E7493C4BB292E739B49E965E8E19CE4AC9AA89B494E2F619C4959F00FB207063` | 11,383 字节，SHA-256 `25AAA84F832501276C9B70325475FE15E7FFE03E0E4C2321D6785AC6F939990C` |
| 进程顺序与日志 | round1 `17:11:31.9876422 → 17:11:47.0566790`，句柄 `5443002`，stderr 914 字节；round2 `17:11:47.6453714 → 17:12:02.3360592`，句柄 `3149190`，stderr 914 字节 | round1 `17:12:21.3920193 → 17:12:36.4218534`，句柄 `4984310`，stderr 913 字节；round2 `17:12:37.0523976 → 17:12:51.7185606`，句柄 `5508564`，stderr 914 字节 |
| 两轮结果对外可见的位置与轨迹 | 两轮普通移动、返回、最大化及恢复拖动轨迹相同；每个进程的 stderr 含 native queued、最大化及布局诊断 | 同左；仅按对应轮次句柄、时间、路径及 PNG 前缀核对 |

- 每轮独占的 532 字节隔离配置 SHA-256：run1 `BBCAF230879E24C3729822C346E5EA36F22A30F14989D64285702C55AF8138E9`，run2 `48EAE4D96EBEC8441D4AE6ECF8F7BE0F2FD40DE206F7A0BC9DED9D58573BA1C1`。受控样例 450 字节、两轮 SHA-256 `1C903754FA255B509861A971DE5E1EA52C0219493508044D0E3D2A686F7D3873`；确认文件 8 字节、两轮 SHA-256 `91D4E99279ACC3A040D1FA8E23F3A184049D676D009E5DC757E65FCCE12A35BA`。
- stdout 四个文件均 0 字节、SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`。stderr 哈希（文件名中的 1/2 是每轮内进程顺序）：run1 两文件 `2A793F48C8CC51B25ECEA3865D8B4A39E0936D2E8DAAC13EC22015A99BFE59B5` / `8943F0EAE3F566982D5D04A1F7EF530EEB001B6292FA465808DF96DFCC4B8F32`；run2 两文件 `0789A4D2755DBCA78BD79EE7FCFD2C0E84236CBAC3658D65CA15EF3AAA9423D8` / `FF06C9EC08AFCCFC7D36947258394DB649676D4467E26BDA8782A2E7A5A8696C`。

**截图完整性。** 每轮 14 张完整窗口 PNG，命名前缀分别为 `r1-` 与 `r2-`；两轮除前缀外对应文件大小与 SHA-256 逐项一致：

| 短名（加 `r1-` 或 `r2-` 前缀） | 字节数 | SHA-256 |
| --- | ---: | --- |
| before-titlebar-drag.png | 15,892 | `D22183927A1E7CABD5456A46C9ED6E31E1F5171DC8F8EB0A68C15D1F8DCDFDE1` |
| after-titlebar-drag.png | 15,913 | `7018B55341EDD9DA242A5351BDE5E8087DAE617EFDBC8F5B005C2176443E24B2` |
| after-return-titlebar-drag.png | 16,470 | `AB9EB8E13F3098CEC4B71A353487841DF88086623D0B673EF834E9D0B4C3BA7A` |
| maximized-by-titlebar-double-click.png | 22,247 | `A1309106242AA15BD786E8DD24BB553ACBCD2148C2A8CDE73069444387D09486` |
| after-restored-drag-from-maximized.png | 16,470 | `AB9EB8E13F3098CEC4B71A353487841DF88086623D0B673EF834E9D0B4C3BA7A` |
| settings-keyboard-after-drag.png | 46,664 | `72592031ABB60D3D8F660CE5861EFB7AB13AA1B9F4E8ED5EC2D55B853060512D` |
| settings-mouse-after-drag.png | 46,664 | `72592031ABB60D3D8F660CE5861EFB7AB13AA1B9F4E8ED5EC2D55B853060512D` |

返回起点、最大化恢复拖动及拖动后两种设置入口同轮截图相同，是相应状态与布局一致的辅助证据；位置/尺寸/原生诊断和实际输入是主判据。试跑阶段读取了拖动后、双击最大化后和鼠标模态的 PNG，确认深色自绘标题栏、终端的 `gpuipass` 与回复及十行单色设置弹层可读；未宣称对正式 28 张逐张人工审美签收。该测试不重测前轮 2.33 的最小化/关闭圆形按钮和像素调色板门禁，也不把旧构建哈希或截图当作本构建的证据。拖动切片覆盖的是本机一个工作区的普通窗口、最大化窗口、默认配置路径、真实系统指针输入与 Windows 窗口管理；实体鼠标手感、高 DPI/混合 DPI、多显示器、Aero Snap 贴靠、标题栏菜单、Esc 取消拖动、触控与长时压力仍未验收。


### 2.35 深色编辑器式重设计：两列设置面板、行内菜单、品牌图标与真实交互回归

2026-12-21，以编辑器式深色排版重构 `rustshell-gpui`，没有把旧的蓝灰或 SpaceX 阶段截图当作本轮证据。界面只保留近黑、纯白与冷白文字，以大号加粗标题、分组眉题、细微描边、充足留白和固定底栏建立层次；终端内容仍按所选终端主题绘制，保留真实 ANSI 彩色。最终发布版 `target/release/rustshell-gpui.exe` 为 **8,924,672 字节**，SHA-256 `F5DB3CD7A57A35E90B8601E2ED4A3028E36CEA66002FEA2980879170D6E3A43F`；最终独立脚本 `scripts/smoke-gpui-redesign.ps1` 为 40,320 字节，SHA-256 `1386D5A8BCFBF1F43D7CA4BE4CCB1642B8DE7F0AA6A78AEEF913FC7ED3ACADAF`。本轮没有修改旧桌面壳，也未把旧的 132 项结果冒作当前二进制验证。

#### 界面与资源改动

- **主窗**：统一标题栏采用深色编辑器式字标与状态信息，保留自绘设置入口、三枚窗控及显式原生拖动；去除旧品牌方块和蓝色装饰，设置按钮使用低饱和细描边。终端网格、PTY 排空、`Ctrl+,` 应用级快捷键、鼠标入口、主题/字体实时应用与失败回滚模型保持原职责。
- **设置面板**：同一模态内分为 `APPEARANCE / 外观` 与 `TERMINAL / 终端` 两列，每列五项，合计仍是十项。左列是字号、行高、内边距、字体族、配色；右列是光标样式、选中即复制、光标闪烁、右键粘贴、回滚缓冲。面板使用近黑纸面、较亮的独立分组、选中条与充足触达区域；footer 固定显示保存状态与键位提示，不随设置选项滚动。
- **行内选择器**：字体族、配色与光标样式采用面板内的下拉列表，支持鼠标点选并同步原子保存，列表文字与状态保持可读。最终设计常量与布局函数位于 `apps/rustshell-gpui/src/design.rs`，含颜色对比、弹层宽度/高度/选项数计算以及菜单上下翻转的纯逻辑测试；本轮新增下翻/上翻、720 与 1080 高度、紧凑高度和列表可见项测试，GPUI 单测由 15 增至 **17**。
- **应用图标**：`apps/rustshell-gpui/build.rs`、`apps/rustshell-gpui/resources/windows/rustshell.rc` 与 `apps/rustshell-gpui/assets/windows/rustshell.ico` 将 RustShell 品牌图标嵌入 Windows 可执行资源；图标沿用既有炭色底、浅灰字形与橙色光标点缀，属于图标资产，不表示终端或窗口表面加入橙色装饰。源 ICO 71,300 字节，SHA-256 `7942C433398A11EEC1F5F06C42DF57B7F6270B60BC9F3EAD2570972D06F80AB1`。内嵌字体仍是 Inter 与 JetBrains Mono；无暖色 Claude 阶段资产进入最终构建。

#### 方法、动作与结果

脚本直接启动最终 release，以隔离配置启动真实 `pwsh` 多色命令行样例；用系统 `SendInput` 键鼠、渐进指针移动、窗口矩形、设置/动作 trace、配置文件哈希和 `PrintWindow` 截图交叉取证。每轮是两次全新的应用与真实 shell：第一实例完成交互并由自绘关闭按钮退出；第二实例从同一配置启动，只读检查保存值与重开面板，再以 `WM_CLOSE` 正常关闭。最终正式运行两次（`run1`、`run2`），每次内部再完成上述两实例；两次结果均 `status=ok`、`passed=true`，各 **68/68** 项检查为真（四实例各 17 项）。四份 shell stdout 均为 0 字节；四实例退出码均为 0，真实 shell 子进程全部回收。第一实例 stderr 为设置导航/保存/窗口动作诊断，第二实例 stderr 只含启动、布局与只读开合诊断；没有失败保存或脚本强制杀进程。

| 正式采集 | 开始（Asia/Shanghai） | 完成 | 结果字节 / SHA-256 |
| --- | --- | --- | --- |
| run1 | `2026-12-21T12:06:45.5215646+08:00` | `2026-12-21T12:07:27.1817732+08:00` | 21,628 / `3A64617BB5DCF13D7484FAA2952D94B107CCA8BFA4A92E24019C22264CCF4A81` |
| run2 | `2026-12-21T12:07:35.1273153+08:00` | `2026-12-21T12:08:16.6955742+08:00` | 21,628 / `F8764D8B28242E91DC2FE794CBAB637638036696756A303B280E13BA31E0656E` |

每实例的交互及证据如下：

1. **真实会话与两层皮肤**：启动独立 PTY 子进程，客户区默认 `1120×720`、外窗矩形 `(392,200)–(1528,929)`（1136×729，含系统边框）；截图可见深色应用栏、近黑终端和六段 ANSI 色块。启动时未先点击终端内容，真实 `Ctrl+,` 即打开完整两列设置面板。
2. **鼠标操作行内菜单与开关**：真实指针打开光标下拉并选“下划线”，磁盘保存 `underline`；点选开启“选中即复制”；打开字体下拉（长列表上翻显示）选择 `Consolas`，原子保存且字体实际生效；打开配色下拉选择第三项 `rustshell-contrast`，终端立即重着色为高对比主题，保存 `rustshell-contrast`。
3. **模态层次与键盘**：`Esc` 只关闭面板，保留已应用的高对比主题；再次真实 `Ctrl+,` 打开面板，控件仍完整显示。鼠标把回滚缓冲从 `10000` 减至 `9000`，鼠标把字号从 `15` 增至 `16 pt`，关闭再经键盘右箭头增至 `17 pt`；最终鼠标点自绘关闭按钮退出第一实例，真实 shell 被回收。
4. **真实输入、窗口拖动**：设置关闭后真实输入 `gpuipass` 并 Enter，样例收到并回显，写回输入确认；在标题栏拖动区域以真实指针移动窗口，矩形由 `(392,200)` 至 `(456,248)`，位移精确 `(+64,+48)`、外窗尺寸不变；之后自绘关闭仍正常。
5. **保存与重启**：第一实例最终写入的 `settings.json` 为 1,336 字节，SHA-256 `5C661CF7C290BA2DAEAE2921CA318398F18329E17E0D79D9243294A3D8B4BA24`（run1；两轮因隔离目录不同文件哈希不同，run2 为 `8252AE89F9E7C0FD29602077F41294807D0AAE53957C3C0B9A563826FB6ECFBD`）。第二进程无需重放调整即读回 `rustshell-contrast`、`Consolas`、`17 pt`、`9000`、`underline`、`copy_on_select=true`；真实热键重新打开面板显示持久化值，`Esc` 后终端恢复，重开前后配置 SHA 完全一致（不产生意外写回）。
6. **图标资源**：exe 内嵌图标资源可由 Win32 提取；四实例窗口类的图标句柄均非零，`ExtractAssociatedIcon` 返回 32×32 图像且中心非透明通道为 254（暗炭图标）。`WM_GETICON` 三组句柄为 0，不能把这写成“窗口消息直接返回图标”；本轮也未逐显示器验证 Explorer 任务栏的实际渲染。新窗口与重启后窗口、自绘关闭及真实输入证据互补。

run1 四实例（按时间）真实 shell PID 为 `4580`、`22684`、`13196`、`14916`；run2 为 `16240`、`22392`、`9648`、`24104`。四实例的 `stdout_bytes` 均为 0；每实例的 `stderr_bytes`、`stderr_sha256`、设置哈希与时间戳保存在 [run1 原始结果](evidence/gpui-redesign/run1/result.json)，该次运行归档的两份 `gpui-stderr-*.txt` 与两份 `gpui-stdout-*.txt` 是脚本实际保存的捕获文件；本文不另行推定重定向文件与实例字段的归并规则。

#### 精确颜色与视觉范围

以下为归档 PNG 原始颜色的独立 Pillow 计数，两轮同阶段的所选计数一致，不代表人工审美评分：

- `r1-i1-terminal-redesigned-chrome.png` 与 `r2` 对应：1136×729；`#000000` 808,200 像素、近黑 `#0a0a0a` 24、冷白 `#f0f0fa` 1,274、纯白 `#ffffff` 2,072、暗发丝线 `#3a3a3f` 1,196；六段语义色红/绿/黄/蓝/紫各 1,400、青 `#56b6c2` 1,420。旧蓝灰装饰 `#111821`、`#223041`、`#6cc7ff` 均为 0。`#f3f3f3` 1,136 像素出现在 `PrintWindow` 捕获图边缘，不能据此认定窗口应用了浅色标题栏；应用自身颜色与真实界面由 [初始窗口](evidence/gpui-redesign/run1/r1-i1-terminal-redesigned-chrome.png) 对照。
- `r1-i1-settings-two-columns.png` 与 `r2` 对应：近黑遮罩/画布 `#000000` 363,455、面板 `#111114` 185,514、控件 `#18181d` 48,622、选中 `#202027` 16,246、软发丝线 `#25252b` 2,828、控件描边 `#6b6b78` 2,160、纯白 7,909、冷白 3,311；终端彩色六语义色全为 0（被遮罩及纸面覆盖，不再显示实时终端色块）。旧蓝灰装饰同时为 0。
- `r1-i1-terminal-high-contrast-live.png`：纯黑底 809,610、纯白 2,898、冷白 309；切到高对比主题后原来的暗色语义六色均不再计数。`r1-i1-terminal-echo-after-settings.png` 显示设置关闭后的真实回显，纯白 3,372、背景 806,371；重启初始终端与重启设置截图的配置值由上节记录与 [重启设置截图](evidence/gpui-redesign/run1/r1-i2-restarted-settings-persisted.png) 支持。
- 归档 `docs/evidence/gpui-redesign/run1` 与 `run2` 各 **45 文件**：38 PNG、`result.json`、`settings.json`、`gpui-sample.ps1`、两份 stdout、两份 stderr；没有独立配置副本或 `ack` 文件，输入确认由脚本在交互时读回并记入 checks。逐文件 SHA 与 `target/gpui-redesign-final-1|2` 同源；每轮 `screenshot_hashes` 38 项与 PNG 实测一致。试跑阶段以视觉工具抽查了设置两列、字体上翻菜单、高对比终端、重启持久化等关键图；正式两轮以逐文件哈希、结果字段、独立像素计数和关键样本核对，未声称对全部 76 张做逐张审美签收，也不把 result 中未填写的 `actions: []` 当作动作日志。完整动作与状态判据为 `checks`、实例设置/结果字段和 stderr trace。

**边界。** 这是真实 GPUI 窗口中一个受控 `pwsh` 多色样例、默认尺寸与单个 Windows 环境的短时输入/渲染/保存复验；不是旧桌面的全量功能迁移，也没有新增长期性能、GPU 资源、多显示器/高 DPI、全键盘布局、实体鼠标或 UX 主观签收。字体族仅实测切换 `Consolas`；配色仅实测选择高对比并重启读回；光标显式选了细线/下划线，其余行值与更多下拉项由模型/可用性检查及历史测试覆盖。行内菜单折叠避免溢出，但触控、高分辨率与不同 DPI 的布局仍需实机。所有新增视觉回归均以本构建 `F5DB3C…A43F` 为准，不把它与旧 `152E2B…560B4`、`E2ABF6…75B6` 的截图、哈希或断言混合。

### 2.36 alpha.2：深色悬停、活动窗光标闪烁与软件更新

- **自动检查与失败保护。** `updater` 的 9 项单测与 `main` 的更新 UI 状态测试随 workspace 测试通过；候选按 SemVer 降序选择，较新候选的清单无效时回退至下一个可信候选。清单只从本仓库 GitHub Release URL 解析；下载大小在上限内、`MZ`、SHA-256、落盘摘要与 `--version` 全部核对。对 URL、状态、重定向策略、回退、坏摘要及 UI 状态/重试边界均有断言；失败不报告已安装。
- **真实 GitHub 检查。** debug `0.1.0-alpha.2` 隔离 `--config` 与 `LOCALAPPDATA`，用真实鼠标点更新按钮；事件为 `update check_started current=0.1.0-alpha.2` → `update up_to_date current=0.1.0-alpha.2`。WinHTTP 经真实 HTTPS 访问公开 GitHub API，截图 [live-after.png](evidence/gpui-alpha2/live-check/live-after.png) 与 [事件记录](evidence/gpui-alpha2/live-check/event-log.txt) 确认“已是最新版本”和按钮状态，面板未遮挡菜单或底部。
- **受控回环的下载、校验、替换、重启。** 临时本地 HTTP 夹具只在 debug 诊断入口使用；不进入正式发布构建。保留的 `alpha.1` 更新器 fixture 位于隔离安装目录，真实鼠标触发检查及安装；[事件记录](evidence/gpui-alpha2/local-e2e/event-log.txt) 记录 `check_started → available → download_started → helper_started → restart_close_queued`，[helper 日志](evidence/gpui-alpha2/local-e2e/updater.log) 记录 `installed version=0.1.0-alpha.2 and relaunched`。[HTTP 记录](evidence/gpui-alpha2/local-e2e/http-requests.jsonl) 表明 Release API、清单、程序的 302 重定向与 200 返回均实际发生。旧进程正常退出后 helper 替换 exe；重启进程重新打开设置，原字号 17、行高 1.39、JetBrains Mono、beam 光标等读回，新文件摘要等于测试候选。此试验证明应用内链路与重定向实现；它不替代下面针对公开 Release 的实测。
- **悬停可读性。** 真实 `PrintWindow` 对比设置行悬停前后，差异集中在控件区域，行底由 `#111114` 改为 `#18181d`；白色文字像素数不增加，不再出现白底白字。设计令牌测试核对正文和次要文字在 dark raised hover/active 上的对比度。
- **真实绘制光标周期。** 隔离配置启用细线光标和下划线/闪烁；同一前景窗口连续抓取 24 张 `PrintWindow` PNG。差异区域仅为光标单元下方 20 个像素（x=183…192，y=140…141），在主题光标色 `#f0f0fa` 与背景 `#000000` 间按可见/隐藏阶段交替；原始帧在 [cursor-frames](evidence/gpui-alpha2/cursor-frames/blink-00.png)。`cursor` 单测覆盖 600/400 ms 相位、输入唤醒、关闭选项及失焦/模态门控。捕获通过 `PrintWindow` 同步重绘，帧时间不是显示器扫描输出或高精度 SLA。

- **公开 alpha.2 Release 的真实升级。** 正式发布后，使用保留的 alpha.1 更新器 fixture（仅验证用 debug 起点，不是已发布且不含更新器的 alpha.1 二进制）、隔离安装目录和 `LOCALAPPDATA`，不设诊断 URL；WinHTTP 从公开 GitHub API 获知 alpha.2、读取实际发布清单、下载 9,402,368 字节的程序并重定向到发布资产。真实鼠标确认安装后，旧 PID 22720 正常退出（exit 0），helper 等待并替换；[helper 日志](evidence/gpui-alpha2/live-update-github/updater.log) 记 `installed version=0.1.0-alpha.2 and relaunched`。新进程正常启动并打开设置；[更新可用截图](evidence/gpui-alpha2/live-update-github/live-02-update-available.png) 显示“发现新版本 v0.1.0-alpha.2（约 9.0 MB）”和安装按钮，[重启后的设置](evidence/gpui-alpha2/live-update-github/live-04-new-settings.png) 显示当前 `v0.1.0-alpha.2`，字体 17 pt、行高 1.39、JetBrains Mono、细线等隔离配置保留。独立执行最终安装副本 `--version` 返回 `RustShell GPUI 0.1.0-alpha.2`，文件 SHA-256 为 `7E9B27FE855444D916F76D3542B95BDB1E04C06EDE7003AB5616C18E6762A4D0`，字节数 9,402,368。GitHub API 回读 Release 为公开 prerelease，五个资产上传完成且 digest 与本地 dist 一致；[旧端到端事件](evidence/gpui-alpha2/live-update-github/event-log.txt) 保留真实请求结果。

**alpha.2 边界。** 这些更新/闪烁端点回归在 debug 构建和隔离环境上执行，不能与更早 `F5DB3C…A43F` release 的两轮证据混写；正式 alpha.2 release 的同哈希、签名和系统安装器情况见 [发布说明](releases/v0.1.0-alpha.2.md)。未做 Authenticode 签名、强制降级注入、断电原子性、任意其它代理/防火墙环境、全量鼠标坐标或逐帧 60 fps 验证；更新器不更新 legacy 壳。

### 2.37 alpha.3：标题栏内嵌品牌标识

- **变更与构建。** 最终 `rustshell-gpui.exe` **10,843,136 字节**，SHA-256 `E807DE7FBA71407B81463327AE93C5C029748BFA6F2BDB0E2C4E515814F08732`，独立执行 `--version` 返回 `RustShell GPUI 0.1.0-alpha.3`。标题栏品牌行采用 `flex_row`、10 px 间距与顶部对齐；27 px 图标 `w/h` 与 27 px 标题行高共享 `BRAND_WORDMARK_HEIGHT`。`EmbeddedAssets` 通过 `include_bytes!` 返回 `assets/branding/rustshell-logo.png`（781,414 字节、1024×1024 RGBA，SHA-256 `0AE882A865B38032B42855BBF491247D12F2AFA0B9C5D87B1067CDCA31DAEE0B`），构建脚本跟踪此 PNG；原有窗口图标 ICO 继续独立嵌入。`titlebar_logo_is_embedded_as_a_square_brand_mark` 核对返回字节与源一致、PNG 签名/尺寸及标题行高度。这里验证资源来源与几何常量，不把纯逻辑测试称作字形或屏幕阅读器验收。
- **自动质量门。** `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 及 `cargo build --release -p rustshell-gpui --locked --offline` 通过；默认 **148 通过、0 失败、1 ignored**（GPUI 31，旧壳 117）。
- **最终 release 的真实窗口。** 用脚本驱动最终 alpha.3 可执行文件、隔离配置与受控真实 `pwsh`，窗口客户区 1120×720，PrintWindow 图 1136×729。捕获中实际可见小尺寸品牌图标、`RUSTSHELL` 字标及副标题、配置/状态、设置入口、自绘窗控与样例文本；`Ctrl+,` 打开十项设置的日志为 `settings open rows=10`。真实运行日志与截图见 [事件记录](evidence/gpui-alpha3/event-log.txt)、[最终 release 标题栏](evidence/gpui-alpha3/titlebar.png)（18,275 字节，SHA-256 `C7085C96B57F5CA037A3BCD35EFD7423CC45006648B6BFCD4CFE33BE787CCE2E`）。图标采用原品牌 PNG 的真实暗炭底、浅灰提示符与橙色竖条/圆点，是独立品牌资产；不把其橙色装饰误写为单色 UI 的渲染回归。小图标经过视觉与早先同代码 release 的最近邻放大检查，本截图本身不用于逐字形或每个 DPI 的像素验收。

**alpha.3 边界。** 本案是对最终发布候选的单个真实桌面、隔离实例、默认尺寸的启动/截图/设置入口回归；alpha.2 的 68/68 深色/悬停等正式套件和 live update 证据保持各自构建身份，不能与 `E807DE…8732` 混写，也不据此把 M0 标成完成。线上更新从 alpha.2 走的兼容链路沿用 §2.36 的已验收实现；未给此版本增加新的签名、安装器或其它平台承诺。

### 2.38 alpha.4：标题栏 Logo 与两行文本等高

- **变更。** 品牌图片的宽高由 27 px 方形改为 `BRAND_LOGO_HEIGHT = BRAND_WORDMARK_HEIGHT (27 px) + BRAND_SUBTITLE_HEIGHT (11 px) = 38 px`。`RUSTSHELL` 字标行与副标题行竖直排列，Logo 与文字列均从标题栏品牌行的上边缘开始；标题栏 64 px 高，仍有上下留白。图片来源、圆角暗炭底、提示符及橙色装饰不变，设置内容和更新器行为未改。[`titlebar_logo_is_embedded_as_a_square_brand_mark`](../apps/rustshell-gpui/src/main.rs) 核对源 PNG 的 1024×1024 尺寸、`include_bytes!` 内容、27 + 11 = 38 的几何关系及 Logo 位于标题栏之内。
- **构建与回归。** 最终 `rustshell-gpui.exe` **10,843,136 字节**，SHA-256 `ACA870A641131777057DBFFF40793C603C0544BDE21EB48DE5D533E2A016F114`，独立执行 `--version` 返回 `RustShell GPUI 0.1.0-alpha.4`。`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与 `cargo build --release -p rustshell-gpui --locked --offline` 均通过；默认 **148 通过、0 失败、1 ignored**（GPUI 31，旧壳 117）。
- **最终 release 的真实窗口。** 从最终可执行文件启动隔离配置、真实 `pwsh` 样例，等待输出并实拍 1136×729 的 `PrintWindow` 图；随后真实 `Ctrl+,` 打开设置。可见 38 px 图标与两行品牌字标、配置/状态、设置入口、自绘窗控、样例与提示符；[事件记录](evidence/gpui-alpha4/event-log.txt) 含 `started`、`layout` 与 `settings open rows=10`。保存 [标题栏实拍](evidence/gpui-alpha4/titlebar.png)（19,140 字节，SHA-256 `D5D0A24EE6D19A969C1D1A71A59D8CD2C1FD75E251E46F245F59349FA72E1400`）。对 alpha.3 旧图与本次实拍使用同一列范围量测非黑像素：Logo 可见纵向范围由标题栏内 33 px 增至 34 px，与两行文字可见组合高度 34 px 一致；布局盒高度由常量测试核对为 38 px，区分字形/位图边距与 CSS 尺寸。字符、子像素抗锯齿按渲染器实际结果保留，不把这种测量写成字形或屏幕阅读器验收。

**alpha.4 边界。** 本次只对标题栏 Logo 做高度与对齐修正，保留 alpha.3 的品牌源、窗口和交互实现。验证限于最终 release 的单个受控 Windows 桌面、默认尺寸、隔离启动/截图/设置入口，不断言全 DPI、多显示器或逐张主观审美验收。此前 alpha.2 的更新/悬停/闪烁和 alpha.3 的证据保持各自构建哈希，不与本版混同；M0 仍进行中。

### 2.39 alpha.5：真实 PowerShell 空格输入与双空格保留

- **根因与修复。** 用户的真实输入反馈是键入空格不出现。用 `SendInput` 向隔离运行的 alpha.4 真实窗口逐键发送 `ls ab cd` 与 Enter，shell 写回为 `READBACK=[lsabcd]`，[Enter 前实拍](evidence/gpui-alpha5/repro-before-enter.png)可读到无空格的 `lsabcd`。Windows 后端的 GPUI 0.2.2 将虚拟键 `VK_SPACE` 解析为命名键 `space`，该路径没有 `key_char`；原 [`KeyChord::printable`](../apps/rustshell-gpui/src/terminal_view.rs)只接受单字符名称，随后 `encode_key` 丢弃它。修复先保留非空 `key_char`，再把 `space`（ASCII 不区分大小写）显式映射为 `" "`，最后才走原有单字符回退。因此裸空格与 Shift+空格成为真实 `0x20`；Ctrl+Space 仍由控制分支发送 NUL，Alt+Space 为 ESC 后加空格，Ctrl+Alt（AltGr）非空字符仍优先。新增 [`space_sends_ascii_space_and_keeps_control_modifiers`](../apps/rustshell-gpui/src/terminal_view.rs)，原有可打印与控制键测试保留。
- **修复候选的真实键盘验证。** debug `0.1.0-alpha.5` 上的独立临时复测把 `ls ab cd` 写回为 `READBACK=[ls ab cd]`；其截图只作诊断，正式证据使用下面的最终 release。持久脚本 [`smoke-gpui-space.ps1`](../scripts/smoke-gpui-space.ps1)发送真实 `VK_A` 到 `VK_Z`、`VK_SPACE` 与 `VK_RETURN`，受控真实 `pwsh` 回执经 UTF-8 文件读取，另在 Enter 前后抓取 `PrintWindow`。期望串是 `alpha beta  gamma delta`：23 个字符、4 个空格，其中 `beta` 与 `gamma` 之间为两个相邻空格；核对所有键事件已发、前台归属、回执精确相等、截图非空、应用与受控样例正常退出和 stdout 空。
- **最终 release 两轮。** `target/release/rustshell-gpui.exe` **10,843,136 字节**，SHA-256 `0729d608d27dd6ff7c7b718debcd762ab89eedf47f2c60050b5bcd442e34acd8`；隔离启动 `--version` 为 `RustShell GPUI 0.1.0-alpha.5`。两轮均 `status=ok`、`passed=true`、**11/11**，实际 client `1120×720`，打印图 `1136×729`，真实布局 `114×29`；每轮的 `sent_line` 与 `acknowledged_line` 都逐字符等于期望串，`sent_char_count=23`、`sent_space_count=4`、`ack_exact_match=true`。真实应用 child PID `23628` / `17180`、受控 shell PID `22312` / `13072` 均正常退出并回收；stdout 均为 0 字节，stderr 仅两行 started/layout 诊断。证据 [run1 结果](evidence/gpui-alpha5/run1/result.json)、[run2 结果](evidence/gpui-alpha5/run2/result.json)；各存 Enter 前、后图，两轮对应 PNG 哈希相同。视觉核对 Enter 前真实回显已有单词间单空格与 `beta  gamma` 双空格，Enter 后回显与 `READBACK=[alpha beta  gamma delta]` 同样保留；不只依赖 OCR 对空白宽度的判断。
- **构建与质量门。** `cargo fmt --all -- --check`、工作区全目标 `clippy --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet`、`cargo build --release -p rustshell-gpui --locked --offline` 通过；默认 **149 通过、0 失败、1 ignored**（旧壳 117、GPUI 32）。

**alpha.5 边界。** 修复与界面证据只针对 GPUI 文本编码和最终 Windows x64 release 的单窗口、默认尺寸、真实 pwsh 英文样例；其它键盘布局、IME、长按、更复杂组合及各 shell 的全部语义不由该样例外推。alpha.4 的 Logo、alpha.2 的更新/悬停/光标等仍是各自构建证据；本次未重新运行那些完整矩阵，也不声称 M0 或全量迁移完成。

### 2.40 alpha.6 标题栏精简与真实交互回归（2026-12-22）

针对用户附带的实际运行画面，最终 release 只精简了 `apps/rustshell-gpui/src/main.rs` 的自绘标题栏：去掉右侧圆点及 `GPUI / CONPTY / 列 × 行` 技术状态（会话退出后的替代状态文案也一并去掉），并去掉 `SETTINGS` 胶囊内重复的 `CTRL+,` 文字。`SETTINGS` 仍为真实鼠标入口且宽度由 188 px 收至 132 px，`Ctrl+,` 仍可开合设置；品牌、副标题、活动配置小组件、三个自绘窗控、hover/press、拖动和双击最大化逻辑保留。终端文字、主题色、PTY 与设置模型不在本次产品改动内。

- 本机验证构建：`target/release/rustshell-gpui.exe`，**10,836,480 字节**，SHA-256 `0290B3284965BBDFC70389E24F870988DE8D25720B91CA2C17FBC68131B62135`，由 `rustc 1.100.0` 构建，`--version` 输出 `RustShell GPUI 0.1.0-alpha.6`。正式发布的资产由该 tag 的 Release 工作流用 `rustc 1.100.1` 独立重建，大小与摘要不同；公布值见下述公开下载复验及 [alpha.6 发布说明](releases/v0.1.0-alpha.6.md)。二者来自同一提交，归档结果中的 `executable_sha256` 明确记录实际运行的是哪一份。
- 新 [标题栏精简烟测](../scripts/smoke-gpui-alpha6.ps1)（35,559 字节，SHA-256 `CCE361C7B0FB356B68B9EF51E91F257A5354BD55F8B0E67B16A81DC1F1CD1F50`）基于旧脚本的只读原生输入助手独立编写，使用最终 release、隔离 `--config`/`--profile` 与受控真实 `pwsh`。每个应用均核对实际可执行文件哈希、版本、真实布局、预期控制台跟踪、退出码、shell 回收与 stdout；PNG 由应用窗口 `PrintWindow` 捕获为 1136×729。测试辅助为真实键鼠输入确保目标窗口归属，不属于产品代码。
- 验证方法：每个脚本运行重复两组；每组实例一在独立真实终端中由鼠标点击 `SETTINGS` 打开模态、`Esc` 关闭、`Ctrl+,` 再开再 `Esc`，随后逐键输入 `gpuipass` 与 Enter，从终端回显与 shell 写回隔离文件确认，再点自绘关闭按钮；实例二以新进程加载同一隔离配置，真实拖动标题栏空白处 `(48,32)`，核对前后原生矩形，再走正常 `WM_CLOSE`。全部通过真实 `SendInput`/鼠标输入；没有注入保存或 GPU 失败。

| 正式运行 | 结果与检查 | 进程回收 | 起止时间（+08:00） | result 摘要 |
| --- | --- | --- | --- | --- |
| [run1](evidence/gpui-alpha6/run1/result.json) | `status=ok`、`passed=true`、35/35 | 2 次内部重复 × 2 实例，共 4 个 GPUI 应用及 4 个真实 shell；全部退出码 0、`child_gone=true`、stdout 0 B | 09:25:52.4176484 → 09:26:19.0712320 | 11,039 B，SHA-256 `03AD4AF094A14F07448D2E55535FA23A2B6844D5CFAC8EECFB4A78E60E158E22` |
| [run2](evidence/gpui-alpha6/run2/result.json) | `status=ok`、`passed=true`、35/35 | 2 次内部重复 × 2 实例，共 4 个 GPUI 应用及 4 个真实 shell；全部退出码 0、`child_gone=true`、stdout 0 B | 09:27:21.7838767 → 09:27:52.4352413 | 11,038 B，SHA-256 `0DC7AE934E470220908BD3B2693392910FC03BC0C0CDEB36D502DE3E7C019B9B` |

- **公开 Release 资产的独立复验。** [v0.1.0-alpha.6](https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.6) 的 Release 工作流（run 50947338917）与 main CI（run 50947365401）成功。从公开 Release 下载全部五份资产到 `target/github-release-verify-v0.1.0-alpha.6`：实际发布的 `rustshell-gpui.exe` 为 **10,835,968 字节**、SHA-256 `99a8102458c8b66e06bee93156c3e51e171b186632ff8428d8d470659f98c8cd`；ZIP **5,167,052 字节**、SHA-256 `5c6b9cbb602915210f523e74a7c13f09f0f5a21debc302efcb40f58df6b76fcd`；`SHA256SUMS.txt` 两行与实际下载一致，`latest.json` 与 `version.json` 逐字节相同，manifest 的大小、摘要、版本和资产 URL 均核对。下载 exe 的 `--version` 输出 `RustShell GPUI 0.1.0-alpha.6`。GitHub API 的 `uploaded` 资产摘要与实际下载的 SHA-256 相同；CI 日志明确使用工作流指定的 `rustc 1.100.1 (20ddd0171 2026-11-25)`，本机为 `rustc 1.100.0 (0ef1bc386 2026-11-09)`，因此独立构建相差 512 字节；不把本机构建摘要当作公开资产摘要。
- **同一脚本复跑实际发布的二进制。** 用 `scripts/smoke-gpui-alpha6.ps1 -Executable <实际下载 exe>` 和独立结果目录，于 10:19:02–10:19:52（+08:00）连续两轮重验公开下载的二进制。每轮 `status=ok`、`passed=true`、35/35，仍各含四个真实 GPUI 应用与四个真实 shell，原始结果见[发布二进制 run1](evidence/gpui-alpha6-published/run1/result.json)（29 个文件，result SHA-256 `3B3627B66485DA31D539B734BD33BC0700738E56DF0735DD6C55967448DFA303`）与 [run2](evidence/gpui-alpha6-published/run2/result.json)（29 个文件，result SHA-256 `157473A76B61E944378C7A9FE5B0890463CEAEFA976E7B76575B93DF7D68F8E9`）；结果内 `executable_sha256` 均为 `99a81024…f98c8cd`、`executable_bytes=10835968`。`docs/evidence/gpui-alpha6-published/run1|2` 与对应 target 目录逐文件 SHA-256 一致。发布版第一轮全部 14 张 PNG 与本机构建第一轮对应文件逐字节一致；第二轮部分捕获不同，因此像素审计仍只引用本机构建归档，不将发布版的跨构建截图视为逐字节一致。

- 四次内部重复的拖动前矩形均为 `(392,200)–(1528,929)`，拖动后为 `(440,232)–(1576,961)`，精确 `(+48,+32)` 且宽高保持 1136×729；原生拖动事件计数 0→1。实例一日志包含 `settings open rows=10`、两次 `settings close`、真实键盘输入及 `window control=close`，实例二包含重启布局与 `window control=drag native_queued=true`，未见未预期控制台错误。
- 两次运行各归档 14 张 PNG、`result.json`、隔离设置与版本/输入回执/捕获文件，加上 [像素审计](evidence/gpui-alpha6/pixel-audit.json) 共 30 个文件；`docs/evidence/gpui-alpha6/run1|2` 与 `target/gpui-alpha6-run1|2` 逐文件 SHA-256 一致，结果中每张截图的摘要与实际文件一致。人工视觉核对初始标题栏、设置模态、输入回执与拖动后画面；[清爽标题栏](evidence/gpui-alpha6/run1/r1-i1-terminal-clean-header.png)、[设置模态](evidence/gpui-alpha6/run1/r1-i1-settings-open-by-keyboard.png)与[输入回执](evidence/gpui-alpha6/run1/r1-i1-terminal-input-acknowledged.png)可复看。没有逐张 OCR 全部 28 图。
- 标题栏内容带取窗口截图 `(x=30…1120, y=8…63)` 实际 RGB。alpha.5 对照图为 [旧发布实际捕获](evidence/gpui-alpha5/run1/space-after-enter.png)：右侧技术状态及按钮区域存在非黑像素；alpha.6 干净图中品牌占 `x=40…361`、设置入口占 `x=834…965`、窗控占 `x=986…1019 / 1028…1061 / 1070…1103`，中间 `x=362…833` 非黑像素为空。品牌裁剪 `(40,8)–(362,64)` 与窗控裁剪 `(980,8)–(1110,64)` 分别与 alpha.5 逐像素相同。干净初始图与新进程重启图、同次运行的鼠标/键盘打开设置图（底部指针 hover 差异不改变模态内容）等由 [审计 JSON](evidence/gpui-alpha6/pixel-audit.json) 记录；真实拖动图与初始图只在窗口顶部 1 px 阴影捕获处有 46 像素差异。像素计数仅是本机 `PrintWindow` 设备像素观察，不是硬件显示器色彩或主观审美认证。

**alpha.6 边界。** 本记录是标题栏增量的最终 release 回归：核对移除的两处文字、保留的真实设置入口/快捷键/输入/拖动/窗控关闭与像素几何，未重新执行悬停全色表、逐光标相位、真实 GitHub 安装替换、字体/主题全矩阵、默认字号热键或所有 DPI；这些保留各自版本证据。八个真实应用均被正常回收，不外推高 DPI/多显示、其他 Windows 版本、触控、长时稳定性或完整 M0 验收；本节与 §2.39 及更早阶段不混用构建身份。

### 2.41 alpha.7 多窗格：独立 PTY、真实键鼠与生命周期（2026-12-22）

- 范围与构建：GPUI 主线在一个原生窗口内增加多个独立 `PaneView`，每格拥有自己的终端/PTY/输出事件/退出与光标相位；树模型管理分割、活动、临时 zoom 与可见矩形。`scripts/smoke-gpui-panes.ps1` 驱动发布前最终本机构建（10,877,952 字节，SHA-256 `d77d7f2cdfcf06d1e5a00ed1df88449dce0ac2c70a64c473bd5aba00e2519e13`，`--version` 输出 `RustShell GPUI 0.1.0-alpha.7`）；其字节与已上传的公开 exe 相同，公布渠道见发布说明。以受控真实 `pwsh` 样本、隔离配置、系统键鼠事件和实际窗口截图核对；只证明所列 Windows x64 本地切片。
- 两次独立运行 `target/gpui-panes-run1`、`target/gpui-panes-run2` 均为 `status=ok`、`passed=true`、**114/114** 检查通过；每次启动两轮全新 GPUI 进程，每轮走完一套交互后由最后的 `Ctrl+Alt+W` 正常关窗，下一轮重启。合计四个应用、十二个独立 `pwsh` 会话（每轮三个窗格 PID，各自有 ready 与输入回执，均由脚本持有并在退出后回收）。四轮应用退出码为 0、各轮 stdout 字节数 0；`child_gone=true` 核对 shell 回收，stderr 中 started/layout/pane_split/pane_spawned 与真实 PID 对应。每轮 16 张窗口 PNG，每次目录保留 53 个文件（32 PNG；根目录 41 项，另有每轮六份 ready/ack 回执）；run1/run2 的 result.json SHA-256 分别为 `ab0ecad848498cf06bf87e1e27f6bc03dc89c532b931712cee9be74414197fc7`、`817a7453fe64a228fe812469a0065036843ee12ad39d13055861945c2b326e44`。
- 分割与焦点：真实 `Ctrl+Alt+Enter` 从单格 114×29 分为两个 56×29，日志有独立 `pane_spawned`/`pane_layout`，各自 shell PID 输出 READY 且能分别回执；真实鼠标点左/右并输入 `leftmouse`/`rightmouse`，随后 `Ctrl+Alt+Left/Right` 与 `leftkeys`/`rightkeys` 切换焦点和路由。右格 `Ctrl+Alt+Shift+Enter` 形成左侧满高、右上/右下两个独立格，左下/右上的位置与各自会话输出分别核对；方向快捷键移到上格输入 `topkeys`、再移下格输入 `bottomkeys`，三 shell 的回执和最终回收不串格。快捷键/鼠标不在同一格时只影响活动输入，不改变其它格已存在的内容。
- 滚动与分隔条：左侧正滚日志 `pane_scroll ... lines=3`，截图像素变化只在左半区；右侧先正方向观测回退视口，再负向恢复，日志 `lines=...` 路由到右格且活动格不变。真实按住左键从分隔线拖动，日志从 `pane_drag_start`、多次 `pane_drag_move` 到 `pane_drag_end ratio=0.3929`，两格列宽由 56/56 改为 44/69 并重排，右格 PTY 收到新尺寸；比例上下限 0.08/0.92 由模型测试核对，未声称用鼠标拖到两端。
- 调整/缩放/关闭：真实 `Ctrl+Alt+Shift+Left` 日志 `pane_resize direction=left split=1 ratio=0.4500`，列宽由 56/56 变 50/62；`Ctrl+Alt+E` 在两格时 `splits=1`、在三格时 `splits=2`，日志布局回到均分；`Ctrl+Alt+Shift+Up` 调嵌套上下格比例 `.45`，再 `E` 均分。`Ctrl+Alt+Z` 后活动三格之一变为满区 114×29，只有这格可见并接收 `zoomedtyped`，其它格 PTY 保留；再按 Z 恢复三窗格树和独立输出。真实 `Ctrl+,` 打开设置模态，模态期间输入 `Ctrl+Alt+W` 未关闭窗格，Esc 后恢复；连续关闭三格→两格→一格，日志 `pane_closed remaining/active` 和等待后子 shell PID 消失相符；最后一个 W 触发正常窗口关闭，所有自有子进程回收。
- 视觉/归档：正式归档 `docs/evidence/gpui-panes/run1|run2`，与 target 原文件逐文件摘要一致；run1/run2 `result.json` 的 `checks` 全 true、每轮 `screenshot_hashes` 16 张均匹配实拍。`pixel-audit.json` 记录尺寸/像素差：双窗格水平比例与拖动后分界一致，右滚变化限制于右半区，zoom 时其它区域消失在后恢复，模态在分屏之上正常显示设置面板和更新条。人工直接读取最终实拍核对三格独立提示符、不同 shell 文本、活动细描边、右下块光标、模态无重叠/裁切；没有把历史 alpha.6 截图、旧临时探针或调用方额外修饰的进程混入本版证据。
- 边界：图像与日志验证的是一台 Windows 本机、默认受控配置、alpha.7 的 1136×729 客户区与所列键鼠序列；没有逐项覆盖高 DPI/多显示器、长时高频后台流、GUI 下真实 8 个重负载 shell、每个方向的边界钳位/所有失败退出路径、实体鼠标可访问性或布局持久化。模型单测验证 8 格上限、所有方向与比例钳制；实际鼠标拖动只在中间比例核对。扩展保留为下一轮工作，不降低或替代 M0 的其余验收。

## 3. 终端核心微基准

```powershell
cargo run --release --offline -p rustshell-term-core --example terminal_bench
```

使用无额外依赖的示例程序，构建 `rustshell-term-core` release，预热后校准样本，取 5 个样本的中位数。日期：2026-12-17。结果：

| 用例 | 每次迭代 | 有效吞吐 | 说明 |
| --- | ---: | ---: | --- |
| `new_terminal_80x24` | 20.261 us | — | 新建 80×24、回溯上限 2,000 行的终端，衡量初始化/分配成本 |
| `feed_ascii_styled_4kish` | 29.752 us | 138.5 MiB/s | 向已创建的 80×24 终端送入约 4 KiB 带 SGR 颜色的 ASCII；不再混入初始化成本 |
| `feed_ascii_styled_64k` | 466.403 us | 142.1 MiB/s | 向已创建的 80×24 终端送入约 64 KiB 带样式 ASCII，稳态吞吐与 4 KiB 样本接近 |
| `feed_cjk_styled` | 173.175 us | 166.8 MiB/s | 向已创建的 80×24 终端送入约 24 KiB 中英文、宽字符与 SGR 混合流 |
| `snapshot_200x50_styled` | 694.104 us | — | 在 200×50 终端、含样式网格上生成完整快照 |
| `frame_cycle_80x24_ascii` | 808.795 us | 2.7 MiB/s | 在 200×50 终端上反复送入 80×24 带样式 ASCII 并取快照；快照占主要部分，是核心处理路径，不是 GPU 呈现 |

解释与边界：

- 终端初始化单独计入 `new_terminal_80x24`，解析用例复用已创建的终端，避免把分配成本误算成解析吞吐。
- 这些数字**不包含** ConPTY 读写、WGSL/图形管线、字形栅格化、交换链呈现和显示延迟，不能据此声称整机交互帧率。`frame_cycle` 中快照成本占主要部分；若按这一核心路径外推，200×50 快照约 0.7 ms/次，但真实呈现还受布局与 GPU 影响，不能直接当作端到端帧时。
- 每次迭代仅用 CPU；测试机显卡较旧，GPU 性能不能由这些数字推断。
- 结果会随 CPU 频率、系统负载、编译器版本而变化；CPU 微基准用于回归对比，必须保持同一机器与测量方法。
- 后续优化应分别记录"新建终端 + 首次解析"与"已有终端稳态解析"，不要混为一谈。

## 4. 发布版 CPU 侧交互时延

脚本：[measure-latency.ps1](../scripts/measure-latency.ps1)。它启动 release 版 `rustshell-desktop.exe`，通过系统 `SendInput` 向真实窗口逐字符输入 `a`，每个 shell 收集 120 个样本；每个样本等到对应的输入帧出现，再等到 45 ms 内无新帧才发下一个字符，避免把 ConPTY/PowerShell 的尾随重绘算到下一次按键上。命令示例：

```powershell
.\scripts\measure-latency.ps1 -Samples 120 -TerminalProfile pwsh
.\scripts\measure-latency.ps1 -Samples 120 -TerminalProfile powershell
.\scripts\measure-latency.ps1 -Samples 120 -TerminalProfile cmd `
  -BurstCommand 'for /L %i in (1,1,300) do @echo %i'
```

日期：2026-12-17；同一台机器与上面的环境一致，release profile，Rust 1.100.0。启用方式是启动 release 程序时设置 `RUSTSHELL_TRACE_LATENCY=1`，程序只在 stderr 追加 `[rustshell:lat]` 行。已保存的原始 JSON 在 [docs/benchmarks](benchmarks/)：`latency-pwsh-release-20261217-161734.json`、`latency-powershell-release-20261217-161758.json`、`latency-cmd-release-20261217-161819.json`；同时包含全部帧的分布、样本明细、机器环境与命令。

### 4.1 指标定义（单位：微秒）

| 指标 | 起点 | 终点 | 包含什么 |
| --- | --- | --- | --- |
| `input_to_output` | RustShell 收到输入并把字节排入 PTY 写队列 | UI 首次消费该输入之后到达的 PTY 输出块 | 应用调度、写线程、ConPTY、目标 shell/控制台的本地回显路径 |
| `input_frame_render` | 该帧 `redraw` 开始 | `Renderer::render` 返回 `Presented` | 网格快照、布局、字形/GPU 提交与 `present` 入队；不含实际扫描输出 |
| `input_to_submit` | 同输入起点 | `Renderer::render` 返回 `Presented` | 上面两段加上应用事件循环与重绘调度，是当前可自动记录的最接近“按键到交付上屏”的指标 |
| `output_to_submit` | UI 首次消费一个输出块 | 对应帧 `Renderer::render` 返回 `Presented` | 输出泵到 GPU 提交入队；不等同于显示器实际显示 |

每个被呈现的帧只取“上一帧以来首个输出块”的起点；连续输出块合并到同一帧。未匹配到输入/输出的旧标记会在帧呈现时清除，防止启动文本或终端自动回复等无回显输出把旧按键时间错误配到后面的帧。`Presented` 仅表示 `queue.submit` 与 `queue.present` 已调用，表示显卡最终可见的 scanout/VSync 不在记录范围内。

### 4.2 120 个单键样本

| Shell / profile | n | `input_to_output` p50 / p95 / p99 / max | `input_to_submit` p50 / p95 / p99 / max | `input_frame_render` p50 / p95 / p99 / max |
| --- | ---: | --- | --- | --- |
| PowerShell 7 / `pwsh` | 120 | 589 / 1115 / 11117 / 16266 | 1773 / 3089 / 13647 / 18904 | 1141 / 2226 / 2518 / 2529 |
| Windows PowerShell / `powershell` | 120 | 592 / 1044 / 1650 / 3345 | 1695 / 3010 / 4597 / 5614 | 1063 / 2090 / 2480 / 3120 |
| CMD / `cmd` | 120 | 207 / 412 / 552 / 840 | 1427 / 2587 / 2819 / 3046 | 1109 / 2057 / 2393 / 2412 |

在本机这一组 release 运行中，三个 shell 的 `input_to_submit` p95 都低于 3.1 ms；`pwsh` 的 p99 为 13.647 ms，来自 120 个样本中的两个孤立离群点（帧 154 输入到输出 11.117 ms、帧 238 输入到输出 16.266 ms，两帧的渲染本身分别约 2.45 ms、2.53 ms），其余 118 个样本的 `input_to_output` 最大约 1.33 ms。它说明尾部会受本轮 shell/ConPTY 或系统调度停顿影响，来源不能由该跟踪区分。上一轮 120 个 `pwsh` 样本的 `input_to_submit` p99 为 3.892 ms、最大 7.259 ms，说明单轮 p99 波动明显，不应把一次结果当作固定上限。CMD 的 `input_to_output` 中位数和尾部更低，和它更轻的控制台行编辑/回显路径一致；PowerShell 的回显包含更多 shell 侧工作。这些是同一台机器上的小样本观测，不设跨机器 SLA。

### 4.3 300 行输出突发

先发送 `1..300`（PowerShell）或等价的 `for /L` 命令（CMD），随后统计最后一个带输入关联的回显帧之后的纯输出帧；PowerShell 的两套实现使用同一命令，CMD 已在独立 `cmd.exe /D /c` 中确认输出 300 行。`output_to_submit_all` 包含输入回显与突发帧，完整分位数见 JSON；突发纯输出帧：

| Shell | 纯输出帧数 | `output_to_submit` p50 | p95 / max |
| --- | ---: | ---: | ---: |
| `pwsh` | 8 | 1382 | 12494 |
| `powershell` | 6 | 1810 | 12611 |
| `cmd` | 1 | 61323 | 61323 |

解释：

- CMD 在这次运行中把突发合并在一个重绘帧里；它的单个突发帧 `output_to_submit` 约 61 ms，但应用提交该帧本身约 2 ms，其余主要时间在 ConPTY 读取/应用事件调度和输出突发到达上。PowerShell 的突发跨多帧，首帧更快、后面的帧受同一批输出持续到达影响。
- `output_to_submit_all` 的三个 shell p50/p95/p99 分别为：`pwsh` 1358 / 2600 / 12053；`powershell` 1308 / 2757 / 12552；`cmd` 1189 / 2291 / 29605。尾部受 300 行突发影响，不能当作空闲单键时延。
- 这只是 CPU 侧交付分布，不是显示器光子到光子时延；没有记录 GPU 占用、VSync、掉帧或帧呈现时间线。M0 的性能门槛仍不能只据此冻结。

## 5. 真机交互观察

| 场景 | 构建 | 观察结果 | 状态 |
| --- | --- | --- | --- |
| 打开默认 PowerShell 并显示提示符 | debug GUI 构建 | 窗口打开、ANSI 彩色提示符与内容显示正常 | 已观察 |
| 键盘执行命令 | debug GUI 构建 | 日志与截图显示 `Get-Date`、`Write-Host`、清屏等命令抵达真实 shell 并显示输出 | 已观察 |
| 微软拼音组合与提交 | debug GUI 构建 | 设置 `RUSTSHELL_TRACE_INPUT=1` 后输入 `nihao`，预编辑从 `n`、`ni` 到 `ni'hao`；空格提交后日志出现 `ime commit "你好"` 与 `send "你好"`，画面显示合成文本 | 已观察；候选翻页/取消等未覆盖 |
| 发布构建启动：默认 | release `0.1.0-alpha.1` | `pwsh` 配置启动；窗口标题更新为 PowerShell 7 可执行文件路径 + `— RustShell`，进程响应正常 | 已观察 |
| 发布构建启动：Windows PowerShell | release `0.1.0-alpha.1` | `--profile powershell` 启动；标题更新为 Windows PowerShell 可执行文件路径，进程响应正常 | 已观察 |
| 发布构建启动：CMD | release `0.1.0-alpha.1` | `--profile cmd` 启动；标题更新为 `cmd.exe` 路径，进程响应正常 | 已观察 |
| 发布构建：会话内查找 | release `0.1.0-alpha.1` | 在真实 pwsh 中生成 25 行 `rustshell search probe line N`；`Ctrl+Shift+F` 打开底部查找栏，输入 `line 2` 显示 `1/7`，第 2/20–25 行全部高亮且当前项为亮琥珀色。`Enter` 步进并首尾循环（`2/7`，继续到 `1/7`），首项 `Shift+Enter` 回到 `7/7`；输入 `zzz` 显示 `无匹配` 且清除高亮，退格 3 次恢复 `1/7`；`Esc` 后真实 shell 接受 `echo search-closed-ok` 并输出同名结果 | 已观察；手工脚本辅助，无自动化像素断言 |
| 发布构建：回溯查找 | release `0.1.0-alpha.1` | 真实 pwsh 生成 120 行，其中第 3 行为 `early-needle line 3`，该行已滚出当前视口；查找 `early-needle` 显示 `1/2`（命中命令行与历史输出），并自动回滚使第 3 行重新可见 | 已观察；核心层有独立回溯测试 |
| 发布构建：交互式 PowerShell 7 多行粘贴 | release `0.1.0-alpha.1`，SHA-256 `F35BE324…CCF2EA1C` | 系统剪贴板三条含 ASCII/中文的命令经真实 `Ctrl+V` 进入交互式 `pwsh`；Enter 前 shell 已写出 `PASTE_OK_LINE_1` 与 `你好 PASTE_CJK_2` 两行，Enter 后标题变为 `PASTE_OK_INTERACTIVE — RustShell`；最终脚本矩阵连续 3 次正常退出、退出码 0、stderr 空 | 已观察；未进入括号模式，报告在 Enter 前已出现，见 2.4 |
| 发布构建：Windows PowerShell 交互式粘贴 | 同上 | 真实 `Ctrl+V` 后、Enter 前报告已由 Windows PowerShell 写出，标题标记仍为假；Enter 后标题变为 `PASTE_OK_WINDOWS_POWERSHELL — RustShell`，两行 ASCII/中文核对一致，正常退出；3 次 `status=ok`、退出码 0、stderr 空 | 已观察；5.1 / PSReadLine 2.0.0，小载荷原始 CR，非括号交互或 CMD，见 2.4 |
| 发布构建：CMD 交互式粘贴 | 同上 | `chcp 65001`、两条含 ASCII/中文的追加命令及 `title PASTE_OK_CMD` 经真实 `Ctrl+V` 进入 `cmd.exe /D /Q`；Enter 前报告已存在、标题标记未出现，Enter 后标题更新；3 次 `status=ok`、退出码 0、stderr 空 | 已观察；真实 CMD 写出 UTF-8 报告，小载荷原始 CR，见 2.4 |
| 发布构建：Git Bash 括号多行粘贴 | 同上 | 真实剪贴板三条含 ASCII/中文的 bash 命令；最终脚本矩阵 3 次均为 Ctrl+V 后、Enter 前报告不存在，Enter 后报告两行与标题 `PASTE_OK_GIT_BASH` 均出现，正常退出；早先同路径 `RUSTSHELL_TRACE_INPUT` 跟踪显示 `ESC[200~ … ESC[201~` 后才独立发送 Enter | 已观察；真实 Readline 括号小载荷，跟踪是旧版脚本独立证据，不等于 16 MiB；截图提示符装饰存在方框字符待定位，见 2.4 |
| 发布构建：双击选词/三击选行 | release `0.1.0-alpha.1` | 真实双击 `BRAVO` 后 `Ctrl+C` 得到精确单词；真实三击第三行后 `Ctrl+C` 得到整行；无选择再按 `Ctrl+C` 仍抵达真实 PowerShell 并触发正常退出 | 已观察；脚本驱动真实 release 窗口，见 2.3.1 |
| 发布构建：应用鼠标上报 | release `0.1.0-alpha.1` | 专用鼠标探针开启 SGR 1006；真实左/右/中键、跨格拖动、上下滚轮被编码为 26–27 个 SGR 事件（12 个拖动事件），探针收到 269/281 字节并正常退出 | 已观察；真实输入到专用探针，非第三方应用兼容矩阵，见 2.3.2 |
| 发布构建：滚轮回溯与 Shift 旁路 | release `0.1.0-alpha.1` | 真实滚轮输入驱动普通会话到达历史顶部 offset=129 再回到底部 offset=0；鼠标上报会话中未修饰滚轮仅向子进程交付 2 个 SGR wheel-up 且不动本地视口，Shift 滚轮本地到达偏移 130 并回到 0、不泄漏滚轮报告。两轮截图、诊断与探针报告一致 | 已观察；专用 pwsh fixture 与专用探针，非第三方 TUI/全部修饰键，见 2.7 |
| 发布构建：多标签会话 | release `0.1.0-alpha.1` | 两轮均由真实系统键盘/鼠标驱动三个独立交互式 pwsh：不同 PID、后台标签完成后报告、`Ctrl+Tab`/`Ctrl+Shift+Tab`/`Alt+1`/`Alt+2`/点击切换、运行中关闭的取消与确认、中键关闭后台标签、最终退出码 0；两轮各 20 项检查通过，截图显示标签文字/活动态、标题更新及最后恢复单会话布局 | 已观察；脚本与真实输入，覆盖 3 个顺序标签，非完整 FR-02，见 2.8 |
| 发布构建：标签拖拽重排 | release `0.1.0-alpha.1`，SHA-256 `4EA40220…F2076098A` | 真实系统鼠标把活动 ALPHA 从槽 0 经槽 1 拖至槽 2，保持原 PID 与激活；后台 CHARLIE 从槽 1 拖到槽 0 并保留原 PID。重排后为 CHARLIE、BRAVO、ALPHA，实际点击中/右槽与各原 shell 的报告相符，额外点击不改变顺序；两轮各 14 项检查通过、正常确认退出、退出码 0、stderr 无预期内容、三个子进程回收 | 已观察；脚本与真实鼠标拖动，三标签可见槽位，不含拖出/溢出/高 DPI，见 2.14 |
| 发布构建：标签键盘重排 | release `0.1.0-alpha.1`，SHA-256 `D57B1725…B2868B831` | 真实系统 `Ctrl+Shift+←/→` 把活动 CHARLIE 从槽 2 移至槽 0，原 PID 与活动归属保持；两端各多按一次同向键，应用实际收到第三次左键与第二次右键但不移动、不环绕；`Ctrl+Tab` 后把后台 ALPHA 右移一槽，再以真实点击核对 BRAVO/ALPHA 原 shell。两轮各 17 项检查通过、恰 3 次键盘重排和 3 次原 shell 报告，正常确认退出、退出码 0、无预期外 stderr、三个子进程回收 | 已观察；脚本与真实主键盘扩展方向键，三标签可见槽位，不含溢出/拖出/高 DPI/模态组合，见 2.15 |
| 发布构建：可选光标闪烁 | release `0.1.0-alpha.1`，SHA-256 `0108B58C5991DC32214B44F2DF426EBBCE1D1E158726EFEAEEC1E9CAD33A12A8` | 全新隔离配置默认关闭，1.8 s 静止帧 `2 → 2`、无闪烁呈现；真实键盘打开第六项并持久化，重启后自动闪烁，实际提交的切换间隔为 `529.567–531.336 ms`；隐藏时真实 Shift 输入使下一提交帧恢复可见，下一次隐藏延后约 530 ms；隐藏/可见截图像素不同且输入恢复后哈希回到可见帧。模态打开及禁用后各 1.5 s 无新增帧或闪烁呈现；两轮 19/19、每轮两个进程均退出码 0、无预期外 stderr | 已观察；真实系统输入、隔离配置与提交遥测，默认块光标/单标签 pwsh/100% DPI/短时，不是 GPU 或长时耐久测量，见 2.16 |
| 发布构建：本地键盘回溯与输入回底 | release `0.1.0-alpha.1`，桌面 SHA-256 `3CA2C68A3F2F109A4A2DC3AE864003DA9755FEA5F0C4F4D1F9B37C1A3F098DCC`，探针 `32F3C938…9CB4A3` | 无鼠标上报的原始探针保留 129 / 130 行历史，真实 `Ctrl+Shift+PageUp/PageDown/↑/↓/Home/End` 与 `Shift+PageUp/PageDown` 共九次动作全部被应用本地处理，翻页、逐行、首尾偏移正确且不泄漏按键；真实粘贴 `q` 将 offset 34 自动归零，探针仅收到 1 字节 `0x71` 和终止 Enter，随后正常退出。两轮各 18/18、截图阶段哈希与退出状态一致 | 已观察；专用探针、普通屏幕、默认块光标与 100% DPI；不含鼠标上报/备用屏/全套 TUI，见 2.17 |
| 发布构建：运行中回滚缓冲上限 | release `0.1.0-alpha.1`，桌面 SHA-256 `28069490F14A91C2CABC435DA88C3FAC3997DF32D68CE8FDFBF2633ED759F4EF`，探针 `DB10DF4E…BF3E3C7` | 真实七项面板把新会话的 `scrollback=1500` 调到 `500`，磁盘保存后活动历史当即由 `1500` 裁到 `500` 且仍可到顶；逐次提高到 `1500/2500` 时实际历史保持 `500`。真实粘贴 `m` 让探针再输出 1200 行，历史随真实输出增至 `1701`，输入使偏移 `500→0`，探针只收到 `m` 和终止 Enter（`6d0d`）。再次降低上限即时裁到 `1500`、`500`；重启同配置实际历史只有 `500`，再经面板升至 `2500` 保存后，本进程仍为 `500`。两轮各 18/18、两进程退出码 0、未强制、无预期外 stderr、无残留 | 已观察；真实面板、隔离配置、专用探针与截图，单标签/普通屏/100% DPI；核心另覆盖备屏、选择和缓存，非完整 FR-08 或极端容量压力，见 2.18 |
| 发布构建：新标签终端配置选择器 | release `0.1.0-alpha.1`，桌面 SHA-256 `AC4A4F3FC8E4304EF56AB353DBEB3036A394DEB5FDFB0F356AE628368C9F1778`，探针 `DB10DF4E…BF3E3C7` | 真实 `Ctrl+Shift+N` 打开三项隔离配置并预选当前 Alpha；上下键循环、`Home/End` 跳转。模态下真实 `X` 由窗口吸收；`Esc` 取消后对原 Alpha 发 `Ctrl+F12`，其完整原始报告仅 7 字节结束标记、无 `x` 字节，正常退出后标签与报告保留。重开仍预选 Alpha，选 Beta 启动独立真实探针；Beta 上重开预选 Beta，取消后同一进程存活；再从 Beta 经选择器确认及 `Ctrl+Shift+T` 新建另一个独立 Beta，而非默认 Alpha。`Alt+1` 回保留的原 Alpha 标签，退出提示与原始报告可见。两轮各 26/26、13 条选择器事件、实测 DPI 96、八张截图；Alpha 由结束标记正常退出，应用与两个运行中的 Beta 正常退出，全部回收、无强制、无预期外 stderr | 已观察；真实系统键盘与标题栏聚焦、原始 VT 报告/原生确认，短配置名、单标签起步到三标签、100% 缩放；Alpha/Beta 为同程序不同参数，Gamma CMD 仅列出未启动。未测鼠标点选、其他程序类型、高 DPI，非完整 FR-02 或配置管理，见 2.19 |
| 发布构建：字体族切换与真实回滚 | release `0.1.0-alpha.1`，桌面 SHA-256 `BFE5F260C89C546778823CB45BF4743BE7870095C4267DF2B3314823CFDE7601`，探针 `DB10DF4E…BF3E3C7` | 隔离默认 `Cascadia Mono` 经系统后备实测宽度 `13.469`/行高 `20`；真实 `Ctrl+,`/`End` 打开八项面板，只读配置上的 `→` 报真实 `os error 5`、回滚旧字体与配置字节。恢复可写保存 `Consolas` 后宽度实测 `8.247`、再保存 `Courier New` 宽度 `9.001`、行高保持 `20`；`Enter` 不触发字体确认。`Esc` 后可见新字形，重启新探针尚未输入就报告保存字体及相同度量；两轮各 25/25、实测 DPI 96、八截图、两进程正常退出/回收、无强制、只读失败外无预期外 stderr | 已观察；真实字体库 13 个等宽族名、本机实际应用三种字体、一个普通标签/默认块光标/100% DPI；不保证每个族名等宽或字形完整，未验多标签、CJK/兜底、高 DPI 或 GPU 故障，见 2.20 |
| 发布构建：内置配色预设与现有终端重着色 | release `0.1.0-alpha.1`，桌面 SHA-256 `B5AE364F…DECE44F71` | 隔离受控 `pwsh` 样例输出文字与六段 ANSI 48 色块；真实 `Ctrl+,`/`End`/`→` 打开九项面板、暗色→亮色→高对比度→暗色依次保存并即时重着色现有画面，`Esc` 后暗色客户区恢复初始哈希；真实 `←` 回绕高对比度后退出。同配置重启直接为高对比度，再切亮色、高对比度，最终磁盘高对比度。每轮 43/43，两应用/两样例退出码 0、回收、无强制、无预期外 stderr；精确 RGB 计数见 2.21 | 已观察；三套内置预设与一个受控样例、默认前景/背景及六段 48 色，核心另覆盖语义/truecolor；未逐色 GUI、真机多标签/parked、备用屏或 GPU 压力，见 2.21 |
| 发布构建：固定容量标签窗口与边缘箭头 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `EE69256B…4129F752`，原始探针 `9FA18D…FB7AF9A7` | 隔离配置只运行真实 `tab-label` 原始探针；七次真实新建得到七个独立 PID，客户区 `1,120` 像素时稳定容量五槽。第七项活动只左箭头；真实点击隐藏路由至第二项、窗口平移到第二至第六项并双箭头；只有该隐藏项经 `Ctrl+F12` 写七字节结束标记并退出，标签保留。右箭头回第七项，`Ctrl+Tab` 回绕到第一项只右箭头；点击可见槽位、连续 `Ctrl+Tab` 到第六项使窗口最小右移一槽、`Alt+1` 回隐藏首项均命中预期标题/PID；非活动已退出项中键关闭保留其余进程与首项活动。真实拖第七项两槽依次 `from=5 to=4`、`from=4 to=3`，最终顺序 `[1,3,4,7,5,6]`，点击第四槽命中第五项。两轮各 32/32、十张 PNG、箭头底色 836/0 像素核对、全部正常退出回收，无预期外 stderr | 已观察；同一控制台探针程序、ASCII/PID 短标签、七项/一次关闭与拖拽、`100%` DPI/单窗口宽度，非完整 FR-02，见 2.22 |
| 发布构建：本地清空回溯 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `54C0BAE0…6A5E69B08`，原始探针 `A82BAA45…69C7092A` | 隔离配置运行真实 `scrollkeys` 原始探针，真实 `Ctrl+Shift+Home` 到非空历史顶部（run1 偏移/历史 `130/130`，run2 `129/129`），`Ctrl+Shift+K` 后偏移/历史均为 0，重复清空 `changed=false`，空历史顶部仍为 0；真实粘贴 `q` 后等待无报告，真实 Enter 使探针报告唯一字节 `hex=71` 并正常退出，第二 Enter 关闭 release。每轮 13/13，退出码 0、无强制、stdout 空、无预期外 stderr，实时基线/清空/重复/空顶部 PNG 同轮同哈希；首次清空与重复清空 `changed`、后继 Enter 和最终报告见 2.23 | 已观察；普通屏单标签、无鼠标上报、受控探针、当前默认缩放、短时；备用屏由核心测试覆盖，真实鼠标选择/模态/并发输出/长时内存未在 GUI 矩阵中验证，见 2.23 |
| 发布构建：可选右键粘贴与保存重启 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `9D6D55B3…E169918B`，原始探针 `A82BAA45…69C7092A` | 隔离配置默认 `right_click_paste=false`、`copy_on_select=false`；真实右键后无报告、无粘贴发送、剪贴板未改、子进程仍活。真实 `Ctrl+,`/`End`/`Enter` 把十项面板中的右键粘贴保存为开，未向探针发送字节；`Esc` 后一次真实右键仅一条括号粘贴发送，原始探针收到规范化 60 字节且 FNV-1a `b1e3b6ee735e1411`。正常退出、重启无需输入已载入开值，再次右键得到同样发送与正文报告；两轮各 23/23、九个截图、两应用与两探针均正常退出回收、退出码 0、强制关闭 false、stdout 空、无预期外 stderr | 已观察；文本剪贴板、括号原始探针、普通活动单标签、默认 DPI 96、短时；未逐项实机覆盖应用鼠标上报/Shift 旁路、备屏、模态/标签、其它鼠标键、空/不可读/超大剪贴板，见 2.24 |
| 发布构建：键盘字号缩放与回滚 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `4B45F541…156D2D4`，原始探针 `A82BAA45…69C7092A` | 两轮各 `34/34` 项检查为真、DPI 96、两进程退出码 0、全部子进程回收。隔离默认字体 `15 pt` 实测 `13.469×20.000`；只读配置上真实 `Ctrl+=` 报 `saved=false` 并保留字号/布局/配置字节；恢复可写后 `16/17 pt` 依次保存重建为 `14.367×21.000`、`15.265×23.000`，`Ctrl+-` 回 16、`Ctrl+Shift+=` 到 17、`Ctrl+0` 回 15、最终增至 `18 pt` 即 `16.163×24.000`。真实 `Ctrl+F12` 让受控原始探针正常结束，只报告七字节 `1b5b32343b357e`；第二进程启动即读回 `18 pt` 与同布局、零条缩放事件，真实 `Ctrl+,` 仅打开显示该字号的十项面板。每轮十张 PNG，同轮同字号客户区像素一致；未覆盖全键盘别名、极端/小数真实 GUI、长按、多标签/高 DPI/GPU 故障注入 | 已观察（脚本与真实输入，见 2.25）；不标完整 FR-12 或 M0 |
| 发布构建：Windows Terminal 配置导入 | release `0.1.0-alpha.1`，最终 `rustshell-config.exe` / `rustshell-desktop.exe` | 读取本机真实 WT JSONC 到隔离目标：预览退出 0、不创建目标；`--write` 保留源哈希并写候选；报告 2 个静态终端导入、6 个动态终端跳过、13 项未支持、7 项注意；用导入的 CMD GUID 启动 release GUI，真实键入 `echo RUSTSHELL_IMPORTED_PROFILE_OK` 后截图与输出一致，`exit` 后正常关闭退出码 0、stderr 空 | 已观察；真实配置的静态子集 + 合成全字段夹具；不是完整 WT schema/兼容性，见 2.9 |
| 发布构建：Windows Terminal 图形导入预览、保存候选与重启加载 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `0018E912094C9C18DED7923C7E84686B34361AEB1374FC1CDFBC826635482019` | 两轮各 `40/40` 项检查为真、两次桌面退出码均 0；真实 `Ctrl+,`/`End`/`Enter` 打开受控静态 JSONC 的只读预览（已导入 8、未支持 8、注意 3），真实翻页/取消，再预览并显式保存；取消不改配置，Windows Terminal 源前后哈希一致，保存后当前终端仍用旧渲染、新标签选择器列出导入项并启动一个新真实探针，重启直接加载 `Consolas 16 pt`、自定义深蓝主题与导入终端。保存后的两 RustShell 与三受控 shell 均退出/回收，无意外 stderr。精确字段、颜色计数与限制见 2.26 | 已观察（脚本与真实系统输入）；受控静态 fixture、单窗口，结果未单独记录 DPI；不覆盖完整 WT schema、动态 source、写入失败回滚或热切换 |
| 发布构建：自定义调色板逐通道编辑与重启读回 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `EE5D771F7060AF9F481C7FAF2027F15307147205225D473ED2895DF2E1532B6C`，原始探针 `A82BAA45…69C7092A` | 两轮各 `32/32` 项检查为真、status ok/passed true、两应用与其受控样例均退出码 0 并回收、无预期外 stderr。隔离受控样例显示文字与 SGR 41–46 色块；真实 `Ctrl+,`/`End`/`Enter` 打开第十二行“自定义颜色”的独立十行滚动编辑器。`→` 把前景 R `f0→ff` 钳制为 `#fff0fa`，切换 G 后 `←` 把 ANSI 1 G `6c→5c` 为 `#e05c75`，切回 R 后 `→` 把 ANSI 2 R `98→a8` 为 `#a8c379`；每次仅所选颜色变并即时原子保存、`theme applied` 重着现有终端，其它角色/光标/选区与配置其它项保持。返回设置显示“配色：自定义”，重启无新应用事件而终端已呈现新 RGB，重开编辑器读到保存值，再退出回收。每轮 12 张真实整窗 PNG，颜色计数和精确字段见 2.27 | 已观察（脚本与真实系统输入）；默认暗色起点、普通单标签、默认块光标、一个样例的跨预设前景与两个 ANSI 角色，结果未单独记录 DPI；其它角色/通道循环为单测，无真实保存失败注入、直接色值/颜色选择器、主题导入导出或多标签压力 |
| 发布构建：自定义颜色十六进制直接录入与重启读回 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `ADFB856DC4189C4A426CEC5AF1433BD3A718965D3645C29949BB32D1D31929F3`，9,179,136 字节 | 两轮各 `43/43` 项为真、status ok/passed true；真实隔离副本启动受控 `pwsh` 多色样例，两个真实 RustShell 及各自真实样例均退出码 0 并回收、无预期外 stderr。真实 `Ctrl+,`/`End`/`Enter`/`E` 后逐键大写 `20C0D0` 提交保存为 `#20c0d0`，等价大写提交无写入/无重着色；`F2` 开 ANSI 1 草稿，`G` 与两位串分别触发字符/位数错误且无写入，清空后三位 `3A6` 保存为 `#33aa66`；ANSI 2 草稿中 →/Tab 不改选、不提交，六位 `abcdef` 保存为 `#abcdef`；ANSI 3 `#ab` 按 Esc 仅取消草稿并保留旧色。三次有效保存各即时 `theme applied`，重启零重放并读回三值。实际 RGB：新前景 `#20c0d0` 从 0→280，旧前景与光标色 `#f0f0fa` 从 540→260；红/绿旧各 4,320→0，新 `#33aa66`/`#abcdef` 各 0→4,320，未改黄仍 4,300；两轮计数相同。保留 23 张 PNG、配置、样例、stdio 与 result 共 30 文件/轮，详见 2.28；不含拾色/粘贴整串/全角色/故障注入 | 已观察；真实键盘与受控样例的有限角色/错误路径，不替代完整 FR-12 或 M0 |
| 发布构建：按角色还原编辑器入口快照 | release `0.1.0-alpha.1`，最终桌面 SHA-256 `BA73AED5B47FF257D650372583AB2ADB39D31143170DF0B906496E0AF2DD7551`，9,182,208 字节 | 两轮各 `37/37` 项为真、`status=ok`/`passed=true`；两桌面与两受控真实样例均正常退出并回收、退出码 0、stdout 空、预期外 stderr 空；结果未单独记录 DPI。逐次核对前景加值后 `R` 恢复入口色、重复无操作、ANSI 1/2 分别改色后逐角色还原且保留另一个自定义角色、全部恢复暗色预设、草稿内真实 `R` 被拒绝而非触发还原、取消后浏览态 `R` 无操作；两轮各 6 条现有终端 `theme applied`，最终规范化配置 1,334 字节、重启后只读且再次等价还原无写入；18 张 PNG 两轮逐字节一致，三时刻颜色计数核验最终恢复入口配色（见 2.29） | 已观察；单标签/暗色入口，前景及两个 ANSI 角色 G 通道实机，非整主题事务或全角色矩阵 |
| 发布构建：内联设置面板 | release `0.1.0-alpha.1`，SHA-256 `A45D6496…D67FAFC5` | 真实 `Ctrl+,` 打开底部面板；系统按键分别把字号 `15→16`、行高 `1.34→1.39`、光标 `block→beam`、选中即复制 `false→true`，逐次从磁盘读回；`Esc` 关闭后原 `pwsh` 由真实 `Ctrl+V`、`Enter` 执行命令并写出 `SETTINGS_SHELL_OK`；退出后重启并重新打开面板，截图仍显示相同四项值。连续两轮退出码 0、stderr 空 | 已观察；脚本与真实键盘/剪贴板，仅单会话、100% DPI 和五项设置中的四项实际调整，见 2.10 |
| 发布构建：修饰键命名键协议 | release `0.1.0-alpha.1`，桌面 SHA-256 `F35BE324695E67FCE2001109F29E63D959AA0B49021938B2CA4F14C0CCF2EA1C` | 真实 `SendInput` 向原始 VT 探针发送 13 组命名键组合与 `Ctrl+F12` 结束标记；两轮均收到 86 字节、十六进制 172 字符逐字节等于期望（方向键 Ctrl/Shift/Ctrl+Shift、Home/End/Delete/PageUp/PageDown/F1/F5/F12），探针正常退出，应用随后 `Enter` 正常关闭，退出码 0、stderr 空；截图可读 | 已观察；脚本与真实系统输入到专用探针，非完整快捷键或 shell 编辑语义矩阵，见 2.11 |
| 发布构建：xterm 焦点上报 | release `0.1.0-alpha.1`，桌面 SHA-256 `E614C4E4…1FDE340`，探针 `F86D3FFA…EA3F6CC` | 两轮均在应用与独立窗口之间真实来回切换焦点；启用模式 `1004` 的原始探针各收到 12 字节 `1b5b4f1b5b491b5b4f1b5b49`（out、in、out、in），与四处应用诊断一致；前台判定全部匹配，探针退出后第二枚真实 Enter 使应用正常退出，两个进程退出码 0、无强制结束；截图可读 | 已观察；单会话、100% DPI、真实系统焦点与专用探针，仅覆盖基础焦点入/出，未验证多标签/其他模态组合，见 2.12 |
| 发布构建：窗口缩放 | release `0.1.0-alpha.1` | 真实顶层窗口缩放到 `936×599` / `1256×819`、最大化到 `1904×1072`、还原到 `1256×819`，再由系统鼠标输入拖右下角到 `1106×735`。完整生命周期连续两轮 `status=ok`，两轮各有 24 个一致的 ConPTY 尺寸事件，最终网格 `79×33`，截图、探针报告与退出状态相互一致 | 已观察；`MoveWindow` + `ShowWindow` + 系统鼠标输入，见 2.5、2.6；无手工实体鼠标、高 DPI 或多显示器覆盖；1920×1080 屏幕下 100% 缩放 |
| 发布构建：静止窗口空闲 CPU 与重绘 | release `0.1.0-alpha.1`，焦点重绘修复后的二进制 | 20 s 预热后连续运行 300 s，61 个 5 s 样本全部响应；帧计数从 3 保持为 3，静止期间零新提交，进程 CPU 时间增加 0.25 s，相当于单逻辑核平均 0.08331%；`WM_CLOSE` 经运行中确认框正常退出，stderr 为空 | 已测量 5 分钟；仅进程 CPU、样本与呈现提交，不是直接 GPU 计数器或耐久结论，见第 8 节 |

发布构建启动冒烟中，两次默认 `pwsh` 启动约 2 秒后的 WorkingSet 分别约为 153 MiB 和 145 MiB。这是少量启动样本，含进程初始化与 shell 首次提示符，不代表稳态或长稳内存。

发布构建冒烟用脚本启动进程、等待窗口句柄出现并检查标题/响应状态，再关闭窗口。会话内查找冒烟通过 Win32 真实键盘输入驱动发布版窗口，并用 `PrintWindow` 截取窗口表面核对画面与计数器；这不是自动化 GUI 测试套件。时延脚本已在 release 版用真实系统键盘输入分别向 `pwsh`、`powershell`、`cmd` 输入回显字符、发送 `Ctrl+C`、执行一个 300 行输出命令并输入 `exit` 退出（`cleanup=shell-exit`）；它不核对 ANSI 颜色、长任务中断后的完整状态或窗口画面。系统剪贴板 `Ctrl+V` 到括号探针已由 `smoke-bracketed-paste.ps1` 在 release 版验证（见 2.2），但目标仍是非交互探针。鼠标拖选、双击选词、三击选行、`Ctrl+C` 复制和再次 `Ctrl+C` 透传已由 `smoke-selection-copy.ps1` 验证（见 2.3、2.3.1），外部应用粘贴仍未覆盖；应用鼠标上报已由 `smoke-mouse-reporting.ps1` 在 release 版验证到专用探针（见 2.3.2）。`smoke-interactive-paste.ps1` 在 release 中验证了真实 PowerShell 7、Windows PowerShell、CMD 的原始 CR 多行粘贴与 Git Bash 的括号模式多行粘贴（见 2.4）：最终脚本矩阵四种 shell 各连续 3 次、共 12 次通过，均检查 shell 自己写出的报告、Enter 前后标题与正常退出；Git Bash 的括号模式不代表 PowerShell/CMD 也启用该模式。窗口缩放与完整生命周期已由 `smoke-resize.ps1` 在 release 版经真实顶层窗口、ConPTY 尺寸事件和截图核对（见 2.5、2.6）；`smoke-scrollback.ps1` 在 release 版用真实滚轮输入核对普通会话回溯、回底、应用上报和 Shift 本地旁路（见 2.7）；`smoke-tabs.ps1` 在 release 版用真实键盘和鼠标核对三个独立 shell 标签的新建、后台完成、切换、关闭确认、中键关闭与正常退出（见 2.8）；`smoke-tabs-reorder.ps1` 在 release 版默认以真实系统鼠标拖动活动/后台标签跨槽位，并核对重排后的原 shell PID、报告、点击路由与正常退出（见 2.14）；其 `-InputMode Keyboard` 在最终 release 上另跑两轮，用真实系统修饰方向键验证活动标签左右相邻移动、两端保持原顺序与活动会话、原 shell PID 报告和点击路由（见 2.15）；WT 配置导入由 `config_cli` 集成测试、本机真实配置隔离导入以及导入 CMD 的 release GUI 真实键入闭环核对（见 2.9）；`smoke-settings-panel.ps1` 在 release 版用真实键盘调整设置、逐项核对磁盘写入、关闭后原 shell 执行命令以及重启后重新打开面板，连续两轮通过（见 2.10）；`smoke-keyboard-protocol.ps1` 在 release 版以真实修饰键输入向原始 VT 探针交付两轮一致的 86 字节序列（见 2.11）；`smoke-focus-reporting.ps1` 在 release 版与独立窗口之间真实切换前台焦点两轮，启用模式 `1004` 的探针每次收到 out/in/out/in 共 12 字节，应用随后由 Enter 正常关闭（见 2.12）；`smoke-cursor-blink.ps1` 在最终 release 上以两份独立隔离配置、真实键盘/剪贴板和实际提交遥测连续两轮验证默认关闭静止、开启保存与重启闪烁、输入恢复可见、截图像素回到可见帧、模态暂停及禁用后静止（见 2.16）；`smoke-viewport-keys.ps1` 在最终 release 上用真实键盘导航、原始探针和视口截图连续两轮验证正常屏幕键盘回溯、九次动作无原始泄漏及粘贴 `q` 自动回底（见 2.17）；`smoke-scrollback-limit.ps1` 在最终 release 上以真实七项设置面板、隔离探针、磁盘回读与重启连续两轮验证调低即时裁剪、提高不造历史、新输出在容量内增长、再次裁剪、输入归底与最终退出（见 2.18）；仍待覆盖的是高 DPI/多显示器、手工操作手感与选区/光标对齐。发布版的完整键盘与 IME 交互复测、交互式 shell 的括号大粘贴、WSL 等仍按下节清单执行，Git Bash 提示符方框字符另待定位。一次用 `SendKeys` 向 release CMD 发送文本时，系统处于中文输入法模式，输入进入预编辑而非直接执行，因此没有把该尝试计作命令执行通过。`smoke-font-settings.ps1` 在最终 release 上以真实键盘、隔离只读配置与原始探针连续两轮核对字体族循环、可写后成功重建和落盘、保存失败回滚、应用后画面及同配置重启读回（见 2.20）；`smoke-theme-settings.ps1` 另在最终 release 上以真实键盘操作九项面板、受控 RGB 样例、精确像素统计、磁盘回读和同配置重启连续两轮核对内置配色与现有终端重着色（见 2.21）；其余字体族/自定义主题及高 DPI 组合仍待覆盖。

`smoke-profile-picker.ps1` 在 release 版上以真实系统快捷键、方向导航、字母输入与确认，核对三项终端配置选择器的预选、环绕/跳转、模态字符隔离、原始报告无泄漏、非默认配置独立进程启动，以及 `Ctrl+Shift+T` 从当前标签继承所选 Beta 配置。它不读写剪贴板，主窗口存活时实测 DPI 96，两轮各 26 项（见 2.19）；仍不能替代实体键鼠手感、高 DPI、其他程序类型或完整 shell 兼容矩阵。

`smoke-tab-overflow.ps1` 以隔离配置与七个真实原始探针驱动固定容量标签窗口，核对真实新建/切换/中键关闭、两端箭头出现与真实命中、隐藏模型路由、活动项自动平移、退出后标签保留及拖拽重排后的点击归属。它读取发布版运行诊断和带 PID 的就绪/结束报告，并从截图像素核实箭头可见性；两轮各 32 项，实测主窗口 DPI 96、客户区 1120 像素、稳定五槽（见 2.22）。边界是一个探针程序和短英文 PID 标签、七项及一次关闭/拖拽，不外推连续像素滚动、自动缩窄、拖出或持续高频输出压力。

`smoke-clear-scrollback.ps1` 在隔离配置中只启动一个无鼠标上报的原始 `scrollkeys` 探针，以真实系统按键先导航到保留历史顶部，再执行本地清空、重复清空与空历史顶部，核对新清空诊断、实时视口/历史计数、子进程存活、真实 `q`/Enter 后唯一原始字节、同轮截图哈希及正常退出；两轮各 13 项（见 2.23）。它验证的是普通屏幕已保留历史的释放与返回实时底部，不覆盖备用屏实机、真实鼠标建立选区后的清空或内存回收量化。

`smoke-right-click-paste.ps1` 用隔离配置、真实系统右键和键盘、共享 Windows 剪贴板及原始 `bracketed` ConPTY 探针，核对默认忽略、十项面板开启并保存、第一次和重启后各一次右键的唯一括号发送及 60 字节原始报告。两轮各 23 项、实测 DPI 96、每轮九张 PNG；它不依赖截图 OCR 判定输入，且不是完整终端剪贴板/鼠标语义矩阵（见 2.24）。

`smoke-font-zoom.ps1` 以隔离配置、真实系统 `Ctrl+=/-/0`、只读保存失败及两个真实原始按键探针验证本地字号缩放、GPU 重建后单元度量、截图及客户区像素、保存与重启读回。两轮各 34 项，窗口 DPI 96，原始探针只收到全部结束标记；证据是默认字体、块光标、普通单标签且整数字号 15–18 pt 的短时路径。它不证明小数/极值 GUI、多标签 parked 同步、备用屏、高 DPI、连续长按、GPU 重建失败注入或长时间性能（见 2.25）。

`smoke-theme-editor.ps1` 以隔离配置、真实受控多色 `pwsh` 样例、真实键盘、整窗 PNG、受控 trace、精确 RGB 计数、配置字节与进程重启，验证第十二项进入自定义调色板、逐通道步进、原子保存与即时重着色。两轮各 32 项，分别对已落盘的前景 `#fff0fa`、ANSI 1 `#e05c75` 与 ANSI 2 `#a8c379` 核对显示及重启读回；它不替代其它 17 个角色的真机验证、直接色值/拾色器、失败注入、多标签或长时间性能（见 2.27）。

`smoke-theme-reset.ps1` 直接驱动最终 release 桌面与受控真实多色 PowerShell 样例，读取隔离设置、应用诊断、整窗 PNG、逐阶段配置哈希与重启后的只读检查；两轮各 37 项、18 张跨轮同字节 PNG，核对单角色还原到入口色、保留其他已提交修改、重复等价无操作、草稿中 `R` 作为非法字符拒绝、取消与重启只读。它不替代整主题多步历史、其余 17 角色真机、多标签停放、高 DPI 或长时压力（见 2.29）。

`smoke-theme-history.ps1` 直接驱动最终 release 桌面与隔离配置下的受控真实多色 `pwsh` 样例，通过真实系统键盘完成步进、整主题撤销/重做、只读保存失败、新分支、草稿隔离、关闭重开与重启，核对 trace、磁盘 SHA、像素计数和正常进程退出。两轮各 40/40，只覆盖单窗口/单标签的有限历史，不是 32 步或全角色真机矩阵（见 2.30）。

`smoke-gpui-chrome.ps1` 驱动独立的 GPUI 发布构建与受控真实 `pwsh` 样例，通过真实系统鼠标和键盘验证无浅色 caption 的深色自绘标题栏、设置按钮与 `Ctrl+,` 应用级快捷键、最大化/还原、最小化恢复和关闭。两轮各 32/32，覆盖最大化后的标题栏与窗口控制修复路径；旧桌面壳的测试与证据保留在下面，不能当作 GPUI 主线的覆盖记录（见 2.32）。

`smoke-gpui-spacex.ps1` 进一步以真实原生输入驱动 SpaceX 黑白重构后的两个独立发布进程，两轮各 34/34 项检查通过。它核对标题栏无浅色 caption、黑/冷白文字与发丝线的精确像素、未先聚焦终端即可用 `Ctrl+,` 打开单色设置弹层、真实鼠标重新打开、键盘步进字号并保存、最大化/还原、最小化后系统恢复仍可操作及正常关闭回收。完整窗口图与实屏图互补；实屏中可能出现的任务栏缩略浮卡不是应用界面。证据见 2.33。

`smoke-gpui-drag.ps1` 以真实系统渐进指针拖动最终 release 的自绘标题栏，核对原生窗口矩形精确位移、反向返回、双击最大化、最大化标题栏拖动恢复，以及之后 `Ctrl+,`、鼠标设置、真实键盘输入和正常退出回收。两轮各 26/26 并与上一轮候选构建字节区分；证据以窗口矩形、事件和确认文件为主，PNG 为辅助（见 2.34）。


## 6. 待执行的人工验收清单

每项记录构建版本、shell、DPI/显示器和输入法，并保留失败时的日志或截图。未勾选前在里程碑中保持未完成。

1. 分别在 default `pwsh`、`powershell`、`cmd` 发布版中输入命令、查看彩色输出、按 `Ctrl+C` 中断长任务并 `exit`。
2. 若 WSL 可用，启动 `wsl`，运行 `printf` 颜色和 `stty size`，调整窗口大小后再次核对；不可用则标注环境不适用。
3. 拖动选择多行中英文，复制到记事本/外部编辑器；在 CMD 与 PowerShell 中粘贴多行文本；确认 `Ctrl+C` 有/无选择的不同行为。自动化已覆盖拖选三行中英文、一次 `Ctrl+C` 复制进系统剪贴板、选择清除后再次 `Ctrl+C` 抵达真实子进程（见 2.3）；系统剪贴板真实 `Ctrl+V` 进入交互式 PowerShell 7、Windows PowerShell、CMD 与 Git Bash 的小载荷多行中英文粘贴已通过最终脚本矩阵（见 2.4）。RustShell 选区复制后直接粘贴进外部编辑器、手工粘贴与不同 IME/版本组合仍须记录。
4. 用微软拼音输入中英文混合内容、翻页选词、Esc 取消、提交后立即回车；再测一次切换英文键盘后的物理键入。修饰键到命名键的字节编码另有自动真机证据：release 脚本两轮核对 13 组 Ctrl/Shift/Alt 组合与结束标记（见 2.11）；焦点入/出另有真实窗口切换验证，探针启用模式 `1004` 后两轮均收到 12 字节，应用正常退出（见 2.12）；模态层的焦点组合、候选翻页/取消、不同键盘布局、按键长按重复、shell/编辑器中的完整快捷键语义仍须人工确认。
5. 滚动回溯到历史顶部与底部，输入新命令时观察是否回到活动视口。脚本已用真实滚轮输入在普通 release 会话达到历史顶部并回到实时底部，也在应用开启鼠标上报时验证未修饰滚轮上报、`Shift` 本地回溯与回底（见 2.7）；本地键盘导航另在无鼠标上报的普通屏幕用九次真实快捷键动作验证逐行、整页和首尾偏移，探针零导航泄漏，真实粘贴 `q` 使偏移 `34 → 0` 并恢复实时光标（见 2.17）。最终 release 另以两轮各 13/13 核对普通屏本地清空：从非空历史顶部真实 `Ctrl+Shift+K` 后历史/偏移归零、实时屏幕不变、受控探针继续运行，重复清空无变化，空历史顶部不越界，真实 `q` 经补发的 Enter 后才产生唯一原始报告（见 2.23）；真实鼠标建立选区后清空、备用屏 GUI、并发持续输出、搜索/设置/查找/IME 模态组合和长时内存回收量化仍待人工或在后续矩阵确认。运行中回滚上限也在最终 release 上经真实面板两轮验证：1500→500 保存后实际历史立即裁到 500，提高到 2500 不恢复旧行，后续真实输出令历史在容量内增加 1201 行至 1701（含第二批 1200 行与输入回显/提交行），输入自动归底，再降到 1500→500 即时裁剪，重启从 500 恢复，更高上限保存后只开放未来容量（见 2.18）。仍需人工确认实体滚轮/键盘手感、鼠标上报与本地键盘并存、备用屏幕/TUI、自动输出期间的浏览保持与回溯交互、多标签/备屏真实裁剪及高 DPI 下的体验；不能把局部脚本视为完整 FR-08 验收。
6. 最大化、还原、手动拖拽改变尺寸，检查文本是否错位、最后一行是否可达、光标是否与选区对齐。发布版脚本已通过 `MoveWindow` 缩小/放大、`ShowWindow` 最大化/还原，以及系统鼠标从真实窗口右下角连续拖到 `1106×735`；两轮各 24 个 ConPTY 事件与截图一致（见 2.5、2.6）。仍需人工确认实体鼠标手感、选择高亮与光标在缩放后的精确对齐。
7. 在 100%、125%、150%、200% 缩放或不同 DPI 显示器间移动窗口，观察字体清晰度与点击命中位置。
8. 打开输出大量彩色文本的命令，CPU/GPU 应持续响应；停止后确认重新获得输入框控制。
9. 从 RustShell 选择复制多行中英文到记事本；在交互式 PowerShell、Windows PowerShell 与 CMD 中分别粘贴含多字节/多行的文本，核对显示与命令解析。自动化已覆盖系统剪贴板 `Ctrl+V` 到括号探针的 16 MiB 完整性、传输期消息泵响应与 1 秒内存观测（见 2.2），以及系统剪贴板到四种真实交互式 shell 的小载荷报告/标题闭环（见 2.4）；选区复制后进入外部应用、交互式 shell 的 16 MiB 括号大粘贴、手工粘贴后的长期内存回收仍须记录。
10. 运行至少 2 小时混合空闲/输出负载，定时采样 WorkingSet、Private Bytes、句柄、GDI/USER 对象，记录趋势。12 秒干跑与 2 小时完整运行均已通过；2 小时观察到的平台期、斜率与未覆盖资源见第 7 节，不把它外推为 8 小时或 GPU 显存结论。
11. 连续新建多个标签页（包括超过一屏的窄窗口/大量标签），确认标签标题可辨、可切换与关闭，后台标签持续输出、退出或异常时仍可识别；尝试拖拽重排/分离、多窗口、分屏及恢复布局。自动化已跑两轮同窗口 3 标签的独立 PID、后台完成、真实键盘/鼠标切换、关闭取消/确认、中键关闭与正常退出（见 2.8）；重排另由真实鼠标把活动与后台标签跨槽拖动，核对原 PID、点击路由与正常退出（见 2.14）；最终 release 又以真实 `Ctrl+Shift+←/→` 两轮验证活动标签相邻移动、两端不环绕、`Ctrl+Tab` 按新顺序切换、原 shell PID 报告与点击路由（见 2.15）。新标签配置选择器另在两轮 release 观察中从单个 Alpha 原始探针出发：真实字母被模态吸收且 `Esc` 取消后只收到结束标记，无 `x` 字节；Alpha 正常退出但标签保留。再从保留标签用面板确认 Beta，在 Beta 上重开预选、取消保留同 PID；`Ctrl+Shift+T` 得到第二个独立 Beta 探针而非默认 Alpha；`Alt+1` 返回保留的原 Alpha 标签及原始报告。两轮各 26 项、13 条选择器事件、实测 DPI 96；当前矩阵未启动 Gamma CMD，也不验证 Beta 存活至应用关闭（见 2.19）。尚未人工确认鼠标点选、搜索/筛选、配置管理、空列表或启动失败、长列表、高 DPI 与其他布局；固定容量标签窗口与左右箭头另在最终 release 上以七个独立原始探针两轮验证，各 32/32：新建/回绕/点击的隐藏模型路由、退出后标签保留与原位中键关闭、活动自动平移、精确箭头底色、真实拖拽两槽和重排后点击均通过（见 2.22）；仍只覆盖单一探针、短 ASCII/PID 标签、一个窗口宽度和短时交互。溢出后的连续像素滚动/自动缩窄、拖出/分离、多窗口、分屏、标签重命名/布局持久化、长时后台高压输出与异常隔离仍须记录。
12. 内联设置面板已由 release 脚本两轮验证字号、行高、光标样式、选中即复制的键盘调整、即时写入、原 shell 存活与重启回显（见 2.10）；还需人工确认极端字号/行高/内边距边界、多 DPI、多标签外观同步以及主题配色等扩展。WT 导入已有命令行预览/隔离写回与真实导入 CMD 启动（见 2.9），以及图形入口的只读预览、滚动/取消、显式保存候选、默认项切换、新标签选择与重启真实配色/字体读回两轮各 40/40（见 2.26）；图形写入失败回滚、损坏源错误界面、更多 schema/安装版本、动态 source、键位/动作语义、全部配色角色逐值与热重载仍待覆盖。当时六项面板中的光标闪烁开关已用最终 release 连续两轮验证：默认关闭静止、键盘开启与磁盘值、重启自动闪烁、实际提交周期、隐藏态按键恢复可见、模态暂停及禁用后静止（见 2.16）；第七项“回滚缓冲”已用真实键盘调节、磁盘回读、运行中裁剪/增长、重新裁剪及重启连续两轮验证，18/18 检查通过且原始探针仅收到应交付输入（见 2.18）；第八项“字体”另有真实只读保存失败与旧布局回滚、等宽族名循环选中的真实重建度量、原子落盘与应用/重启回读，两轮 25/25（见 2.20）；新增第九项“配色”已用真实面板方向键在暗色/亮色/高对比度间保存切换，以精确 RGB 计数核对现有客户区重着色、回绕、最终磁盘和重启读回，两轮各 43/43（见 2.21）；当前第十项“右键粘贴”默认关闭忽略、真实面板开启/落盘、首次和重启右键原始括号探针载荷另两轮各 23/23（见 2.24）；键盘字号缩放另在最终 release 上两轮各 34/34，核对只读失败回滚、15→16→17→16→17→15→18 pt 的保存与 GPU 布局、客户区像素和重启读回，仍只覆盖默认字体块光标普通单标签（见 2.25）；第十二项“自定义颜色”另有真实独立编辑器、三次逐通道改动与原子保存即时重着色、实际 RGB 与重启读回，两轮各 32/32（见 2.27）；自定义颜色的直接十六进制录入另在最终 release 上两轮各 43/43：真实键入大小写六位/三位缩写、规范化保存与等价无写入、逐键字符错误与两位提交错误不写盘、ANSI 2 草稿中方向键/Tab 不改选也不提交、Esc 取消脏草稿保留旧角色、实际色块 RGB 只变所选角色及重启回读（见 2.28）。仍需人工确认鼠标点选/粘贴整串/拾色器、其余颜色角色与光标/选区、自定义起点、真实保存失败注入。鼠标点选面板/拖拽或长按方向键的量化体验、其他光标样式/速度、失焦/遮挡/最小化、滚动回溯/查找/IME 组合、多标签真机同步、其他字体、主题导入导出以及多 DPI/长时资源验证继续保留。整主题多级撤销/重做已在最终 release 上两轮各 40/40 验证：真实三次步进后撤销整份上一主题、重做、在只读配置上撤销被拒绝并保留磁盘字节和游标、恢复可写后继续往返、新分支丢弃旧重做、十六进制草稿忽略组合键、关闭和重启清空历史而保留已保存主题；仍需人工确认所有修饰键/布局、`R`/步进/色值的全部历史组合、实际 32 步长链、多标签同步、高 DPI、并发编辑与长时资源（见 2.30）。按角色还原已另做真机两轮各 37/37：真实演示前景与 ANSI 1/2 的 G 通道分别还原、保留其它自定义角色、重复无操作、草稿内 `R` 非法字符拒绝、取消后再还原无操作及重启只读（见 2.29）；其余 17 角色、未捕获/畸形基线、保存/GPU 失败注入、高 DPI 或整主题一次性事务仍待补充。

GPUI 主线是新的独立可执行文件，上面第 1–12 项中引用的旧桌面壳自动矩阵不自动迁移为 GPUI 的验收。GPUI 真机证据覆盖默认 `pwsh` 子进程、受控真实多色输出、应用级 `Ctrl+,` 开合、鼠标点击标题栏设置入口、键盘步进并原子保存字号到隔离配置、自绘标题栏最大化/还原、系统恢复最小化、自绘关闭与进程回收（标题栏修复阶段见 2.32；SpaceX 黑白皮肤复验见 2.33）。标题栏拖动修复（2.34）另以两轮 26/26 真实输入核对普通窗口连续拖动与返回、双击最大化、从最大化标题栏拖动恢复，以及拖动后两路设置入口和 shell 输入。仍需人工确认不同缩放与多显示器、高对比/色觉辅助、实体鼠标手感与 Aero Snap 贴靠/标题栏菜单/Esc 取消拖动/长按按钮、焦点/剪贴板/IME 输入、备用屏幕、鼠标上报、标签页、其它字体族与行高/内边距/回滚/光标/配色/右键粘贴等设置的逐项实际效果、设计稿相比的字体替代与非关键间距/字距取舍、保存错误及长时资源。不能把当前 GPUI 迁移切片当作完整终端或 M0 验收。

## 7. 长稳测试脚手架与结果

`scripts/soak.ps1` 启动一次真实 release 窗口，子会话运行 `scripts/soak-load.ps1`：默认 30 秒一个周期，前段以 8 ms 间隔输出 150 行带 ANSI 颜色、含中英文和周期换行的文本，余下时间保持空闲；总计运行 120 分钟、约 240 个周期/36,000 行，超过默认 10,000 行回溯上限，用于观察稳态内存是否随输出持续增长。它使用后台输出而不抢键盘焦点，也不修改剪贴板。

采样器每 10 秒直接从 RustShell 进程读取 WorkingSet、Private Bytes（`PrivateMemorySize64`）、Peak WorkingSet、句柄数、`GetGuiResources` 的 GDI/USER 对象数、线程数、CPU 时间与 `Responding`。每行立即追加到 `soak-samples.csv`，结束写 `soak-summary.json`，再通过 `WM_CLOSE` 走正常关窗路径并核对退出码。复现：

```powershell
# 短干跑：验证采样、完成标记与正常关窗
./scripts/soak.ps1 -DurationSeconds 12 -CycleSeconds 3 -SampleSeconds 1 -ResultDirectory target/soak-dry
# 目标长稳：120 分钟，30 秒周期
./scripts/soak.ps1 -DurationSeconds 7200 -CycleSeconds 30 -SampleSeconds 10 -ResultDirectory target/soak-2h
```

### 已完成的干跑

2026-12-17 的 12 秒干跑状态 `complete`：4 个周期、600 行，15 个样本，采样失败 0，`forced_close=false`，关窗退出码 0，stderr 为空。它只验证测试装置，不构成稳态结论。启动初期样本包含进程/图形资源初始化，WorkingSet 从约 30 MiB 升到 157 MiB、Private Bytes 约 427 MiB，说明必须以完整 2 小时曲线判断平台期和增长趋势。

### 被环境计划关机中断的首次 2 小时尝试

2026-12-17 16:41 启动的第一次正式尝试（进程 10280）只采到 296 个样本、最后 `elapsed_s=2950.061`（约 49 分 10 秒），没有完成标记或退出摘要。Windows 事件日志在 2026-12-17 17:30:32 记录 `User32` 事件 1074：由 `Atrium.exe` 代表用户启动计划内关机，随后是 6006/109 事件。因此该段是环境计划关机中断，不能宣称 2 小时通过，也不据此判定产品失败。中断前 295 个采样均响应，WorkingSet 初始化后峰值约 164.11 MiB、末值约 66.8 MiB，Private Bytes 末值约 445.02 MiB，句柄末值约 530；这些只是 49 分钟分段观察，不代替完整趋势分析，原始分段 CSV 保存在 `target/soak-2h/`。

### 重新启动的 2 小时运行

2026-12-18 09:13:45 至 11:13:46（Asia/Shanghai）从独立复制的 release 可执行文件完成 2 小时运行，实际墙钟 `7201.609 s`（运行 `7201.421 s`），采样、周期与参数不变。独立二进制 SHA-256 为 `f80e04807d656bbf019d84f022529729fa2b65a3d4994a7c189d277f7d67156a`。归档见 [运行摘要](evidence/soak/2h-rerun/soak-summary.json)、[722 行原始 CSV](evidence/soak/2h-rerun/soak-samples.csv)、[配置](evidence/soak/2h-rerun/soak-config.json)、[负载完成标记](evidence/soak/2h-rerun/load-complete.txt) 与 [由 CSV 重算的趋势分析](evidence/soak/2h-rerun/resource-analysis.json)。

运行结论：本次 2 小时混合输出/空闲记录 **completed**，应用进程正常退出，退出码 0，`forced_close=false`，`window_exited_early=false`，采样失败 0，stderr 为空；722 个样本均 `Responding=true`，相邻样本最大间隔 `10.103 s`。负载脚本完成 240 个周期、36,000 行、`elapsed_s=7200.024`，超过默认回溯上限，验证了持续追加、淘汰历史与重绘路径，而非 2 小时静止窗口。

| 进程指标（MiB 或计数） | 启动首样本 | 全程峰值与时间 | 15–60 分钟 | 末小时 | 结束/解读 |
| --- | ---: | ---: | --- | --- | --- |
| Working Set | 34.68 | 172.71 @ 670.1 s（11分10秒） | 62.81–77.70 | 62.43–77.32，均值 69.29 | 67.27；初始化后回落并在约 62–78 MiB 区间波动，没有单调上升 |
| Private Bytes | 31.63 | 445.74 @ 6010.0 s（100分10秒） | 444.18–445.32 | 445.32–445.74，均值 445.68 | 445.74；快速加载后进入平台，最后 30 分钟仅 445.70–445.74，最后约 20 分钟采样值不变 |
| 句柄 | 329 | 557 @ 10.0 s | 538，间有短暂 544 | 536–544，常驻 538 | 537；没有持续增长趋势 |
| 线程 | 8 | 28 @ 10.0 s | 19–20 | 恒定 19 | 19；预热后稳定 |
| GDI 对象 | 13 | 17 @ 40.0 s | 恒定 17 | 恒定 17 | 17；无增长 |
| USER 对象 | 15 | 31 @ 120.1 s | 恒定 22 | 22，短暂 23/25 | 22；无持续增长 |

末小时 Private Bytes 最小二乘斜率为 `+0.25 MiB/h`、最后 30 分钟为 `+0.11 MiB/h`，对应已进入平台后的两位小数采样波动；Working Set 末小时斜率为 `-3.77 MiB/h`，不能把这种下降当成主动释放回基线的证明。累计 CPU 时间 `96.72 s`，相当于约 `1.34%` 单个逻辑核的平均占用，但这是带 8 ms 节奏输出的合成负载，**不是空闲 CPU 门槛的测量**。本结论限定于采样的进程 Working Set/Private Bytes/句柄/GDI/USER/线程/响应状态：2 小时预热后没有可见的持续增长，支持 M0 的 2 小时记录要求；Private Bytes 高水位约 446 MiB 并未回到启动基线，未归因 GPU 驱动/显存分配、未做堆级泄漏分析，8 小时耐久、快速开关窗口与 shell 异常退出后的资源回收仍待验证。

## 8. 发布版空闲 CPU 与重绘

项目对静止窗口的目标是：首帧呈现后不持续用 CPU/GPU 重绘，RustShell 在窗口静止时平均占用低于单个逻辑核的 1%。这不是 120 Hz 持续动画的性能测试，也不以合成长稳负载的 CPU 占用替代。

复现命令：

```powershell
.\scripts\measure-idle.ps1 -DurationSeconds 300 -WarmupSeconds 20 -SampleSeconds 5 -ResultDirectory docs\evidence\idle-cpu\release-300s-after-fix
```

脚本为本次测量生成独立配置，只用 release `rustshell-desktop.exe` 启动一个交互式 `pwsh -NoLogo -NoProfile`，不发送命令也不抢焦点。它通过 `RUSTSHELL_TRACE_LATENCY=1` 的 stderr 行读取已提交帧号及相对启动时刻；预热后每 5 s 读取该进程的总 CPU 时间（`TotalProcessorTime`）、WorkingSet、Private Bytes、句柄、线程、GDI/USER 对象与 `Responding`，同时把每个样本追加到原始 CSV。结束只发 `WM_CLOSE`，处理运行中 shell 的确认框并核对真实退出码；不强制结束正常路径。`status=ok` 同时要求：预热后没有新增呈现提交、全部样本响应、平均 CPU 小于单核 1%、正常关窗退出码 0、没有预期之外的 stderr。可另设 `RUSTSHELL_TRACE_EVENTS=1`，仅输出窗口焦点/IME/resize/PTY 收包及重绘请求诊断行，用于区分无效唤醒；该开关默认关闭，启用时的诊断行由测试脚本按非预期 stderr 处理。

**定位并修复的无效唤醒。** 两次修复前 300 s 预检各出现 1 个孤立呈现帧（其余指标满足），原始预检因此被判 `failed` 并移到 `target/idle-cpu/diagnostic-before-focus-fix/`，没有作为通过结果。随后用事件诊断看到 `Focused(false) → Focused(true) → RedrawRequested → frame`：应用在重新获得焦点时无条件请求重绘，而界面没有焦点装饰或光标闪烁，画面本来完全不变；再次呈现还会让文本排版/图形工作线程和句柄回升。现在焦点事件只处理退出按下态、选择与鼠标状态，不再单凭聚焦请求重绘。修复后的 210 s 诊断运行确认出现焦点事件时帧号保持为 1；该诊断运行自身的非空 stderr 来自明确开启的事件日志，不计作正式门禁。

**通过的正式运行。** 证据目录为 [idle-cpu/release-300s-after-fix](evidence/idle-cpu/release-300s-after-fix/idle-result.json)，包含 [摘要 JSON](evidence/idle-cpu/release-300s-after-fix/idle-result.json)、[61 行原始样本](evidence/idle-cpu/release-300s-after-fix/idle-samples.csv) 与 [完整帧跟踪；本目录无预期外 stderr](evidence/idle-cpu/release-300s-after-fix/frame-trace.txt)。运行时间为 2026-12-18 12:08:33–12:13:55（Asia/Shanghai），实测 300.070 s，预热 20 s，间隔 5 s；release SHA-256 为 `e0a65e47ecefc430e8ccdd841902bf3cf8f42f379f5857bb5607558d71bd01e4`。

| 指标 | 观察值 | 结论边界 |
| --- | ---: | --- |
| 预热后新增呈现帧 | 0（帧号 3 → 3，0 次/分钟） | 300 s 内无新的 `queue.present`；末次启动帧在相对启动约 0.814 s 完成 |
| CPU 时间 | 0.2812 → 0.5312 s，增量 0.2500 s | 除以墙钟 300.070 s 得单逻辑核平均 **0.08331%**；5 s 区间采样最高 0.93841%，低于 1% |
| Working Set | 137.51 → 149.35 MiB（样本最小值 137.48） | 采样开始后约 40 s 有一次性资源回升；5 分钟静止样本不构成长期稳定或泄漏证明 |
| Private Bytes | 415.26 → 420.94 MiB | 同上，不归因 GPU 驱动/显存 |
| 句柄 / 线程 | 425 → 534 / 16 → 22 | 预热开始时线程池仍在回落，随后恢复并再缓慢回落；本次不以短样本判定其长期趋势 |
| 响应、关闭与 stderr | 61/61 响应；确认框出现；退出码 0；强制结束 false；预期外 stderr 0 行 | 正常 `WM_CLOSE` 路径；没有手工点击或强制终止 |

因此本次正式 release 样本通过了项目定义的空闲 CPU 门禁（0.08331% < 1% 单核）以及 300 s 内无持续重绘检查。限制：只测一个 release 二进制、一个默认空闲 pwsh 会话和一段 5 分钟窗口；CPU 是进程总 CPU 时间而非 GPU 利用率，帧跟踪只证明应用没有提交新画面，不等于直接读取 GPU 引擎/显存或验证整个桌面合成器。没有以这 5 分钟替代 2 小时混合负载，也没有将 2 小时负载或空闲样本外推为 8 小时耐久。

### 2.42 alpha.8 Starship 提示符预设：SpaceX 斜切与 Logo 橙 Git 状态（2026-12-23，已发布）

**范围与状态。** `v0.1.0-alpha.8` 在 alpha.7 的真实独立 PTY 多窗格基础上正式加入 Starship 提示符预设。设置弹窗右列 `Starship 提示符` 提供四档：`原生 · 原配置`（Off，不改启动计划）、`Night · 品牌橙`、`Mono · 冷白`、`SpaceX · 黑白斜切`。后三档是随 RustShell 内置、采用 Starship 官方 TOML 格式的专用风格，不声称复刻某个上游命名主题。SpaceX 按用户指定的 `DESIGN-spacex.md` 将参考图的两行圆角胶囊改为向右倾斜的平行四边形，并在后续修改中把显示 `!?` 的 Git 状态模块背景改为从 Logo 取样的橙色；菜单名称保留 `SpaceX · 黑白斜切`。当前是纯黑画布上的中性斜切条，只有 Git 状态是橙色。它是内置配色与启动计划，调用本机真实 Starship 并输出 ANSI，不是离线静态提示符，也不声称对参考图像素、字体或专有图标逐像素复制。Night/Mono 保留；旧本地草稿的配置值 `orbit` 仅作为读取别名迁移为 `spacex`，新保存写 `spacex`，菜单不保留第五档。以下证据已随 alpha.8 提交和归档。

**实现边界。**

- `apps/rustshell-gpui/src/starship.rs` 发现 PATH 中的 Starship、准备托管文件、维护异步探测状态与启动计划。`crates/settings/src/lib.rs` 将预设持久化为 `off` / `night` / `mono` / `spacex`，旧配置缺少 `starship` 节默认 Off；旧本地草稿 `orbit` 读取为 SpaceX，新保存写 `spacex`。`settings_dialog.rs` 的下拉按同序列出四档，SpaceX 位于末尾。选择和修改先克隆、校验、原子写入，失败回滚。
- 仅对新建的受支持 PowerShell 窗格追加隔离 bootstrap 并设置该子进程的 `STARSHIP_CONFIG`；不改用户 PowerShell profile 或已有 Starship TOML，也不热改已有窗格。Off 保留原生启动参数与环境；不支持或无法确认启动语义的程序、异常参数保持原启动计划。探测缺失时显示不可用及重新检测；成功探测后新窗格继承当前保存值，已有窗格保留自己的提示符。
- Night、Mono、SpaceX 三份内置 TOML 均含 `scan_timeout = 500`、`command_timeout = 3000`。默认 500 ms 命令超时在 Windows 冷启动 Git 状态查询中会告警，最终主题在真实仓库渲染无警告。SpaceX 调色板含 `ink #000000`、`on_primary #ffffff`、`on_primary_mute #f0f0fa`、`canvas_night #000000`、`canvas_light #ffffff`、`canvas_cool #f0f0fa`、`hairline_on_dark #3a3a3f` 和 `logo_orange #fe7715`。`#fe7715` 取自品牌 Logo 图像的主要不透明橙色，仅用于 `[git_status]` 的填充和两端斜切三角，正文为 `ink #000000` 粗体，黑色对 Logo 橙的 WCAG 相对亮度对比度约 **7.86:1**；`!?`、ahead/behind/diverged 等 Git 状态共用该橙色模块。用户白底黑字，目录石墨底冷白字，分支冷白底黑字，命令耗时与六种语言版本石墨底冷白字，时间白底黑字，均保持不变；全部 12 个模块以 `U+E0BA` / `U+E0BC` 对角半格围合。第二行成功/错误提示符为纯白 `❯`，Vim 模式为冷白 `❮`。图标需 Nerd Font；正式截图使用隔离样例配置 `Maple Mono NF CN`、16 pt、行高 1.35、内边距 12，不外推任意字体的字形覆盖。
- Starship 提示符仅在 Git 状态模块使用橙色；PowerShell/PSReadLine 对已键入命令的语法着色属于 shell 输出，像素结论只取未键入前的提示符及独立分屏右窗格，不把命令输出整屏当作单色。

**质量门与身份。**

- `cargo fmt --all -- --check`、工作区全目标 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline` 和隔离 release 构建均通过。**167 项默认测试通过、0 失败、1 项显式资源压力测试 ignored**：desktop 62、config_cli 4、GPUI 49、settings 20、term-core 23、pty 7 与独立 pty-tests 2。GPUI 49 含 terminal_view 8、settings_dialog 7、design 3、main 3、cursor 3、updater 9、panes 11、starship 5。Starship 测试覆盖 PATH 顺序、仅受支持 PowerShell 注入、保守参数回退、三套内置配色、斜切平行四边形、Logo 橙仅用于 Git 状态且配黑字、超时和受管文件原子更新；settings/dialog 测试覆盖缺字段兼容、四档往返、旧 `orbit` 别名迁移、SpaceX 位于第四档及选择保存/重开读回。模型测试不等同真实 GPU 或每个 shell 兼容。
- 最终 release `target/alpha8-release/release/rustshell-gpui.exe` **10,976,768 字节**，SHA-256 `8476f462911bbd1cdd5826f219cf37ff82869216a6f4546ff40f160edfa20d18`，`--version` 退出码 0 输出 `RustShell GPUI 0.1.0-alpha.8`。它从 `Cargo.toml`/`Cargo.lock` 的 `0.1.0-alpha.8` 用独立 `CARGO_TARGET_DIR` 构建，避免覆盖运行时实例，`cargo build --release -p rustshell-gpui --locked --offline` 成功。包内 exe 与该验证二进制逐字节一致。三份主题源 SHA-256：Night `418e2754f0d653bc9e7b34a4e5abfd14c07c264179ee6918526cd8800613e884`（2,012 字节），Mono `86295661fbb8dfc91c6f6187848ec3fcb00646e6f910abb6a8daf26d1317cc7e`（1,862 字节），SpaceX `5cd5dfa08fed4c1741ca8ef4e0cbed86e79369d127f5efd7a62e09d2cc75479d`（3,465 字节）；归档受管目录中的对应主题与源一致。bootstrap 写入各隔离目录绝对路径，因此摘要逐实例不同是预期。

**验证入口。** 正式脚本 `scripts/smoke-gpui-starship.ps1`（67,389 字节，SHA-256 `abfd3345d5dc27d0545f74bdd91a42e2bb6065ab5924fc824246fbdf91f4374a`）驱动上述最终 alpha.8 release、真实 `pwsh` 与 Starship 1.27.0。脚本用真实 `STARSHIP_CONFIG` 运行托管 TOML 的 `starship prompt --status 0 --terminal-width 100`，核对退出码、stderr 空、无 `[WARN]`／`timed out`／`[ERROR]`；真实 ANSI 允许的 RGB 令牌是黑、白、冷白、石墨和 Logo 橙 `254;119;21`，并核对两枚斜切端帽与 `!?` 正文处于 `bg #fe7715 / fg #000000`。真实窗口内的快捷键、下拉、聚焦、缩放和鼠标点击由原生键鼠输入驱动；PowerShell 命令文本用实际 `Ctrl+V` 粘贴，之后真实 Enter 执行并由独立 PTY 写出回执。脚本在运行前保存文本剪贴板并在 finally 恢复，不改用户 profile/Starship 配置或安装的二进制。GUI 自动化对异步输入采用有界重试，Enter 仅在该选择未记录时重发，回执仅在本轮文件缺失时重试，每轮开始清理旧回执，关闭只发送正常关闭请求；调试中的失败试验不纳入归档。最终两次正式调用均一次完成、每份两轮 260/260。

**真实运行矩阵。** 每次独立正式运行执行两轮，每轮启动四个应用实例：① Night 原生首窗 → 菜单选 Mono 保存并新开分屏 → 切 Off 保存并新开第三窗，三个独立真实提示符并存，分别实际粘贴命令并取得 `nightok` / `monook` / `offok`；② 同配置重启进入 Off 原生提示符，界面选回 Night、新开继承窗格并取得 `nightagain`；③ 测试子进程 PATH 仅保留系统目录，真实找不到 Starship 时原生回退、设置不可用；把测试持有的 Starship 副本放进隔离 `probe-bin` 后由鼠标重新检测，新 Night 窗格恢复并取得 `recoverok`；④ 从已保存 Night 起步，真实鼠标开下拉、键盘高亮确认并选择保存 SpaceX，新开分屏窗格；旧 Night 保持暖橙主题、新 SpaceX 显示中性斜切与橙色 Git 状态模块，向活动窗格粘贴 `Set-Content $env:RUSTSHELLACK spacexok` 并取得 `spacexok`；在未输入前的 SpaceX 全宽活动画面取证，随后还原分屏并核实命令输出，再缩放输出窗格。设置截图可见 `SpaceX · 黑白斜切`、`Starship v1.27.0 · 新窗格生效`。

| 独立正式运行 | 开始 / 结束（Asia/Shanghai，2026-12-23） | `result.json` 字节 / SHA-256 | 顶层检查 | 应用启动 / PNG |
| --- | --- | --- | --- | --- |
| [run1](evidence/gpui-starship/run1/result.json) | 11:18:09.964 / 11:20:46.145 | 26,800 / `e38de5585796ff26d11d0e74106082e6f8bbd11d6810c44947518e1c0fe3aeec` | 260/260 | 8 / 58 |
| [run2](evidence/gpui-starship/run2/result.json) | 11:20:46.179 / 11:23:04.063 | 26,800 / `358b2a36ff9fc5fb8447f62d59eb5b509fcb08c9dc14afe0fdbada6cba3966f2` | 260/260 | 8 / 58 |

两次独立调用均 `status=completed`、`passed=true`、`checks_passed=260`，每次内部两轮、每轮四应用，共 16 次真实应用启动、116 张声明的 PNG。每份报告列出两轮共 18 个 shell PID 条目（每轮 3+2+2+2），两次共 36 个条目；不把同一实测进程在日志和回执中的重复引用另算独立应用。16 份应用日志逐个核对摘要、退出码 0、stdout 0 字节，且不含 Starship `[WARN]`／`[ERROR]`／`timed out` 或应用 panic、保存/探测/预设应用失败。每份报告的真实回执内容与 `nightok`、`monook`、`offok`、`nightagain`、`recoverok`、`spacexok` 匹配。260 是每份汇总报告的顶层断言数，不是 260 个彼此独立功能点；判定以顶层全 true、实际归档及日志为准。最终两条运行的首轮与第二轮均产生各自回执和不同时间戳；调试中早期脚本发现并修正了跨轮旧回执、合成键入丢字和关闭请求延迟，这些失败试验隔离于交付归档之外，最终产品代码未因此修改。

**证据、像素观察与审阅范围。** [审计清单](evidence/gpui-starship/audit.json)（44,555 字节，SHA-256 `018d4c4124dd3629321aedbe066c9143e298c1d78bc4afbcb97631a42f0aea52`）记录最终 alpha.8 二进制、主题与相关源码摘要、Starship 宿主、方法、限制、每份报告/应用日志/回执/受管文件、全部 PNG 大小与 SHA-256。[run1](evidence/gpui-starship/run1/result.json) 与 [run2](evidence/gpui-starship/run2/result.json) 各有 107 个归档文件，共 214 个，加审计清单为 215；各含 58 张 1136×729 PNG（常规多预设 34、缺失恢复 10、SpaceX 选择/分屏/输入/缩放 14），另含报告、配置、样例、各运行八份应用日志、真实回执及托管文件。归档副本与对应原始工作产物逐文件字节比较一致，116 张 PNG 全部核对大小、路径、字节与摘要。最终 release 的代表画面已视觉核读：SpaceX 设置已保存（四档、十一项设置/更新条/状态完整）、Night 与 Mono 双窗格各只有一条干净命令回显、Night 与 SpaceX 并排（左暖橙旧主题与右中性斜切加橙色 Git 状态独立显示）、未输入的长/正常提示符；另将 Git 状态模块裁出放大，核读为橙色斜切背景上的黑色 `!?`。定量结论来自精确像素统计；其余状态依据归档哈希、真实事件与计数，不声称对 116 张逐张 OCR 或完整审美签收。用户参考图和指定设计文档仅在对话中用于此增量，未嵌入仓库。

审计脚本用 Pillow 解码真实归档 PNG，对每份报告每轮测量两帧；颜色测量为精确 RGB、有界中性分类和橙色抗锯齿线性混合检查。未键入的满宽黑色终端 `x=8..1127, y=65..720` 共 734,720 像素：run1 两轮精确黑画布 716,503 / 716,512，纯白 4,538 / 4,523，冷白 5,882，石墨 4,617，Logo 橙 `#fe7715` 935；run2 两轮黑 716,501 / 716,506，白 4,555 / 4,548，冷白 5,882，石墨 4,617，Logo 橙 935。以中性 `R==G 且 0<=B-R<=10` 分类，四帧严格非中性像素均 **1,044**＝935 个精确橙（该模块填充与两端斜切三角）＋109 个橙色抗锯齿混合；所有 1,044 个像素的绝对坐标都落在 `[491,78]..[548,99]`（含端点，宽 58、高 22）的 Git 状态区域，每个非中性像素均符合橙（254,119,21）与纯黑的线性混合，通道误差小于 1。红色、琥珀、湖蓝、紫、靛、Night 面板/次要暖色在未键入的 SpaceX 提示符内精确计数均为 0；白、黑、冷白与石墨均实际存在，证明不是缺少提示符或只统计到空屏。

SpaceX 新分屏后的双窗格画面中，右窗格 `x=568..1120, y=65..719` 四轮计数（run1 两轮后 run2 两轮）：严格黑 346,533 / 346,542 / 346,531 / 346,536，纯白 4,451 / 4,436 / 4,468 / 4,461，冷白均 3,030，石墨均 4,515，精确 Logo 橙均 935，界面活动描边 `#6b6b78` 均 552。以 `R==G 且 0<=B-R<=13` 分类，四帧非中性均 **1,044**，全部是橙色-黑色混合，绝对包围盒均 `[1051,78]..[1108,99]`，仅 Git 状态模块；红、琥珀、湖蓝、紫、靛、Night 面板/次要色等禁色精确计数均为 0。左窗格独立保留 Night 暖橙、冷白、面板与次要色，左右边界明确。以上支持最终 SpaceX 提示符仅在 Git 状态模块使用 Logo 橙，其余模块/抗锯齿为中性，新窗格没有把旧 Night 改色或相反；不声称穷尽全部像素调色板，也不要求各轮 PNG 逐字节相同。全部数值与逐帧摘要见审计清单。

**尚未覆盖。** 仅本机单一 Windows 桌面、100% DPI、受控真实 PowerShell 7 与 Starship 1.27.0；Windows PowerShell 5.1、cmd、WSL、Git Bash 的 Starship 旁路、每个第三方模块/语言工具、上游升级兼容、其他字体/缺 Nerd Font 字形、窄窗格折行截断、真实慢仓持续高负载、远程 shell 或高 DPI 均未外推。像素审计只覆盖上述受控未键入提示符与分屏右画面；真实输入命令的回显/语法着色、光标和其它 UI 状态不在「只有 Git 状态橙色」的统计范围。恢复测试使用隔离 PATH 中宿主程序副本和测试持有的 Starship 副本，不改系统安装。切换预设只影响后来新开的受支持 PowerShell 窗格；要换色请新开窗格或重开应用。M0 仍进行中；alpha.8 为预发布且 exe 未做 Authenticode 签名，SHA-256 与清单仅用于完整性校验，不能替代发布者身份认证。

### 2.43 alpha.9：中文 TOML 热加载、双图标标题栏与中文悬停提示（2026-12-23，已发布）

**范围与实现。** `v0.1.0-alpha.9` 的 GPUI 使用 `%APPDATA%\RustShell\config.toml`，取代旧窗内弹窗；alpha.8 及更早构建的弹窗、资产和历史记录保留。`crates/settings/src/config.rs` 负责严格校验、热加载及新初始文件生成；首次生成的完整 TOML 用中文解释保存后生效、无效修改保留上一有效快照、外观/终端热更新、Profiles 仅用于新窗格或重启、颜色格式、调色板顺序及每个字段的用途或取值。`annotated_starter` 按 TOML 作用域逐项写注释和值，保留合法字符串转义与最短小数；只用于新文件，已存在的手编 TOML 不回写、不补注释或自动格式化。`CONFIG_HEADER` 和模型测试验证初始注释，真实首跑输出共 41 个非空注释行且每行含中文，旧英文说明不在其中；测试还验证注释中的字号、调色板、光标、Starship、环境变量说明与手编往返保持。当前最终 `config.rs` 为 32,523 字节，SHA-256 `19f3541c1b059c63e762c1940bf0dc8bb8238ea1abe901af5ffadfac950e02ba`。

**标题栏与悬停。** 设置保留黑底白描边 52×36 药丸内的纯白 24×24 三滑杆矢量；原“检查更新”文字也换为同尺寸纯白循环刷新箭头 SVG，默认空闲/悬停/按下使用相同的黑白层级，忙碌时图标降为冷白，下方非模态更新状态条继续承载进度、错误及安装交互。两枚图标均经 `EmbeddedAssets` 内嵌，无字面或外部字体依赖；`config-trigger` 与 `update-trigger` 保持各自真实点击语义。两按钮都注册官方 GPUI 原生悬停提示：白色圆角卡、黑色粗体标题、灰色正文，设置副标题含 `Ctrl + ,`；空闲更新提示为“检查更新 / 从 GitHub Releases 检查新版本”，检查/已是最新/发现版本（含大小）/下载/安装/失败等状态使用相应说明。实际模型单测核对资源内嵌、描边矢量无文字、标题栏提示及状态文案。当前最终 `main.rs` 96,761 字节，SHA-256 `5d9c4731cb1dcd44a242fc7b3ab713dfa83091c08684f7024b5944f3defad824`；`assets/icons/update.svg` 371 字节，SHA-256 `5c326b0784a3fa31c9570ae50205bd7250380ca1c551c93c15319f455c9b4712`；滑杆图标仍为 393 字节，SHA-256 `da55c2fd763982e082be48653d00b9a3c880a1f6d6ae2f4136638a051d01cd97`。

**质量门。** `v0.1.0-alpha.9` 最终源在隔离 `CARGO_HOME=target\cargo-home-unlocked`、`CARGO_TARGET_DIR=target\alpha9-release-target` 下通过 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与锁定离线 release 构建，日志位于 `target/alpha9-checks`。以 Rust/Cargo 1.100.0 构建；默认 **168 项通过、0 失败、1 ignored**：desktop 62、desktop config_cli 4、GPUI 43、pty 7、独立 pty-tests 2、settings 27、term-core 23。最终二进制 `target/alpha9-release-target/release/rustshell-gpui.exe` 为 **11,340,800 字节**，SHA-256 `72d3de54aec1f93f06edc07c2bc1707b546ad9d51994bc0f380b12d5acbcf553`；`--version` 退出 0 输出 `RustShell GPUI 0.1.0-alpha.9`。这是公开发布的最终 release 二进制，打包使用同一份文件；构建使用独立 target，不覆盖正在运行的旧候选进程。

**真实桌面验证。** `v0.1.0-alpha.9` 的 `scripts/smoke-gpui-config.ps1` 最终 43,047 字节，SHA-256 `e901c19da3b9a1c1ffef71ea8402b9c4eed010c9b64d47c25cdc1dc23f09fcae`；只给自启的最终二进制传隔离 `--config`，不调用已移除的弹窗。它用真实鼠标悬停分别停在设置与更新图标上，读取实际应用截图后移开，校验两枚图标为无字面的中性纯白矢量并保持点击功能；使用真实 `Ctrl+V`、真实 PTY、外部磁盘手编和系统记事本。每份报告启动两次应用：首次生成中文注释 TOML，检查字体、主题、行为等编辑热加载与真实重绘；写入错误类型 `"huge"` 后，上一有效快照继续运行、真实 PowerShell 仍写出 `alive` 回执，修复后自动恢复并清除错误条；正常关闭后第二次启动从手写配置读回，文件字节未被重写。真实点击设置图标打开应用自有记事本（标题 `config.toml - Notepad`），正常关闭；真实点击更新图标让最终 alpha.9 二进制发出一次 `update check_started current=0.1.0-alpha.9`，只观察检查已启动，不触发下载/安装，也不要求异步网络检查完成。脚本辅助含共享桌面慢启动的有界等待、窗口恢复及截图/点击重试；调试中失败试验仅留作诊断，正式证据只收最终成功运行。两个应用启动均退出 0、stdout 空、stderr 经摘要和禁词检查无预期外失败（有意触发的 `reload_failed` 为负例证据）。截图中旧 Night 提示符的部分 Nerd 图标以方框显示，是测试字体的字形覆盖现象，不当作字体验收，也不影响工具栏或中文提示阅读。

**最终报告、像素证据与边界。** 独立运行两次均退出 0，各输出 `RustShell config smoke passed: 69 checks.`；两份报告 `status=completed`、`passed=true`、69/69 检查为 true、9 张 1136×729 PNG，每份 16 文件。run1 `result.json` 9,828 字节 SHA-256 `5feaaa5b182f949d294b2b5e0fff973cda21cc826dc1c269c03f260e3937b396`，2026-12-23T16:15:43.4049838+08:00 至 16:16:26.3778019+08:00；run2 同为 9,828 字节 SHA-256 `6361e62ebf855e1e360b0b48b531dbe0b120ad16c430c95d108fbea97e53300f`，16:16:35.1294133 至 16:17:15.9908061（+08:00）。[run1 报告](evidence/gpui-config/run1/result.json)、[run2 报告](evidence/gpui-config/run2/result.json)及图片逐文件与正式原件一致；[审计清单](evidence/gpui-config/audit.json) 31,898 字节 SHA-256 `9ef1289ee870768595f8ce8c1a790c62ddb234db3ff4a3839a2c8446e54103cc`，核对 exe/源码/脚本摘要、每轮两次真实启动（合计四次）的进程与日志、真实回执、最终 TOML、逐图摘要和精确 RGB。两次正式运行量测一致：滑杆按钮区域非零 221、亮像素 176、纯白 26；刷新按钮非零 188、亮像素 140、纯白 50，均全中性。设置悬停白卡 `[580,68]..[869,123]`（290×56）区域含 **14,454** 纯白像素，更新悬停白卡 `[630,68]..[919,104]`（290×37）含 **9,789**；两处区域在空闲和移开后均为 **0**。整幅窗口工具栏以下的纯白像素数在空闲／设置悬停／更新悬停／移开后为 0／14,905／10,240／451；移开后余下的 451 个位于右缘滚动条等界面区域，不在提示卡内。因此判断提示出现与消失以实际白卡区域为准，整窗计数仅作辅助，不把滚动条等界面像素误作残留提示。边界仍是单一 Windows 桌面、100% DPI、受控 release 与隔离配置，不推及所有 TOML/字体/平台；未逐张人工审 18 图、未 OCR 每个状态，更新仅验证点击真实发起，不宣称实际下载安装成功；旧壳、真实用户 `%APPDATA%` 和公开 alpha.8 资产不在本版发布验证的写入范围。

### 2.44 alpha.10：右侧命令库的添加、填入、执行、确认删除与持久化（2026-12-24，公开预发布）

**范围与实现。** `v0.1.0-alpha.10` 在终端区域右上方常驻黑底白描边、带橙色终端图标的「命令库」悬浮入口，点击展开右侧面板并实时缩窄终端工作区，不遮住终端内容；再次点击或按 `Esc` 收起。`crates/settings/src/commands.rs` 把命令库存于活动配置旁的独立 `commands.json`，模型限制单条 1–4096 个字符、最多 200 条、单行、禁止控制字符、去首尾空白后不可为空或重复，拒绝未知版本/非法或重复 ID，分配不回退的单调 ID。写盘使用同目录临时文件、`create_new`、`sync_all` 与原子替换；写失败保留原文件并返回错误。`apps/rustshell-gpui/src/commands.rs` 的面板自动进入单行编辑，物理键盘/粘贴由应用级拦截器优先路由到草稿，`Esc` 取消，`Enter` 或「+ 添加」保存。卡片点击经活动窗格 `paste_bytes(command, bracketed)` 写真实 PTY，只写原始命令，不追加 Enter，也不自动执行；用户随后物理按 Enter 才执行。删除第一次只进入橙色确认态，同卡第二次点击才移除，焦点或选择变化取消确认；保存失败恢复内存快照及界面。实现与使用边界见[配置指南的命令库说明](configuration.md#命令库与-toml-分开保存)。

**质量门与构建身份。** 以 Rust/Cargo **1.100.0**、离线锁定依赖验证 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet`，最后在隔离 `CARGO_TARGET_DIR=target\alpha10-release-target` 中执行锁定离线 release 构建，不覆盖 alpha.9 或用户运行中的旧构建。最终日志位于 `target/alpha10-checks/{fmt,clippy,tests,build}.log` 和 `codes.json`；fmt/clippy/tests/build 退出 0。默认测试 **178 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 48、pty 7、独立 pty-tests（2 passed、资源压力 1 ignored）、settings 32、term-core 23。Clippy 以 `-D warnings` 完成，第三方依赖 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示保留，不宣称第三方依赖零提示。最终 `target/alpha10-release-target/release/rustshell-gpui.exe` **11,529,728 字节**，SHA-256 `288F0C9BF37A205C64140A0F9EA3DD970D9D29BA486EF92A8DC5FB3C0C00DE1A`。以独立进程把 stdout/stderr 重定向到 `target/alpha10-version.stdout`、`target/alpha10-version.stderr`，退出 0、stdout 为 `RustShell GPUI 0.1.0-alpha.10`、stderr 0 字节。公开 prerelease 打包与归档 exe 使用这份验证件；`target/alpha10-command-audit-generate.py` 是只读校验与留档的临时生成器，不属于产品源。发布者本机以验证件打包上传；标签触发的 CI Release 工作流独立重建，已有完整同名资产时保留。发布资产与摘要见 [alpha.10 发布说明](releases/v0.1.0-alpha.10.md)。

**真实桌面回归脚本。** `scripts/smoke-command-library.ps1` **22,181 字节**，SHA-256 `eb48686d12b920b1e9d460cc4c64272d7b500569b6817ff58bb61501884bf96d`。它只对自启的最终 release 传隔离 `--config`，使用真实 Windows 键鼠输入、系统剪贴板粘贴与真实 PowerShell PTY，不改日常 `%APPDATA%\RustShell`、不向旧版窗口发送输入。首启真实键盘粘贴两条命令；点击保存条目后等待 800 ms，终端有已填入命令但探针回执尚不存在；随后真实物理 Enter 才由 PowerShell 写出无换行 `enter-only`。重开验证两条持久化，首点删除只确认不改文件，同卡二击只删目标；第三次启动核对唯一幸存条目及磁盘内容。GUI 的按键记录、真实 pty 回执、文件内容和截图相互核对；只读、损坏、未来版本及写盘失败回滚由单测覆盖，没有在真实 GUI 强制注入写盘失败。

**两次正式结果。** 用同一最终 release 与脚本串行独立运行两次，均输出 `Command library smoke passed: 47 checks.`；报告 `schema=1`、`task=command-library`、`status=passed`、`failure=null`、47/47 检查均 true、9 张 1136×729 PNG，加报告、commands.json、config.toml、probe-ack.txt、三组 stdout/stderr 共 **19 文件/轮**。run1 `result.json` **8,493 字节** SHA-256 `8e5b8c0058845f5214d8408e600c582ebebc0cb81473491998f9bac1cbe5cf54`，UTC `2026-12-24T04:55:43.0371747Z` 至 `2026-12-24T04:56:23.0443527Z`；run2 **8,492 字节** SHA-256 `1f1724b92f9e8b79b136c73f9b437747625aaae3822d11118d90473e26077ff4`，`2026-12-24T04:56:32.5525001Z` 至 `2026-12-24T04:57:09.4944486Z`。三轮启动各自正常退出 0、stdout 0 字节；stderr 事件在每轮一致：首次 `loaded count=0` → `added id=1 chars=12 count=1 source=keyboard` → `added id=2 chars=107 count=2 source=keyboard` → 仅一次 `command_inserted id=2 chars=107 bytes=107 bracketed=false pane=1 written=true`；第二次 `loaded count=2` → `delete_armed id=2` → `deleted id=2 count=1`，无任何 insert；第三次 `loaded count=1`。最终两份 `commands.json` 同字节 115 字节，均为 `version=1`、`next_id=3`、唯一 ID 1/`Get-Location`；两份真实回执同字节 `enter-only`（10 字节，SHA-256 `8e718692ddd3d58508226f8022c56377db4b310ba2d30f65aaac24d673b467eb`）。未验证任意 IME/布局、复杂 Unicode 组合、超长真实终端粘贴、所有 shell 或真实跨版本自动替换升级，不把这些外推成已覆盖。

**归档与审阅。** [run1](evidence/command-library/run1/result.json) 与 [run2](evidence/command-library/run2/result.json) 完整原样归档在 `docs/evidence/command-library`，各 19 文件并逐字节回读匹配运行原件；审计 [audit.json](evidence/command-library/audit.json) **14,113 字节** SHA-256 `a4390e755fa5c98ec025663130357b47c5324bbfec29b1bda522ff26f70239a4`，记录六个产品源文件、四份最终质量日志、候选 exe、版本回执、每轮报告/事件/回执/最终 JSON 与全部文件摘要。人工读取本地回归实拍确认：01 idle 有黑底描边悬浮「命令库」及橙色终端图标；03 added 显示新条目在上、深色侧栏及中文标题/添加表单；04 filled-not-executed 终端可见已填入命令而回执尚未产生（机器检查另外等待 800 ms）；05 executed 出现第二行 shell 提示并生成回执；07 delete-armed 仅在目标 #02 出现橙色「确认删除」；08 deleted 与 09 survivor-after-reload 仅余 `Get-Location`。读取了 run1 的 01/03/04/05/07/08/09 与 run2 的 04；其余 10 张只做报告/大小/PNG/摘要回读，未声称逐张人工审美审阅。实拍里部分旧 Night 提示符 Nerd 字形为测试字体缺字方框，不属于命令库控件的失败。此前使用 alpha.9 版本号的本地隔离构建记录已被本候选版本取代，不作为公开下载或更新身份。

### 2.45 alpha.11：右上角按钮样式统一与既有交互回归（2026-12-24，公开预发布）

**范围与实现。** `v0.1.0-alpha.11` 把设置、更新、命令库三个入口与最小化、最大化/还原、关闭三枚窗口按钮统一为 `apps/rustshell-gpui/src/design.rs::chrome_control` 的 34×34 圆形描边样式：1 px 描边、居中图标、相同的默认/悬停/按下反馈。设置保留内嵌白滑杆 SVG，更新保留白刷新 SVG，命令库在收起时为终端提示符 `>_`、展开后为白 `×`，窗口按钮仍为短横线、方框/重叠双框和 `×`。提示条组件与颜色的角色没有改名；不新增、不改名配置字段。前三个入口继续调用各自原有动作，命令库仍持有独立 `commands.json`，卡片点击只写入当前活动终端，由用户物理 Enter 才执行。最小化由左键按下事件改为左键释放事件；普通/最大化布局都保持自绘、相互独立且不挡终端的命中范围。证据源码为上述隔离 release 对应的 `main.rs` 96,133 字节 SHA-256 `de73994c13db1f99386d7a9e04d53028db4fe4964af5afd1776a168778b40c99`、`design.rs` 5,657 字节、`commands.rs` 51,161 字节；完整摘要见审计。

**质量门与构建身份。** 以 Rust/Cargo **1.100.0**、锁定离线依赖验证格式、全工作区全目标 `-D warnings` Clippy、工作区测试和独立 release 构建，退出均为 0；产物位于 `target/alpha11-release-target/release/rustshell-gpui.exe`，不覆盖旧版发布物或日常使用的应用。最终 exe **11,505,152 字节**，SHA-256 `639FB9E90074D745876306BE4B7138B3A37C0018549A82D919DA515ADD8A0E20`；独立进程 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.11`、stderr 0 字节。默认测试 **178 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 48、pty 7、独立 pty-tests 2 通过／资源压力 1 ignored、settings 32、term-core 23。Clippy 的 `proc-macro-error2 v2.0.1` 第三方 future-incompatibility 提示保留；临时检查日志和版本回执归档在 `target/alpha11-checks/`，不冒充仓库产品文件。

**真实桌面回归脚本。** `scripts/smoke-command-library.ps1` **25,035 字节**，SHA-256 `664c7df4215dbf37c0187fac966aca5390efccaddae9352bb6980791b28e6010`。仅对自启的最终 release 传隔离 `--config`，使用真实 Windows 键鼠、系统剪贴板和真实 PowerShell PTY；不修改日常 `%APPDATA%\RustShell`、不向旧运行窗口发送输入。它保留 alpha.10 的添加/只填不执行/物理 Enter 后执行/保留草稿/持久化/二次确认删除路径，并加入标题栏入口的实拍像素门禁：默认 `rgb(0,0,0)` 邻域与 `rgb(58,58,63)` 描边；展开或悬停/按下时入口内部实拍分别为 `rgb(42,42,48)`（既有冷石墨）与 `rgb(21,21,21)`，外缘出现亮抗锯齿；展开后入口仍为按下反馈且图标为白 `×`，旧橙色胶囊像素计数为 0。删除确认态的橙色是面板内的独立删除状态，不混入入口样式门禁。

**两次正式结果。** 同一最终 release 串行独立运行两次，均退出 0、输出 `Command library smoke passed: 52 checks.`；每轮 `status=passed`、52/52、9 张 1136×729 PNG，连同报告、`commands.json`、`config.toml`、`probe-ack.txt` 和三组 stdout/stderr 共 **19 文件**。run1 `result.json` SHA-256 `257df187fdfa7fd01b8c5262228e61eabcaa413bb5b324693967497199839bff`，UTC `2026-12-24T06:56:39Z` 至 `06:57:18Z`；run2 `ce4554d2ae6b22be39e4cd581f4e5671409a9b3c3fa172791ebc84e39be654f3`，`06:57:19Z` 至 `06:57:58Z`。每轮三次应用启动均正常退出；真实悬停/按下像素核对通过；首次输入两条命令各只产生一次插入，首次添加后没有回执，点击库条目等待 800 ms 仍无回执，随后物理 Enter 才产生 10 字节无换行 `enter-only`（SHA-256 `8e718692ddd3d58508226f8022c56377db4b310ba2d30f65aaac24d673b467eb`）；重开只确认删除写入前文件不变，同卡二击仅移除目标，再次重开仅余 ID 1 `Get-Location`，`next_id=3` 保持单调。最终磁盘文件同字节 115 字节，文本写入边界和 7 种故障语义由单测覆盖，未在真实 GUI 注入写盘失败。

**最终 release 的六按钮指针与窗口状态。** 另用受控隔离配置启动最终 release，由系统鼠标指针逐个悬停并截图；日志确认最大化/还原、命令库开合、最小化隐藏与恢复及干净关闭。归档 **19 张** PNG（16 张 1136×729、3 张最大化 1904×1072），逐图读取六按钮 SVG/字形区域像素并与实际状态核对：所有默认态内部为黑、描边为 `rgb(58,58,63)` 类冷灰；六按钮各自悬停时仅目标内部变为 `rgb(21,21,21)` 并出现亮描边，其余保持默认；按下态（最大化、命令库、最小化）实拍对应 `rgb(42,42,48)` 冷石墨填充，旧暖橙色零命中。最大化原生已生效而左键尚未释放时，最大化入口显示冷白按下填充与重叠双框；释放后回到默认；恢复入口悬停时显示双框与亮边。最小化按下并释放后真实隐藏，`SW_RESTORE` 恢复后指针仍在按钮上时仅显示 `rgb(21,21,21)` 悬停，不残留按下；移开后回到默认。像素的精确区域坐标、主色计数和每图摘要见[审计清单](evidence/command-library-alpha11/audit.json)的 `physical_pointer_probe`。

**归档、审阅与边界。** 最终回归原样归档在 [alpha.11 run1](evidence/command-library-alpha11/run1/result.json)／[run2](evidence/command-library-alpha11/run2/result.json)，窗口控制证据在 `docs/evidence/chrome-controls-alpha11`（19 PNG 加探针脚本与 stdout/stderr）。[审计清单](evidence/command-library-alpha11/audit.json) **78,782 字节**，SHA-256 `43ead097428d07bb318551f2ad10a1d86ab10bf267b62c28490906e95171b7c0`，逐文件核对正式原件与归档副本的字节数和摘要，并记录发布 exe、产品源、质量门、两轮报告、逐图按钮区域与探针日志；临时审计生成器不属于产品源码。已人工读取典型截图并核对按钮图标含义，但未对全部 19 张另做逐图审美签收。结论限于单一 Windows 桌面、100% DPI、默认暗色主题、受控最终 release 与所测真实键鼠切片；不逐主题、DPI、实体鼠标手感、IME、其他 Windows 版本或长时压力推广，也未验证签名。exe 未签名，缺口关闭前 M0 保持进行中。

### 2.46 命令库面板说明字段、紧凑列表与圆控统一（alpha.12 冻结前样式候选）

> 本节记录版本号与图标切换到 alpha.12 之前的同源样式候选；其 exe 身份仍是历史候选，最终发布件见 §2.47。

**范围与实现。** 在 alpha.11 之后的工作区中，命令库模型升级为 `commands.json` 版本 2：条目可带可选单行 `description`（去首尾空白、最多 160 字符、拒绝控制字符、不参与去重，也不写入 PTY）。版本 1 文件加载时在内存升级且不改写磁盘，下一次成功保存时写入版本 2。面板新增第二个输入字段，`Tab` 在命令与说明之间切换，`Enter`（含 `Shift+Enter`）或底部 `+` 提交，说明为空时卡片显示「暂无说明」。卡片增加说明行，同时缩小卡片内边距、列表间距和滚动区内边距；卡片命令与说明各自限制为两行。卡片删除圆控和表单添加圆控改用 `design.rs::chrome_control`（与最小化、最大化相同外框、描边、悬停/按下反馈）；添加使用白色加号描边，删除使用共享圆框内的垃圾桶描边，确认时仅图标转为品牌橙色；点击行为、二次确认、草稿生命周期、只读错误与原子保存语义保持。使用边界见[配置指南](configuration.md#命令库与-toml-分开保存)。

**源码冻结后的最终质量门。** `cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出码均为 0；Clippy 日志仅保留第三方 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示。`cargo test --workspace --locked --offline --quiet` 退出码 0，**181 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 49、pty 7、独立 pty-tests 2、settings 34、term-core 23；唯一 ignored 为既有 pty 资源压力测试。独立目标目录 `target/release-final` 的锁定离线 release 构建退出码 0，产物 `target/release-final/release/rustshell-gpui.exe`：**11,521,536 字节**，SHA-256 `C66D368BB315C3DFC8570B31DBB1524FD53D38AF13DD0DC7D89586C821B3A3DC`，`--version` 退出码 0、stdout `RustShell GPUI 0.1.0-alpha.11`（未提升版本号、未发布）。原始质量日志保存在 `target/command-redesign-qa/`，exe 身份与版本回执同目录留档；该 exe 是本地未发布候选，不是上面的 alpha.11 公开下载件，且整轮未提交或推送。

**最终候选的真实桌面定向回归。** 用临时 Win32 指针探针在隔离 `--config target/command-redesign-live/config.toml` 上启动上述最终 exe，使用真实系统鼠标输入、键盘/系统剪贴板与真实 PowerShell PTY；不改日常 `%APPDATA%\RustShell`，不向其他运行窗口发输入。一次完整通过（退出码 0，`target/command-redesign-qa/release-probe.log`、`target/command-redesign-live/`）：六次添加覆盖鼠标 `+`、`Enter`、`Tab`、粘贴和带/不带说明、两行截断；新增 1–6 的状态与长度写入 trace，最终 `commands.json` 为版本 2、只保留 ID 1–5、`next_id=7`，其中 ID 5 的说明为空字符串、其余长度 10/13/12/32 字符。第一次点击删除圆控产生 `delete_armed id=6`（文件不变），第二次产生 `deleted id=6 count=5`；同时最大化/还原日志与窗口尺寸 `1888×1056`→`1136×729`、进程清理退出 0。探针曾因延迟的悬停提示遮挡底部添加圆控或干扰按下时序而只得到部分证据；这些轮次不计为通过，调整临时探针先移开再在提示延迟内完成按下后，最终 exe 上重新完整通过。

**实际像素状态。** 对最终通过的截图核对同一色板：添加圆控默认内部 `rgb(0,0,0)`、悬停 `rgb(21,21,21)`、按下 `rgb(42,42,48)`，对应色域计数 733/717/717；删除圆控默认黑、悬停 `rgb(21,21,21)`、按下 `rgb(42,42,48)`，对应计数 691/675/675。同一 exe 标题栏最小化与最大化悬停内部也是 `rgb(21,21,21)`（729/706 像素），且两组控件直接共用 `chrome_control`。第一次删除点击后垃圾桶图标出现橙色并保留圆控结构，第二次点击移除条目；取消确认由面板状态机单测覆盖。探针截图是 `target/` 下的临时验收物，不纳入版本库，不声称为逐图审美审阅；未做真实 GUI 写盘失败注入、任意 IME、其他 DPI/主题矩阵，这些边界沿用既有单测并保留为未覆盖。

### 2.47 alpha.12 最终发布件：Rust Signal 图标、质量门与隔离桌面回归

**版本与门禁。** 工作区版本统一为 `0.1.0-alpha.12`；源冻结后记录 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet`，退出码均为 0（`target/alpha12-qa/gates.exit`、`fmt.log`、`clippy.log`、`test.log`）。默认测试 **181 passed / 0 failed / 1 ignored**，唯一忽略为既有 pty 资源压力测试；Clippy 仅保留第三方 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示。独立 `CARGO_TARGET_DIR=target/alpha12-release-target` 的锁定离线 release 构建退出 0（`target/alpha12-qa/release-build.exit`、`release-build.log`），产物 `target/alpha12-release-target/release/rustshell-gpui.exe` 为 **10,755,584 字节**，SHA-256 `5eba587e2289adab68573990b36cf317233c2b5e28c27de4ee28982cb6e2dbf2`；`--version` 退出 0 并输出 `RustShell GPUI 0.1.0-alpha.12`。上述门禁与身份只对应这一份最终源和 exe。

**最终 release 的图标资源。** 用 `System.Drawing.Icon.ExtractAssociatedIcon` 的临时探针从最终 exe 提取图标为 `target/alpha12-qa/extracted-release-icon.png`（1630 字节）；其 SHA-256 与调试件 `target/alpha12-qa/extracted-debug-icon.png` 相同，为 `4C8018DC9B6DC43203209A6E87F5D728F841C3BF4358C8EEE206922D96A22E12`。以最终 exe 和隔离配置 `target/alpha12-qa/release-live-icon/config.toml` 启动，记录 `target/alpha12-qa/release-live-icon.log`，窗口实拍 `target/alpha12-qa/release-live-icon/00-idle.png`；从实拍裁出的标题栏放大核对图 `target/alpha12-qa/release-titlebar-brand-3x.png` 可见左侧圆形深色品牌位、白色 RUSTSHELL 字样与由内嵌资源绘制的标识。原压缩包内 PNG/ICO 已复制进 `assets/branding` 与 GPUI 资源目录，应用运行时仍从 exe 和内嵌资源加载，不依赖外部路径。

**最终 release 的受控桌面回归。** 用 `target/command-redesign-probe.ps1` 对上述同哈希 exe 在隔离 `--config target/command-redesign-live/config.toml` 下发送真实系统指针/键盘与系统剪贴板输入：窗口从 `1136×729` 最大化到客户区 `1888×1056` 后恢复 `1136×729`，进程正常退出 0；空库启动后六次添加均成功（鼠标 `+`、`Tab`、`Enter`、有无说明与两行截断），第一次删除点击产生 `delete_armed id=6`，第二次产生 `deleted id=6 count=5`。最终隔离库读回为版本 2，仅保留 ID 1–5、`next_id=7`，说明长度 10/13/12/32 与空说明均保留。最终通过记录 `target/alpha12-qa/release-command-probe-rerun.log`，截图为 `target/command-redesign-live/00`–`16`。同一 exe 的首次探针运行中第二次系统鼠标按下没有产生应用事件，该轮未删除并留档 `target/alpha12-qa/delete-flicker-run1`，未计为通过；相同脚本复跑成功，未将一次输入时序异常记为压力稳定性结论。探针产物只留 `target/`，不纳入版本库；本切片不覆盖高 DPI、多显示器、任意 IME、写盘失败注入或长时间交互压力。

### 2.48 文件目录按钮与当前 shell 目录树（上一轮候选，由 2.49 取代）

**实现与边界。** 右上角命令库按钮下方新增同款悬浮按钮，沿用圆角外形、边框、悬停/按下和展开状态令牌，使用文件夹图标。打开后右侧显示「文件目录 / FILE TREE / SHELL CWD」、当前目录和可展开/收起的目录树；子目录按节点异步读取，支持滚动，点击文件不会向终端写入。命令库与目录面板互斥，`Esc`、点击外部、切换焦点或窗格操作收起目录面板，轮换到其他窗格时重新读取该窗格目录。终端核心从该 PTY 的输出流增量解析 `OSC 7` 与 PowerShell `OSC 9;9` 目录报告，启动的参数路径、shell 命令和提示符文本不参与目录猜测。受管 PowerShell 7 启动脚本保留原提示符并追加目录报告；无该报告的会话回退到平台进程当前目录查询，因此 `cd` 后打开或再次点击可读到新目录。面板已经打开时，定时轮询也会对照活动终端的最新目录报告：根目录改变就重置滚动并重新读取，路径等价（仅大小写或分隔符不同）或窗格未变时保留当前展开状态；点击瞬间先同步一次，已有未同步的目录变化时刷新并保持打开，否则本次点击收起。无目录报告的 shell 不会仅靠定时查询发现任意后台目录变化，但再次点击会重新查询；所有这些路径都不向终端注入命令。隔离验证没有改写用户 PowerShell profile 或日常配置。

**最终质量门与产物。** 在加入打开状态自动跟随的最终源码上，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 退出码均为 0；Clippy 仅保留第三方 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示。测试 **192 passed / 0 failed / 1 ignored**，唯一忽略为既有 16 MiB ConPTY 资源压力测试。独立目标目录 `target/release-final` 的锁定离线 release 构建退出码 0，产物 `target/release-final/release/rustshell-gpui.exe` 为 **10,904,064 字节**，SHA-256 `0A39B23D1C7157EABB9B964C848F8BFE3739180B5C54290CC5E7B231B4445E58`，重定向读取 `--version` 退出 0、stderr 为空、输出 `RustShell GPUI 0.1.0-alpha.12`。质量日志和版本回执保存在 `target/fmt-live-final.log`、`target/clippy-live-final.log`、`target/test-live-final.log`、`target/release-live-final-build.log`、`target/live-release-version.txt`；没有提交、推送或发布。

**同一最终 exe 的隔离桌面回归。** 用 `target/probe-directory-menu.ps1` 对上述哈希的 release 驱动本次启动的隔离 PowerShell 7，仅使用真实系统指针/键盘/系统剪贴板输入和隔离 `--config`。`target/ad-hoc-directory-live-release/` 记录 14 张窗口截图，`target/final-live-release-smoke.log` 记录 PASS：按钮与命令库按钮的默认、悬停、按下及收起恢复；目录面板显示并展开 `apps`，折叠后回到初始树；滚动到 `files`、文件点击无副作用、第二次点击关闭、点击外部关闭、`Esc` 收起；命令库打开时目录关闭，再点目录按钮可切换回目录。最后在目录面板保持打开时向终端真实输入 `cd apps`，没有关闭、重开或再次点击按钮，日志自动报告 `directory_menu followed ... generation=6 cwd=E:\RustShell\apps`，目录树读取 `node=0 path=E:\RustShell\apps entries=2 dirs=2 files=0`，且整个探针的打开/关闭切换次数保持 5/4 不变；[归档截图](evidence/directory-menu/release-live-apps.png)（SHA-256 `48EDE84C0585D8CEA727CCF93F212FEA5C70E57023352D47EEE4D15AEE6819DF`）中终端命令、已打开面板的新路径和两个子目录相互对应。该切片覆盖本机 100% DPI 的 PowerShell 7、受管目录报告和普通目录；无目录报告时的后台自动刷新、其他 shell/平台回退、高 DPI、无权限或读取失败注入、大目录和符号链接循环未做真机矩阵，已有目录模块单测覆盖同路径保留与新根目录/窗格刷新。

### 2.49 文件目录右键菜单：用系统默认程序打开（alpha.13 冻结前候选）

**实现与交互。** 文件目录树中只有普通文件和文件夹提供右键动作：在光标所在的工作区位置显示一个小型菜单，列出条目图标、名称和「文件」或「文件夹」类型，以分隔线下的「用默认程序打开」作为唯一动作。其他条目类型不弹出菜单。菜单沿用目录面板的深色表面、细描边和圆角，动作行悬停使用 `COMMAND_SURFACE_HOVER`，按住时使用 `NIGHT_CONTROL_ACTIVE`；选择目标只是临时浮层，不会展开、折叠或重新读取目录树。左键或其他右键会切换目标；`Esc`、在面板内空白处左键或外部点击仅关闭浮层，原目录树及滚动保持。动作在鼠标按下时立即消费，防止重复触发；原生 `ShellExecuteW` 在短生命周期工作线程执行，结果经现有定时轮询返回 UI，避免在 GPUI 鼠标回调中启动默认程序时嵌套系统消息导致窗口状态重入。启动失败写入目录面板底部的「打开失败」提示；已关闭、切换目标或换代目录树的迟到结果不会覆盖当前界面。实现不向终端输入命令。

**最终质量门与产物。** 在右键菜单及异步启动修复的最终源码上，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 退出码均为 0；Clippy 仅保留第三方 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示。测试 **196 passed / 0 failed / 1 ignored**，唯一忽略为既有 16 MiB ConPTY 资源压力测试；目录模块的 10 项定向单测另单独通过。独立目标目录 `target/release-final` 的锁定离线 release 构建退出码 0，产物 `target/release-final/release/rustshell-gpui.exe` 为 **10,979,328 字节**，SHA-256 `76EB65A505A9BD84162DEDC1474482CCAAAC4E6E8FB6D74818CA7FB2B79836E3`，重定向读取 `--version` 退出 0、stderr 为空、stdout 为 `RustShell GPUI 0.1.0-alpha.12`。没有提交、推送或发布。

**同一最终 exe 的隔离桌面回归。** 用 `target/probe-directory-context.ps1` 对上述同哈希 exe 启动本次隔离 PowerShell 7（`--config target/ad-hoc-directory-context-release/config.toml`，工作目录为该次生成的夹具），用真实系统指针/键盘输入。`target/ad-hoc-directory-context-release/` 的 10 张截图与 `stderr.log` 记录 PASS：文件目录按钮打开当前目录树；右键文件夹显示橙色文件夹图标、名称、类型和默认程序动作，移入动作行见悬停背景 `#202028`，按下后浮层立即关闭、原树保持不变，系统实际打开带该夹具标题的 Explorer 文件夹窗口；右键文件显示文件图标和「文件」类型，动作按下后系统实际启动默认关联的 RustOpen，新建进程打开对应 `Note-<夹具>.txt`（PID 5192，随后仅关闭探针启动的窗口和进程）。`directory_open` 两条日志均为 `result=ok`，没有 `panicked`。随后验证 `Esc` 只关闭右键浮层而目录树保留、连续右键在两个目标间切换且不会读写子目录、左键点面板只关浮层；关闭应用进程退出 0。归档悬停截图：[文件夹菜单](evidence/directory-menu/release-context-folder.png)（SHA-256 `FCCAE58A7D242D600DFB082920060A5A5373114E8D94CE3AABDEFAA32373AD0D`）与[文件菜单](evidence/directory-menu/release-context-file.png)（SHA-256 `61F472F4D69A14133FA2205FF5146FE0542CF04973F3C60268EF4A8D4AD68D8B`）。动作在按下时即消费并关闭，故按住期间未保留独立 pressed 颜色截图；按下触发与恢复由实际系统打开、日志及前后截图核对。失败提示和迟到结果过滤由目录单测覆盖，未做权限拒绝的系统注入；本机默认程序关联是文件夹 Explorer 与 `.txt` 的 RustOpen，不外推到其他文件类型、无关联 handler、高 DPI、多显示器、长菜单或触摸/键盘导航。

### 2.50 alpha.13 最终发布件：版本升级、质量门与同一 exe 的目录打开回归

**版本与质量门。** 三个功能增量在 alpha.12 本地候选上验收后，发布前把 workspace 各包版本同步提升为 `0.1.0-alpha.13`，锁定依赖与最终发布元数据随后冻结；此后只编辑 README、配置/发布/M0/测试文档与发行说明，不再改源码或资源。在最终源码上，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 退出码均为 0（`target/release-final-build.log`、`target/final-clippy.log`、`target/final-tests.log`）；Clippy 仅保留第三方 `proc-macro-error2 v2.0.1` 的 future-incompatibility 提示。测试 **196 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 60、pty 9、独立 pty-tests 2 通过／1 资源压力忽略、settings 34、term-core 25。独立目标目录 `target/release-final` 的锁定离线 release 构建退出码 0，产物 `target/release-final/release/rustshell-gpui.exe` 为 **10,979,328 字节**，SHA-256 `5E7BD065FAF98FF39B6A2D81469EE1A7EEC6E6ADAA369A805BEDD0A15C912BE1`；重定向读取 `--version` 退出 0、stderr 为空、stdout `RustShell GPUI 0.1.0-alpha.13`（`target/alpha13-version.stdout`）。这些门禁、字节摘要与版本只对应这份最终 exe；三份功能候选在版本提升前的旧摘要见 §2.48–§2.49，不冒充发布件。

**最终 exe 的定向桌面回归。** 用 `target/probe-directory-context.ps1` 对上述同哈希 alpha.13 exe 在隔离 `--config target/alpha13-release-context/config.toml` 与临时夹具上发送真实系统指针/键盘输入；命令 `pwsh -NoProfile -File target\probe-directory-context.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\alpha13-release-context` 退出 0，`target/alpha13-release-context.log` 末行为 `DIRECTORY CONTEXT MENU SMOKE PASSED`。应用日志 `target/alpha13-release-context/stderr.log` 无 `panicked`：目录按钮打开夹具树 `entries=2 dirs=1 files=1`；右键文件夹出现「文件 / 文件夹」菜单，动作后浮层关闭且 `directory_open kind=文件夹 ... result=ok`，真实打开带夹具标题的 Explorer 窗口；右键文件后 `directory_open kind=文件 ... result=ok`，系统实际启动默认关联的 `E:\RustOpen\target\release\rustopen.exe`（pid 13216，探针随后仅关闭该次启动的窗口/进程）；`Esc` 只关右键浮层而目录树保留，连续在两个目标间切换菜单，面板内点击只关菜单。10 张隔离截图存于 `target/alpha13-release-context/`，不纳入版本库。其他目录树、自动跟随、右键/异步启动的逐项状态机与失败边界沿用 §2.48–§2.49 的候选证据及单测，发布件本轮不重复铺开全部三个探针；不外推其他文件关联、无权限、高 DPI、多显示器、长时压力或键盘菜单导航。

### 2.51 alpha.14 冻结前候选：凭据保存、一键登录与远端 SFTP 目录树

**范围与实现。** 这是 `0.1.0-alpha.14` 版本提升前的冻结候选证据，候选仍报告 `0.1.0-alpha.13`；它的身份不冒充最终发布件，最终同源重建与回归见 §2.52。`ssh.rs` 在文件目录按钮下方增加共享圆控的 SSH 入口、连接列表、密码/密钥表单、二次确认移除与分屏登录；`remote.rs` 负责校验、DPAPI 加密存储（活动配置旁的 `ssh-credentials.json`）、系统 OpenSSH 参数、自调用 askpass、SFTP v3 列目录与属性读取；`directory.rs` 的记录按本地或远端来源区分，远端根由 SFTP 解析，子目录按需读取，本地 `ShellExecuteW` 右键动作不作用于远端；`main.rs` 与 `commands.rs` 将 SSH 面板、分屏及目录来源接入活动的 SSH 窗格，`Cargo.toml` 仅启用已有的 `windows-sys` Cryptography 特性。

**冻结源码的质量门。** 调试候选（`target/ad-hoc-ssh-debug-10`，18 张截图）通过后只编辑 README 与配置/测试文档。最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet`、独立 `CARGO_TARGET_DIR=target/release-final` 的锁定离线 release 构建退出码均为 0。日志为 `target/final-ssh-fmt.log`、`target/final-ssh-clippy.log`、`target/final-ssh-tests.log`、`target/final-ssh-release-build.log`；Clippy 仅有第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试合计 **205 passed / 0 failed / 1 ignored**，其中 desktop 62、desktop config_cli 4、GPUI 69、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25；新增针对性检查包括 SSH 表单焦点/密钥字段/非法控制字符、凭据校验与 DPAPI 原子替换、SFTP 短包及边界属性解析。

**冻结候选 exe。** `target/release-final/release/rustshell-gpui.exe` 当时为 **11,290,624 字节**，SHA-256 `7734DADAEE4FC8592529B2767B61C313E8D411C8E185D5D15EC853FD0F961C01`；经 `.NET Process` 重定向读取 `--version`，退出 0、stderr 0 字节、stdout `RustShell GPUI 0.1.0-alpha.13`（`target/final-ssh-version.stdout`/`.stderr`）。该阶段仍是开发候选；其后版本提升并用最终发布件重新验收，最终证据见 §2.52。

**冻结候选的真实桌面回归。** 对上述同哈希 exe 运行 `pwsh -NoProfile -File target\probe-ssh.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ssh-release`，退出 0，`target/final-ssh-release-probe.log` 末两行为 `SSH PROBE PASSED` 与产物目录。探针使用隔离的 `--config target\ad-hoc-ssh-release\config.toml`、独立的本机回环 paramiko SSH/SFTP 夹具（端口 `22422`）以及真实系统指针/剪贴板/键盘输入，共 18 张 `1136×729` 截图；应用 `stderr.log` 39 行、无 `panicked`/`RefCell already borrowed`，`stdout.log` 0 字节，探针拥有的应用正常关闭且退出 0。日志核对与截图抽查结果：

- SSH 入口在文件目录下方，同款圆控具备默认/悬停视觉，点击展开表单；首开表单可录入主机、非默认端口、用户名、密码与可选名称，`Tab`/`Shift+Tab` 生效。`Enter` 保存并登录后日志为 `ssh_credential saved id=1 auth=密码`、`ssh_login pane=2 endpoint=fixture@127.0.0.1:22422 ok=true`、`pane_spawned pane=2 kind=ssh ...`；隔离凭据文件存在明文密码为 false，含 DPAPI 密文和正确元数据。SSH 分屏接受真实命令 `printf remote-roundtrip-641`，回显样例包含 `fixture-shell-ready` 与 `remote-roundtrip-641`。
- 在该活动 SSH 分屏点击文件目录，日志从本机路径切换为 `directory_menu toggled open=true pane=2 remote=fixture@127.0.0.1:22422`；首次 SFTP 根为 `/home/fixture`（`entries=5 dirs=2 files=3`），面板显示 `~`、`.config`、`项目空间`、`README.md`、`run.sh`、`中文文件.txt`。点击 `项目空间` 后由服务端加载 `/home/fixture/项目 空间`（`entries=1 dirs=0 files=1`），展开显示 `设计稿.txt`。右键远端文件夹不产生本地默认程序菜单日志。归档的 [远端目录树](evidence/ssh/remote-tree.png) 已更新为 §2.52 最终 exe 的截图。
- 切换 SSH 面板不破坏已保存列表；点击已保存的密码行，一次点击即创建独立 `pane=3` 并再次认证成功。随后用受口令保护的隔离 RSA 夹具私钥录入密钥方式：真实认证服务端记录 `AUTH publickey fixture True`，保存的 JSON 有两条正确记录且不含私钥口令明文；再次点击保存的密钥行，一按创建 `pane=5` 且服务端公钥认证计数增加，无需重新键入口令。归档的 [保存的密码与密钥连接](evidence/ssh/saved-connections.png) 已更新为 §2.52 最终 exe 的截图。

**覆盖边界。** 真实桌面只验证一个受控 Windows 桌面的本机 OpenSSH 9.5 客户端与回环 paramiko 夹具，不能等同于公网/真实服务器矩阵；未逐项实机覆盖移除凭据、重启读回、错误密码/口令、主机密钥变更、断网/超时/超大目录、键盘完整遍历和无口令私钥。相应校验、原子替换、过期结果、远端空态/错误与 SFTP 异常/上限主要由单元测试覆盖，未验证远端上传下载、端口转发、SFTP 自动跟随或远端默认程序打开。终端最初本地提示符仍出现既有的缺字方框（见 §9），不属于 SSH 表单或远端路径的错误；未逐张人工审美签收全部 18 图。

### 2.52 alpha.14 公开预发布：版本提升、质量门与同一 exe 的 SSH 回归

**版本与质量门。** SSH 增量在冻结候选上验收后，发布前只把 workspace 各包版本同步提升到 `0.1.0-alpha.14`（`Cargo.toml` 与 `Cargo.lock` 的五个工作区包）；随后源码冻结，只编辑 README、配置/发布/M0/测试文档、归档截图与发行说明，并打包上传。在最终源码上，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 均退出 0；日志为 `target\alpha14-fmt.log`、`target\alpha14-clippy.log`、`target\alpha14-tests.log`，退出码另记在对应的 `target\alpha14-*.exit`。Clippy 仅有第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试合计 **205 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 69、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。独立目标目录 `target\release-final` 的锁定离线 release 构建退出 0（`target\alpha14-release-build.log`、`target\alpha14-release-build.exit`）。

**最终 exe 身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,290,624 字节**，SHA-256 `26668AD9FF696588E8D1237839240763DFB235B2F9DFA7158599774E235633B5`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stderr 0 字节，stdout 为 `RustShell GPUI 0.1.0-alpha.14`（`target\alpha14-version.stdout` / `.stderr`）。这些身份与 §2.51 的冻结候选 `7734DADA…` 分开；最终回归后未再修改源码。

**同一最终 exe 的真实桌面回归。** 用已启动的隔离本机回环 paramiko SSH/SFTP 夹具（`target\ssh-probe\server.py 22422`，`target\ssh-probe\server-current.log`）运行 `pwsh -NoProfile -File target\probe-ssh.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ssh-alpha14-release`；退出码 0（`target\alpha14-release-probe.exit`），`target\alpha14-release-probe.log` 末两行为 `SSH PROBE PASSED` 与最终产物目录。探针只通过真实系统指针/剪贴板/键盘输入驱动本次隔离应用，产物目录 18 张 `1136×729` 截图；`stderr.log` 39 行、无 `panicked` 或 `RefCell already borrowed`，`stdout.log` 0 字节。核对日志及隔离凭据：

- **凭据与登录。** 密码和带口令 RSA 密钥均从表单保存并登录，日志依次出现 `ssh_credential saved id=1 auth=密码`、`ssh_credential saved id=2 auth=密钥`，以及 `pane=2` 至 `pane=5` 的 `pane_spawned kind=ssh`、`ssh_login ... ok=true`（每次对应独立新分屏）。密码分屏接受真实命令并回显 `remote-roundtrip-641`；点击已保存的密码行和密钥行分别再次一按登录，无需重新填写凭据。夹具服务端本次记录 `AUTH password fixture True` 四条、`AUTH publickey fixture True` 四条。`ssh-credentials.json` 可解析为版本 1、两条元数据正确（密码和密钥各一条）的记录，两条 `secret` 均为 492 字符十六进制 DPAPI 密文；文件不含夹具密码明文，也没有私钥口令明文字段。测试密码仅存在受控夹具，归档截图未显示已保存口令。
- **远端目录树。** 在活动 SSH 分屏点击文件目录，日志 `directory_menu toggled open=true pane=2 remote=fixture@127.0.0.1:22422 generation=1`；SFTP 根 `loaded pane=2 node=0 path=/home/fixture entries=5 dirs=2 files=3`，展开服务端目录 `项目 空间` 后 `loaded pane=2 node=2 path=/home/fixture/项目 空间 entries=1 dirs=0 files=1`。截图显示双分屏中右侧 SSH 会话、目录栏 `/home/fixture`、`~`、`.config`、`项目空间`、`设计稿.txt`、`README.md`、`run.sh`、`中文文件.txt`；这一轮仍保持单目录面板覆盖终端右缘，未把远端路径交给本机打开。归档成品截图：[远端目录树](evidence/ssh/remote-tree.png)（35,979 字节，SHA-256 `4500B169F4CAAD4146A4AB70E0E9E50A2681C16C9101F7C2C3D107995BD56ED9`）与[两条已保存密码/密钥连接](evidence/ssh/saved-connections.png)（40,882 字节，SHA-256 `280E17AABE74694EDF83E6AB11F9123E339012E8D678B06206E90DDD96CC851D`），均取自本次最终 exe 产物。

**边界。** 本轮为定向复验，不重复铺开全部错误状态或 UI 变体；单测与 §2.51 的冻结前真实桌面证据继续覆盖表单焦点/密钥字段、非法字符、DPAPI 原子替换、SFTP 短包/属性解析、远端右键不触发本机打开等边界。真实桌面仅一个受控 Windows 桌面、本机 OpenSSH 9.5 客户端与回环夹具，不外推公网、其他服务器、移除/重启读回、错误口令、主机密钥变更、断网/超时、超大目录或全部键盘导航；不提供远端上传下载、端口转发、远端默认程序打开或 SFTP 目录自动跟随。终端本地提示符的既有缺字方框不属于 SSH 表单或远端路径错误；未逐张人工审美签收 18 张图。

### 2.53 alpha.14 后续源码候选：SSH 表单剪贴板与右键粘贴

**范围与实现。** §2.52 的发行件发布后，用户反馈 SSH 新建表单难以粘贴内容。该修复只改 `apps/rustshell-gpui/src/ssh.rs`：表单获得键盘焦点时，`Ctrl+V`（以及平台主修饰键 `Cmd+V`）与 `Shift+Insert` 读取剪贴板并追加到当前字段；每个可编辑字段支持真实右键打开一个小型「粘贴 Ctrl+V」菜单，左键动作只作用于它所对应的字段，菜单随字段/焦点与面板生命周期关闭。首尾 `CR`/`LF` 仅作为剪贴板行框架剥离，内部换行与控制字符、空文本、超长内容不修改表单并显示提示；保留密码、路径和口令中的空格，不记录粘贴明文，不将快捷键传入终端。右键菜单定位限在当前表单面板可见范围内，不跨越文件目录菜单或窗口边缘。§2.51–§2.52 保留为已公开发行件及其冻结前候选的历史证据；本节实测的修复 exe 版本字符串仍为 `0.1.0-alpha.14`，但哈希不同，尚未提交、推送或重新发布。

**冻结源码的质量门。** 调试候选通过真实桌面交互后冻结源码，仅在 `ssh.rs` 的测试模块新增右键菜单边界、字段对应与焦点/生命周期清理检查；随后只编辑文档和归档一张已生成的截图。最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 和独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建均退出 0；日志与退出码记录在 `target/paste-fix-fmt.log`/`.exit`、`target/paste-fix-clippy.log`/`.exit`、`target/paste-fix-tests.log`/`.exit`、`target/paste-fix-release-build.log`/`.exit`。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **208 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 72、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。新增单测覆盖空文本、多行/内部控制字符、超长内容、首尾换行剥离、追加及空格保留，以及右键菜单的字段作用域、边界夹取和焦点/表单生命周期清理；快捷键与菜单点击的输入路由由真实桌面回归核对。

**同源最终候选身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,317,760 字节**，SHA-256 `DE3305E2A456158AFE144421BF1500419C484E931990308156D65C0E4A299091`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.14`，stderr 0 字节（`target/paste-fix-version.stdout`/`.stderr`）。它是本节候选修复件，不替代 §2.52 的公开发行资产身份。

**同一候选 exe 的真实桌面回归。** 对上述 exe 运行 `pwsh -NoProfile -File target\probe-ssh-paste.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ssh-paste-release`，退出 0，日志 `target/paste-fix-release-probe.log` 末行为 `SSH PROBE PASSED`。探针用真实系统剪贴板、键盘与鼠标输入驱动隔离配置下的应用，连接本机回环 OpenSSH/SFTP 夹具，产出 22 张截图；应用 `stderr.log` 4,151 字节、`stdout.log` 0 字节，无 `panicked` 或 `RefCell already borrowed`。日志确认：

- 主机字段用 `Shift+Insert` 贴入 `127.0.0`，真实右键出现 `ssh_form paste_menu opened field=host`，左键菜单项后追加 `.1`（`ssh_form pasted field=host chars=2`）；整个表单继续保存密码凭据并登录 `fixture@127.0.0.1:22422`。端口、用户名、密码（28 字符）、名称及密钥路径、口令也各自通过真实剪贴板写入和 `Ctrl+V` 录入并保存；第二个 SSH 分屏一按已保存凭据即登录成功。事件日志不含明文密码或口令。
- 在同一活动的 SSH 分屏打开文件目录，SFTP 根目录加载 `/home/fixture`（`entries=5 dirs=2 files=3`），展开远端子目录成功；远程目录识别与分屏登录路径没有回归。产物 `config.toml` 与 `ssh-credentials.json` 仅位于隔离目录，夹具密码未明文落盘。
- 归档[最终候选的字段右键粘贴菜单](evidence/ssh/paste-menu.png)取自本次候选的 `03b-host-paste-menu.png`：31,727 字节，SHA-256 `7DACB68AD58D8B3EBE5AEC8F5F77795B2321D4D902474812D3646FBD5BB07455`。

**边界。** 真实桌面测试集中在一个受控 Windows 桌面、本机 OpenSSH 9.5 与回环夹具；快捷键与右键菜单的 GUI 验证聚焦主机路径与密码/密钥保存主流程，其余字段和边界主要由单测及表单控件验证。未将修复件混同已公开的 alpha.14 发行资产，也未声称 CI、发布或公网服务器验证完成；原发行说明仍保留其自身哈希与验收记录。

### 2.54 alpha.14 后续源码候选：SSH 表单原生中文输入与输入法组合（触发按钮图标调整前）

**范围与实现。** 用户继续反馈 SSH 表单输入中文时上屏及拼音残留问题。新增共享的 GPUI 文本输入桥接 `apps/rustshell-gpui/src/text_input.rs`，仅当终端根获得焦点时向 GPUI 注册元素输入处理器；根键盘拦截只有在真正处理该事件时才停止传播，原生文本输入不阻断。`apps/rustshell-gpui/src/ssh.rs` 的新建表单接入文本/组合事件：中文输入法等待选时的拼音只作为临时预览，上屏才提交到对应字段，取消、失焦或切换字段清理临时态；直接 Unicode 字符同样可入字段，控制字符、超长输入与组合范围边界由单测校验。本次没有改写终端自身的键盘编码和普通终端 IME 路径。§2.51–§2.53 保留为发行件及此前候选的历史证据；本节 exe 的版本字符串仍是 `0.1.0-alpha.14`，但源码与哈希已不同，尚未提交、推送或重新发布。

**冻结源码的质量门。** 调试候选完成真实桌面验收后冻结源码，只在 `ssh.rs` 的测试模块追加两条组合态检查，随后仅编辑文档和归档两张已生成截图。最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 和独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建均退出 0；日志与退出码在 `target/ime-final-fmt.exit`、`target/ime-final-clippy.log`/`.exit`、`target/ime-final-tests.log`/`.exit`、`target/ime-final-release-build.log`/`.exit`。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **210 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 74、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。新增单测验证预填内容与组合范围、替换及提交 Unicode、空提交、取消/切换模式不残留预览、非法内部控制文本与字段上限不改动原值；SSH 定向测试 7 项通过。

**同源最终候选身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,353,088 字节**，SHA-256 `4D2369967E6DB0DF90D6D26F02FBDD1626EEE5B9211FE4C6D51B376EF3383FF3`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.14`，stderr 0 字节（`target/ime-final-version.stdout`/`.stderr`）。这是图标调整前的候选修复件，其验收记录保持当时的产物身份；仅修改触发按钮绘制的后续候选见 §2.55，不替代 §2.52 的公开发行资产身份。

**同一候选 exe 的真实桌面 IME 验收。** 对上述 exe 运行 `pwsh -NoProfile -File target\probe-ime-compose.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ime-final-release`，退出 0，日志 `target/ime-final-release-probe.log` 末行为 `IME PROBE PASSED: 04090409 -> 08040804 ; 08040804 -> 04090409`。探针用真实系统键盘事件驱动隔离配置下的 SSH 新建表单，切换到中文键盘布局（`08040804`）后依次按 `N I H A O`，应用记录五次 `ssh_form composition field=host chars=1/2/4/5/6`；[组合中截图](evidence/ssh/ime-composing.png)可见主机字段直接显示待上屏的 `中文ni'hao`。真实空格提交后只记录一次 `ssh_form text_input field=host chars=2`，切到英文布局（`04090409`）逐键输入 `abc123` 产生六条 `chars=1`，[提交后截图](evidence/ssh/ime-committed.png)显示 `中文你好abc123`；更早的逐字符原生 Unicode 探针也确认直接输入“中文输入测试”可用。最终 exe 的 `stderr.log` 1,443 字节、`stdout.log` 0 字节，无 `panicked` 或 `RefCell already borrowed`。归档两张图分别为 30,801 字节／SHA-256 `18917A7BACB34578FAF2F1832A23B6EBEC02075EFF6F429930470B6C79FB0D6A` 与 31,024 字节／SHA-256 `580B4A67F2DA1BAB79592D4FCEA469DF5E3364A0B7D89544E9DE02D923A31EE4`。

**同一候选 exe 的相邻回归。** 对同一 exe 再运行 `target\probe-ssh-paste.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ime-regression-release`，退出 0，日志 `target/ime-final-ssh-regression.log` 为 `SSH PROBE PASSED`；剪贴板与右键粘贴录入、密码与密钥凭据保存、一键登录、远端 SFTP 文件目录仍通过。测试只启动隔离配置和自有进程；未触碰桌面上原有的用户进程。

**边界。** GUI 实测覆盖一个受控 Windows 桌面、微软拼音简体中文与英文布局及主机字段的临时组合、提交、直接 Unicode 和 ASCII 输入；候选窗口本身的定位、遮挡与各字段的 GUI 组合态没有逐项截屏，其余字段共用表单状态机并由七项定向单测覆盖。不外推到其他输入法、其他语言、终端本体 IME、多显示器、高 DPI 或已公开的 alpha.14 发行件。

### 2.55 alpha.14 后续源码候选：SSH 触发按钮改用矢量图标

**范围与实现。** 用户提供按钮截图要求把圆形入口的 `SSH` 字样换成图标。本次只在 `apps/rustshell-gpui/src/design.rs` 新增白色单色矢量 `chrome_ssh_glyph()`（带显示器和底座的远程终端，屏幕内为阶梯绘制的 `>` 提示符与光标下划线），并在 `apps/rustshell-gpui/src/ssh.rs` 的 `render_trigger` 中用它替换原文字子节点。仍复用未改动的 `chrome_control`，因此圆形尺寸、位置、描边、悬停/按下底色与边框、提示和点击动作保持一致；面板标题及已保存凭据行的 SSH 徽标保留，仅入口由字母改为图标。未改输入、登录、凭据或远端目录逻辑，也未新增外部资源或依赖；纯绘制调整不新增单测。§2.53–§2.54 保留为前两个候选的历史证据。

**冻结源码的质量门。** 调试候选通过真实桌面回归并查看默认图标后冻结源码，随后只编辑文档和归档截图。最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建均退出 0；记录在 `target/ssh-icon-fmt.log`/`.exit`、`target/ssh-icon-clippy.log`/`.exit`、`target/ssh-icon-tests.log`/`.exit`、`target/ssh-icon-release-build.log`/`.exit`。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **210 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 74、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。

**同源最终候选身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,361,280 字节**，SHA-256 `C02E5E2D86425BDAFA670FB2BC4B61B6AE4B1FE7575A5A7F399175623C553B5C`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.14`，stderr 0 字节（`target/ssh-icon-version.stdout`/`.stderr`）。这是本节候选修复件，不替代 §2.52 的公开发行资产身份。

**同一候选 exe 的真实桌面回归。** 对上述 exe 运行 `pwsh -NoProfile -File target\probe-ssh-paste.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ssh-icon-release`，退出 0，日志 `target/ssh-icon-final-probe.log` 为 `SSH PROBE PASSED`。默认和悬停截图可见第三个圆形入口不再显示 `SSH` 字母，而是居中的白色显示器／终端提示符图标；悬停时仍出现 SSH 连接提示并保留共享亮边。后续真实剪贴板与右键粘贴、密码和密钥保存、一键 SSH 登录、远端 SFTP 文件目录全流程仍通过，应用 `stderr.log` 4,151 字节、`stdout.log` 0 字节，无 `panicked` 或 `RefCell already borrowed`；探针位于隔离目录，测试自有进程在记录后关闭。归档[最终候选的 SSH 入口图标](evidence/ssh/ssh-trigger-icon.png)是从本次 `01-idle.png` 的按钮区域裁出 70×60 像素，再以最近邻放大 4 倍为 280×240 像素，4,329 字节，SHA-256 `7C6C767F5D2A938DFF7B47CA1EAF4147747E2EFEE3A9A61DB3079C9FFF8EEB50`。

**边界。** 真机核对覆盖一个受控 Windows 桌面、默认窗口尺寸和 100% 缩放下的默认与悬停图标外观；没有单独截图逐项核对最大化、多显示器或高 DPI，也不把这些外推到其他字体环境或桌面主题。图标为几何矢量，提示符为刻意阶梯绘制；未改测试数、共享按下态实现或 alpha.14 公开发行资产。

### 2.56 alpha.15 公开预发布：版本提升、质量门与同一 exe 的 SSH 回归

**版本与质量门。** 剪贴板与右键粘贴、原生中文输入法和矢量入口图标在 alpha.14 之后的同源候选上验收（§2.53–§2.55）；发布前只将 workspace 五个包版本从 `0.1.0-alpha.14` 提升为 `0.1.0-alpha.15` 并刷新锁文件，源码功能冻结。在最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建退出码均为 0。输出记录在 `target/release-alpha15-{fmt,clippy,tests,build}.log`、退出标记 `target/release-alpha15-gates.exit`；Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **210 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 74、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。

**最终发布件身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,361,280 字节**，SHA-256 `ABC8D45309097B283638CF526C69C7F43369659D7332F4C950D1ECDAB4A17DB4`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.15`，stderr 0 字节；回执在 `target/release-alpha15-version.stdout`/`.stderr`。版本提升后的 exe 与 §2.55 的同大小候选哈希不同，四份发行资产由发布者从这一最终件打包，CI 独立重建。§2.52 的 alpha.14 公开资产及 §2.53–§2.55 的候选验收均保留自身产物身份。

**同一最终 exe 的隔离桌面回归。** 对上述最终 exe 运行 `pwsh -NoProfile -File target\probe-ssh-paste.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-ssh-alpha15-release`，退出 0，输出记录 `target/ssh-alpha15-final-probe.log` 末行为 `SSH PROBE PASSED`。探针使用真实系统鼠标/键盘/剪贴板与隔离配置、受控本机回环 OpenSSH/SFTP 夹具，22 张截图保存在 `target/ad-hoc-ssh-alpha15-release/`。应用 `stdout.log` 0 字节、`stderr.log` 4,154 字节，无 `panicked` 或 `RefCell already borrowed`：主机字段经 `Shift+Insert`、真实右键「粘贴 Ctrl+V」菜单与 `Ctrl+V` 录入，其余字段经剪贴板粘贴，密码和带口令 RSA 密钥凭据保存后分别点击一键在独立分屏认证成功，日志无夹具密码或口令明文，隔离凭据 JSON 不含两段明文。SSH 活动分屏打开远端 SFTP 目录树并展开嵌套目录，远端条目不触发本机默认程序；探针自有应用退出并回收分屏。实看最终[空闲窗口及第三个矢量入口](evidence/ssh/alpha15-idle.png)（17,159 字节，SHA-256 `640F776198618BA3A54916480B541F27620B69B1BB6459A479F5E472AA928F3B`）；原始终端提示符中的字体缺字方框为既有渲染现象，非本版引入。

**相邻证据与边界。** 最终提升只改包版本，不修改输入、登录或图标代码；中文输入法的真实桌面合成、提交和英文布局续输入由 §2.54 同源候选探针核对，矢量图标的默认/悬停及完整粘贴/保存/登录/远端树路径由 §2.55 同源候选与本节最终 exe 分别核对。归档的[字段右键菜单](evidence/ssh/paste-menu.png)、[组合中](evidence/ssh/ime-composing.png)、[上屏后](evidence/ssh/ime-committed.png)与[入口图标近照](evidence/ssh/ssh-trigger-icon.png)是此前同源候选的历史证据，不冒充 alpha.15 最终 exe 的新截图。未在最终 exe 上重新运行 IME 探针，亦未逐项覆盖其他输入法/语言、终端本体 IME、高 DPI、多显示器、公网服务器或全部凭据错误分支；这些边界同 §2.53–§2.55 与 §2.52。

### 2.57 alpha.15 后续开发候选：Docker 镜像按钮、活动主机隔离与最终桌面回归

**范围与实现。** 在既有 SSH 圆形入口下新增第四个 Docker 入口。`docker.rs` 只针对活动且有运行中 PTY 的终端分屏决定目标：本地分屏查询本机 Docker CLI，SSH 分屏沿用该分屏的凭据与 askpass，经系统 OpenSSH 查询服务器上的 Docker；没有 Docker 时按钮不渲染。`remote.rs` 的独立有界命令捕获读取 stdout/stderr、限制输出字节数并在线程外等待；`design.rs` 添加单色容器鲸鱼矢量图标，`main.rs`/`commands.rs` 接入异步检测、列表刷新、来源隔离、面板开合与相邻菜单关闭。Docker、SSH 与文件目录弹出面板均移到第四个圆控下方，避免遮住入口。没有新增 Cargo 依赖或 TOML 字段，版本字符串仍为 `0.1.0-alpha.15`，本候选尚未提交或发布。

**同一最终源码的质量门与产物身份。** 在最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建退出码均为 0；输出记录为 `target/docker-final-{fmt,clippy,tests,release-build}.log`，测试与 release 另有 `.exit` 标记。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **217 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 81、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。新增 7 项单测覆盖 Docker JSON 解析与运行中引用标记、非法/无身份条目拒绝、单行错误压缩、活动目标与可见性/面板布局，以及 Windows 下命令输出双管读取、超限失败与超时进程终止；使用受控输出而非真实 Docker Engine。最终 `target\release-final\release\rustshell-gpui.exe` 为 **11,542,016 字节**，SHA-256 `DBD19CE8E22D6715DCFC5995A9F87DEB21077ADC293CAF6873543219D1978917`；`.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout `RustShell GPUI 0.1.0-alpha.15`、stderr 0 字节，回执 `target/docker-final-version.stdout`/`.stderr`。此哈希与公开 alpha.15 的 `ABC8D453…17DB4` 不同，公开发行件不包含 Docker 功能。

**同一 release exe 的真实桌面证据。** 使用真实系统指针/键盘/剪贴板、隔离 `--config`、回环 OpenSSH/SFTP 夹具和五个独立结果目录运行既有 `target/probe-docker.ps1`（过程脚本位于 `target/`，不入库），五组最终均退出 0，应用 stdout 为 0 字节、stderr 无 `panicked` 或 `RefCell already borrowed`：

- `Absent`（`target/final-docker-absent`、`target/final-docker-absent.log`）：主机确实无 Docker，仅显示原有三个工具圆控；点击第四位置无 `docker_menu toggled open=true`。归档[无 Docker 按钮](evidence/docker/no-docker.png)（17,270 字节，SHA-256 `5B1C7F6285D560F7AF443E313B267285BF737EEA406839959E9828B79A58B020`）。
- `LocalFake`（`target/final-docker-localfake`、`target/final-docker-localfake.log`）：通过仅测试使用的 `RUSTSHELL_DOCKER_PROGRAM` 指向受控 CLI，真实点击 Docker 入口后显示「Docker 镜像 / LOCAL ENGINE / IMAGES / 本机 Docker Engine」及四个受控镜像（两个运行中）；已验证再次关闭、悬停、与目录/SSH 面板的开合替换。归档[本机 Docker 镜像面板](evidence/docker/local-images.png)（33,984 字节，SHA-256 `02770AEDE93704FD947E2F64C7ABA13FFB21700579CAE72BDE5BFBDE8808D7D0`）。
- `Remote`（`target/final-docker-remote`、`target/final-docker-remote.log`）：经真实 SSH 密码保存、分屏登录，在右侧 SSH 窗格点击 Docker，主机日志记录 `source=remote pane=2 endpoint=fixture@127.0.0.1:22422 available=true version=Docker version 27.5.1-fixture` 与 `count=4 running=2`，界面显示「SSH SERVER / IMAGES」、SSH 端点、nginx/postgres 运行中与 redis/alpine 未运行；再次关闭后文件目录仍能读取远端 `/home/fixture`（5 项、2 目录、3 文件）。归档[SSH 服务器镜像面板](evidence/docker/remote-images.png)（40,822 字节，SHA-256 `00FE16AB6A76A8ACDFAD07F38A4B103A9A5EEE730A31BDBA702D05E8F972F2EC`）。
- `RemoteAbsent`（`target/final-docker-remoteabsent`、`target/final-docker-remoteabsent.log`）：受控服务器返回 Docker 不可用，真实桌面日志 `source=remote ... available=false`；右侧 SSH 已登录时仍不显示第四按钮，点击该位置不打开。
- `Switch`（`target/final-docker-switch-2`、`target/final-docker-switch-2.log`）：环境同时提供受控本地 CLI 和远端镜像；右侧 SSH 活动时只显示 SSH 服务器镜像，切到左侧本地窗格后重新检测为 `source=local`，打开同一按钮显示带 `-local` 后缀的本机镜像，证明按钮跟随活动终端而非固定本机或残留远端结果。一次初次指针注入命中标题栏，未触及界面动作；新隔离目录重跑完整通过。

**证据边界。** 本机没有实际 Docker Engine 或 Docker Desktop，因此本机“有 Docker”的真实桌面流程使用受控 CLI 替身；SSH 流程使用实际系统 OpenSSH、真实 askpass/凭据往返与受控服务器端 `docker` 输出，并非连接公网服务器或实际容器 daemon。已验证的是产品对标准 Docker CLI 只读命令、退出状态与 JSON 行的集成；未声称真实 daemon 的全部版本、异常输出、高 DPI、自动实时刷新、容器管理等其他场景。探针初始截图中的旧提示符缺字方框与本功能无关。上述回归使用同一 Docker-only release exe；之后只更新说明和归档图片，不再改写源码。该快照的二进制随后被下述终端输入候选覆盖，本节身份和证据仅属 Docker-only 历史候选。

### 2.58 alpha.15 后续开发候选：终端原生中文输入、预编辑、取消与相邻 SSH 表单回归

**范围、根因与实现。** 此前 GPUI 根键盘拦截器在终端分支把普通可打印 `KeyChord` 直接编码并写 PTY，同时停止事件传播，Windows 因而不会生成 `WM_CHAR` 或进入输入法组合；候选窗虽可显示，终端只收到拉丁字母。新 `terminal_input.rs` 为活动终端保存带所属窗格的预编辑状态、UTF-16 范围、清洗后的文本与近似光标；`main.rs` 的普通可打印键不再抢占，改由已注册的 `RootInputElement`/`EntityInputHandler` 接收原生字符与 IME 事件。`ssh.rs` 的根输入回调在表单与终端间分流：组合更新只改变终端内的下划线临时预览，不写 PTY；提交回调将上屏的 Unicode 文本以 UTF-8 写入活动 PTY 一次，空提交或取消不写入。`main.rs` 在原光标位置绘制预览覆盖层，并随活动窗格光标位置更新；切换窗格、鼠标操作、窗口失活、粘贴或打开相邻面板时取消未提交状态。未新增依赖、TOML 字段或版本号提升；此为未提交、未发布的开发候选。

**新增单测与最终源码质量门。** `terminal_input.rs` 新增 4 项单测：UTF-16 范围与末尾空格（含汉字、表情代理对）、预览不提交且取消/空更新丢弃、控制字符绝不进入预览或提交及窗格所属校验、表意空格与组合附标可作预编辑。在最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-final` 的锁定离线 release 构建退出码均为 0；输出在 `target/ime-terminal-final-{fmt,clippy,tests,release-build}.log`，另有对应 `.exit` 标记。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **221 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 85、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25；GPUI 比 Docker-only 快照新增 4 项。

**最终候选身份。** `target\release-final\release\rustshell-gpui.exe` 为 **11,558,912 字节**，SHA-256 `AA871102F060C7F1E669778AB1BE67EC82A495F24159C97AC6172247DBC9AFA1`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.15`，stderr 0 字节；回执 `target/ime-terminal-final-version.stdout`/`.stderr`。该哈希与公开 alpha.15 的 `ABC8D453…17DB4` 及 §2.57 Docker-only 快照的 `DBD19CE8…78917` 均不同；公开预发布不包含 Docker 入口或终端输入修复。

**同一最终 exe 的终端真实桌面证据。** 对上述 exe 运行 `pwsh -NoProfile -File target\probe-terminal-ime.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-terminal-ime-release-final`，退出 0，日志 `target/ime-terminal-final-release-probe.log` 末尾为 `TERMINAL IME PROBE PASSED: 08040804 -> 04090409 ; 04090409 -> 08040804 ; 08040804 -> 04090409`。探针通过真实系统键盘事件、隔离配置和本机已安装的 Windows 微软拼音运行，7 张截图为 `target/ad-hoc-terminal-ime-release-final/01-ascii-echo.png` 至 `07-after-cancel-ascii.png`；应用 stdout 0 字节、stderr 2,738 字节，无 `panicked` 或 `RefCell already borrowed`。日志先记录英文按键产生 5 次单字符提交 `chars=1 bytes=1 from_composition=false written=true`，随后在中文布局出现 6 个字符的预编辑更新 `terminal_ime composition pane=1 chars=1,2,4,5,6`，此时提交计数未增加；空格确认只新增一次 `terminal_text committed pane=1 chars=2 bytes=6 from_composition=true written=true`，UTF-8 六字节对应“你好”，未重复发送拼音或末字母。实看[终端执行 `echo 你好` 并返回中文输出](evidence/terminal/ime-output.png)（从最终 `04-terminal-command-output.png` 原样归档，19,160 字节，SHA-256 `7355A3A419F7D7ABEE5BA9E734CE024ACF8A79B718930AA52E2796EFF9C75785`）；提示符现有缺字方框非输入内容。随后第二轮预编辑达到 4 个字符，按 `Esc` 后日志为 `terminal_ime cancelled pane=1 reason=empty_preedit`，提交数未增加，shell 输出保持不变；切回英文后 7 次单字符提交并得到 `echo ok` 与 `ok`，ASCII 恢复。

**相邻 SSH 表单回归与边界。** 同一最终 exe 运行 `pwsh -NoProfile -File target\probe-ime-compose.ps1 -Executable target\release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-form-ime-release-final`，退出 0，日志 `target/ime-terminal-final-form-probe.log` 为 `IME PROBE PASSED: 04090409 -> 08040804 ; 08040804 -> 04090409`，4 张截图、stdout 0 字节、stderr 1,567 字节且无 panic/RefCell，确认此前 SSH 新建连接表单的原生中文输入与英文切换未被终端路由改动破坏。本次最终 exe 的定向桌面验收只重跑终端 IME 与表单 IME；完整密码/密钥保存登录、远端目录及 Docker 五模式桌面验收属于 §2.57 的 Docker-only 源码快照和 §2.56 的公开 alpha.15，不冒充本次最终 exe 新跑结果。终端原生组合的真实桌面证据为本机 PowerShell 7 与系统微软拼音；SSH 分屏的终端使用同一活动窗格输入与写 PTY 通路，但未单独记录远端终端的真实 IME 探针。未穷举其他输入法/语言、第三方候选窗、高 DPI、多显示器或所有 shell/TUI 组合；这些限制不等于已否定已记录路径。测试后没有提交、推送或重新发布，源码冻结于最终候选，之后仅更新文档与本条归档图片。

### 2.59 alpha.15 后续开发候选：线性文件夹图标与最终 release 桌面回归

**范围与实现。** 文件夹入口原为实心白色轮廓，与上方终端提示符、下方 SSH 显示器及可选的 Docker 线形图标不一致。新增内嵌 `assets/icons/folder.svg`：24×24 视框、单条圆角文件夹轮廓、`fill="none"`、白色描边、1.8 线宽、圆头端点与圆角连接。`design.rs` 的共享 `chrome_folder_glyph(color)` 改为以 18×18 绘制该矢量文件并保留调用方的颜色；因此目录按钮为冷白线性图标，面板标题、根目录与目录右键动作为橙色线性图标，普通子目录为更克制的冷白/灰色，不再是实心填充。`main.rs` 的 `EmbeddedAssets` 嵌入同一资产；没有修改目录选择、打开、跟随或面板布局逻辑，没有新增依赖、TOML 字段或版本号。版本字符串仍为 `0.1.0-alpha.15`，本候选与前述 Docker、终端输入修复均未提交或发布。

**新增单测与最终源码质量门。** GPUI 新增 `folder_icon_is_an_embedded_outline_glyph`，核对内嵌字节与资产一致、视框与无填充白色描边、线宽与圆头/圆角、单一路径且无文字或位图节点。在最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 均退出 0；记录为 `target/folder-final-{fmt,clippy,tests}.log` 与对应 `.exit`。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **222 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 86、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25；GPUI 比 §2.58 的终端输入快照新增 1 项。

**最终 release 身份。** 首次尝试写入共享的 `target/release-final` 时，exe 正被先前候选的运行实例占用，构建以 `os error 5` 退出，因此那次输出不作为最终产物；没有终止该运行实例。最终源改在独立的 `CARGO_TARGET_DIR=E:\RustShell\target\release-outline-final` 完成锁定离线 release 构建，退出 0，日志与标记为 `target/folder-outline-release-build.log`、`target/folder-outline-release-build.exit`。最终 `target\release-outline-final\release\rustshell-gpui.exe` 为 **11,557,376 字节**，SHA-256 `2A895E40346A0427B0BBF0BB8609102F4036D1BA308C8D8F02BC05A3191C6FE6`；经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout `RustShell GPUI 0.1.0-alpha.15`、stderr 0 字节，回执 `target/folder-outline-final-version.stdout`/`.stderr`。该身份不同于公开 alpha.15、§2.57 的 Docker-only 快照与 §2.58 的终端输入-only 快照。

**同一最终 exe 的真实桌面证据。** 对上述 exe 运行 `pwsh -NoProfile -File target\probe-folder-outline.ps1 -Executable target\release-outline-final\release\rustshell-gpui.exe -ResultDirectory target\folder-outline-release-1`，退出 0，日志 `target/folder-outline-release-probe.log` 末尾为 `FOLDER OUTLINE PROBE PASSED`。探针以真实 Win32 系统鼠标输入、隔离 `--config` 和 `PrintWindow` 抓取默认、悬停及打开目录三个状态，结果目录含 `01-idle-linear-folder.png`（17,416 字节）、`02-folder-hover.png`（20,652 字节）、`03-directory-open.png`（30,366 字节），均为 1136×729；应用 `stdout.log` 0 字节、`stderr.log` 845 字节，无 `panicked` 或 `RefCell already borrowed`，探针自有进程已退出。查看最终悬停截图确认中间入口为空心细线文件夹、内部透出深色背景、标签页与轮廓完整居中，显示「文件目录」提示且未遮住按钮；查看最终打开目录截图确认橙色标题徽标与根目录、冷白普通子目录的轮廓区分，列表对齐、无错位遮挡或裁切。最终打开状态原样归档为[目录面板线性文件夹实拍](evidence/directory/outline-folder.png)（30,366 字节，SHA-256 `C2A02F1241D8DC81BF0F14875FFBA647B96FA21E73FB1ABC58269A00D366D69B`）。

**边界与历史归属。** 最终 exe 的定向回归覆盖图标入口默认/悬停与本地目录面板打开状态；右键动作、远端目录、SSH 表单与 Docker 入口沿用 §2.57–§2.58 及 §2.56 各自产物的历史证据，不冒充本次最终 exe 重新跑过。资产渲染验收使用真实桌面截图及受控视觉识图，不将识图文字当作逐像素或色彩数值测量；高 DPI、其他缩放与非 Windows 前端不在本次范围。源码在最终 release 构建前冻结，之后仅更新说明、测试记录与归档单张最终截图；未提交、推送或发布。

### 2.60 alpha.16：最终版本提升、同 exe 综合定向回归与发布身份

**最终源码与质量门。** alpha.15 后续开发树的三项能力先分别作为未发布的同源候选验收；随后仅将 workspace 版本提升到 `0.1.0-alpha.16`（`Cargo.toml` 与 `Cargo.lock` 五个 workspace 包），源码冻结。最终源上 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与 `CARGO_TARGET_DIR=E:\RustShell\target\release-outline-final` 的锁定离线 release 构建全部退出 0；记录为 `target/release-alpha16-{fmt,clippy,tests,build}.log` 和对应 `.exit`。Clippy 仅保留既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility。测试 **222 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 86、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。版本提升没有修改功能逻辑或测试。

**最终 release 身份。** `target\release-outline-final\release\rustshell-gpui.exe` 为 **11,557,376 字节**，SHA-256 `9E5763E7C239E729EE092001BE01E97972FB4AD019224FAD85FCE07BE258FF13`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.16`、stderr 0 字节；回执 `target/release-alpha16-version.stdout`/`.stderr`。版本提升前 alpha.15 候选与公开 alpha.15 仅作为 §2.56–§2.59 的历史身份；以下真实桌面结果均来自这份最终 alpha.16 exe。

**线性文件夹。** 运行 `target\probe-folder-outline.ps1 -Executable target\release-outline-final\release\rustshell-gpui.exe -ResultDirectory target\alpha16-final-folder-outline` 退出 0，`target\alpha16-final-folder-outline.log` 末尾 `FOLDER OUTLINE PROBE PASSED`。真实系统指针与隔离配置下 3 张截图：空闲 17,475 字节、入口悬停 20,707 字节、打开目录 30,417 字节；应用 stdout 0、stderr 851 字节，无 panic/RefCell。最终打开状态覆盖归档[目录面板实拍](evidence/directory/outline-folder.png)（30,417 字节，SHA-256 `ABABA809FA91129325D87290DAC085C299A38530DF7704BA2EB58DE194BA29B5`），确认入口为空心细线文件夹、目录标题/根与子目录使用同源轮廓并保留层级强调。

**终端原生中文输入。** 运行 `target\probe-terminal-ime.ps1 -Executable target\release-outline-final\release\rustshell-gpui.exe -ResultDirectory target\alpha16-final-terminal-ime` 退出 0，`target\alpha16-final-terminal-ime.log` 末尾 `TERMINAL IME PROBE PASSED: 08040804 -> 04090409 ; 04090409 -> 08040804 ; 08040804 -> 04090409`。真实系统键盘与 Windows 微软拼音在隔离 PowerShell 7 中先以英文逐字符输入，再在中文布局预编辑、空格上屏并执行 `echo 你好`，按 `Esc` 取消第二轮预编辑且提交计数不增，最后恢复英文字符；7 张截图的最终命令输出覆盖归档[终端中文命令实拍](evidence/terminal/ime-output.png)（19,386 字节，SHA-256 `8E822A92B261427261FBD2D2B961164390E11DF982991B6731A15EDF74CE1ED3`）。应用 stdout 0、stderr 2,731 字节，无 panic/RefCell；底层日志 `terminal_ime composition` 只预览，`terminal_text committed` 仅在确认后记录一次其 UTF-8 字节数。

**Docker：受控本机 CLI。** 设置仅测试用 `RUSTSHELL_PROBE_MODE=LocalFake`，由探针将 `RUSTSHELL_DOCKER_PROGRAM` 指向 `target\docker-fixture\fake_docker.exe`，运行 `target\probe-docker.ps1` 到 `target\alpha16-final-docker-localfake`，退出 0，日志 `target\alpha16-final-docker-localfake.log` 末尾 `DOCKER LOCAL PROBE PASSED`。真实点击确认第四个 Docker 入口、深色面板标题/来源、四个受控镜像与运行中标记、关闭后恢复，以及打开目录/SSH 表单时 Docker 入口仍可见并能替换弹层；应用 stdout 0、stderr 1,550 字节，无 panic/RefCell。最终镜像面板覆盖归档[本机 Docker 镜像](evidence/docker/local-images.png)（34,301 字节，SHA-256 `2694EB96629E4F22A9E10063352F448E653A7F9E714D0E575C4C57D23EBACF63`）。本机没有真实 Docker Engine；此回归验证产品与标准 CLI 只读命令和 JSON 行契约，不代表实际 daemon。

**Docker：真实 SSH 凭据与受控服务器输出。** 启动隔离回环 `target\ssh-probe\server.py`（127.0.0.1:22422），设置 `RUSTSHELL_PROBE_MODE=Remote` 后在最终 exe 上运行同一探针到 `target\alpha16-final-docker-remote`，退出 0，`target\alpha16-final-docker-remote.log` 末尾 `DOCKER Remote PROBE PASSED`。受控服务器日志确认真实密码认证后经 `docker images --no-trunc --format "{{json .}}"`、`docker ps --no-trunc --format "{{json .}}"` 读取服务器镜像；界面显示 SSH 服务器来源、端点和四个镜像（两个运行中），关闭 Docker 后读取 SFTP `/home/fixture` 仍成功。应用 stdout 0、stderr 2,218 字节，无 panic/RefCell。最终远程面板覆盖归档[SSH 服务器 Docker 镜像](evidence/docker/remote-images.png)（40,980 字节，SHA-256 `6DB676888597EB4D6711F4E7D7B2A51EC6BD86B67209A4EF184D16AFEDDFAD37`）。验收后已停止自有回环夹具，未修改或关闭用户启动的 RustShell 实例。

**发布范围。** §2.57 的五模式 Docker 矩阵（包括真实本机无 Docker 的隐藏、服务器无 Docker 的隐藏、本地/SSH 活动分屏切换）、§2.58 的终端/SSH 表单 IME 边界与 §2.59 的初始线性图标截图仍是各自同源候选的历史证据；本节的最终 exe 回归选取线性文件夹、终端 IME、本地受控 Docker CLI 与真实 SSH 远程 Docker/目录四条路径。未声称真实 Docker daemon 全版本矩阵、其他输入法或高 DPI、多显示器、公网服务器或全部异常分支；也没有把视觉识图当作逐像素测量。最终 release 与打包资产均未做 Authenticode 签名，五个公开资产的大小与 SHA-256 见 [alpha.16 发布说明](releases/v0.1.0-alpha.16.md)。

### 2.61 alpha.16 后续源码修复：展开命令库时删除按钮不再被工具入口遮挡

**问题与改动。** 公开 alpha.16 中，文件目录、SSH 与 Docker 圆形入口挂在主工作区右缘；命令库展开后，这一列叠在侧栏卡片之上，SSH 入口恰好遮住第一张卡片的垃圾桶，导致用户点不到第一条命令的删除按钮。修复仅调整 `apps/rustshell-gpui/src/main.rs` 的布局归属：目录、SSH 与 Docker 入口放进 `terminal_area` 的右缘（存在 Docker 时才加入对应入口），命令库自己的入口仍留在侧栏标题处。侧栏展开时，工具入口排在其左侧的缩窄终端区域旁；侧栏收起后恢复主窗口最右列。未修改命令删除状态机、`commands.json`、版本号或服务端功能。此修复只在当前未提交源码中，公开 alpha.16 发布件不包含它。

**冻结源码质量门。** `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 及 `CARGO_TARGET_DIR=E:\RustShell\target\release-delete-fix` 的 `cargo build --release -p rustshell-gpui --locked --offline` 全部退出 0。记录为 `target\command-delete-{fmt,clippy,tests,release-build}.log`，release 退出码另存 `target\command-delete-release-build.exit`。Clippy 仅保留既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility。默认测试 **222 passed / 0 failed / 1 ignored**（与 §2.60 相同；纯布局修复未增改测试）；包括 desktop 62、config_cli 4、GPUI 86、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25。

**最终候选身份。** `target\release-delete-fix\release\rustshell-gpui.exe` 为 **11,556,352 字节**，SHA-256 `950E76A52AF9EDD02C85C02786A50B40EEC82601F240AEBAC6CB77AAD9B63294`。经 `.NET Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.16`、stderr 0 字节；回执 `target\command-delete-version.stdout`／`.stderr`。版本提升前的 release 身份与旧截图只属于各自历史测试。

**同一最终 exe 的真实桌面定向回归。** 运行 `pwsh -NoProfile -File target\probe-command-delete.ps1 -Executable target\release-delete-fix\release\rustshell-gpui.exe -ResultDirectory target\command-delete-release-1`，退出 0，`target\command-delete-release-probe.log` 末尾为 `COMMAND DELETE PROBE PASSED`，应用事件见结果目录 `stderr.log`。探针用隔离 `--config` 和独立命令库（第三条为安全命令，工具有效，不受真实个人命令影响），以真实 Win32 系统鼠标输入打开命令库，并只为子进程设置受控 `RUSTSHELL_DOCKER_PROGRAM=target\docker-fixture\fake_docker.exe` 让第四个 Docker 入口也出现，验证即使四个入口同时存在也不遮挡卡片。日志从 `command_library loaded ... count=3` 到 `command_panel toggled open=true count=3 editing=true`，第一次点击垃圾桶只记录 `command_library delete_armed id=3`，第二次才记录 `command_library deleted id=3 count=2`；隔离 `commands.json` 回读只剩 `id` 1 和 2，第三条已写盘删除。实际查看[最终命令库实拍](evidence/command-library/toolbar-beside-drawer.png)（38,469 字节，SHA-256 `39A7F03698235CC26193107045461667DDED65263C84C614C7B923CC2AF14682`，即结果目录 `03-command-library-with-four-tools.png`）：右侧卡片全部露出且每行垃圾桶清晰，命令入口为标题栏内 `×`，目录/SSH/Docker 三个入口在其左侧终端右缘。确认态、删除后卡片仅剩两条及命令栏计数减一也有对应的 `04`–`06` 截图。随后真实点击侧栏左侧的目录入口，事件为 `command_panel toggled open=false count=2 editing=false reason=directory_menu`，目录打开并加载 `E:\RustShell` 的 21 个条目；关闭后按钮恢复右侧列见 `08-directory-opened-from-beside-drawer.png`。探针自有应用已退出，`stdout.log` 0 字节、`stderr.log` 1,301 字节，无 `panicked` 或 `RefCell already borrowed`。未向用户已有的 RustShell 实例发输入。

**覆盖边界。** 最终 exe 的定向回归覆盖 100% 缩放、1136×729 窗口中的本地终端、四工具同时出现时第一条命令的确认删除与落盘，以及从侧栏左边打开目录和关闭后恢复。SSH/Docker 入口在本例中只作为相邻图标显示；未逐一重开它们的面板，也不声称实际本机 Docker daemon 测试；真实 Docker→SSH 与终端/SSH IME 见 §2.57–§2.60 的历史范围。该候选修复未提交、推送或发布为新的公开版本。

### 2.62 alpha.16 后续功能：Docker 容器列表与 shell 查看日志

**需求与改动。** 用户指出 RustShell 的 Docker 入口列的是镜像，而服务器 1Panel 显示的是容器列表，要求改为列出容器，并可点击查看日志，由 shell 自动执行命令。公开 alpha.16 的镜像列表仍属于 §2.60 及其发布说明；后续源码在 `apps/rustshell-gpui/src/docker.rs` 把后台查询改为单次 `docker ps -a --no-trunc --format "{{json .}}"`，保留既有活动本地/SSH 分屏检测、请求编号、过期结果丢弃和输出上限。解析器要求 12–64 位纯十六进制完整容器 ID，从 `Names` 取首个非空名称（去除前导 `/`），显示 `Image` 与映射为运行中／已停止／已暂停／重启中／已创建等的 `State`。面板标题、来源计数、行状态和提示文字随之调整；所有状态容器同列，行内显示「查看日志」。`main.rs` 仅更新 Docker 悬停提示，无新增依赖、TOML 字段或版本提升。

**点击行为与隔离。** 整行或「查看日志」的鼠标按下进入 `view_docker_container_logs`：先核对该面板仍打开且跟踪目标等于当前活动 Docker 目标，再将已验证的容器 ID 插入固定命令 `docker logs --tail 200 <ID>`，补回车写入**提供列表的同一活动窗格的 PTY**，随后关闭面板。本地查到的 ID 写回本地窗格，SSH 查到的 ID 写回对应远端 pane；不把名称、镜像或远端 JSON 拼入 shell，也不从本地另行执行远端日志。普通 `docker logs`（不带 `--follow`）在终端显示末尾 200 行后返回提示符，输出、错误及正常终端操作均留在 shell；无内嵌日志窗格、后台日志抓取、自动刷新或容器生命周期操作。

**冻结源码质量门。** `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR=E:\RustShell\target\release-docker-containers-final` 的锁定离线 release 构建退出码均为 0。输出及退出标记为 `target/docker-containers-final-{fmt,clippy,tests,release-build}.log`／`.exit`。Clippy 仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示。测试 **223 passed / 0 failed / 1 ignored**：desktop 62、desktop config_cli 4、GPUI 87、pty 9、独立 pty-tests 2 通过／1 既有资源压力忽略、settings 34、term-core 25；GPUI 比 alpha.16 增加 2 项。Docker 的 6 项单测覆盖单次 `ps -a` 输出中的运行/停止/暂停容器、缺失名称与镜像回退、非法 JSON/ID/非十六进制/长度越界拒绝、状态文字、命令只插入被验证 ID 并以 CR 结尾、错误压缩及主机可见性与面板布局。

**最终候选身份。** `target\release-docker-containers-final\release\rustshell-gpui.exe` 为 **11,562,496 字节**，SHA-256 `86469E6EB6B095B852E6EE5EF588F75BB4DCCA93547F5644470D62E8151B6633`。正确以 `.NET Diagnostics.Process` 重定向执行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.16`，stderr 0 字节；回执 `target/docker-containers-final-version.stdout`／`.stderr`。该身份包含 §2.61 命令库布局修复与本轮 Docker 容器改动，不是公开 alpha.16 的镜像版本。

**同一最终 exe：受控本机 Docker CLI。** `pwsh -NoProfile -File target\probe-docker-containers-local.ps1 -Executable target\release-docker-containers-final\release\rustshell-gpui.exe -ResultDirectory target\alpha16-post-docker-containers-release-local` 退出 0，`target/docker-containers-final-local-probe.log` 末行 `DOCKER CONTAINERS LOCAL PROBE PASSED`。隔离配置与受控 `RUSTSHELL_DOCKER_PROGRAM`（真实独立夹具进程及调用记录文件）配合真实 Win32 系统鼠标输入：点击 Docker 圆控后日志为 `docker_probe source=local available=true`、`docker_containers loaded source=local count=6 running=2`。六个受控容器覆盖 running、exited、paused、created、restarting；面板可见运行中橙色与其它状态。真实点击运行中首行写入 `container=1111…` 并 `written=true`，重新打开点击已停止第三行写入 `container=3333…` 且 `written=true`；受控 CLI 调用日志分别记录 `logs --tail 200 <对应完整 ID>`，终端截图显示本地日志输出及新提示符。归档[最终本机容器面板](evidence/docker/containers-local.png)（44,064 字节，SHA-256 `F0890B72F35DC90F8F766D25C5FA69E83E7CAEDDE68EC428000F37018FEE5AB7`）与[已停止容器日志在本地 shell 中](evidence/docker/containers-local-stopped-logs.png)（37,116 字节，SHA-256 `6E92E859981DF0D52763F15A989F96B703EC20B52BCE613C68C4591D597A6B53`）。探针自有应用退出 0，stdout 0、stderr 1,963 字节，无 panic/RefCell。

**同一最终 exe：真实 SSH 凭据与回环服务器。** 仅在本机启动 `target\ssh-probe\server.py` 的 `127.0.0.1:22422` 隔离回环夹具，执行 `pwsh -NoProfile -File target\probe-docker-containers-remote.ps1 -Executable target\release-docker-containers-final\release\rustshell-gpui.exe -ResultDirectory target\alpha16-post-docker-containers-release-remote` 退出 0，`target/docker-containers-final-remote-probe.log` 末行 `DOCKER CONTAINERS REMOTE PROBE PASSED`。本地 Docker 检测不可用，经系统 OpenSSH 与隔离保存的密码凭据登录 pane 2；事件确认 `docker_probe source=remote ... available=true`、`docker_containers loaded source=remote ... count=3 running=2`。真实点击首行，事件 `docker_logs requested source=remote ... pane=2 container=aaaa… command=docker logs --tail 200 written=true`，服务器夹具日志记录 `SHELL line 'docker logs --tail 200 aaaa…'`；截图中右侧 SSH 终端显示远端 `remote-api` 日志后返回提示符，左侧仍为原本地 shell。归档[SSH 容器日志在远端 shell 中](evidence/docker/containers-remote-logs.png)（31,261 字节，SHA-256 `E2A0691ED5E204E2F782939FECB28C5FF30D007538E2AE25BFE06EF83ED2DC3C`）。自有应用退出 0，stdout 0、stderr 2,255 字节，无 panic/RefCell；探针后确认监听端口已关闭，只保留用户原有的 `D:\rustshell-gpui.exe` 实例未触碰。

**证据边界。** 本机没有实际 Docker daemon，受控本地 CLI 和回环 SSH 夹具验证的是真实产品对标准 `docker ps -a --no-trunc --format "{{json .}}"` 输出、已保存 SSH 凭据、各状态渲染及把日志命令写入同活动 shell 的集成；未连接用户的实际服务器或 1Panel，也未声称真实环境的所有容器/日志格式都已实测。最终 exe 的定向回归覆盖 100% 缩放、1136×729、本地六个与远端三个夹具容器的首屏列表、本地运行中/已停止容器和远端运行中容器的点击、命令入 shell 与日志可见性；面板高列表的鼠标拖动滚动、超过 200 行日志、`--follow`、持续输出停止、其它 shell、Docker context 切换或高 DPI 未逐项实测。既有 §2.61 命令库、§2.60 IME 等未在本轮重新跑完整矩阵，保留各自历史证据。该源码变更和文档未提交、推送或发布为新的公开版本。

### 2.63 alpha.17版本提升：最终质量门、同 exe 定向回归与发布身份

**版本与冻结源。** 用户明确要求提交、推送并发布新版本后，将 `Cargo.toml` 的 workspace 版本和 `Cargo.lock` 内五个工作区包 `rustshell-desktop`、`rustshell-gpui`、`rustshell-pty-windows`、`rustshell-settings`、`rustshell-term-core` 从 `0.1.0-alpha.16` 同步提升为 `0.1.0-alpha.17`。产品源码沿用 §2.61 的命令库布局修复与 §2.62 的容器/日志实现，本段不再修改源码、不增加依赖或配置字段。版本字符串已嵌入最终程序，因此旧 alpha.16 候选及历史截图身份不代替本段最终产物。

**最终门禁。** Windows x64、`rustc 1.100.0`／`cargo 1.100.0`，在提升版本后的最终源上运行：`cargo fmt --all -- --check` 退出 0（`target/alpha17-final-fmt.log`／`.exit`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`target/alpha17-final-clippy.log`／`.exit`），仅有既有的第三方 `proc-macro-error2 v2.0.1` future-incompatibility，非零警告；`cargo test --workspace --locked --offline --quiet` 退出 0（`target/alpha17-final-tests.log`／`.exit`），**223 passed、0 failed、1 ignored**：desktop 62、desktop config_cli 4、GPUI 87、pty 9、独立 pty-tests 2（另 1 个既有资源压力测试 ignored）、settings 34、term-core 25，其余空测试目标无失败；在独立 `CARGO_TARGET_DIR=target/alpha17-release-final` 下 `cargo build --release -p rustshell-gpui --locked --offline` 退出 0（`target/alpha17-final-release-build.log`／`.exit`），日志仅为既有第三方 future-incompatibility，未把零提示当作通过条件。自动门禁与 release 均是锁定离线命令，同一最终 exe 上的后续定向回归全部通过后才冻结交付。

**最终候选身份。** `target\alpha17-release-final\release\rustshell-gpui.exe` 为 **11,562,496 字节**，SHA-256 `6EA23855800D5F4AF28AA27B2AEB4A57720247F94E3AB5D096A19D033BCFDCDE`。以 `System.Diagnostics.Process` 重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.17`，stderr 空；回执 `target/alpha17-final-version.stdout`／`.stderr`。以下三组均使用这个完整路径的 exe；原始日志、截图和隔离配置在 `target/`，不写入用户的日常配置或命令库。

**同版 exe：命令库删除与收纳恢复。** `pwsh -NoProfile -File target\probe-command-delete.ps1 -Executable target\alpha17-release-final\release\rustshell-gpui.exe -ResultDirectory target\alpha17-final-command-delete-b` 通过，日志 `target\alpha17-final-command-delete-probe-b.log` 末行 `COMMAND DELETE PROBE PASSED`。隔离夹具有三条命令（`id=3` 为安全样例 `Write-Output top-card`／说明“搜歌”，不执行真实搜歌命令），受控 Docker CLI 仅用于显示第四入口，四个工具按钮同时出现时也正常。真实 Win32 系统指针点击命令入口后事件 `command_panel toggled open=true count=3 editing=true`；连续两次点击展开面板后第一张卡片的垃圾桶，第一次只 `command_library delete_armed id=3` 且文件仍三条，第二次 `command_library deleted id=3 count=2`；JSON 读回版本 2、`next_id=4`，仅余 `id=1,2`，证明有持久化删除而非仅隐藏画面。然后点击抽屉左侧终端右缘的文件夹入口，事件 `command_panel toggled open=false count=2 editing=false reason=directory_menu`、`directory_menu toggled open=true pane=1`、`directory_tree loaded pane=1 node=0 ... entries=22 dirs=11 files=11`，说明命令库可收起且邻近工具仍可操作。应用正常关闭退出 0，stdout 0／stderr 1,307 字节，无 panic/RefCell。八张截图在结果目录；归档[命令库展开实拍](evidence/command-library/toolbar-beside-drawer.png)取 `03-command-library-with-four-tools.png`（38,483 字节，SHA-256 `3BED695870D9CFEE5CB386FEEEB6AC992FEFB9938DFAD3FD9E8CDC17AB3B7384`），可见缩窄侧栏中完整卡片及未被覆盖的删除圆控。首跑隔离探针的稳定截图门槛要求大于 15,000 字节，拒绝了本最终 release 的合法空闲帧（14,472 字节，PNG 输出变短）；仅将探针阈值调整到大于 10,000 字节后重跑上述同一 exe，产品源码和二进制未变。

**同版 exe：受控本机 Docker 容器与日志。** `pwsh -NoProfile -File target\probe-docker-containers-local.ps1 -Executable target\alpha17-release-final\release\rustshell-gpui.exe -ResultDirectory target\alpha17-final-docker-local` 退出 0，日志 `target\alpha17-final-docker-local-probe.log` 末行 `DOCKER CONTAINERS LOCAL PROBE PASSED`。隔离配置加独立受控 `RUSTSHELL_DOCKER_PROGRAM=target/docker-fixture/fake_docker.exe` 和调用记录；该程序不是 Docker daemon，按产品发出的真实只读参数返回六个标准容器对象（运行中、已退出、暂停、已创建、重启中，共两个运行中），并记录 `logs` 调用。真实系统指针点击最右列 Docker 入口后：`docker_probe source=local available=true`、`docker_containers loaded source=local count=6 running=2`。点击运行中首行后 `docker_logs requested source=local pane=1 container=1111…(64位) command=docker logs --tail 200 written=true`；重新打开面板看见已停止第三行，点击后 `container=3333…(64位)` 且 `written=true`。夹具调用日志依次记录 `--version`、`ps -a --no-trunc --format {{json .}}`、`logs --tail 200 1111…`、再次 `ps -a --no-trunc --format {{json .}}`、`logs --tail 200 3333…`；终端截图显示受控日志输出并回到新提示符。自有应用退出 0，stdout 0／stderr 1,945 字节，无 panic/RefCell。归档[本机全部容器](evidence/docker/containers-local.png)取 `02-local-containers.png`（44,107 字节，SHA-256 `7D687533552FAFF132033C96E688F8DBAF518BD308D19A69594A90DB763DE252`）；[已停止容器的本地日志](evidence/docker/containers-local-stopped-logs.png)取 `06-local-stopped-logs-in-shell.png`（37,131 字节，SHA-256 `4B96C17B9D3D4B1DDC99F2922712460DBB82A934A4A4D3CB1E9A467D3883B2F1`）。

**同版 exe：真实保存凭据、SSH 目标隔离与远端日志。** 在本机启动 `target\ssh-probe\server.py` 的 `127.0.0.1:22422` 回环夹具，确保独立后台进程可接受连接后运行 `pwsh -NoProfile -File target\probe-docker-containers-remote.ps1 -Executable target\alpha17-release-final\release\rustshell-gpui.exe -ResultDirectory target\alpha17-final-docker-remote-c`，退出 0，日志 `target\alpha17-final-docker-remote-probe-c.log` 末行 `DOCKER CONTAINERS REMOTE PROBE PASSED`。探针自有环境无受控本机 Docker 程序，事件 `docker_probe source=local available=false ... program not found`，未错误显示第四本机入口；系统剪贴板经真实粘贴键输入 SSH 表单，保存 DPAPI 测试密码凭据并创建 pane 2，事件 `ssh_login pane=2 endpoint=fixture@127.0.0.1:22422 ok=true`、`docker_probe source=remote pane=2 ... available=true version=Docker version 27.5.1-fixture, build test-remote`、`docker_containers loaded source=remote pane=2 ... count=3 running=2`。真实点击运行中首行：`docker_logs requested source=remote ... pane=2 container=a…(64位) command=docker logs --tail 200 written=true`。独立 SSH 夹具自身记录 `EXEC 'docker --version'`、`EXEC 'docker ps -a --no-trunc --format "{{json .}}"'` 与 `SHELL line 'docker logs --tail 200 a…(64位)'`；归档远端终端截图呈现 `remote-api` 日志并回到提示符、左侧仍是本地 shell。自有应用退出 0，stdout 0／stderr 2,238 字节，无 panic/RefCell；归档[远端容器日志](evidence/docker/containers-remote-logs.png)取 `04-remote-logs-in-shell.png`（31,269 字节，SHA-256 `186CC9F19147F0AA3C39F3906ADE034BF9B66E183FB0DB224F2B908EC79B06C8`）。另有两条失败尝试仅属隔离夹具启动/剪贴板交接：初次把夹具标准输出重定向到其自身日志文件引起打开失败；改由独立后台作业承载后，一次剪贴板就绪前粘贴被产品正确拒绝为“没有可粘贴的文本”。在探针的粘贴辅助函数内读回确认剪贴板就绪并留出系统传递时间后，使用同一最终 exe 重跑通过，未改产品输入逻辑。最终关闭自有应用并终止该回环夹具进程，确认 22422 不监听；没有向用户 `D:\rustshell-gpui.exe` 发送输入或覆盖它。

**发布与证据边界。** 五资产的最终大小、摘要与回读状态记录于[alpha.17 发布说明](releases/v0.1.0-alpha.17.md)。最终 exe 上的三组回归覆盖 100% 缩放、1136×729、真实 Win32 系统鼠标输入与隔离配置下的上述路径；本地为受控 CLI、远端为回环 SSH 夹具，本版制作环境没有真实 Docker Engine，也未连接用户实际服务器或 1Panel。未声称真实 daemon 的所有状态/日志格式、高列表拖动滚动、超过 200 行输出、`--follow`、容器生命周期操作、其他 shell、高 DPI/多显示或 GPU/长时压力已实测；已知边界和升级影响以发行说明为准。

### 2.64 终端多标签候选（未发布）

**历史快照说明：** 本节记录顶部标签栏版本的调试与旧 release 证据；后续用户要求把入口改为左侧工作区会话栏，当前布局的修订验证见 §2.65。本节保留当时产物身份，不用于证明修订后的版式。

**请求、实现与边界。** 用户要求 RustShell 支持多标签并让命令库填入当前选中的标签。`apps/rustshell-gpui/src/tabs.rs` 新增 `TabSet<T>`（`push_active`、`activate`、`close`，越界或激活当前项返回 `false`，最后一个标签拒绝关闭；移除当前项优先右邻、否则左邻），现有本地窗格/SSH 窗格保存在各自 `TerminalTab`，不跨标签转移。`main.rs` 用 `tabs: TabSet<TerminalTab>` 取代单个 `workspace`，新增标签栏与 `+` 入口，给每个 shell 独立 ConPTY；SSH 登录创建独立标签；目录、Docker、分屏、焦点、尺寸与渲染以当前标签为范围；`commands.rs` 和 `ssh.rs` 的文本/IME 通路改指向当前标签。`pty_drain_active` 与 `ensure_pty_drain` 确保后台标签继续读取事件，并在所有旧会话结束后重建新标签时恢复 8 ms 事件读取循环。没有新增依赖、TOML 字段、快捷键、标签重排、会话持久化或跨会话输入转发。

**模型单测。** `tabs.rs` 新增两项：`opening_switching_and_closing_tabs_preserves_the_remaining_shells` 覆盖追加、仅激活不同项、越界、关闭当前/其它项、独项拒绝；`closing_the_active_tab_selects_the_next_and_then_the_previous_neighbor` 覆盖活动项关闭后右邻再到左邻。首次严格 Clippy 发现新测试里 `&str` 与 `&T` 比较类型不匹配；修正了测试断言的解引用，产品运行代码、设计及调试 exe 的验收路径未改。最终 `cargo fmt --all -- --check`、全目标 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 与全工作区离线测试均退出 0；见 `target/tabs-final-fmt.log`、`target/tabs-final-clippy.log`、`target/tabs-final-tests.log` 及对应 `.exit`。测试为 **225 passed、0 failed、1 ignored**：desktop 62、desktop config_cli 4、GPUI 89（含新 TabSet 两项）、pty 9、独立 pty-tests 2（另 1 项既有资源压力测试 ignored）、settings 34、term-core 25。Clippy 日志仅有既有第三方 `proc-macro-error2` future-incompatibility，不声称零提示；release 另行在隔离 target 中构建，尚不把调试或历史二进制当最终候选。

**冻结前调试候选：真实桌面。** 使用 `target/debug/rustshell-gpui.exe`（非发布件）在隔离 `--config`、1136×729、100% 缩放下由真实 Win32 系统鼠标/键盘输入运行探针。结果目录 `target/ad-hoc-tabs-debug-10`，日志 `target/tabs-debug-10.log` 末行 `TABS PROBE PASSED: selected tab PIDs 12280 -> 1960`。先在标签 1 输入延时 2 秒的 `Write-Output BACKGROUND_TAB_STILL_DRAINS`，立刻点 `+` 创建标签 2；等 2.9 秒切回标签 1，截图 `01b-background-tab-produced-delayed-output.png` 已显示完成输出，证明后台仍在读取。切回标签 2 后新建标签 3 并执行写 `target/tab-probe-tab1.txt` 的命令；随后打开命令库，`05-command-library-open.png` 为完整无遮挡侧栏，首条命令是隔离夹具写 `target/tab-probe-tab1.txt` 的安全样例，不访问真实搜歌命令。点击卡片后有 `command_inserted id=1 chars=72 bytes=72 bracketed=false pane=1 written=true`，等待 500 ms 时文件仍不存在（没有自动 Enter）；再发 Enter 后一行 PID 为 12280。切回标签 1（`tab_activated tab=1 index=0 tabs=3`、`09-switched-to-first-tab-command-panel-stays.png`），点击同卡片仍写当前选中的活动窗格，回车后追加 1960；文件两行各不同，证明选中的原标签 1 拥有的 shell 与标签 3 独立，命令没有误送最近创建的后台标签。关闭活动标签 1 后有 `tab_closed tab=1 title=Shell 1 remaining=2 active=2`，`11-first-tab-closed-remaining-only.png` 只剩 Shell 2/3，另两份 PTY 仍在；随后对活动标签执行 `exit` 有 `pty_closed pane=1`，点击 `+` 后 `tab_opened kind=shell tab=4 pane=1 tabs=3`，实际执行安全命令写 `target/tab-probe-third.txt`，`13-new-shell-after-drain-restart.png` 显示恢复的新 Shell 4。自有应用正常退出、无 panic/RefCell。探针的坐标及事件计数断言在调试过程中修正过，未为它们改产品行为。

**冻结前调试候选：真实保存凭据与回环 SSH。** `target/probe-ssh-tabs.ps1` 使用调试 exe、复制到隔离目录的两条测试凭据（密码与带口令私钥）及受控 `target/fake-ssh.exe`；只给探针子进程设置 `RUSTSHELL_SSH_PROGRAM`。结果 `target/ad-hoc-ssh-tabs-debug-2`，日志 `target/ssh-tabs-debug-2.log` 末行 `SSH TABS PROBE PASSED: two saved SSH entries opened separate tabs`。真实点击 SSH 入口和保存列表第一行后，保留原 Shell 1，新增标签 2（kind=ssh、pane=1）且 `ssh_login ... ok=true`，输入 `remote-check` 得到 mock 回复；再选第二条凭据后新增标签 3，原两个标签仍在，第二个 SSH 登录成功并显示 `second-remote-check` 回复。此自动证据验证多标签路由、保存凭据启动和真实 PTY 输入输出；SSH 传输为本地 mock，未连接用户服务器，也不代替 alpha.17 留存的真实 OpenSSH 协议回归。旧候选已有 SSH、Docker、IME 等完整矩阵不因本增量自动重跑，保留各自历史证据。

**同最终 exe 的定向回归与未发布边界。** 最终 release 为 `target/tabs-release-final/release/rustshell-gpui.exe`，**11,610,624 字节**，SHA-256 `D54DEBE103A97F0A1F5EAE94157A03C321209453B75E773F01E2B48625DE0E32`；`--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.17`、stderr 为空。`cargo build --release -p rustshell-gpui --locked --offline` 退出 0（`target/tabs-final-release-build.log`，仅既有第三方 `proc-macro-error2` future-incompatibility）。同一 exe 上重新运行两份真实输入探针：`target/tabs-final-probe.log` 末行 `TABS PROBE PASSED: selected tab PIDs 18784 -> 20440`，`target/ad-hoc-tabs-release-final` 留 13 张 PNG；trace 包含新标签 2/3 打开、对当前选中标签两次 `command_inserted ... pane=1 written=true`、`tab_closed ... remaining=2 active=2`、`pty_closed` 和随后新标签 4 打开。`target/ssh-tabs-final-probe.log` 末行 `SSH TABS PROBE PASSED: two saved SSH entries opened separate tabs`，`target/ad-hoc-ssh-tabs-release-final` 留 5 张 PNG；trace 为两次新建 SSH 标签且两次回环登录 `ok=true`。两进程均正常退出，stdout 为空，各自 stderr 无 panic/RefCell；两份最终实拍的最小集合归档为 `docs/evidence/terminal-tabs/local-three-tabs.png` 与 `docs/evidence/terminal-tabs/ssh-separate-tabs.png`。这是对冻结源码最终件的本地多标签、命令路由、关闭/空转恢复与模拟 SSH 标签创建的定向验证；未宣称对真实服务器重验、全旧矩阵重跑、多窗口/会话持久化或已提交/推送/发布。版本号保持 `0.1.0-alpha.17`，公开 alpha.17 发布件不含此候选。

### 2.65 左侧工作区会话栏布局修订（开发候选）

**请求、实现与范围。** 用户要求把多标签改成左侧栏，显示 `WORKSPACE / SESSIONS`，整体保持 SpaceX 风格的黑白线条与面板。`apps/rustshell-gpui/src/main.rs` 以标题栏下 224 逻辑像素宽的纯黑细线会话栏取代顶部标签栏：上方 `WORKSPACE`、粗体 `SESSIONS` 与右对齐的活动会话计数/`OPEN`，下方白描边黑底白字的 `+ NEW SESSION` 胶囊及纵向圆角会话卡片。仅一项时活动卡片为冷白细边、深灰底、白点与亮白粗体 `SHELL 1`，多会话时其他项变灰并显示右侧 `×`，活动项 `×` 始终可见；卡片与按钮悬停、按钮按下的样式均有独立反馈。面板是工作区装饰/控制的一部分，主体继续黑底白字、冷白细描边、无新增彩色按钮面。该改动只替换 `tabs` 的绘制、命中与布局位置，沿用 `TabSet<TerminalTab>`、各会话独立 PTY、SSH 新会话、分屏、命令填入当前会话、关闭确认与相邻选择；没有修改配置格式、增加依赖或改变公开版本号。

**冻结前调试候选。** `cargo fmt --all` 与 `cargo build -p rustshell-gpui --locked --offline` 成功，见 `target/sidebar-debug-build-5.log`（仅既有第三方 future-incompatibility）。先试浅色悬停时发现白字对比不足，改为深灰 `COMMAND_SURFACE_HOVER` 填充、冷白描边并保留白字；`target/probe-sidebar.ps1 -Executable target/debug/rustshell-gpui.exe -ResultDirectory target/ad-hoc-sidebar-debug-5` 用真实 Win32 系统鼠标/键盘及隔离配置通过，日志 `target/sidebar-debug-5.log` 末行 `SIDEBAR PROBE PASSED: add, terminal execution, switch, pressed add, close hover, drawer co-layout`。在 1136×729、实测 100% 缩放下有 12 张截图：默认单会话、按钮悬停、第二会话执行安全标记并写 `tab-two.txt`、灰态会话悬停、前后两项切换与保留屏幕、按钮按下、三项时仅第三项活动、第二项关闭悬停、关闭第二项后剩第一/第三项、命令库与侧栏并排、从终端右缘打开目录树。trace 含 `tab_opened kind=shell tab=2 pane=1 tabs=2`、`tab_activated tab=1`/`tab=2`、`tab_opened ... tab=3 ... tabs=3`、`tab_closed tab=2 title=Shell 2 remaining=2 active=3`、`command_panel toggled open=true count=3 editing=true`，随后 `command_panel toggled open=false ... reason=directory_menu` 与 `directory_menu toggled open=true ... cwd=E:\RustShell`；自有应用正常退出，无 panic/RefCell。截图像素核对：悬停按钮底 `(32,32,40)`、白字主色 `(255,255,255)`；按下时白底主色与黑字主色 `(0,0,0)`；实图可见三项卡片完整、选中项高亮、命令库三条样例及右侧垃圾桶无遮挡。该探针为安全回显样例，不执行用户真实命令；未改用户日常配置、命令库或 `D:\rustshell-gpui.exe`。

**最终质量门。** 调试验收后冻结候选源码；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与 `cargo build --release -p rustshell-gpui --locked --offline` 记录在 `target/sidebar-final-*.log` 及 `.exit`。fmt、Clippy、测试均退出 0；Clippy 日志仅保留既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility，不声称零提示。测试 **227 passed、0 failed、1 ignored**：desktop 62、desktop config_cli 4、GPUI 91、pty 9、独立 pty-tests 2（另 1 项既有资源压力测试 ignored）、settings 34、term-core 25；其余为 0 测试的集成目标。多标签模型既有两项单测继续通过，纯绘制调整不另造测试框架。

**同源最终 release。** 最终候选为 `target/sidebar-release-final/release/rustshell-gpui.exe`，**11,627,008 字节**，SHA-256 `F6AE37CD9638C83BF26B754B4A559996E80DE98DA3BCF6ABFFBD17E5A1FC465F`；在等待退出的子进程中查询 `--version`，退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.17`，stderr 为空（`target/sidebar-final-version.stdout`、`.stderr`、`.exit`）。release 构建日志 `target/sidebar-final-release.log` 退出 0，仅既有第三方提示。用同一 exe 运行 `pwsh -NoProfile -File target\probe-sidebar.ps1 -Executable target\sidebar-release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-sidebar-release-final`，退出 0，日志 `target\sidebar-final-release-probe.log` 末行 `SIDEBAR PROBE PASSED: add, terminal execution, switch, pressed add, close hover, drawer co-layout`。结果目录留 12 张 1136×729 PNG、隔离配置与命令、stdout 为 0 字节、stderr 12,964 字节，无 panic/RefCell。实际 trace 为 `tab_opened kind=shell tab=2 pane=1 tabs=2`，分别激活第一、第二会话，再开第三会话，关闭第二项后 `tab_closed tab=2 title=Shell 2 remaining=2 active=3`；第二个真实本地 shell 的 `tab-two.txt` 内容为 `TAB-TWO`。命令库打开后 `command_panel toggled open=true count=3 editing=true`；从会话栏旁终端右缘点击目录，`command_panel toggled open=false count=3 editing=false reason=directory_menu` 且 `directory_menu toggled open=true pane=1 ... cwd=E:\RustShell`，证明并排布局没有挡住命令卡片或相邻入口。最终截图复核：`02-new-session-hover.png` 悬停主底 `(32,32,40)` 4,459 像素、白字主色 169 像素；`07-new-session-pressed.png` 主底 `(255,255,255)` 4,443 像素、黑字主色 249 像素；`10-second-session-closed.png` 与调试件同哈希，实见关闭第二会话后只余 `SHELL 1`/`SHELL 3`，第三项高亮、右侧 `×` 完整。最小实拍集合归档为[悬停新会话按钮](evidence/terminal-tabs/sidebar-new-session-hover.png)（22,338 字节，SHA-256 `B562A822B86B9324E7F71C630A8BA0972EFF8782FA9FAAD9D76AA6F949EB6D40`）、[两个独立会话与真实输出来自第二项](evidence/terminal-tabs/sidebar-two-sessions-working.png)（29,844 字节，SHA-256 `0A0DE0ED51CAA665DADFFFD609CD3319E5B5F24C092966E981F876F8C5906614`）及[侧栏与展开命令库并排](evidence/terminal-tabs/sidebar-command-drawer.png)（43,873 字节，SHA-256 `BAB37289073B1804F887F3EE9EB65B84DAC5C58BEE9D7FF3F479A6B1D659F6A5`）。归档文件与同一最终 exe 的对应截图逐字节相同；探针结束后自有进程已退出，仅保留用户原有的 `D:\rustshell-gpui.exe`。本次没有提交、推送或发布，公开 alpha.17 的 exe 与历史证据不变。

**证据边界。** 这是左侧布局修订的调试/最终 release 定向验证，不是重新发布，也不改变公开 alpha.17。顶部标签栏的 §2.64 调试与旧 release 证据保留其历史产物身份；本轮未重跑全部 SSH、Docker、IME 或高 DPI/多显示器矩阵，不宣称这些组合已重新实测。真实桌面覆盖单窗口、1136×729、100% DPI、受控本地 PowerShell 安全输出、鼠标新建/切换/按下/关闭与命令库/目录并排；未实测窄窗口压缩公式的所有边界、长会话列表滚动、后台持续高频输出、多窗口或长时资源压力。

### 2.66 紧凑型左侧会话栏（开发候选）

**请求与调整。** 在 §2.65 左纵向会话栏基础上，用户要求把侧栏布局再收紧。参照 `ui-ux-pro-max` 的间距、层级与命中区域指引，调整 `apps/rustshell-gpui/src/main.rs` 的会话栏绘制、宽度与对应断言，并同步 `apps/rustshell-gpui/src/commands.rs` 中两处由栏宽决定的抽屉宽度测试期望；产品运行逻辑未改。栏宽 224 → **192** 逻辑像素（右侧终端相应获得更多空间）；标题区上下内边距 24 / 16 → 14 / 10，标题上下间距 2 → 1，`SESSIONS` 16 → 15；新增按钮高 40 → 34，两侧内边距 20 → 12，标题到按钮间距收紧；分隔线上下留白 20 / 12 → 12 / 8，卡片列表左右/底部内边距 16 / 20 → 12 / 14，卡片间距 8 → 6。会话卡片高 46 → **36**、内边距 12 / 9 → 10 / 8、圆角 8 → 6，关闭控件 24 → 22；卡片与按钮的间距 8 → 6。保留 SpaceX 风格黑白配色、标题与文字层级、按钮悬停深灰 `#202028` 配白字、按下白底黑字、选中项冷白描边和后台会话能力。窄窗口公式继续用 `min(192, max(viewport_width - 240, 0))`；`session_sidebar_takes_space_before_the_terminal_on_narrow_windows` 对应更新并覆盖 1120 / 464 / 424 / 400 / 240 / 100。命令库抽屉宽度测试随栏宽变化更新为 1120 宽开抽屉 332、600 宽 168、464 宽 32、400 宽 0，保证并排时终端至少保留 240 逻辑像素（极窄时侧栏自身也收缩到 0）。无新增配置字段、依赖或持久化。

**冻结前调试候选：真实桌面。** `cargo fmt --all` 后运行 `cargo build -p rustshell-gpui --locked --offline`，退出 0（`target/sidebar-compact-debug-build.log`，仅既有第三方 `proc-macro-error2` future-incompatibility）。`pwsh -NoProfile -File target\probe-sidebar-compact.ps1 -Executable target\debug\rustshell-gpui.exe -ResultDirectory target\ad-hoc-sidebar-compact-debug-1` 使用隔离 `--config`、受控的命令样例及真实 Win32 系统鼠标/键盘输入，退出 0，`target/sidebar-compact-debug-1.log` 末行 `COMPACT SIDEBAR PROBE PASSED: add, terminal execution, switch, pressed add, close hover, drawer co-layout`。在该 1136×729、100% 缩放窗口的 12 张实拍中核对：单会话紧凑栏与纯黑终端（`01`）；新会话按钮默认白描边、悬停深灰可读与按下白底黑字（`02`、`07`）；第二、第三会话新增、灰态悬停、选中切换、安全标记实际写入第二会话（`03`–`08`）；点击第二会话 `×` 后只余第一与第三项，第三项保持活动（`09`–`10`）；命令库展开时紧凑会话栏与终端右侧三条样例并排、无卡片遮挡，点击终端右缘目录后转为目录树（`11`–`12`）。trace 含两次新会话、第一/第二会话激活、`tab_closed tab=2 title=Shell 2 remaining=2 active=3`、命令库开启/目录接管及 `directory_tree loaded pane=1 ... entries=22 dirs=11 files=11`；`tab-two.txt` 内容 `TAB-TWO`，应用 stdout 0 字节、stderr 13,180 字节、无 panic/RefCell。按钮色域核对：`02-new-session-hover.png` 文字区深灰 `(32,32,40)` 为 3,190 像素、白字主色 `(255,255,255)` 169 像素；`07-new-session-pressed.png` 白底 3,184 像素、黑字主色 `(0,0,0)` 320 像素。终端提示的既有字体缺字方框仍属隔离环境字体边界，不作为本布局问题；未对每张过程截图另做逐像素统计。

**最终质量门与同源 release。** 调试验收后冻结源码，运行 `cargo fmt --all -- --check`、全目标严格 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与隔离 `CARGO_TARGET_DIR` 的 `cargo build --release -p rustshell-gpui --locked --offline`，退出码均为 0；日志与回执在 `target/sidebar-compact-final-{fmt-check,clippy,tests,release}.log`／`.exit`。首次完整测试发现旧的抽屉期望仍为栏宽 224 时的数值；已将测试专用断言更新为紧凑栏宽实际推导的 168 / 32，不改变运行时代码，随后重跑严格 Clippy 与全工作区测试均通过。Clippy 日志仅保留既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility，不声称零提示。最终测试 **227 passed、0 failed、1 ignored**：desktop 62、desktop config_cli 4、GPUI 91、pty 9、独立 pty-tests 2（另 1 项既有资源压力测试 ignored）、settings 34、term-core 25，其余为 0 测试的集成目标。

最终候选为 `target\sidebar-compact-release-final\release\rustshell-gpui.exe`，**11,627,520 字节**，SHA-256 `A00125DD720A03FF3FA1F32ACAF0784EBEE9EA9CAF9B2C8697AA03F206F94B4B`；release 构建退出 0、用时 14m49s（仅既有第三方提示）。经等待退出的 Python 子进程查询 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.17`，stderr 0 字节；回执 `target/sidebar-compact-final-version.stdout`／`.stderr`。最终产物晚于最后一次源码修改（仅测试期望与文档），版本号未变，公开 alpha.17 仍为不含多标签候选的发行件。

**同最终 exe 的定向回归与边界。** 用同一最终 exe 运行 `pwsh -NoProfile -File target\probe-sidebar-compact.ps1 -Executable target\sidebar-compact-release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-sidebar-compact-release-final`，退出 0，日志 `target/sidebar-compact-final-release-probe.log` 末行 `COMPACT SIDEBAR PROBE PASSED: add, terminal execution, switch, pressed add, close hover, drawer co-layout`。结果目录留 12 张 1136×729 PNG、隔离配置与安全命令样例、`stdout.log` 0 字节、`stderr.log` 13,823 字节，无 panic/RefCell。trace 为 `tab_opened kind=shell tab=2 pane=1 tabs=2`、先后激活第一与第二会话、再开第三会话、`tab_closed tab=2 title=Shell 2 remaining=2 active=3`；第二会话实际写出的 `tab-two.txt` 为 `TAB-TWO`。命令库 `command_panel toggled open=true count=3 editing=true`，点击旁边终端右缘目录后 `command_panel toggled open=false ... reason=directory_menu`、`directory_menu toggled open=true pane=1 ... cwd=E:\RustShell`、`directory_tree loaded pane=1 ... entries=22 dirs=11 files=11`。最终截图的悬停/按下色域与调试件一致：悬停深灰 `(32,32,40)` 3,190 像素、白字主色 169 像素；按下白底 3,184 像素、黑字主色 320 像素。

从最终结果目录逐字节复制三张最小实拍集合：[悬停紧凑 + NEW SESSION](evidence/terminal-tabs/compact-sidebar-new-session-hover.png)（21,359 字节，SHA-256 `BF995C2C8104BAE1B16BE6A248711687D9237A1D50B2C6267B5E8848E5325888`，对应 `02-new-session-hover.png`）；[三个紧凑会话卡片、第三项活动](evidence/terminal-tabs/compact-sidebar-three-sessions.png)（23,244 字节，SHA-256 `DE67310168195E38E29686CF61582E3310203D79D1FEA033328E31E5FCC61F12`，对应 `08-three-sessions-active-third.png`）；[紧凑会话栏与命令库并排](evidence/terminal-tabs/compact-sidebar-command-drawer.png)（42,550 字节，SHA-256 `33C32CDEAAF9303436EE56E0E3178522C600AFF3D7373C39BE6EA221F8A35F79`，对应 `11-command-drawer-beside-session-rail.png`）。三张均与最终 exe 对应原图同哈希；实看确认纯黑栏宽收紧到约 192、三张卡片等距且完整、悬停/按下高对比、命令库展开时左侧会话栏和右侧样例同时可见无遮挡。本节仅证明紧凑布局修订及相邻本地交互，不重新发布；§2.65 的 224 宽版本与 §2.64 顶部标签栏均为历史身份。测试使用安全控制台样例，未触碰用户配置、真实命令库、用户运行中的 RustShell 或真实服务器；未重复完整 SSH/Docker/IME/高 DPI/多显示器矩阵，也不声称窄窗口每个边界、长列表滚动、持续高频输出或多窗口压力均已在真实桌面逐项测量。

### 2.67 可收起的左侧会话栏（开发候选）

**请求与实现。** 用户在紧凑侧栏之后要求“侧边栏可以关闭和打开”。`apps/rustshell-gpui/src/design.rs` 新增 `chrome_sidebar_glyph(open: bool)`，用白色 16×14 面板描边与左侧轨道区分状态：展开时轨道实心白条，收起时为较低的亮度并带细边；复用标题栏圆形控件的黑白悬停、按下反馈。`apps/rustshell-gpui/src/main.rs` 新增默认开启的 `session_sidebar_open`，把面板开关放在标题栏品牌右侧并消费按下事件，避免触发标题栏拖拽；点击记录 `session_sidebar toggled open=… tabs=… active=…`，同时退出未提交的输入法组合、结束旧分隔条拖动状态并请求重绘。`session_sidebar_width(viewport_width, open)` 在收齐时返回 `0`，展开时返回原来的紧凑栏宽 `min(192, max(viewport_width - 240, 0))`；终端鼠标位置、拖动、滚轮、光标绘制与目录/Docker 工具列使用同一个有效侧栏宽度。仅 `tab_sidebar` 按开关条件加入布局，终端区域仍是同一实例，所有标签、独立 PTY、活动项、命令库、终端缓冲与输出读取循环均保留；`toggle_session_sidebar` 不调用会话创建、关闭或切换动作。`apps/rustshell-gpui/src/commands.rs` 的抽屉宽度改为 `sidebar_width(viewport_width, session_sidebar_open)`，先扣除实际显示的会话栏，再为命令库、终端最小宽度和极窄窗口分配空间。新增 `collapsing_the_session_sidebar_releases_all_of_its_width`，并更新命令库开合测试与运行逻辑；不新增依赖、TOML 字段、快捷键或持久化项。

**调试候选：真实桌面开合。** `cargo fmt --all` 与 `cargo build -p rustshell-gpui --locked --offline` 成功（`target/sidebar-toggle-debug-build.log`，仅既有第三方 future-incompatibility）。`target/probe-sidebar-toggle.ps1` 使用隔离 `--config`、安全的三条命令样例和真实 Win32 系统鼠标/键盘输入，先以调试 exe 跑 `target/ad-hoc-sidebar-toggle-debug-2`，退出 0，`target/sidebar-toggle-debug-2.log` 末行 `SIDEBAR TOGGLE PROBE PASSED: expanded, hover, pressed, collapsed, background PTY output, drawer co-layout, reopened interactive session`。实际截图核对默认展开、开关悬停、按住时已切换的按下态、释放后的全宽终端、后台命令运行与完成、命令库并排、收起态悬停、恢复交互和恢复后的命令库。展开默认按钮为暗圆边配亮白实心左轨；悬停变冷白圆边与深灰底；按住时控制仍保持亮边且背景再提亮，松手后显示为低亮空心轨、灰圆边。随后扩展流程在调试候选 `target/ad-hoc-sidebar-toggle-debug-3` 实际验证命令库保持打开时的两次开合与三张对应截图；扩展探针初稿在末尾把两次命令库打开误计数为三次而报断言失败，trace 已显示 `command_panel toggled open=true` 两次、`open=false` 一次，期间侧栏开合各两次而命令库未被关闭。仅修正探针期望计数，未改产品源码；最终 release 上重跑通过。

**最终质量门。** 调试候选验收后冻结产品源码，运行 `cargo fmt --all -- --check`、全目标严格 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`、`cargo test --workspace --locked --offline --quiet` 与独立 `CARGO_TARGET_DIR` 的 `cargo build --release -p rustshell-gpui --locked --offline`，退出码均为 0；日志及回执在 `target/sidebar-toggle-final-{fmt,clippy,tests,release}.log`／`.exit`。Clippy 仅保留既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility，不改称零提示。全工作区 **228 passed、0 failed、1 ignored**：desktop 62、desktop config_cli 4、GPUI 92、pty 9、独立 pty-tests 2（另 1 项既有资源压力测试 ignored）、settings 34、term-core 25，其余为零测试的集成目标。新增的纯宽度契约单测验证开启/关闭时 1120、400、240 宽度的有效栏宽，命令库测试覆盖展开、收起、窗口宽 600 和 464 时抽屉与终端的分配。

**同源最终 release。** 候选为 `target/sidebar-toggle-release-final/release/rustshell-gpui.exe`，**11,639,296 字节**，SHA-256 `1F62E4CCCF1E9A7DBD6867DB9BF8B34DD8446E95D3B74A0C11BCA9C14A9F2EFE`；release 构建退出 0，用时 7 分 46 秒，仅既有第三方 future-incompatibility。由等待退出的 Python 子进程查询 `--version`，退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.17`、stderr 为空，回执为 `target/sidebar-toggle-final-version.stdout`／`.stderr`／`.exit`。最终 exe 运行 `pwsh -NoProfile -File target\probe-sidebar-toggle.ps1 -Executable target\sidebar-toggle-release-final\release\rustshell-gpui.exe -ResultDirectory target\ad-hoc-sidebar-toggle-release-final`，退出 0，`target/sidebar-toggle-final-release-probe.log` 末行 `SIDEBAR TOGGLE PROBE PASSED: expanded, hover, pressed, collapsed, background PTY output, drawer co-layout, reopened interactive session, toggle with drawer open`。结果目录留 13 张 1136×729 PNG、隔离配置与安全命令、`stdout.log` 0 字节、`stderr.log` 33,721 字节，无 panic/RefCell。

**最终 exe 的证据链。** 真实指针点击后 trace 显示 `session_sidebar toggled open=false tabs=1 active=1`、`session_sidebar toggled open=true tabs=1 active=1` 各两次，未出现 `tab_opened`、第二次 shell 启动或任何 `tab_closed`，同一个初始 shell（PID 18,428）在隐藏、恢复与命令库打开期间持续工作。布局列数随实际可用宽度即时变化：展开初始 `cols=103`，隐藏后 `cols=125`，隐藏并打开命令库 `cols=87`，关闭命令库回到 `125`，展开回到 `103`；打开命令库后再隐藏/恢复为 `65 → 87 → 65`。隐藏时先输入带 3.5 秒延时的安全控制台命令，确认标记文件在输入完成前尚不存在，整段命令与输出在隐藏期间完成并写出一行 `BACKGROUND_WHILE_HIDDEN`；恢复后的同一会话继续接受命令并写出 `REOPENED_SESSION_WORKS`。两次打开命令库事件为 `command_panel toggled open=true count=3 editing=true`，在一次显式关闭之外侧栏开合没有产生额外 `command_panel toggled open=false`，说明抽屉状态与三条卡片保持、布局跟随有效宽度。最终实拍最小集合逐字节复制到 [收起侧栏后的全宽终端](evidence/terminal-tabs/sidebar-toggle-collapsed.png)（16,799 字节，SHA-256 `DE7B851BB3AC83F28E31ED0D03FFE71661EFF4055E1915C6157CB00D580C3BD2`，对应 `04-sidebar-collapsed.png`）、[恢复侧栏与同一会话的实际输出](evidence/terminal-tabs/sidebar-toggle-reopened.png)（39,145 字节，SHA-256 `6D6CA3CE17E9AEBE00BAADFB71C3F82CA2C88657232ED1336DB62FD72779223D`，对应 `10-reopened-session-output.png`）和[命令库保持打开时隐藏侧栏](evidence/terminal-tabs/sidebar-toggle-drawer-hidden.png)（54,154 字节，SHA-256 `7473E023724C0E70FC8E98FACFC35058A03826B01C805F487215FA7795A3CDA9`，对应 `12-drawer-open-sidebar-hidden.png`）。复核最终原图可见标题栏白色开关、收起后的图标与全宽终端布局、恢复后的侧栏与输出，以及命令库在侧栏隐藏后的右侧留白与三条样例；终端提示符的部分既有 Nerd 字体缺字方框不影响功能输出。悬停、按下及检查按钮状态所作局部放大只用于调试验收，不另列为发布资产。

**范围与未发布边界。** 证据覆盖隔离 `--config`、默认本地 PowerShell、同一活动窗口中的开合、终端实时 resize、后台输出、重新输入、命令库开合以及与收起布局的并排；属于本地真实桌面定向回归，未重跑完整 SSH/Docker/IME/分屏/高 DPI/多显示器矩阵，不声称长列表滚动、多窗口或高频输出压力已实测。实现只保留运行时显隐，未写入用户日常配置或命令库，也未向用户已运行的 RustShell 发送输入。该候选版本字符串仍为 `0.1.0-alpha.17`，未提交、推送或发布；上述最终身份仅对应当前开发候选，§2.64–§2.66 保留历史身份。

### 2.68 alpha.18 版本提升与发布

**版本、整理范围与兼容性修复。** 将本工作树的独立多会话/后台 PTY、标题栏下 SpaceX 黑白的左侧会话栏、紧凑间距与可收起布局、命令跟随当前会话、SSH 新建会话等开发成果整理为公开预发布 `0.1.0-alpha.18`，同步 `Cargo.toml`、`Cargo.lock` 与版本展示。最终冻结前，为避免旧版 alpha.17 的标签 CI/Release 在编译检查阶段报 `error: items after a test module`，将 `apps/rustshell-gpui/src/ssh.rs` 中误置于生产代码之前的 `#[cfg(test)] mod tests` 整体移到文件末尾；仅移动测试模块，不改变 SSH 行为或测试名称。旧 alpha.17 的本地门禁与发布身份仍是其当时产物，本节的构建和交互证据只对应本版最终 exe。

**最终质量门与身份。** 最终源码先通过 `cargo fmt --all -- --check`（退出 0，`target/alpha18-final-fmt.log`）。在 Windows x64、rustc/cargo 1.100.0 上，严格 `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`target/alpha18-final-clippy.log`，仅有既有第三方 `proc-macro-error2 v2.0.1` future-incompatibility 提示，不声称为零提示）；`cargo test --workspace --locked --offline --quiet` 退出 0（`target/alpha18-final-tests.log`），**228 项通过、0 失败、1 项既有资源压力测试 ignored**：desktop 62、desktop config_cli 4、GPUI 92、pty 9、独立 pty-tests 2 通过/1 ignored、settings 34、term-core 25。锁定离线 release 在独立 `CARGO_TARGET_DIR=target/alpha18-release-final` 构建退出 0（`target/alpha18-final-release-build.log`），产物 `target/alpha18-release-final/release/rustshell-gpui.exe` 为 **11,639,296 字节**，SHA-256 `884FFA0BD69B1EF66049A77AF26C7E002A2F3892F2A0B8830F6BFFB6D7FF921F`。经重定向运行 `--version` 退出 0，stdout 为 `RustShell GPUI 0.1.0-alpha.18`，stderr 为空（`target/alpha18-final-version.stdout/.stderr`）。

**同一最终 exe 的隔离真实桌面回归。**

- **紧凑侧栏与多会话。** `target/probe-sidebar-compact.ps1` 使用独立 `--config`、真实系统指针与本地 PowerShell；结果 `target/alpha18-final-sidebar-compact-probe.log` 末行 `COMPACT SIDEBAR PROBE PASSED: add, terminal execution, switch, pressed add, close hover, drawer co-layout`，`target/alpha18-final-sidebar-compact/` 留 12 张 PNG。新本地会话真实执行标记命令产生 `tab-two.txt`；切换、按下、关闭、剩两卡及抽屉并排均有截图与 trace。人工看过最终代表图：左栏纯黑、192 宽紧凑层级、三张高 36/gap 6 的卡片与冷白选中边框清楚，`+ NEW SESSION` 悬停为深灰底冷白边白字可读，抽屉展开后卡片与侧栏并排，无遮挡或裁切。
- **收起/展开与后台输出。** `target/probe-sidebar-toggle.ps1` 在同一最终 exe 上通过，结果日志 `target/alpha18-final-sidebar-toggle-probe.log` 末行 `SIDEBAR TOGGLE PROBE PASSED: expanded, hover, pressed, collapsed, background PTY output, drawer co-layout, reopened interactive session, toggle with drawer open`，`target/alpha18-final-sidebar-toggle/` 留 13 张 PNG。trace 记录 `session_sidebar toggled open=false` 后终端列数从 103 重算为 125，展开恢复 103；收起、后台输出、抽屉隐藏/恢复 rail、再输入与关合面板都保持原会话。最终看图确认 collapsed 图保留终端内容、最终 drawer 图 rail 与命令卡片并列，收起按钮释放整列宽度。
- **相邻功能回归。** 同一 release 上分别通过 `COMMAND DELETE PROBE PASSED`（`target/alpha18-final-command-delete-probe.log`，删除后剩两条且目录工具仍可点）、`DOCKER CONTAINERS LOCAL PROBE PASSED`（`target/alpha18-final-docker-local-probe.log`，受控本地 Docker CLI 夹具返回 6 容器，运行中与停止容器均能把有界 logs 命令写入 shell）、`DOCKER CONTAINERS REMOTE PROBE PASSED`（`target/alpha18-final-docker-remote-probe-2.log`，隔离 `--config` 经本地回环 SSH 夹具登录，在独立标签使用远端容器列表并把 `docker logs --tail 200 <id>` 写到该 SSH shell）以及 `SSH TABS PROBE PASSED: two saved SSH entries opened separate tabs`（`target/alpha18-final-ssh-tabs-probe.log`，两保存凭据经本地模拟传输各开独立标签）。Docker 远端探针对应本版已替换的忽略探针 pane 身份更新（独立标签后首窗格为 pane=1）；首跑过时断言中止不是产品故障。SSH mock 探针坐标同步至无顶部标签栏的 192 宽紧凑布局。各最终应用 stdout 空，stderr 无 `panicked`/`RefCell already borrowed`，自有进程关闭并回收；用户原有 `D:ustshell-gpui.exe` 未被输入、替换或停止。
- **最小归档。** 从最终 `target/alpha18-final-sidebar-compact/` 与 `target/alpha18-final-sidebar-toggle/` 原字节复制：[紧凑悬停](evidence/terminal-tabs/compact-sidebar-final-hover.png)（21,796 字节，SHA-256 `49652CB96585BB60C5AD8185C6399E3801212A50E8342DD9A0EA68C907044885`）、[三会话](evidence/terminal-tabs/compact-sidebar-final-three-sessions.png)（23,682 字节，`8A2531D7964AEA0C3F1CC6A2B4D07DD97B3825D44BB3DCCBC8675B066879D8CB`）、[收起](evidence/terminal-tabs/compact-sidebar-final-toggle-collapsed.png)（16,864 字节，`A574048DAB9F5DFC8334DAA49C20E191C0918ED449D0BAF56D6F466242E9B4A9`）与[抽屉展开并排](evidence/terminal-tabs/compact-sidebar-final-toggle-drawer.png)（58,439 字节，`54CE815F64A15A6CF1A83A4590D86B7A9B1132D9EBABAC95B4532BB1E8CAA5DE`）。

**发布与边界。** 本版是本工作树的公开预发布交付，公开仓库以前的历史条目（§2.64–§2.67）仍是对应旧调试/候选件，不能作为最终身份。验证限于一个受控 Windows 桌面、约 1136×729 的已有尺寸与有界控制流；未重跑完整旧矩阵、长列表滚动压力、多窗口、全部 DPI 或真实 SSH/Docker 基础设施，测试机 Starship 提示符的个别字体缺字方框是历史显示边界，不影响真实命令/PID/日志证据。发布资产、标签、提交与远端 CI 的真实状态在交付时报告；标准发布清单包含 exe、便携 ZIP、同字节 `latest.json`/`version.json` 与 `SHA256SUMS.txt`。

## 9. 尚未测量的项目

- 显示扫描输出/光子到光子时延、GPU 栅格化与呈现耗时、VSync/掉帧、稳定负载帧时、设备丢失与恢复、不同驱动矩阵。
- 多次 16 MiB 粘贴后的长期内存回收、Private Bytes/提交内存，以及大规模回溯下的内存峰值。
- 8 小时以上长稳、直接 GPU 利用率/显存计数、快速开关窗口及 shell 异常退出后的资源回收回归待完成；空闲 CPU 已有第 8 节的 5 分钟进程样本，2 小时与静止记录均不外推到这些场景。
- 可选光标闪烁的遮挡/最小化、失焦、滚动回溯、查找与 IME 预编辑期间暂停/恢复、beam/underline 其他样式、自定义速度、多显示器/高 DPI 与不同负载下的长时 CPU/GPU 影响尚未实测；已通过的短时默认块光标单标签证据见 2.16。
- 本地键盘回溯与鼠标上报并存、备用屏幕/TUI、输出到达时的浏览保持或滚动行为及不同 DPI 下的精确对齐尚未真机覆盖；仅验证了普通屏幕、无鼠标上报、输入自动回底和最终 release 上的两轮 18 项专用探针检查（见 2.17）。
- 运行中回滚缓冲上限的真机证据仅覆盖单标签、普通屏幕、默认块光标的 1500/500/2500 行路径；多标签及 parked 同步、备用屏真实返回、查找实际重建、选择清除后的用户可见状态、宽字符/组合字符/超长自动折行历史、极端上限、持续压力与内存峰值回收仍待覆盖，核心测试不等同于这些真实组合（见 2.18）。
- 新标签配置选择器的真机证据只覆盖三项短名称的从单标签到三标签键盘导航/取消/确认/继承，主窗口 DPI 实测 96（100% 缩放）；Alpha 与 Beta 实际都是同一 release 探针程序的不同参数模式，Gamma CMD 仅显示于列表而从未启动。因此未独立验证其他程序类型的启动语义，也不外推高 DPI。鼠标点选、文字搜索、超过可见行（实现预留八行窗口，单测覆盖滚动，真机未验）、空或单配置、启动失败、长名称/宽字符、长按重复、其他布局、配置编辑/热重载/图形导入仍待覆盖（见 2.19）。
- 字体族设置的真机证据只覆盖本机运行时清单的 13 个等宽族名、实际应用的 `Cascadia Mono → Consolas → Courier New`、一个普通标签、默认块光标、100% DPI 与短时运行。未测清单中每个族名的字形完整性或等宽外观、CJK/emoji/布局后备、多标签及备用屏同步、鼠标点选/长按、高 DPI/多显示器、GPU 设备故障或字体资源卸载压力；单测的族名循环与覆盖层断言不等同于完整 GPU 驱动矩阵（见 2.20）。
- 内置配色预设的真机证据只覆盖单标签、受控 `pwsh` 样例、默认块光标、普通屏幕短时运行及主要前景/背景/六段 ANSI 48 色；未逐色验证完整 16 色、光标、选择、反显、全部 256/truecolor 或背景/前景组合，未实测鼠标点选/长按、自定义颜色编辑、后台标签与备用屏真实重着色、高 DPI/窄窗口、保存失败注入、连续切换或显存回收压力。核心单测只证明已有快照的语义色/truecolor 保留及预设值，不等同于完整 GPU 驱动或全应用状态机覆盖（见 2.21）。
- 固定容量标签栏只实测一个 `1,120` 逻辑像素客户区、DPI 96、稳定五槽和同一原始控制台探针的英文 PID 标签，七项扩到七项再关闭为六项；验证了完整模型上的键盘回绕、两端箭头按需命中、最小平移、退出标签保留、非活动项关闭及一次两槽拖拽。尚未验证连续像素滚动、自动缩窄、任意窄窗口和连续实时缩放/其他 DPI、多显示器、标题多样性/宽字符、多种程序或大量长时后台标签、高频输出资源压力、拖出/分离/持久化布局；模型单测不代替这些真机矩阵（见 2.22）。
- 本地清空回溯的 GUI 证据只覆盖受控 `scrollkeys` 原始探针、普通屏幕、单标签、无鼠标上报、本机默认缩放、短时运行，且只以可见屏幕不变、偏移/历史归零、选择清除后的状态查询和原始输入报告核对。核心单测覆盖普通屏清空后的后续输出与配置上限保持、仅选择存在也报告变化，以及备用屏无操作并保留普通历史/选择；没有在真实 GUI 中用鼠标建立选区后再清空，也未验证备用屏实机、搜索/设置/选择器/IME 模态、应用鼠标上报、并发持续输出、不同 DPI/多显示器、只读或已退出会话，以及释放历史的进程内存回收量化。清空实现不增加原配置的回滚上限，也不代表整个 FR-08 已完成（见 2.23）。
- 可选右键粘贴的真机证据仅覆盖默认关闭的实际右键忽略、经十项面板保存开启、重启自动加载及两次真实右键到普通活动单标签原始括号探针，`100%` DPI、单个含中文/符号的 60 字节文本。未在 GUI 逐项核对应用鼠标上报开启时未修饰右键仍归应用、按住 Shift 旁路、备用屏、标签栏/滚动条/模态/已退出时不粘贴、除右键外的鼠标键、空/不可读剪贴板、超长/二进制式文本、取消开启和不同 shell；桌面单测只核对按钮判定及设置往返，不替代这些真实输入组合（见 2.24）。
- 键盘字号缩放的 GUI 证据只覆盖隔离单标签、普通屏、默认 `Cascadia Mono` 回退字体与块光标、`100%` DPI、整数字号 `15–18 pt` 的常用组合及两进程短时运行；只读配置验证保存失败保留旧字号、布局与字节，没有独立 GPU 重建失败注入。核心模型单测的小数步进、`6/96 pt` 极值、各物理键与小键盘/Shift 别名判定，并不等同于对全部键位逐项真机发送，也未验证长按重复、多标签与 parked 恢复、备用屏、高 DPI/多显示器、持续输出/显存回收或 GPU 设备故障（见 2.25）。
- Windows Terminal 图形导入证据使用隔离目录中受控的静态 JSONC 副本，它不是已安装 WT 的真实默认设置；只覆盖一个桌面环境下的普通单窗口、一个活动样例与新标签进程，结果未单独记录 DPI。真实像素核对只验证终端背景、前景和六段主色，其余配色角色/光标/选择主要靠配置相等或字段断言；未验证动态 `source` 执行、任意 WT 版本/完整 schema、损坏源及保存失败时的图形错误界面、长来源路径、其他 DPI、同时启动全部导入项、重复导入同 ID 的完整界面路径、键位/动作/主题迁移或运行中热切换。CLI 的真实已安装配置测试见 2.9，不等同于图形路径覆盖（见 2.26）。
- 自定义调色板编辑器的 GUI 证据只覆盖默认暗色起点、普通单标签、默认块光标和一个真实样例的前景 R、ANSI 1 G、ANSI 2 R：覆盖加/减、钳制到 `#ff`、Tab 前进、下移、即时保存/重着色、重启读回，但未逐角色实机验证其余 17 项、背景/光标/选区 3 项的实际改动、反向键与三通道完整循环、其他内置/导入自定义主题起点、256/truecolor/反显、只读或磁盘写失败时的真实 GUI 回滚、多标签/parked 实时同步、高 DPI、长按重复、直接色值输入/拾色器、主题文件导入导出或显存/长时压力。这些规则由桌面单测核对模型/作用和渲染，未有完整应用失败注入；不把此切片当作完整 FR-12 或 M0 完成（见 2.27）。
- 自定义颜色十六进制直接录入的真机证据只覆盖默认暗色主题、单标签、默认块光标、一个含多色 SGR 的受控 `pwsh` 样例、100% DPI 与短时两轮。验证了前景、ANSI 1/2 三次保存、ANSI 3 的脏草稿取消、大小写、三位缩写、非法字符/位数、等价无写入、实际 RGB 与重启；没有覆盖非暗色/导入起点、ANSI 4–15、背景/光标/选区直接录入、全部错误字符与超长输入的逐项界面表现、粘贴整串/鼠标选字段/拾色器/IME 组合、非默认字体度量或高 DPI、保存或回滚失败注入。键盘方向键/通道循环已有 2.27，完整角色实际显示与全部组合仍待真实 GUI 覆盖。
- 按角色还原的真机证据仅覆盖受控单窗口/单标签、暗色已保存入口，以及前景和 ANSI 1/2 的 G 通道；未逐项覆盖其余角色、背景/光标/选区的还原、其他阈值/缩放档位、未捕获或不可解析基线、GUI 保存或 GPU 失败注入、鼠标操作、长按重复、多标签/parked 实时同步、草稿内多个 `R` 或粘贴/IME、整主题一次性批量还原或长时压力。模型单测核对入口快照、其它已提交角色与主题名保留、重复与未变化不写盘、无捕获或坏基线拒绝；真实 GUI 核对逐角色还原、草稿 `R` 拒绝、取消后的浏览态操作、重启只读和最终配色恢复，不把它当作全角色真机矩阵或完整 FR-12（见 2.29）。
- 整主题多级撤销/重做的真机证据只覆盖受控单窗口/单标签、默认暗色经首次规范化的基线、三次步进提交、两次快捷重做、一次分支步进及一次十六进制提交（共五次成功记录）、一次只读保存失败和一次撤销后的关闭重开与重启。32 步上限、最旧条目淘汰、空栈和精确快捷键边界由模型测试核对；未在 GUI 逐项实机检验 `R` 角色还原入栈、全部修饰键/国际布局、其它角色与预设起点、连续 32 步写盘、只读失败重做/提交或 GPU 重建失败注入、外部并发改盘、多标签/停放、高 DPI、长按重复与长时稳定性，也不把会话内存历史当作持久化版本控制或整配置事务（见 2.30）。
- GPUI 主线的真机证据目前只覆盖 `0.1.0-alpha.1` 的独立 `rustshell-gpui` release 构建、受控真实 `pwsh` 样例、一次默认高度和字体下的自绘标题栏操作，以及设置入口的一次应用级快捷键/鼠标打开与字号保存。两轮各 32/32 核对窗口外沿深色、无浅色系统 caption 像素、客户区不透明命中、最大化经自绘按钮还原（不向不可见 native caption 路由）、最小化后由 Win32 `ShowWindow(SW_RESTORE)` 恢复、正常关闭与进程回收，以及鼠标打开的设置模态收到键盘并保存字号；它没有逐张 OCR 全 22×2 图，也不声称记录独立 DPI 字段。该构建的记录未覆盖：实体或模拟的连续拖动贴靠/双击标题栏/按 Esc 取消拖动、长按最小化/最大化/关闭、系统菜单与 Aero Snap、其他 DPI/多显示器/缩放、真实任务栏点击与最小化动画、多实例、最小化后外部输出或显存回收、GPU 设备故障；其中普通/最大化标题栏拖动与双击由后续 2.34 的独立修复构建验证，不混同旧构建证据；也没有迁移旧桌面的标签页、搜索、查找、配置选择器、右键粘贴、复制选择、字号缩放热键、主题/WT 图形导入编辑器、鼠标上报、备用屏幕与 IME 完整路径。GPUI 当前设置弹窗仅完成字号端到端保存演示，其余设置控件的鼠标/键盘边界、错误回滚及性能不在本次证据范围。M0 保持进行中（见 2.32）。
- SpaceX 黑白视觉重构的真机证据（2.33）覆盖 Windows 本机一个默认尺寸/缩放组合下的自绘标题栏、发丝线、纯黑/冷白像素、完整窗口中的设置弹层、实际打开与字号保存、最大化/还原/最小化恢复及自绘关闭；两轮各 34/34、共 48 张 PNG，归档逐文件同源。它核对的是选中颜色和布局及有限真实输入，未逐张人工审美签收全部 48 图；实屏合成截图有 Windows 任务栏缩略浮卡等外部叠加，不能归为应用绘制。未证实全部 DPI、多显示器、高对比模式、拖动贴靠、完整控件状态与键盘/IME 可达性、字体替代的逐字形像素保真、全主题下弹层对比或长时性能；常量 WCAG 对比度计算不等同硬件实测。
- 自绘标题栏拖动修复的真机证据（2.34）覆盖最终 release `E2ABF6…75B6` 的两轮各 26/26、四个独立应用与四个真实 shell 正常退出回收。核对普通窗口 12 步真实拖动精确位移 `(+88,+64)` 并返回、最大化标题栏拖动后的系统恢复与移动、真实双击最大化、拖动后键盘/鼠标设置入口和样例真实输入；以原生矩形、日志、配置/确认文件与 PNG 共同取证，PNG 跨轮对应哈希相同。该轮没有重新逐按钮验证自绘最小化/关闭及旧配色门禁，未注入保存/GPU 失败，也不外推实体鼠标、高 DPI/多显示、Aero Snap、标题栏菜单、Esc 取消拖动或长时稳定性；无独立 DPI/强制关闭字段。
- alpha.6 标题栏精简的真机证据（2.40）覆盖最终 release 的两次独立运行、每组两次重复，共八个隔离 GPUI 应用与八个真实 `pwsh`，每轮 35/35、每轮 14 张 PNG。核对鼠标/热键设置模态开合、真实逐键回执、自绘关闭、独立新进程读回、标题栏空白拖动 `(+48,+32)`、窗口矩形及实际 RGB 像素。范围是单个受控桌面与所列操作；不声称取代 alpha.5 的空格矩阵、alpha.2 的更新器/悬停/光标全流程或 legacy 验收，也不外推高 DPI、多显示、触控、其它 Windows 版本、全字体/主题组合与长时稳定性。像素审计对内容带和选中区做机器核对，未逐张主观审美签收全部截图。
- 安装包、卸载、升级与签名后的可执行文件冒烟。

- alpha.7 多窗格真机证据（2.41）覆盖最终未签名 release 的两轮脚本、每轮两次新进程，共四个应用/十二个真实 shell，114/114；验证独立输入的独立 PID、焦点/滚动路由、拖动/键盘调整、均分、临时缩放、模态屏蔽与关闭/回收。发布 exe 与测试字节同哈希，线上渠道另见发布说明；未证明长时多 shell 资源稳定性、高 DPI、全部比例端点鼠标行为或布局保存，仍是单机 GPU 可操作增量而非 M0 完整交付。
- alpha.8 Starship 预设（2.42）的真机证据仅覆盖本机 100% DPI、真实 PowerShell 7、Starship 1.27.0、受控样例和 `Maple Mono NF CN` 等隔离配置；审计核对最终 release 的两份报告、16 份应用日志与全部 116 张 PNG，对每轮未键入的全宽提示符及 Night/SpaceX 分屏右窗格做精确色值、有界中性/橙色抗锯齿混合与位置核对，并在代表图上确认橙底黑字 `!?`。其结论是 SpaceX 仅 Git 状态模块（包括 ahead/behind 等共用样式）背景为 Logo 橙 `#fe7715`、正文黑粗体，其余状态条保持中性；未逐张 OCR 或主观签收。它不证明其它字体对斜切端帽/Nerd 图标覆盖完整、所有语言/ Git 状态或用户 profile 组合、Windows PowerShell 5.1 等其它 shell、不同 Starship 版本、窄窗格折行、高 DPI/多显示、长时负载或已运行旧窗格热更新提示符；PowerShell 自身对键入命令的语法着色不归为提示符主题颜色。本功能已包含在 alpha.8 预发布；固定字体/字体回退与不同 IME 的长期兼容仍待扩展验证。
这些缺口关闭前，M0 保持进行中。
