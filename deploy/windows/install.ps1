<#
.SYNOPSIS
  Cài, gỡ hoặc quay lại bản cũ của edge-service chạy như Windows Service (qua NSSM).

.DESCRIPTION
  Bố cục cố định (dịch vụ, dev-console và script này cùng nhìn vào đây):
    File chạy : C:\Program Files\FuelStation\edge-service.exe   (bản trước giữ lại là edge-service.exe.prev)
    Cấu hình  : C:\ProgramData\FuelStation\edge.conf            (chỉ Administrators và SYSTEM đọc được)
    Dữ liệu   : C:\ProgramData\FuelStation\data                 (edge.db, edge.pid, stop.flag, sync.flag, service.log)
  Cập nhật phần mềm chỉ thay file chạy, KHÔNG đụng cấu hình và dữ liệu.
  Script này chỉ lo dịch vụ. Ứng dụng xem và hỗ trợ (dev-console) cài riêng bằng install-console.ps1, ở thư mục khác.

  Cần: chạy PowerShell bằng quyền Administrator và cài sẵn NSSM (https://nssm.cc) trong PATH, hoặc truyền -NssmPath.

.EXAMPLE
  # Cài lần đầu (token đọc từ biến môi trường hoặc hỏi, không để lại trong lịch sử lệnh)
  .\install.ps1 -ExePath .\edge-service.exe -ServerUrl https://server.example.com -StationId TRAM-01

.EXAMPLE
  # Cập nhật file chạy (giữ nguyên cấu hình, dữ liệu)
  .\install.ps1 -ExePath .\edge-service.exe

.EXAMPLE
  .\install.ps1 -Action rollback

.EXAMPLE
  # Đặt hoặc đổi khóa API (khóa lấy từ trang Trạng thái trạm trên admin; hiện hộp nhập, không hiện ra màn hình)
  .\install.ps1 -Action set-token

.EXAMPLE
  # Cài lần đầu bằng cách bấm đúp hoặc chạy không tham số: hiện cửa sổ hỏi địa chỉ server, mã trạm, khóa API và
  # có cài Fuel Station Console (dev-console) hay không (mặc định: có)
  .\install.ps1

.EXAMPLE
  # Cài không hỏi gì, không cài dev-console
  .\install.ps1 -ServerUrl https://server.example.com -StationId TRAM-01 -Console no -NoPrompt
#>
[CmdletBinding()]
param(
    [ValidateSet('install', 'uninstall', 'rollback', 'set-token')]
    [string]$Action = 'install',
    # File edge-service.exe mới (mặc định: cạnh script, hoặc target\release của dự án)
    [string]$ExePath,
    [string]$ServerUrl,
    [string]$StationId,
    # Khóa API của trạm. Không truyền thì lấy từ biến môi trường EDGE_TOKEN, không có thì hỏi.
    [string]$Token,
    [string]$NssmPath = 'nssm',
    # Khi gỡ: xóa luôn cấu hình và dữ liệu (mặc định giữ lại)
    [switch]$PurgeData,
    # Ghi đè edge.conf đã có
    [switch]$ForceConf,
    # Có cài kèm Fuel Station Console (dev-console) hay không: ask (hiện hộp hỏi, mặc định chọn có), yes, no
    [ValidateSet('ask', 'yes', 'no')]
    [string]$Console = 'ask',
    # File dev-console.exe (mặc định: cạnh script). Cài bằng install-console.ps1, vào thư mục riêng của nó.
    [string]$ConsoleExePath,
    # Không hiện cửa sổ hỏi: thiếu thông tin bắt buộc thì báo lỗi, chưa chọn dev-console thì coi là có
    [switch]$NoPrompt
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
    $candidates = @($ExePath, (Join-Path $PSScriptRoot 'edge-service.exe'), (Join-Path $PSScriptRoot '..\..\edge-service.exe'), (Join-Path $PSScriptRoot '..\..\target\release\edge-service.exe')) | Where-Object { $_ }
    foreach ($c in $candidates) { if (Test-Path $c) { return (Resolve-Path $c).Path } }
    throw 'Khong tim thay edge-service.exe moi. Truyen -ExePath <duong dan>.'
}

# ---------- Hộp nhập: hiện cửa sổ khi chạy trên máy có giao diện, không thì hỏi trong cửa sổ lệnh ----------
function Test-CanShowGui {
    if ($NoPrompt) { return $false }
    try {
        if (-not [Environment]::UserInteractive) { return $false }
        Add-Type -AssemblyName System.Windows.Forms
        Add-Type -AssemblyName System.Drawing
        return $true
    } catch { return $false }
}

function Read-PlainFromSecure($secure) {
    [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
}

# Cửa sổ cài đặt: các ô còn thiếu của edge.conf (chỉ cài lần đầu) và lựa chọn cài dev-console (mặc định có). Bấm Hủy trả về $null.
function Show-SetupDialog([bool]$AskConf, [bool]$AskConsole, [string]$Server, [string]$Station) {
    $form = New-Object Windows.Forms.Form
    $form.Text = 'Cài đặt Fuel Station Edge'
    $form.StartPosition = 'CenterScreen'
    $form.FormBorderStyle = 'FixedDialog'
    $form.MaximizeBox = $false
    $form.MinimizeBox = $false
    $form.TopMost = $true
    $form.Font = New-Object Drawing.Font('Segoe UI', 10)
    $width = 460
    $y = 16
    $boxes = @{}
    if ($AskConf) {
        $intro = New-Object Windows.Forms.Label
        $intro.Text = 'Nhập thông tin của trạm. Khóa API do trang admin cấp (Trạng thái trạm & Đồng bộ).'
        $intro.SetBounds(16, $y, $width - 32, 40)
        $form.Controls.Add($intro)
        $y += 48
        foreach ($field in @(@('server', 'Địa chỉ server (ví dụ https://server.example.com)', $Server, $false), @('station', 'Mã trạm (station_id)', $Station, $false), @('token', 'Khóa API của trạm', '', $true))) {
            $label = New-Object Windows.Forms.Label
            $label.Text = $field[1]
            $label.SetBounds(16, $y, $width - 32, 22)
            $form.Controls.Add($label)
            $y += 24
            $box = New-Object Windows.Forms.TextBox
            $box.Text = $field[2]
            $box.UseSystemPasswordChar = $field[3]
            $box.SetBounds(16, $y, $width - 32, 28)
            $form.Controls.Add($box)
            $boxes[$field[0]] = $box
            $y += 40
        }
    }
    $check = $null
    if ($AskConsole) {
        $check = New-Object Windows.Forms.CheckBox
        $check.Text = 'Cài kèm Fuel Station Console (ứng dụng xem và hỗ trợ tại trạm)'
        $check.Checked = $true
        $check.SetBounds(16, $y, $width - 32, 28)
        $form.Controls.Add($check)
        $y += 40
    }
    $ok = New-Object Windows.Forms.Button
    $ok.Text = 'Cài đặt'
    $ok.SetBounds($width - 220, $y, 96, 32)
    $ok.DialogResult = [Windows.Forms.DialogResult]::None
    $cancel = New-Object Windows.Forms.Button
    $cancel.Text = 'Hủy'
    $cancel.SetBounds($width - 116, $y, 96, 32)
    $cancel.DialogResult = [Windows.Forms.DialogResult]::Cancel
    $form.Controls.Add($ok)
    $form.Controls.Add($cancel)
    $form.AcceptButton = $ok
    $form.CancelButton = $cancel
    $form.ClientSize = New-Object Drawing.Size($width, ($y + 52))
    $ok.Add_Click({
        if ($AskConf -and (-not $boxes['server'].Text.Trim() -or -not $boxes['station'].Text.Trim() -or -not $boxes['token'].Text.Trim())) {
            [void][Windows.Forms.MessageBox]::Show('Hãy nhập đủ địa chỉ server, mã trạm và khóa API.', 'Còn thiếu thông tin')
            return
        }
        $form.DialogResult = [Windows.Forms.DialogResult]::OK
        $form.Close()
    }.GetNewClosure())
    if ($AskConf) { $form.ActiveControl = $boxes['token'] }
    $result = $form.ShowDialog()
    if ($result -ne [Windows.Forms.DialogResult]::OK) { return $null }
    $answer = @{ WithConsole = $true }
    if ($AskConf) {
        $answer.ServerUrl = $boxes['server'].Text.Trim()
        $answer.StationId = $boxes['station'].Text.Trim()
        $answer.Token = ($boxes['token'].Text -replace '\s', '')
    }
    if ($check) { $answer.WithConsole = $check.Checked }
    return $answer
}

# Hộp nhập riêng một khóa API (cho set-token). Không có giao diện thì hỏi trong cửa sổ lệnh, không hiện ký tự.
function Read-TokenPrompt {
    if (Test-CanShowGui) {
        $form = New-Object Windows.Forms.Form
        $form.Text = 'Đặt khóa API'
        $form.StartPosition = 'CenterScreen'
        $form.FormBorderStyle = 'FixedDialog'
        $form.MaximizeBox = $false
        $form.MinimizeBox = $false
        $form.TopMost = $true
        $form.Font = New-Object Drawing.Font('Segoe UI', 10)
        $form.ClientSize = New-Object Drawing.Size(460, 140)
        $label = New-Object Windows.Forms.Label
        $label.Text = 'Dán khóa API mới của trạm (lấy từ trang Trạng thái trạm trên admin):'
        $label.SetBounds(16, 14, 428, 40)
        $box = New-Object Windows.Forms.TextBox
        $box.UseSystemPasswordChar = $true
        $box.SetBounds(16, 58, 428, 28)
        $ok = New-Object Windows.Forms.Button
        $ok.Text = 'Đặt khóa'
        $ok.SetBounds(244, 98, 96, 32)
        $ok.DialogResult = [Windows.Forms.DialogResult]::OK
        $cancel = New-Object Windows.Forms.Button
        $cancel.Text = 'Hủy'
        $cancel.SetBounds(348, 98, 96, 32)
        $cancel.DialogResult = [Windows.Forms.DialogResult]::Cancel
        $form.Controls.AddRange(@($label, $box, $ok, $cancel))
        $form.AcceptButton = $ok
        $form.CancelButton = $cancel
        $form.ActiveControl = $box
        if ($form.ShowDialog() -ne [Windows.Forms.DialogResult]::OK) { return '' }
        return ($box.Text -replace '\s', '')
    }
    return (Read-PlainFromSecure (Read-Host 'Khoa API moi cua tram' -AsSecureString))
}

# Cài kèm Fuel Station Console bằng install-console.ps1 (thư mục riêng, không đụng dịch vụ). Lỗi ở đây không làm hỏng việc cài dịch vụ.
function Install-ConsoleIfWanted([bool]$Wanted) {
    if (-not $Wanted) { Write-Host 'Bo qua Fuel Station Console (cai sau bang install-console.ps1).'; return }
    $installer = Join-Path $PSScriptRoot 'install-console.ps1'
    $consoleExe = @($ConsoleExePath, (Join-Path $PSScriptRoot 'dev-console.exe'), (Join-Path $PSScriptRoot '..\..\dev-console.exe')) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not (Test-Path $installer) -or -not $consoleExe) {
        Write-Warning 'Khong tim thay dev-console.exe hoac install-console.ps1 canh script: bo qua Fuel Station Console. Cai sau bang install-console.ps1 -ExePath <duong dan>.'
        return
    }
    try { & $installer -ExePath $consoleExe -CloseRunning } catch { Write-Warning "Khong cai duoc Fuel Station Console: $($_.Exception.Message)" }
}

function Write-Conf {
    if ((Test-Path $ConfFile) -and -not $ForceConf) {
        Write-Host "Giu nguyen $ConfFile (dung -ForceConf neu muon ghi de)."
        return
    }
    if (-not $ServerUrl -or -not $StationId) { throw 'Cai lan dau can -ServerUrl va -StationId.' }
    if (-not $Token) { $Token = $env:EDGE_TOKEN }
    if (-not $Token) { $Token = Read-TokenPrompt }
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

    # Hỏi mọi thứ còn thiếu TRƯỚC khi đụng vào máy (hủy là không thay đổi gì): thông tin trạm khi cài lần đầu, và có cài
    # Fuel Station Console hay không (mặc định có).
    if (-not $Token) { $script:Token = $env:EDGE_TOKEN }
    $needConf = (-not (Test-Path $ConfFile)) -or $ForceConf
    $missingConf = $needConf -and (-not $ServerUrl -or -not $StationId -or -not $Token)
    $askConsole = ($Console -eq 'ask') -and -not $NoPrompt
    $wantConsole = ($Console -ne 'no')
    if (($missingConf -or $askConsole) -and (Test-CanShowGui)) {
        $answer = Show-SetupDialog $missingConf $askConsole $ServerUrl $StationId
        if ($null -eq $answer) { Write-Host 'Da huy, khong thay doi gi.'; return }
        if ($missingConf) { $script:ServerUrl = $answer.ServerUrl; $script:StationId = $answer.StationId; $script:Token = $answer.Token }
        if ($askConsole) { $wantConsole = $answer.WithConsole }
    } elseif ($missingConf -and -not $NoPrompt) {
        # Khong co giao dien (SSH, Server Core): hoi trong cua so lenh
        if (-not $ServerUrl) { $script:ServerUrl = Read-Host 'Dia chi server (vi du https://server.example.com)' }
        if (-not $StationId) { $script:StationId = Read-Host 'Ma tram (station_id)' }
        if (-not $Token) { $script:Token = Read-TokenPrompt }
        if ($askConsole) { $reply = Read-Host 'Cai kem Fuel Station Console? [Y/n]'; $wantConsole = -not ($reply -match '^(n|no)$') }
    } elseif ($askConsole) {
        $reply = Read-Host 'Cai kem Fuel Station Console? [Y/n]'
        $wantConsole = -not ($reply -match '^(n|no)$')
    }
    if ($missingConf -and (-not $ServerUrl -or -not $StationId -or -not $Token)) {
        throw 'Cai lan dau can dia chi server, ma tram va khoa API (truyen -ServerUrl -StationId va EDGE_TOKEN, hoac de script hien hop nhap).'
    }

    New-Item -ItemType Directory -Force -Path $BinDir, $ConfDir, $DataDir | Out-Null
    Stop-EdgeService
    if (Test-Path $Exe) { Copy-Item $Exe $ExePrev -Force; Write-Host "Giu ban cu lam $ExePrev" }
    Copy-Item $new $Exe -Force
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
    Install-ConsoleIfWanted $wantConsole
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

function Set-EdgeToken {
    Assert-Admin
    if (-not (Test-Path $ConfFile)) { throw "Chua co $ConfFile. Hay cai truoc bang -Action install." }
    if (-not $Token) { $Token = $env:EDGE_TOKEN }
    if (-not $Token) { $Token = Read-TokenPrompt }
    $Token = ($Token -replace '\s', '')
    if (-not $Token) { throw 'Thieu khoa.' }
    if (-not $Token.StartsWith('edge_')) { Write-Warning 'Khoa do admin cap co dang edge_..., hay kiem tra lai da dan dung.' }
    # Chi thay dung dong token (hoac them vao cuoi neu chua co), giu nguyen cac dong khac
    $lines = [IO.File]::ReadAllLines($ConfFile)
    $out = New-Object Collections.Generic.List[string]
    $done = $false
    foreach ($line in $lines) {
        if ($line -match '^\s*token\s*=') {
            if (-not $done) { $out.Add("token = $Token"); $done = $true }
        } else { $out.Add($line) }
    }
    if (-not $done) { $out.Add("token = $Token") }
    # Ghi de noi dung tai cho de giu nguyen quyen (chi Administrators va SYSTEM)
    [IO.File]::WriteAllLines($ConfFile, $out, (New-Object Text.UTF8Encoding($false)))
    Write-Host "Da cap nhat token trong $ConfFile."
    if (Test-ServiceInstalled) {
        Stop-EdgeService
        Start-EdgeService
        Write-Host 'Da khoi dong lai dich vu. Xem trang Trang thai tram tren admin: tram bao Online la xong.'
    } else {
        Write-Host 'Chua co dich vu FuelStationEdge; hay khoi dong edge-service de dung khoa moi.'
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
    'set-token' { Set-EdgeToken }
}
