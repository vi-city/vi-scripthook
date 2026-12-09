# Repository quality gate: formatting, clippy with warnings denied, the front end's types, and the 600-line file
# limit (AGENTS.md).
# Run from anywhere: `powershell -File tools/check.ps1`.
# It runs no tests; run the affected ones by name (AGENTS.md, rule 12).

$ErrorActionPreference = "Stop"

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$maxLines = 599
$failed = $false
$formatToolchain = if ($env:VI_RUSTFMT_TOOLCHAIN) { $env:VI_RUSTFMT_TOOLCHAIN } else { "nightly" }

Push-Location $repositoryRoot
try {
    # rustfmt.toml uses nightly-only options; the pinned stable toolchain would ignore them.
    Write-Output "== rustfmt ($formatToolchain)"
    cargo "+$formatToolchain" fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { $failed = $true }

    Write-Output "== clippy"
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    if ($LASTEXITCODE -ne 0) { $failed = $true }

    # The desktop app's front end. Its packages are not installed by this script.
    Write-Output "== front end (tsc)"
    $frontEnd = Join-Path $repositoryRoot "crates/vi-desktop/ui"
    if (Test-Path (Join-Path $frontEnd "node_modules")) {
        pnpm --dir $frontEnd check
        if ($LASTEXITCODE -ne 0) { $failed = $true }
    }
    else {
        Write-Output "not checked: run 'pnpm install' in crates/vi-desktop/ui first"
    }

    Write-Output "== file size (max $maxLines lines)"
    # Written by `cargo xtask natives`, a file per first letter of the commands' names (AGENTS.md, rule 2).
    $generated = 'crates[\\/]vi-natives[\\/]src[\\/]generated[\\/]'
    $oversized = @("crates", "xtask") | ForEach-Object {
        Get-ChildItem -Path (Join-Path $repositoryRoot $_) -Recurse -Filter *.rs -File
    } |
        Where-Object { $_.FullName -notmatch '[\\/]target[\\/]' -and $_.FullName -notmatch $generated } |
        ForEach-Object {
            $lines = [System.IO.File]::ReadAllLines($_.FullName).Length
            if ($lines -gt $maxLines) {
                [PSCustomObject]@{ Lines = $lines; File = $_.FullName.Substring($repositoryRoot.Length + 1) }
            }
        }
    if ($oversized) {
        $oversized | Sort-Object Lines -Descending | Format-Table -AutoSize | Out-String | Write-Output
        $failed = $true
    }
}
finally {
    Pop-Location
}

if ($failed) {
    Write-Output "check: FAILED"
    exit 1
}
Write-Output "check: ok"
