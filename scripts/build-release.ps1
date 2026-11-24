<#
.SYNOPSIS
  Build edge-service (Rust) va dev-console (Tauri) ban release, gom thanh goi cai dat san sang chep len mini server.

.DESCRIPTION
  Ket qua nam o dist\fuel-station-package\ (va file .zip canh do), dung dung bo cuc ma huong dan trien khai mo ta:
    edge-service.exe
    dev-console.exe
    deploy\windows\install.ps1, install-console.ps1
    deploy\edge.conf.example
    docs\huong-dan-trien-khai.html
  Chep ca thu muc (hoac file zip) len mini server roi chay deploy\windows\install.ps1 (xem huong dan).
  Chi build cho Windows. Ban Linux phai build tren may Linux bang scripts/build-release.sh.

.EXAMPLE
  .\scripts\build-release.ps1

.EXAMPLE
  .\scripts\build-release.ps1 -SkipConsole     # chi build dich vu
#>
[CmdletBinding()]
param(
    # Khong build dev-console (Tauri)
    [switch]$SkipConsole
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$Pkg = Join-Path $Root 'dist\fuel-station-package'

function Invoke-Step([string]$Title, [scriptblock]$Body) {
    Write-Host "==> $Title" -ForegroundColor Cyan
    & $Body
    if ($LASTEXITCODE -ne 0) { throw "Buoc '$Title' loi (ma $LASTEXITCODE)" }
}

Invoke-Step 'Build edge-service (Rust, release)' {
    Push-Location $Root
    try { cargo build --release -p edge-service } finally { Pop-Location }
}

if (-not $SkipConsole) {
    $console = Join-Path $Root 'tools\dev-console'
    Invoke-Step 'Cai thu vien giao dien dev-console (npm install)' {
        Push-Location $console
        try { npm install --no-audit --no-fund } finally { Pop-Location }
    }
    Invoke-Step 'Build dev-console (Tauri, release)' {
        Push-Location $console
        try { npx tauri build } finally { Pop-Location }
    }
}

Write-Host '==> Gom goi cai dat' -ForegroundColor Cyan
if (Test-Path $Pkg) { Remove-Item $Pkg -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Pkg, "$Pkg\deploy\windows", "$Pkg\docs" | Out-Null
Copy-Item (Join-Path $Root 'target\release\edge-service.exe') $Pkg
if (-not $SkipConsole) {
    Copy-Item (Join-Path $Root 'tools\dev-console\src-tauri\target\release\dev-console.exe') $Pkg
}
Copy-Item (Join-Path $Root 'deploy\windows\*.ps1') "$Pkg\deploy\windows"
Copy-Item (Join-Path $Root 'deploy\edge.conf.example') "$Pkg\deploy"
Copy-Item (Join-Path $Root 'deploy\README.md') "$Pkg\deploy"
Copy-Item (Join-Path $Root 'docs\huong-dan-trien-khai.html') "$Pkg\docs"

$zip = Join-Path $Root 'dist\fuel-station-package.zip'
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path "$Pkg\*" -DestinationPath $zip

Write-Host ''
Write-Host "Xong. Goi cai dat: $Pkg" -ForegroundColor Green
Write-Host "File zip: $zip"
Get-ChildItem $Pkg -Recurse -File | ForEach-Object { '  {0,10:N0} KB  {1}' -f ($_.Length / 1KB), $_.FullName.Substring($Pkg.Length + 1) }
