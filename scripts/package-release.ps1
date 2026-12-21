param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,
    [string]$Version = '',
    [string]$Executable = '',
    [string]$OutputDirectory = '',
    [string]$Repository = 'zhangteng0208/rustshell'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$projectRoot = Split-Path -Parent $PSScriptRoot
if (-not $Version) { $Version = $Tag.TrimStart('v') }
if ($Tag -notmatch '^v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$' -or $Version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') {
    throw "Tag and version must be SemVer, for example v0.1.0-alpha.1."
}
if ($Tag -ne "v$Version") { throw "Tag '$Tag' does not match version '$Version'." }
if (-not $Executable) { $Executable = Join-Path $projectRoot 'target\release\rustshell-gpui.exe' }
if (-not [IO.Path]::IsPathRooted($Executable)) { $Executable = Join-Path $projectRoot $Executable }
if (-not (Test-Path -LiteralPath $Executable -PathType Leaf)) { throw "Executable not found: $Executable" }
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $projectRoot 'dist' }
if (-not [IO.Path]::IsPathRooted($OutputDirectory)) { $OutputDirectory = Join-Path $projectRoot $OutputDirectory }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)

$cargo = Get-Content -LiteralPath (Join-Path $projectRoot 'Cargo.toml') -Raw -Encoding utf8
$versionMatch = [regex]::Match($cargo, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success -or $versionMatch.Groups[1].Value -ne $Version) {
    throw "Workspace Cargo.toml version does not match requested version '$Version'."
}
$reported = (& $Executable --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0 -or $reported -ne "RustShell GPUI $Version") {
    throw "Executable version check failed: expected 'RustShell GPUI $Version', got '$reported'."
}

$rawName = 'rustshell-gpui.exe'
$zipName = "rustshell-$Version-windows-x64.zip"
$checksumName = 'SHA256SUMS.txt'
$manifestName = 'latest.json'
$prerelease = $Version.Contains('-')
$channel = if ($prerelease) { ($Version -split '-', 2)[1] -replace '\..*$', '' } else { 'stable' }
$releaseBase = "https://github.com/$Repository/releases/download/$Tag"
$releaseUrl = "https://github.com/$Repository/releases/tag/$Tag"
$versionUrl = "https://github.com/$Repository/releases/download/$Tag/version.json"
$publishedAt = [DateTimeOffset]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
$expectedFiles = @($rawName, $zipName, $checksumName, $manifestName, 'version.json')

New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
foreach ($name in $expectedFiles) {
    $old = Join-Path $OutputDirectory $name
    if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Force }
}
$rawPath = Join-Path $OutputDirectory $rawName
Copy-Item -LiteralPath $Executable -Destination $rawPath
$rawBytes = [IO.File]::ReadAllBytes($rawPath)
$rawHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($rawBytes)).ToLowerInvariant()

$stage = Join-Path ([IO.Path]::GetTempPath()) ("rustshell-package-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
    Copy-Item -LiteralPath $rawPath -Destination (Join-Path $stage $rawName)
    Copy-Item -LiteralPath (Join-Path $projectRoot 'README.md') -Destination (Join-Path $stage 'README.md')
    Copy-Item -LiteralPath (Join-Path $projectRoot 'LICENSE-MIT') -Destination (Join-Path $stage 'LICENSE-MIT')
    Copy-Item -LiteralPath (Join-Path $projectRoot 'LICENSE-APACHE') -Destination (Join-Path $stage 'LICENSE-APACHE')
    $zipPath = Join-Path $OutputDirectory $zipName
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
}
$zipBytes = [IO.File]::ReadAllBytes($zipPath)
$zipHash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($zipBytes)).ToLowerInvariant()
[IO.File]::WriteAllText(
    (Join-Path $OutputDirectory $checksumName),
    "$rawHash  $rawName`n$zipHash  $zipName`n",
    $utf8
)

$manifest = [ordered]@{
    schema = 1
    name = 'RustShell'
    version = $Version
    tag = $Tag
    channel = $channel
    prerelease = $prerelease
    published_at = $publishedAt
    release_url = $releaseUrl
    notes_url = $releaseUrl
    platforms = [ordered]@{
        'windows-x86_64' = [ordered]@{
            executable = $rawName
            url = "$releaseBase/$rawName"
            size = $rawBytes.Length
            sha256 = $rawHash
            archive = $zipName
            archive_url = "$releaseBase/$zipName"
            archive_size = $zipBytes.Length
            archive_sha256 = $zipHash
        }
    }
}
$manifestText = ($manifest | ConvertTo-Json -Depth 8) + "`n"
[IO.File]::WriteAllText((Join-Path $OutputDirectory $manifestName), $manifestText, $utf8)
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'version.json'), $manifestText, $utf8)
Get-ChildItem -LiteralPath $OutputDirectory -File | Where-Object { $_.Name -in $expectedFiles } | Sort-Object Name | ForEach-Object {
    [pscustomobject]@{ Name = $_.Name; Bytes = $_.Length; SHA256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() }
} | Format-Table -AutoSize
