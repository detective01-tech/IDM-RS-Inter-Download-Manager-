param(
    [string]$ChromeExtId = ""
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$HostExe = Join-Path $ScriptDir "idm-rs-host.exe"
if (-not (Test-Path $HostExe)) {
    $BinHost = Join-Path $ScriptDir "bin\idm-rs-host.exe"
    if (Test-Path $BinHost) {
        $HostExe = $BinHost
    }
}
$HostExe = (Resolve-Path $HostExe).Path

$ExtDir = Join-Path $ScriptDir "extension"
$DataDir = Join-Path $env:LOCALAPPDATA "idm-rs"
$BinDir = Join-Path $DataDir "bin"
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null

# If running from Downloads/Temp/Desktop or a non-system drive, mirror extension to permanent C: AppData
$SysDrive = $env:LOCALAPPDATA.Substring(0, 2).ToLower()
$IsVolatile = ($ExtDir -match '(?i)\\(downloads|download|temp|tmp|desktop)(\\|$)') -or ($ExtDir.Substring(0, 2).ToLower() -ne $SysDrive)
if ($IsVolatile -and (Test-Path (Join-Path $ExtDir "manifest.json"))) {
    $PermExtDir = Join-Path $DataDir "extension"
    New-Item -ItemType Directory -Force -Path $PermExtDir | Out-Null
    Copy-Item -Recurse -Force (Join-Path $ExtDir "*") $PermExtDir
    $ExtDir = $PermExtDir
}

# Download/update latest official yt-dlp.exe (avoids YouTube HTTP 403 errors)
$YtDlpPath = Join-Path $BinDir "yt-dlp.exe"
Write-Host "Checking/updating latest yt-dlp.exe in $YtDlpPath ..."
try {
    Invoke-WebRequest -Uri "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" -OutFile "$YtDlpPath.tmp" -UseBasicParsing
    Move-Item -Force "$YtDlpPath.tmp" $YtDlpPath
    Write-Host "  yt-dlp.exe updated!"
} catch {
    Remove-Item -ErrorAction SilentlyContinue "$YtDlpPath.tmp"
    Write-Warning "Could not download yt-dlp.exe (offline?). Keeping existing copy if present."
}

# Write Chromium native messaging manifest
$ChromeManifestPath = Join-Path $DataDir "com.idmrs.host.chrome.json"
$Origins = @()
if ($ChromeExtId -ne "") {
    $Origins += "chrome-extension://$ChromeExtId/"
}
$ChromeManifest = [ordered]@{
    name            = "com.idmrs.host"
    description     = "IDM-RS Native Messaging Host"
    path            = $HostExe
    type            = "stdio"
    allowed_origins = $Origins
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($ChromeManifestPath, $ChromeManifest, [System.Text.UTF8Encoding]::new($false))

# Register in HKCU for Chrome, Chromium, Brave, Edge, and Vivaldi (no admin required)
$RegKeys = @(
    "HKCU:\SOFTWARE\Google\Chrome\NativeMessagingHosts\com.idmrs.host",
    "HKCU:\SOFTWARE\Chromium\NativeMessagingHosts\com.idmrs.host",
    "HKCU:\SOFTWARE\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.idmrs.host",
    "HKCU:\SOFTWARE\Microsoft\Edge\NativeMessagingHosts\com.idmrs.host",
    "HKCU:\SOFTWARE\Vivaldi\NativeMessagingHosts\com.idmrs.host"
)
foreach ($Key in $RegKeys) {
    New-Item -Path $Key -Force | Out-Null
    Set-ItemProperty -Path $Key -Name "(Default)" -Value $ChromeManifestPath
}

# Write & register Firefox native messaging manifest
$FfManifestPath = Join-Path $DataDir "com.idmrs.host.firefox.json"
$FfManifest = [ordered]@{
    name               = "com.idmrs.host"
    description        = "IDM-RS Native Messaging Host"
    path               = $HostExe
    type               = "stdio"
    allowed_extensions = @("idm-rs@local")
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($FfManifestPath, $FfManifest, [System.Text.UTF8Encoding]::new($false))

$FfKey = "HKCU:\SOFTWARE\Mozilla\NativeMessagingHosts\com.idmrs.host"
New-Item -Path $FfKey -Force | Out-Null
Set-ItemProperty -Path $FfKey -Name "(Default)" -Value $FfManifestPath

Write-Host ""
Write-Host "IDM-RS browser integration configured!"
Write-Host "  Host binary: $HostExe"
Write-Host "  Extension:   $ExtDir"
if ($ChromeExtId -eq "") {
    Write-Host ""
    Write-Host "Next step for Chrome / Brave / Edge / Vivaldi:"
    Write-Host "  1. Open chrome://extensions -> enable Developer mode -> Load unpacked -> select:"
    Write-Host "     $ExtDir"
    Write-Host "  2. Copy the shown Extension ID and run:"
    Write-Host "     powershell -ExecutionPolicy Bypass -File `"$($MyInvocation.MyCommand.Path)`" -ChromeExtId <YOUR_EXTENSION_ID>"
} else {
    Write-Host "  Registered Chromium Extension ID: $ChromeExtId"
}
Write-Host ""
Write-Host "Firefox:"
Write-Host "  Open about:debugging -> This Firefox -> Load Temporary Add-on -> select:"
Write-Host "  $(Join-Path $ExtDir 'manifest.firefox.json')"
