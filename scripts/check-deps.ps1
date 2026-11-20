# Kiểm tra ranh giới giữa các crate. Tương đương no-restricted-imports / eslint-plugin-boundaries bên TypeScript.
#
# Trong Rust, một crate chỉ `use` được crate đã khai báo trong Cargo.toml. Nên cách ép "tầng này không được dùng tầng kia"
# là ép nội dung [dependencies] của từng crate. Script này đọc luật ở scripts/deps-rules.json rồi so với `cargo metadata`.
# Ngoài ra quét mã nguồn của tầng THUẦN (domain, ports) tìm thứ bị cấm: async, tokio, std::fs/net/thread/process, unsafe.
#
# Chạy:  .\scripts\check-deps.ps1        (check.ps1 cũng gọi script này)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Set-Location (Join-Path $PSScriptRoot "..")

$rules = Get-Content scripts/deps-rules.json -Raw -Encoding UTF8 | ConvertFrom-Json
$meta  = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
$root  = (Get-Location).Path.Replace('\', '/')
$errors = New-Object System.Collections.Generic.List[string]

function Get-List($layerRule, $override, $name) {
    # Danh sách của crate (override) thay thế danh sách của tầng nếu có.
    if ($override -and $override.PSObject.Properties[$name]) { return @($override.$name) }
    if ($layerRule.PSObject.Properties[$name]) { return @($layerRule.$name) }
    return @()
}

# 1) Mọi crate dưới crates/ phải nằm trong workspace
$inWorkspace = @{}
foreach ($pkg in $meta.packages) { $inWorkspace[(Split-Path $pkg.manifest_path -Parent).Replace('\', '/')] = $true }
foreach ($f in Get-ChildItem crates -Recurse -Filter Cargo.toml) {
    $d = (Split-Path $f.FullName -Parent).Replace('\', '/')
    if (-not $inWorkspace.ContainsKey($d)) { $errors.Add("$($d.Substring($root.Length + 1)): có Cargo.toml nhưng chưa nằm trong [workspace].members") }
}

# 2) Luật phụ thuộc theo tầng
foreach ($pkg in $meta.packages) {
    $dir = (Split-Path $pkg.manifest_path -Parent).Replace('\', '/')
    $rel = $dir.Substring($root.Length + 1)
    $parts = $rel -split '/'
    if ($parts[0] -ne 'crates') { continue }          # lessons, sandbox: chỗ học, không kiểm
    if ($parts.Count -lt 3) { continue }
    $layer = $parts[1]
    $lr = $rules.layers.PSObject.Properties[$layer]
    if (-not $lr) { $errors.Add("$($pkg.name): tầng '$layer' chưa khai báo trong scripts/deps-rules.json"); continue }
    $lr = $lr.Value
    $ov = $null
    if ($rules.overrides.PSObject.Properties[$pkg.name]) { $ov = $rules.overrides.($pkg.name) }

    $intAllow    = Get-List $lr $ov 'internalAllow'
    $devIntAllow = Get-List $lr $ov 'devInternalAllow'
    $extAllow    = Get-List $lr $ov 'externalAllow'
    $devExtAllow = Get-List $lr $ov 'devExternalAllow'

    foreach ($dep in $pkg.dependencies) {
        $isDev = ($dep.kind -eq 'dev')
        $isInternal = ($null -ne $dep.path)
        $name = $dep.name
        if ($isInternal) {
            $ok = ($intAllow -contains $name) -or ($isDev -and ($devIntAllow -contains $name))
            if (-not $ok) {
                $kind = if ($isDev) { 'dev-dependency' } else { 'dependency' }
                $errors.Add("$($pkg.name) [$layer]: không được phép có $kind vào crate nội bộ '$name'. Được phép: " + (($intAllow + $(if ($isDev) { $devIntAllow } else { @() })) -join ', '))
            }
        } else {
            $allowed = $extAllow
            if ($isDev) { $allowed = @($extAllow) + @($devExtAllow) }  # @(): hai danh sách một phần tử mà không bọc thì thành cộng chuỗi ("*" + "*" = "**")
            $ok = ($allowed -contains '*') -or ($allowed -contains $name)
            if (-not $ok) { $errors.Add("$($pkg.name) [$layer]: thư viện ngoài '$name' chưa được phép ở tầng này. Được phép: " + ($allowed -join ', ') + ". Nếu thật sự cần, sửa scripts/deps-rules.json.") }
        }
    }

    # 3) Quét mã nguồn tầng thuần
    if ($lr.pure) {
        $src = Join-Path $dir 'src'
        if (Test-Path $src) {
            foreach ($file in Get-ChildItem $src -Recurse -Filter *.rs) {
                if ($file.Name -eq 'tests.rs') { continue }   # test được phép dùng những thứ này (nhưng clippy vẫn canh)
                $lineNo = 0
                foreach ($line in Get-Content $file.FullName -Encoding UTF8) {
                    $lineNo++
                    $code = ($line -replace '//.*$', '')       # bỏ comment
                    foreach ($pf in $rules.pureForbidden) {
                        if ($code -match $pf.regex) {
                            $errors.Add("$($file.FullName.Replace('\','/').Substring($root.Length + 1)):${lineNo}: $($pf.why) (khớp '$($matches[0])')")
                        }
                    }
                }
            }
        }
    }
}

if ($errors.Count -gt 0) {
    Write-Host "VI PHẠM RANH GIỚI ($($errors.Count)):" -ForegroundColor Red
    $errors | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}
Write-Host "Ranh giới các crate hợp lệ." -ForegroundColor Green
