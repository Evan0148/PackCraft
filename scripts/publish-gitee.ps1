param(
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$AssetsDir,
    [string]$Owner = $env:GITEE_OWNER,
    [string]$Repo = $env:GITEE_REPO,
    [string]$Branch = $env:GITEE_BRANCH,
    [string]$Token = $env:GITEE_TOKEN,
    [string]$FeedUrl = $env:PACKCRAFT_GITEE_FEED
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$ProgressPreference = 'SilentlyContinue'

$Token = "$Token".Trim()
$Owner = "$Owner".Trim()
$Repo = "$Repo".Trim()
$Branch = "$Branch".Trim()
$FeedUrl = "$FeedUrl".Trim()

if ([string]::IsNullOrWhiteSpace($Token)) {
    Write-Host 'GITEE_TOKEN 未配置，跳过 Gitee 镜像。'
    exit 0
}
if ([string]::IsNullOrWhiteSpace($Owner) -or [string]::IsNullOrWhiteSpace($Repo)) {
    throw '请配置 GITEE_OWNER 和 GITEE_REPO。'
}
if ([string]::IsNullOrWhiteSpace($Branch)) {
    $Branch = 'master'
}

$version = $Tag.TrimStart('v')
$feed = "https://gitee.com/$Owner/$Repo/raw/$Branch/update/latest.json"
if ([string]::IsNullOrWhiteSpace($FeedUrl)) {
    throw "请配置 PACKCRAFT_GITEE_FEED=$feed"
}
if ($FeedUrl.TrimEnd('/') -cne $feed) {
    throw "PACKCRAFT_GITEE_FEED 必须为 $feed"
}

$assets = @(
    @{ Kind = 'portable'; Name = "PackCraft-$Tag-windows-x64-portable.zip" },
    @{ Kind = 'setup'; Name = "PackCraft-$Tag-windows-x64-setup.exe" }
)
foreach ($asset in $assets) {
    $path = Join-Path $AssetsDir $asset.Name
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "缺少发行资产：$path"
    }
    if (!(Test-Path -LiteralPath "$path.sig" -PathType Leaf)) {
        throw "缺少签名：$path.sig"
    }
}
$sourceManifest = Get-Content -LiteralPath (Join-Path $AssetsDir 'latest.json') -Raw | ConvertFrom-Json
if ($sourceManifest.version -ne $version) {
    throw "latest.json 版本 $($sourceManifest.version) 与标签 $Tag 不一致。"
}

$api = "https://gitee.com/api/v5/repos/$Owner/$Repo"
$tokenQuery = [uri]::EscapeDataString($Token)
$branchQuery = [uri]::EscapeDataString($Branch)

function Hide-Token([string]$text) {
    return $text.Replace($Token, '***')
}

function Invoke-GiteeJson {
    param([string]$Method, [string]$Path, $Body)
    $uri = "$api$Path"
    try {
        if ($null -ne $Body) {
            return Invoke-RestMethod -Method $Method -Uri $uri -ContentType 'application/json' -Body ($Body | ConvertTo-Json -Depth 8 -Compress)
        }
        return Invoke-RestMethod -Method $Method -Uri $uri
    } catch {
        throw "Gitee API $Method $Path 失败：$(Hide-Token $_.Exception.Message)"
    }
}

function Invoke-GiteeGet {
    param([string]$Path)
    $separator = if ($Path.Contains('?')) { '&' } else { '?' }
    $uri = "$api$Path${separator}access_token=$tokenQuery"
    try {
        return Invoke-RestMethod -Method Get -Uri $uri
    } catch {
        throw "Gitee API GET $Path 失败：$(Hide-Token $_.Exception.Message)"
    }
}

function Get-GiteeList {
    param([string]$Path)
    $result = Invoke-GiteeGet $Path
    if ($null -eq $result) {
        return @()
    }
    if ($result -is [System.Array]) {
        return $result
    }
    return @($result)
}

function Get-GiteeFileSha {
    param([string]$Path)
    $uri = "$api/contents/${Path}?access_token=$tokenQuery&ref=$branchQuery"
    try {
        $existing = Invoke-RestMethod -Method Get -Uri $uri
        if ($existing -is [array]) {
            if ($existing.Count -eq 0) {
                return $null
            }
            throw "Gitee 路径是目录：$Path"
        }
        return $existing.sha
    } catch {
        $status = $_.Exception.Response.StatusCode
        if ($status -and [int]$status -eq 404) {
            return $null
        }
        throw "读取 Gitee 文件 $Path 失败：$(Hide-Token $_.Exception.Message)"
    }
}

