param(
    [Parameter(Mandatory)][string]$Tag,
    [string]$ConfigPath
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$metadata = cargo +stable metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'rpc-desktop').version
if ($Tag -cne "v$version" -or $Tag -cnotmatch '^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
    throw "正式标签必须与 Cargo workspace 版本一致：v$version（收到 $Tag）。"
}

$candidates = @(
    (Get-Command iscc.exe -ErrorAction SilentlyContinue)?.Source,
    'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
    'C:\Program Files\Inno Setup 6\ISCC.exe',
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
)
$iscc = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $iscc) {
    if (Get-Command choco.exe -ErrorAction SilentlyContinue) {
        Write-Host '未检测到 ISCC，正在安装 Inno Setup...'
        choco install innosetup --no-progress -y
        $iscc = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    }
}
if (-not $iscc) {
    throw '未找到 Inno Setup 6 的 ISCC.exe。请安装 Inno Setup 6 后重试。'
}

$cli = '@tauri-apps/cli@2.13.0'
if ($ConfigPath) {
    npm exec --yes "--package=$cli" -- tauri build --no-bundle --config $ConfigPath -- --locked
} else {
    npm exec --yes "--package=$cli" -- tauri build --no-bundle -- --locked
}

$targetDir = $metadata.target_directory
$sourceDir = Join-Path $targetDir 'inno-source'
New-Item -ItemType Directory -Force -Path $sourceDir | Out-Null
Copy-Item -LiteralPath (Join-Path $targetDir 'release/rpc-desktop.exe') -Destination (Join-Path $sourceDir 'PackCraft.exe') -Force

$out = Join-Path $targetDir 'release-assets'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$appIcon = Join-Path (Get-Location) 'src-tauri/icons/icon.ico'
$baseVersion = "$version.0"
$outputBase = "PackCraft-$Tag-windows-x64-setup"
& $iscc /Qp "/DMyAppVersion=$version" "/DMyAppBaseVersion=$baseVersion" "/DSourceDir=$sourceDir" "/DOutputDir=$out" "/DOutputBaseFilename=$outputBase" "/DAppIcon=$appIcon" 'installer/PackCraft.iss'
if ($LASTEXITCODE -ne 0) {
    throw 'Inno Setup 编译失败。'
}
$setup = Join-Path $out "$outputBase.exe"
if (!(Test-Path -LiteralPath $setup)) {
    throw "未找到安装包：$setup"
}
Write-Host "已生成安装包：$setup"
