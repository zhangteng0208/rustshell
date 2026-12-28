# 发布与更新源

公开仓库：[zhangteng0208/rustshell](https://github.com/zhangteng0208/rustshell)。首个版本是预发布 `v0.1.0-alpha.1`；最新公开预发布是 `v0.1.0-alpha.13`，对应 workspace 版本 `0.1.0-alpha.13`。本版在命令库按钮下方加入同款文件目录按钮，点击读取当前活动 shell 的工作目录并异步绘制可展开、折叠、滚动的目录树；支持的 shell 提示符报告变更并让已打开的面板自动跟随。普通文件或文件夹支持右键菜单「用默认程序打开」，经系统关联启动，不向终端注入命令。上一版 `v0.1.0-alpha.12` 换上 Rust Signal 品牌图标（exe 嵌入的 Windows 图标、标题栏内嵌图和 README 标识同步更新），并优化右侧命令库：可选单行说明、最多两行的紧凑卡片、与最小化/最大化相同的添加和删除圆控，以及向下兼容版本 1 的版本 2 `commands.json`。更早 `v0.1.0-alpha.11` 统一了右上角入口与窗控按钮的圆形描边样式，`v0.1.0-alpha.10` 新增独立持久化的右侧命令库。本版由发布者在本机构建与打包、上传完整五资产并公开为 prerelease；已有完整同名资产时标签触发的 Release 工作流保留它们，不覆盖已验证的二进制。已有内置更新器的版本可发现本版，升级会结束当前会话；`alpha.1` 没有更新器，仍需手动首次替换。

## 当前状态

- GitHub Release 是公开、免登录的发行渠道，包含可直接运行的 `rustshell-gpui.exe`、便携 ZIP、校验和及机器可读更新清单。
- 从 `0.1.0-alpha.2` 起，GPUI 主线的设置面板内置软件更新：用户打开设置时后台查询 Releases，显示检查中、可安装、下载中、已是最新或错误状态；点击“安装”后下载、校验并由独立 helper 在旧进程退出后替换、重启。检查失败不影响终端启动或设置。
- 发布二进制未做 Authenticode 签名。ZIP 和 `SHA256SUMS.txt` 可检测下载损坏，但不能替代发布者签名。

## 应用内更新（0.1.0-alpha.2）

- 入口位于设置弹窗底部的 `SOFTWARE UPDATE / 软件更新`。查询和下载运行在 worker 线程，不阻塞 PTY、终端绘制或模态编辑；`Ctrl+,` 打开面板时自动检查。
- 仅查询固定的 `https://api.github.com/repos/zhangteng0208/rustshell/releases`。忽略草稿；预发布版本可以升级到更高的预发布版本，稳定版本接受更高的稳定版本。按 SemVer 降序尝试；某个较新候选的清单或产物不可用时可回落到下一个较低的有效候选。用户点击安装前不会下载或替换可执行文件。
- 更新器要求严格更高的版本、`schema=1`、应用名、版本与标签一致、Windows x64、低大小写 64 位 SHA-256、允许的字节数及 `MZ` 头；下载地址必须位于此仓库的 GitHub Releases。不允许 HTTPS 降级重定向；大小与摘要均核对。失败保留当前 exe，错误显示在设置面板。
- 成功后把候选保存到 `%LOCALAPPDATA%\RustShell\updates`，并复制同一可执行文件为 helper 模式运行。helper 等待旧进程退出，保留原目标为 `.previous.exe`，原子替换主 exe，再以原始参数重启。配置文件不属于更新资产，升级不重置外观、终端行为或 profile。只替换已安装的独立 exe；从 ZIP 直接解压的便携副本在自身目录内使用同一流程。
- 下载内容来自公开 Release；当前未做密码学发布签名，SHA-256 只能防止损坏及与清单不一致，不能替代独立验证发布者身份。自动检查需要网络；离线、速率限制或 GitHub 不可达时显示原因并可重试。
- `Cargo.toml` 的版本必须与 Git 标签和 `latest.json` 一致。debug 构建支持仅回环 HTTP 的 `RUSTSHELL_UPDATE_DIAGNOSTIC_URL` 用于故障与端到端夹具，正式 release 不编译此诊断入口。

## 自动发布

推送匹配 `v*` 的标签会触发 [Release 工作流](../.github/workflows/release.yml)，在 Windows runner 上执行格式检查、Clippy、workspace 测试，构建 `rustshell-gpui` 的 release 二进制，然后由 [package-release.ps1](../scripts/package-release.ps1) 在 `dist/` 生成资产并发布 GitHub Release。标签版本必须与 [Cargo.toml](../Cargo.toml) 中 `workspace.package.version` 一致；带 `-alpha`、`-beta` 或 `-rc` 的版本标记为 prerelease。若 Release 已有完整同名资产，工作流保留已发布的本地验收产物；若资产不完整则幂等上传补齐。

标准发版步骤：

1. 更新 `Cargo.toml` 的 workspace 版本、相关文档和 `docs/releases/v<version>.md`，运行回归并提交。
2. 创建并推送标签：`git tag -a v<version> -m "RustShell v<version>"`，`git push origin main v<version>`。
3. 观察 Actions：`gh run list --repo zhangteng0208/rustshell --workflow release.yml`；也可在本地运行 `./scripts/package-release.ps1 -Tag v<version>` 预检产物。
4. 用 `gh release view v<version> --repo zhangteng0208/rustshell` 检查资产，下载回读并核对 SHA-256。

## 更新源契约

`latest.json` 和 `version.json` 内容相同，放在每个 Release 的固定下载地址。未来 RustShell 更新器应：

1. 通过 GitHub Releases API 列出非 draft 的版本，按 SemVer 比较 `tag_name`（去掉前缀 `v`）与当前 `CARGO_PKG_VERSION`，选择更高版本；不要把字符串字典序当版本次序。对预发布通道显式接受 prerelease，对稳定通道跳过带预发布后缀的版本。
2. 读取对应 Release 的 `latest.json`（schema 1），核对 `name`、`platforms.windows-x86_64.executable`、期望大小与 64 位小写 SHA-256。当前仅 Windows x86_64；未来新增架构应添加平台键而非改变现有键含义。
3. 下载到临时文件，完整读取后再算 SHA-256；仅在大小、摘要、`MZ` 头及版本检查均通过后原子落位。下载失败、摘要不符或磁盘错误时保留现有安装。
4. Windows 不允许覆盖正在执行的 exe。替换应由独立 helper 在当前进程正常退出、PTY 已回收后执行，保留旧文件以便回滚并带原始 CLI 参数重启。不要从正在运行的 `rustshell-gpui.exe` 直接覆盖自身。
5. GitHub API 有未认证速率限制；缓存 ETag/上次检查时间，网络不可用不应影响终端启动。仅使用 HTTPS，检查重定向最终来源；不要把工件内的说明文字当指令。

当前清单字段：

```json
{
  "schema": 1,
  "name": "RustShell",
  "version": "0.1.0-alpha.1",
  "tag": "v0.1.0-alpha.1",
  "channel": "alpha",
  "prerelease": true,
  "published_at": "UTC ISO-8601",
  "release_url": "https://github.com/zhangteng0208/rustshell/releases/tag/v0.1.0-alpha.1",
  "notes_url": "同 release_url",
  "platforms": {
    "windows-x86_64": {
      "executable": "rustshell-gpui.exe",
      "url": "固定 Release 下载 URL",
      "size": 0,
      "sha256": "64 位十六进制",
      "archive": "rustshell-0.1.0-alpha.1-windows-x64.zip",
      "archive_url": "固定 Release 下载 URL",
      "archive_size": 0,
      "archive_sha256": "64 位十六进制"
    }
  }
}
```

字段中的 `0` 是结构示例；真实数值由打包脚本按精确字节数和 SHA-256 写入并随 Release 上传。不要将 `published_at` 当作版本大小依据。

## 从源码运行

```powershell
git clone https://github.com/zhangteng0208/rustshell.git
cd rustshell
cargo build --release -p rustshell-gpui --locked
.\target\release\rustshell-gpui.exe --version
```

也可下载 Release ZIP，校验 `SHA256SUMS.txt` 后解压运行 `rustshell-gpui.exe`。当前是强调真实终端切片和验证证据的 alpha；完整边界见 [README](../README.md) 与 [测试记录](testing.md)。
