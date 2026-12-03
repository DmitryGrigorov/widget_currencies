# Сборка релиза: один exe без установщика, кладётся в .\release
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    $out = Join-Path $root "release"
    Remove-Item $out -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory $out | Out-Null
    Copy-Item target\release\quotes-widget.exe (Join-Path $out "WidgetCurrencies.exe")
    Compress-Archive -Path (Join-Path $out "WidgetCurrencies.exe") -DestinationPath (Join-Path $out "WidgetCurrencies-$version-x64.zip")
    Get-ChildItem $out | ForEach-Object { "  release\{0}  ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB) }
} finally { Pop-Location }
