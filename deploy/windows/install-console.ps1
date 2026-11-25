<#
.SYNOPSIS
  Cai, go hoac quay lai ban cu cua dev-console (ung dung xem va ho tro tai tram). TACH RIENG voi dich vu edge-service.

.DESCRIPTION
  Bo cuc (khac thu muc cua dich vu, nen cap nhat ben nay KHONG dung toi dich vu va nguoc lai):
    File chay : C:\Program Files\FuelStation Console\dev-console.exe   (ban truoc giu lai la dev-console.exe.prev)
    Loi tat   : Start Menu > "Fuel Station Console"
  Script nay khong dung, khong khoi dong lai, khong sua dich vu FuelStationEdge, edge.conf hay du lieu.
  Dev-console tu tim edge.conf o C:\ProgramData\FuelStation\edge.conf; chay bang quyen Administrator de doc duoc tep nay.

.EXAMPLE
  .\install-console.ps1 -ExePath .\dev-console.exe

.EXAMPLE
  .\install-console.ps1 -Action rollback
#>
[CmdletBinding()]
param(
    [ValidateSet('install', 'uninstall', 'rollback')]
    [string]$Action = 'install',
    # File dev-console.exe moi (mac dinh: canh script, hoac target\release cua du an)
    [string]$ExePath,
    # Dong dev-console dang mo de thay file (mac dinh: bao loi va yeu cau tu dong)
    [switch]$CloseRunning
)

$ErrorActionPreference = 'Stop'
$AppDir = Join-Path $env:ProgramFiles 'FuelStation Console'
$Exe = Join-Path $AppDir 'dev-console.exe'
$ExePrev = "$Exe.prev"
$Shortcut = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Fuel Station Console.lnk'

function Assert-Admin {
    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Hay chay PowerShell bang quyen Administrator.'
    }
}

function Assert-NotRunning {
    $running = Get-Process -Name 'dev-console' -ErrorAction SilentlyContinue
    if (-not $running) { return }
    if (-not $CloseRunning) { throw 'dev-console dang mo. Hay dong no truoc (hoac them -CloseRunning). Dich vu edge-service khong bi anh huong.' }
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 800
}

function Resolve-NewExe {
    $candidates = @($ExePath, (Join-Path $PSScriptRoot 'dev-console.exe'), (Join-Path $PSScriptRoot '..\..\dev-console.exe'), (Join-Path $PSScriptRoot '..\..\target\release\dev-console.exe'), (Join-Path $PSScriptRoot '..\..\tools\dev-console\src-tauri\target\release\dev-console.exe')) | Where-Object { $_ }
    foreach ($c in $candidates) { if (Test-Path $c) { return (Resolve-Path $c).Path } }
    throw 'Khong tim thay dev-console.exe moi. Truyen -ExePath <duong dan>.'
}

function Install-Console {
    Assert-Admin
    $new = Resolve-NewExe
    Assert-NotRunning
    New-Item -ItemType Directory -Force -Path $AppDir | Out-Null
    if (Test-Path $Exe) { Copy-Item $Exe $ExePrev -Force; Write-Host "Giu ban cu lam $ExePrev" }
    Copy-Item $new $Exe -Force
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = $Exe
    $link.WorkingDirectory = $AppDir
    $link.Description = 'Fuel Station Console (xem va ho tro tai tram)'
    $link.Save()
    Write-Host "Da cai dev-console vao $AppDir. Dich vu edge-service khong bi dung hay thay doi."
    Write-Host 'Mo bang quyen Administrator de doc duoc edge.conf (chua token).'
}

function Uninstall-Console {
    Assert-Admin
    Assert-NotRunning
    Remove-Item $Shortcut -Force -ErrorAction SilentlyContinue
    Remove-Item $AppDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host 'Da go dev-console. Dich vu, cau hinh va du lieu khong bi anh huong.'
}

function Undo-Console {
    Assert-Admin
    if (-not (Test-Path $ExePrev)) { throw "Khong co ban cu ($ExePrev) de quay lai." }
    Assert-NotRunning
    $swap = "$Exe.swap"
    Move-Item $Exe $swap -Force
    Move-Item $ExePrev $Exe -Force
    Move-Item $swap $ExePrev -Force
    Write-Host 'Da quay lai ban cu (ban vua go duoc giu lai lam .prev, chay lai lenh nay de di toi).'
}

switch ($Action) {
    'install' { Install-Console }
    'uninstall' { Uninstall-Console }
    'rollback' { Undo-Console }
}
