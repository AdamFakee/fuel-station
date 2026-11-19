# Kiểm tra trước khi commit: định dạng, clippy (cảnh báo = lỗi), test.
# Chạy từ bất kỳ đâu:  .\scripts\check.ps1
# Bỏ qua crate sandbox (chỗ nháp + bài tập chưa làm, cố ý có test đỏ).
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

Step "cargo fmt --check"  { cargo fmt -p montech-codec -p pump-fsm -p montech-sim -p edge-service -p lessons -- --check }
Step "cargo clippy"       { cargo clippy --workspace --exclude sandbox --all-targets -- -D warnings }
Step "cargo test"         { cargo test --workspace --exclude sandbox }

Write-Host "Tất cả đều đạt." -ForegroundColor Green
