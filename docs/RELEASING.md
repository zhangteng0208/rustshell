# 发布与更新源

公开仓库：[zhangteng0208/rustshell](https://github.com/zhangteng0208/rustshell)。首个版本是预发布 `v0.1.0-alpha.1`，对应 workspace 版本 `0.1.0-alpha.1`。

## 当前状态

- GitHub Release 是公开、免登录的发行渠道，包含可直接运行的 `rustshell-gpui.exe`、便携 ZIP、校验和及机器可读更新清单。
- 当前可执行文件**尚未内置自动下载器/替换器**。它不会在后台自行升级；本次先固定版本、产物校验与更新源契约，避免后续实现被资产命名或元数据阻塞。
- 发布二进制未做 Authenticode 签名。ZIP 和 `SHA256SUMS.txt` 可检测下载损坏，但不能替代发布者签名。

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
