<#
.SYNOPSIS
  Cài, gỡ hoặc quay lại bản cũ của edge-service chạy như Windows Service (qua NSSM).

.DESCRIPTION
  Bố cục cố định (dịch vụ, dev-console và script này cùng nhìn vào đây):
    File chạy : C:\Program Files\FuelStation\edge-service.exe   (bản trước giữ lại là edge-service.exe.prev)
    Cấu hình  : C:\ProgramData\FuelStation\edge.conf            (chỉ Administrators và SYSTEM đọc được)
    Dữ liệu   : C:\ProgramData\FuelStation\data                 (edge.db, edge.pid, stop.flag, sync.flag, service.log)
  Cập nhật phần mềm chỉ thay file chạy, KHÔNG đụng cấu hình và dữ liệu.

  Cần: chạy PowerShell bằng quyền Administrator và cài sẵn NSSM (https://nssm.cc) trong PATH, hoặc truyền -NssmPath.

.EXAMPLE
  # Cài lần đầu (token đọc từ biến môi trường hoặc hỏi, không để lại trong lịch sử lệnh)
  .\install.ps1 -ExePath .\edge-service.exe -ServerUrl https://server.example.com -StationId TRAM-01

.EXAMPLE
  # Cập nhật file chạy (giữ nguyên cấu hình, dữ liệu)
  .\install.ps1 -ExePath .\edge-service.exe

.EXAMPLE
  .\install.ps1 -Action rollback
#>
[CmdletBinding()]
param(
    [ValidateSet('install', 'uninstall', 'rollback')]
    [string]$Action = 'install',
    # File edge-service.exe mới (mặc định: cạnh script, hoặc target\release của dự án)
    [string]$ExePath,
    # File dev-console.exe (tùy chọn, chép cạnh edge-service để dùng khi cần xem, hỗ trợ từ xa)
    [string]$DevConsolePath,
    [string]$ServerUrl,
    [string]$StationId,
    # Khóa API của trạm. Không truyền thì lấy từ biến môi trường EDGE_TOKEN, không có thì hỏi.
    [string]$Token,
    [string]$NssmPath = 'nssm',
    # Khi gỡ: xóa luôn cấu hình và dữ liệu (mặc định giữ lại)
    [switch]$PurgeData,
    # Ghi đè edge.conf đã có
    [switch]$ForceConf
)

$ErrorActionPreference = 'Stop'
$ServiceName = 'FuelStationEdge'
$BinDir = Join-Path $env:ProgramFiles 'FuelStation'
$ConfDir = Join-Path $env:ProgramData 'FuelStation'
$DataDir = Join-Path $ConfDir 'data'
$ConfFile = Join-Path $ConfDir 'edge.conf'
$Exe = Join-Path $BinDir 'edge-service.exe'
$ExePrev = "$Exe.prev"

function Assert-Admin {
    $principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
        throw 'Hay chay PowerShell bang quyen Administrator.'
    }
}

function Assert-Nssm {
    if (-not (Get-Command $NssmPath -ErrorAction SilentlyContinue)) {
        throw "Khong tim thay NSSM ('$NssmPath'). Tai tai https://nssm.cc roi them vao PATH hoac truyen -NssmPath."
    }
}

function Test-ServiceInstalled {
    [bool](Get-Service -Name $ServiceName -ErrorAction SilentlyContinue)
}

function Stop-EdgeService {
    if (Test-ServiceInstalled) {
        $svc = Get-Service -Name $ServiceName
        if ($svc.Status -ne 'Stopped') {
            Write-Host 'Dang dung dich vu (cho khoa van cac tru)...'
            Stop-Service -Name $ServiceName -Force
            $svc.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(40))
        }
    }
}

function Start-EdgeService {
    Start-Service -Name $ServiceName
    $pidFile = Join-Path $DataDir 'edge.pid'
    for ($i = 0; $i -lt 30; $i++) {
        if (Test-Path $pidFile) { Write-Host "Dich vu da chay (PID $((Get-Content $pidFile).Trim()))."; return }
        Start-Sleep -Milliseconds 500
    }
    Write-Warning "Da gui lenh bat nhung chua thay edge.pid, hay xem $DataDir\service.log"
}

function Resolve-NewExe {
    $candidates = @($ExePath, (Join-Path $PSScriptRoot 'edge-service.exe'), (Join-Path $PSScriptRoot '..\..\target\release\edge-service.exe')) | Where-Object { $_ }
    foreach ($c in $candidates) { if (Test-Path $c) { return (Resolve-Path $c).Path } }
    throw 'Khong tim thay edge-service.exe moi. Truyen -ExePath <duong dan>.'
}

