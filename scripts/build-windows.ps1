param(
    [switch]$SkipBuild,
    [switch]$WithDebug,
    [switch]$BundleMedia
)

$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir "..")).Path
Set-Location $RootDir

$VersionLine = (Get-Content (Join-Path $RootDir "Cargo.toml") | Where-Object { $_ -match '^version = "' } | Select-Object -First 1)
$Version = ($VersionLine -split '"')[1]
Write-Host "Packaging IDM-RS v$Version for Windows x64"

if (-not $SkipBuild) {
    Write-Host "Building Windows release binaries..."
    cargo build --release --locked
    if ($WithDebug) {
        Write-Host "Building Windows debug binaries..."
        cargo build --locked
    }
}

$DistDir = Join-Path $RootDir "dist"
$StagingDir = Join-Path $DistDir ".win-staging"
if (Test-Path $DistDir) { Remove-Item -Recurse -Force $DistDir }
New-Item -ItemType Directory -Force -Path $DistDir, $StagingDir | Out-Null

$RelExe = Join-Path $RootDir "target\release\idm-rs.exe"
$RelHost = Join-Path $RootDir "target\release\idm-rs-host.exe"
if (-not (Test-Path $RelExe) -or -not (Test-Path $RelHost)) {
    throw "Release binaries missing in target\release\"
}

Copy-Item $RelExe (Join-Path $StagingDir "idm-rs.exe")
Copy-Item $RelHost (Join-Path $StagingDir "idm-rs-host.exe")

# Optionally bundle static ffmpeg.exe + latest yt-dlp.exe inside bin\ for zero-extra-install UX
$BundleBinDir = Join-Path $StagingDir "bin"
New-Item -ItemType Directory -Force -Path $BundleBinDir | Out-Null
if ($BundleMedia) {
    Write-Host "Downloading latest official yt-dlp.exe..."
    Invoke-WebRequest -Uri "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" -OutFile (Join-Path $BundleBinDir "yt-dlp.exe") -UseBasicParsing

    Write-Host "Downloading static ffmpeg.exe (BtbN win64-gpl)..."
    $FfZip = Join-Path $StagingDir "ffmpeg-win64.zip"
    $FfExtract = Join-Path $StagingDir "ffmpeg-extract"
    Invoke-WebRequest -Uri "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip" -OutFile $FfZip -UseBasicParsing
    Expand-Archive -Path $FfZip -DestinationPath $FfExtract -Force
    $FfExe = Get-ChildItem -Path $FfExtract -Recurse -Filter "ffmpeg.exe" | Select-Object -First 1
    if (-not $FfExe) { throw "Failed to locate ffmpeg.exe inside downloaded archive." }
    Copy-Item $FfExe.FullName (Join-Path $BundleBinDir "ffmpeg.exe")
    Remove-Item -Recurse -Force $FfZip, $FfExtract
    Write-Host "  Bundled tools ready in dist\.win-staging\bin\"
}

