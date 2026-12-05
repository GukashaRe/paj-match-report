<#
.SYNOPSIS
    按语义化版本（SemVer）升级本项目的版本号。

.DESCRIPTION
    版本号的唯一来源是 Cargo.toml 的 [package] version。
    本脚本会：
      1. 校验新版本号是合法的 SemVer（MAJOR.MINOR.PATCH，可带 -pre / +build）
      2. 改 Cargo.toml 的 version
      3. 在 CHANGELOG.md 顶部插入新的版本小节
      4. 提示后续的 git commit / tag / push 命令

    注意：不会自动 commit、不会自动打 tag —— 让你先 review diff。

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/bump-version.ps1 -Version 0.4.0

.EXAMPLE
    # 也可以给 0.4.0-beta.1 这类预发布版本
    powershell -ExecutionPolicy Bypass -File scripts/bump-version.ps1 -Version 0.4.0-beta.1
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Version
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$cargoPath = Join-Path $root 'Cargo.toml'
$changelogPath = Join-Path $root 'CHANGELOG.md'

# ── 1) 校验 SemVer ──
$semver = '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$'
if ($Version -notmatch $semver) {
    throw "版本号 '$Version' 不是合法的 SemVer（应形如 1.2.3 / 1.2.3-rc.1）"
}

# ── 2) 读当前版本并检查是否真的变了 ──
$cargo = [System.IO.File]::ReadAllText($cargoPath)
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw "在 Cargo.toml 里找不到 version 字段"
}
$current = $Matches[1]
if ($current -eq $Version) {
    Write-Host "当前已经是 $Version，无需修改。" -ForegroundColor Yellow
    exit 0
}

# ── 3) 写回 Cargo.toml（只替换第一处 version，即 [package] 的）──
$updated = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1)
if ($updated -eq $cargo) {
    throw "替换 Cargo.toml 的 version 失败（正则未命中）"
}
[System.IO.File]::WriteAllText($cargoPath, $updated, [System.Text.UTF8Encoding]::new($false))
Write-Host "Cargo.toml: $current -> $Version" -ForegroundColor Green

# ── 4) 在 CHANGELOG 插入新小节 ──
$today = Get-Date -Format 'yyyy-MM-dd'
$entry = @"
## [$Version] - $today

### Added

-

### Changed

-

### Fixed

-


"@

if (Test-Path $changelogPath) {
    $cl = [System.IO.File]::ReadAllText($changelogPath)
    $marker = '## [Unreleased]'
    if ($cl.Contains($marker)) {
        $cl = $cl.Replace($marker, "$marker`n`n$($entry.TrimEnd())`n")
    }
    else {
        $cl = "$entry$cl"
    }
    [System.IO.File]::WriteAllText($changelogPath, $cl, [System.Text.UTF8Encoding]::new($false))
    Write-Host "CHANGELOG.md: 已插入 [$Version] 小节（记得填内容）" -ForegroundColor Green
}

# ── 5) 提示后续步骤 ──
Write-Host ""
Write-Host "下一步：" -ForegroundColor Cyan
Write-Host "  1) 补完 CHANGELOG.md 里的条目，然后 review：git diff"
Write-Host "  2) git add -A; git commit -m `"chore(release): v$Version`""
Write-Host "  3) git tag -a v$Version -m `"v$Version`""
Write-Host "  4) git push origin main --follow-tags"
Write-Host ""
Write-Host "推送 tag 后 GitHub Actions 会自动构建并发布 Release（tag 必须与 Cargo.toml 的版本一致）。" -ForegroundColor DarkGray