function Write-Conf {
    if ((Test-Path $ConfFile) -and -not $ForceConf) {
        Write-Host "Giu nguyen $ConfFile (dung -ForceConf neu muon ghi de)."
        return
    }
    if (-not $ServerUrl -or -not $StationId) { throw 'Cai lan dau can -ServerUrl va -StationId.' }
    if (-not $Token) { $Token = $env:EDGE_TOKEN }
    if (-not $Token) {
        $secure = Read-Host 'Khoa API cua tram (token)' -AsSecureString
        $Token = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
    }
    if (-not $Token) { throw 'Thieu token.' }
    $text = @"
# edge.conf (tao boi deploy\windows\install.ps1). Khong dua tep nay vao git.
server_url = $ServerUrl
station_id = $StationId
token = $Token
data_dir = $DataDir
cloud = http
utc_offset_min = 420
"@
    New-Item -ItemType Directory -Force -Path $ConfDir | Out-Null
    [IO.File]::WriteAllText($ConfFile, $text, (New-Object Text.UTF8Encoding($false)))
    # Chi Administrators va SYSTEM doc/ghi (tep co token)
    & icacls $ConfFile /inheritance:r /grant:r '*S-1-5-32-544:(F)' '*S-1-5-18:(F)' | Out-Null
    Write-Host "Da tao $ConfFile (quyen han che)."
}

function Install-Edge {
    Assert-Admin; Assert-Nssm
    $new = Resolve-NewExe
    New-Item -ItemType Directory -Force -Path $BinDir, $ConfDir, $DataDir | Out-Null
    Stop-EdgeService
    if (Test-Path $Exe) { Copy-Item $Exe $ExePrev -Force; Write-Host "Giu ban cu lam $ExePrev" }
    Copy-Item $new $Exe -Force
    if ($DevConsolePath) { Copy-Item $DevConsolePath (Join-Path $BinDir 'dev-console.exe') -Force }
    Write-Conf

    if (-not (Test-ServiceInstalled)) {
        & $NssmPath install $ServiceName $Exe $ConfFile | Out-Null
    } else {
        & $NssmPath set $ServiceName Application $Exe | Out-Null
        & $NssmPath set $ServiceName AppParameters "`"$ConfFile`"" | Out-Null
    }
    & $NssmPath set $ServiceName DisplayName 'Fuel Station Edge' | Out-Null
    & $NssmPath set $ServiceName Description 'Dieu khien tru bom, may cham cong va dong bo voi server' | Out-Null
    & $NssmPath set $ServiceName Start SERVICE_AUTO_START | Out-Null
    & $NssmPath set $ServiceName AppDirectory $DataDir | Out-Null
    & $NssmPath set $ServiceName AppEnvironmentExtra 'EDGE_LOG=info' | Out-Null
    # Nhat ky vao <data_dir>\service.log (dev-console doc tep nay), tu xoay vong khi qua 10 MB
    & $NssmPath set $ServiceName AppStdout (Join-Path $DataDir 'service.log') | Out-Null
    & $NssmPath set $ServiceName AppStderr (Join-Path $DataDir 'service.log') | Out-Null
    & $NssmPath set $ServiceName AppRotateFiles 1 | Out-Null
    & $NssmPath set $ServiceName AppRotateOnline 1 | Out-Null
    & $NssmPath set $ServiceName AppRotateBytes 10485760 | Out-Null
    # Loi (thoat khac 0) thi tu chay lai sau 5 giay. Thoat 0 (dung em bang stop.flag) thi dung han, khong chay lai.
    & $NssmPath set $ServiceName AppExit Default Restart | Out-Null
    & $NssmPath set $ServiceName AppExit 0 Exit | Out-Null
    & $NssmPath set $ServiceName AppRestartDelay 5000 | Out-Null
    # Dung bang Ctrl+C de dich vu khoa van cac tru truoc khi thoat; cho toi da 30 giay
    & $NssmPath set $ServiceName AppStopMethodConsole 30000 | Out-Null
    & $NssmPath set $ServiceName AppStopMethodWindow 0 | Out-Null
    & $NssmPath set $ServiceName AppStopMethodThreads 0 | Out-Null

    Start-EdgeService
    Write-Host "Xong. Cau hinh: $ConfFile | Du lieu: $DataDir | Quay lai ban cu: .\install.ps1 -Action rollback"
}

function Uninstall-Edge {
    Assert-Admin; Assert-Nssm
    Stop-EdgeService
    if (Test-ServiceInstalled) { & $NssmPath remove $ServiceName confirm | Out-Null }
    if (Test-Path $Exe) { Remove-Item $Exe, $ExePrev -Force -ErrorAction SilentlyContinue }
    if ($PurgeData) {
        Remove-Item $ConfDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Host 'Da go dich vu va XOA cau hinh, du lieu.'
    } else {
        Write-Host "Da go dich vu. Giu lai cau hinh va du lieu o $ConfDir (them -PurgeData neu muon xoa)."
    }
}

function Undo-Edge {
    Assert-Admin
    if (-not (Test-Path $ExePrev)) { throw "Khong co ban cu ($ExePrev) de quay lai." }
    Stop-EdgeService
    $swap = "$Exe.swap"
    Move-Item $Exe $swap -Force
    Move-Item $ExePrev $Exe -Force
    Move-Item $swap $ExePrev -Force
    Start-EdgeService
    Write-Host 'Da quay lai ban cu (ban vua go duoc giu lai lam .prev, chay lai lenh nay de di toi).'
}

switch ($Action) {
    'install' { Install-Edge }
    'uninstall' { Uninstall-Edge }
    'rollback' { Undo-Edge }
}
