# Kiểm tra trước khi commit: ranh giới crate, định dạng, clippy (cảnh báo = lỗi), test.
# Chạy từ bất kỳ đâu:  .\scripts\check.ps1
#
# Chỉ kiểm các crate dự án (default-members). lessons và sandbox là chỗ học, không bị kiểm.
$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Join-Path $PSScriptRoot "..")

function Step($name, [scriptblock]$cmd) {
    Write-Host "==> $name" -ForegroundColor Cyan
    & $cmd
    if ($LASTEXITCODE -ne 0) {
        Write-Host "THẤT BẠI: $name" -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

# Tên các crate dự án, lấy từ default-members. (`cargo fmt` không có cờ này, và nếu để trần nó sẽ đụng cả lessons, sandbox.)
$meta = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
$defaults = @($meta.workspace_default_members)
$pkgArgs = @()
foreach ($p in $meta.packages) { if ($defaults -contains $p.id) { $pkgArgs += @('-p', $p.name) } }

Step "kiểm tra ranh giới crate"  { & "$PSScriptRoot\check-deps.ps1" }
Step "cargo fmt --check"         { cargo fmt @pkgArgs -- --check }
Step "cargo clippy"              { cargo clippy --all-targets -- -D warnings }
Step "cargo test"                { cargo test }

Write-Host "Tất cả đều đạt." -ForegroundColor Green
