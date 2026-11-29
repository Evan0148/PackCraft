param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$Repository
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$metadata = cargo +stable metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'rpc-desktop').version
if ($Tag -cne "v$version" -or $Tag -cnotmatch '^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
    throw "正式标签必须与 Cargo workspace 版本一致：v$version（收到 $Tag）。"
}

if ([string]::IsNullOrWhiteSpace($env:PACKCRAFT_UPDATER_PUBLIC_KEY) -or
    [string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY)) {
    throw '请先配置 PACKCRAFT_UPDATER_PUBLIC_KEY 和 TAURI_SIGNING_PRIVATE_KEY。'
}

$base = "https://github.com/$Repository/releases"
$endpoints = @("$base/latest/download/latest.json")
if ($env:PACKCRAFT_GITEE_FEED) {
    $mirror = [uri]$env:PACKCRAFT_GITEE_FEED
    if ($mirror.Scheme -cne 'https' -or $mirror.Host -cne 'gitee.com' -or
        !$mirror.IsDefaultPort -or $mirror.UserInfo -or
        !$mirror.AbsolutePath.EndsWith('/update/latest.json', [StringComparison]::Ordinal)) {
        throw 'PACKCRAFT_GITEE_FEED 必须是公开的 gitee.com HTTPS 地址，且指向 /update/latest.json。'
    }
    $endpoints += $mirror.AbsoluteUri
}

$config = @{ plugins = @{ updater = @{ pubkey = $env:PACKCRAFT_UPDATER_PUBLIC_KEY.Trim(); endpoints = $endpoints } } }
$targetDir = $metadata.target_directory
$configPath = Join-Path $targetDir 'release-tauri.json'
$out = Join-Path $targetDir 'release-assets'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$config | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $configPath -Encoding utf8

./scripts/build-inno.ps1 -Tag $Tag -ConfigPath $configPath
$portableExe = Join-Path $out 'PackCraft.exe'
Copy-Item -LiteralPath (Join-Path $targetDir 'inno-source/PackCraft.exe') -Destination $portableExe -Force
$portableZip = Join-Path $out "PackCraft-$Tag-windows-x64-portable.zip"
Compress-Archive -LiteralPath $portableExe -DestinationPath $portableZip -Force
$installer = Join-Path $out "PackCraft-$Tag-windows-x64-setup.exe"
if (!(Test-Path -LiteralPath $installer -PathType Leaf)) {
    throw "未找到 Inno Setup 安装包：$installer"
}

$cli = '@tauri-apps/cli@2.13.0'
$platforms = @{}
foreach ($asset in @(@{ Kind = 'portable'; File = $portableZip }, @{ Kind = 'setup'; File = $installer })) {
    npm exec --yes "--package=$cli" -- tauri signer sign --app-version $version $asset.File
    if ($asset.Kind -eq 'portable') {
        $platforms['windows-x86_64-portable'] = @{
            url = "$base/download/$Tag/$(Split-Path -Leaf $asset.File)"
            signature = (Get-Content -LiteralPath "$($asset.File).sig" -Raw).Trim()
        }
    }
}
@{ version = $version; platforms = $platforms } | ConvertTo-Json -Depth 5 |
    Set-Content -LiteralPath (Join-Path $out 'latest.json') -Encoding utf8