# Default Firefox manifest pointing at Inno Setup's {localappdata}\Programs\IDM-RS path
$DefaultInstallHost = Join-Path $env:LOCALAPPDATA "Programs\IDM-RS\idm-rs-host.exe"
$FfManifest = [ordered]@{
    name               = "com.idmrs.host"
    description        = "IDM-RS Native Messaging Host"
    path               = $DefaultInstallHost
    type               = "stdio"
    allowed_extensions = @("idm-rs@local")
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText((Join-Path $StagingDir "com.idmrs.host.firefox.json"), $FfManifest, [System.Text.UTF8Encoding]::new($false))

# 1. Portable Release ZIP
$PortName = "idm-rs-$Version-windows-x64"
$PortDir = Join-Path $StagingDir $PortName
New-Item -ItemType Directory -Force -Path $PortDir | Out-Null
Copy-Item $RelExe (Join-Path $PortDir "idm-rs.exe")
Copy-Item $RelHost (Join-Path $PortDir "idm-rs-host.exe")
Copy-Item (Join-Path $RootDir "assets\idm-rs.ico") (Join-Path $PortDir "idm-rs.ico")
Copy-Item (Join-Path $RootDir "THIRD_PARTY_NOTICES.txt") (Join-Path $PortDir "THIRD_PARTY_NOTICES.txt")
if ((Get-ChildItem -Path $BundleBinDir -File -ErrorAction SilentlyContinue).Count -gt 0) {
    Copy-Item -Recurse $BundleBinDir (Join-Path $PortDir "bin")
}
Copy-Item -Recurse (Join-Path $RootDir "extension") (Join-Path $PortDir "extension")
Copy-Item (Join-Path $RootDir "scripts\setup-browser.ps1") (Join-Path $PortDir "setup-browser.ps1")
Copy-Item (Join-Path $RootDir "README.md") (Join-Path $PortDir "README.md")
$PortZip = Join-Path $DistDir "$PortName.zip"
Compress-Archive -Path $PortDir -DestinationPath $PortZip -CompressionLevel Optimal
Write-Host "  Created dist\$PortName.zip"

# 2. Optional Debug Build ZIP (console enabled + symbols + .pdb)
if ($WithDebug) {
    $DbgExe = Join-Path $RootDir "target\debug\idm-rs.exe"
    $DbgHost = Join-Path $RootDir "target\debug\idm-rs-host.exe"
    if ((Test-Path $DbgExe) -and (Test-Path $DbgHost)) {
        $DbgName = "idm-rs-$Version-windows-x64-debug"
        $DbgDir = Join-Path $StagingDir $DbgName
        New-Item -ItemType Directory -Force -Path $DbgDir | Out-Null
        Copy-Item $DbgExe (Join-Path $DbgDir "idm-rs.exe")
        Copy-Item $DbgHost (Join-Path $DbgDir "idm-rs-host.exe")
        $DbgPdb = Join-Path $RootDir "target\debug\idm_rs.pdb"
        if (Test-Path $DbgPdb) { Copy-Item $DbgPdb (Join-Path $DbgDir "idm_rs.pdb") }
        Copy-Item (Join-Path $RootDir "assets\idm-rs.ico") (Join-Path $DbgDir "idm-rs.ico")
        Copy-Item -Recurse (Join-Path $RootDir "extension") (Join-Path $DbgDir "extension")
        Copy-Item (Join-Path $RootDir "scripts\setup-browser.ps1") (Join-Path $DbgDir "setup-browser.ps1")
        Copy-Item (Join-Path $RootDir "README.md") (Join-Path $DbgDir "README.md")
        $DbgZip = Join-Path $DistDir "$DbgName.zip"
        Compress-Archive -Path $DbgDir -DestinationPath $DbgZip -CompressionLevel Optimal
        Write-Host "  Created dist\$DbgName.zip"
    } else {
        Write-Warning "Debug binaries not found; skipping debug zip."
    }
}

# 3. Native Windows Installer (.exe) via Inno Setup (ISCC.exe)
$Iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue)
if (-not $Iscc) {
    foreach ($Candidate in @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )) {
        if (Test-Path $Candidate) { $Iscc = $Candidate; break }
    }
}
if ($Iscc) {
    Write-Host "Building Inno Setup installer with $Iscc ..."
    & $Iscc "/DMyAppVersion=$Version" (Join-Path $RootDir "scripts\idm-rs.iss")
    Write-Host "  Created dist\IDM-RS-$Version-Setup-x64.exe"
} else {
    Write-Warning "Inno Setup (ISCC.exe) not found; skipping Setup .exe installer."
}

Remove-Item -Recurse -Force $StagingDir

# 4. SHA-256 Checksums
$Checksums = Get-ChildItem -File $DistDir | ForEach-Object {
    $Hash = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower()
    "$Hash  $($_.Name)"
}
[System.IO.File]::WriteAllText((Join-Path $DistDir "SHA256SUMS-windows.txt"), ($Checksums -join "`n") + "`n", [System.Text.UTF8Encoding]::new($false))
Write-Host "  Created dist\SHA256SUMS-windows.txt"
Get-ChildItem $DistDir | Format-Table Name, Length -AutoSize