$releases = Get-GiteeList '/releases?per_page=100'
$release = $releases | Where-Object { $_.tag_name -eq $Tag } | Select-Object -First 1
if ($null -eq $release) {
    $notes = "PackCraft $Tag"
    if ((Get-Command gh -ErrorAction SilentlyContinue) -and $env:GITHUB_REPOSITORY) {
        $fetched = gh release view $Tag --repo $env:GITHUB_REPOSITORY --json body --jq .body 2>$null
        if ($LASTEXITCODE -eq 0 -and ![string]::IsNullOrWhiteSpace($fetched)) {
            $notes = $fetched
        }
    }
    $release = Invoke-GiteeJson -Method Post -Path '/releases' -Body @{
        access_token = $Token
        tag_name = $Tag
        name = "PackCraft $Tag"
        body = $notes
        target_commitish = $Branch
    }
    if ($null -eq $release.id) {
        throw 'Gitee 发行版创建失败：响应缺少 id。'
    }
    Write-Host "已创建 Gitee 发行版 $Tag（id=$($release.id)）。"
} else {
    Write-Host "复用 Gitee 发行版 $Tag（id=$($release.id)）。"
}
$releaseId = $release.id

$attachments = Get-GiteeList "/releases/$releaseId/attach_files"

$uploaded = @{}
foreach ($asset in $assets) {
    $path = Join-Path $AssetsDir $asset.Name
    $size = (Get-Item -LiteralPath $path).Length
    $sameName = @($attachments | Where-Object { $_.name -eq $asset.Name })
    if ($sameName.Count -eq 1 -and $sameName[0].size -eq $size) {
        $uploaded[$asset.Name] = $sameName[0].browser_download_url
        Write-Host "已存在，跳过上传：$($asset.Name)"
        continue
    }
    foreach ($old in $sameName) {
        Invoke-GiteeJson -Method Delete -Path "/releases/$releaseId/attach_files/$($old.id)?access_token=$tokenQuery" -Body $null
        Write-Host "已删除旧附件 $($old.name)。"
    }
    $response = curl.exe --silent --show-error --fail-with-body --connect-timeout 15 --max-time 900 -X POST -F "access_token=$Token" -F "file=@$path" "$api/releases/$releaseId/attach_files"
    if ($LASTEXITCODE -ne 0) {
        throw "上传 $($asset.Name) 到 Gitee 失败：$(Hide-Token ($response -join "`n"))"
    }
    $upload = $response | ConvertFrom-Json
    $url = $upload.browser_download_url
    if ([string]::IsNullOrWhiteSpace($url)) {
        throw "Gitee 上传 $($asset.Name) 未返回 browser_download_url。"
    }
    $uploaded[$asset.Name] = $url
    Write-Host "已上传 $($asset.Name) -> $url"
}

$platforms = [ordered]@{}
foreach ($asset in $assets | Where-Object { $_.Kind -eq 'portable' }) {
    $signature = (Get-Content -LiteralPath (Join-Path $AssetsDir "$($asset.Name).sig") -Raw).Trim()
    $platforms["windows-x86_64-$($asset.Kind)"] = [ordered]@{
        url = $uploaded[$asset.Name]
        signature = $signature
    }
}
$manifest = [ordered]@{
    version = $version
    platforms = $platforms
} | ConvertTo-Json -Depth 5
$encoded = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($manifest))
$sha = Get-GiteeFileSha 'update/latest.json'
$payload = @{
    access_token = $Token
    content = $encoded
    message = "Update Gitee update manifest for $Tag"
    branch = $Branch
}
if ($sha) {
    $payload.sha = $sha
    Invoke-GiteeJson -Method Put -Path '/contents/update/latest.json' -Body $payload | Out-Null
    Write-Host '已更新 Gitee 清单。'
} else {
    Invoke-GiteeJson -Method Post -Path '/contents/update/latest.json' -Body $payload | Out-Null
    Write-Host '已创建 Gitee 清单。'
}
Write-Host "Gitee 更新源：$feed"
