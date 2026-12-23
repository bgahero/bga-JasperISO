# bga-JasperISO 1-click installer for Windows (per-user, no admin required)
# Usage: irm https://raw.githubusercontent.com/bgahero/bga-JasperISO/main/install.ps1 | iex
$ErrorActionPreference = 'Stop'

# Ensure TLS 1.2 is enabled for the download
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$DownloadUrl = 'https://github.com/bgahero/bga-JasperISO/releases/latest/download/bga-JasperISO.exe'
$InstallDir  = Join-Path $env:LOCALAPPDATA 'Programs\bga-JasperISO'
$ExePath     = Join-Path $InstallDir 'bga-JasperISO.exe'
$TempPath    = Join-Path $InstallDir 'bga-JasperISO.exe.download'

Write-Host ''
Write-Host 'Installing bga-JasperISO...' -ForegroundColor Cyan

# 1. Create the install folder and download the latest release
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
try {
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -Uri $DownloadUrl -OutFile $TempPath -UseBasicParsing
} catch {
    if (Test-Path $TempPath) { Remove-Item $TempPath -Force -ErrorAction SilentlyContinue }
    throw "Download failed from $DownloadUrl. Check your internet connection and that a release exists at https://github.com/bgahero/bga-JasperISO/releases/latest. Details: $($_.Exception.Message)"
}

# 2. Sanity-check the download (must be a Windows PE executable, not an error page)
$bytes = [IO.File]::ReadAllBytes($TempPath)
if ($bytes.Length -lt 1024 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
    Remove-Item $TempPath -Force -ErrorAction SilentlyContinue
    throw 'The downloaded file is not a valid Windows executable. Installation aborted.'
}
try {
    Move-Item -Path $TempPath -Destination $ExePath -Force
} catch {
    Remove-Item $TempPath -Force -ErrorAction SilentlyContinue
    throw "Could not replace $ExePath. If bga-JasperISO is running, close it and run the installer again. Details: $($_.Exception.Message)"
}

# 3. Create Start Menu and Desktop shortcuts
function New-AppShortcut {
    param([string]$LinkPath, [string]$TargetPath)
    $parent = Split-Path -Parent $LinkPath
    if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($LinkPath)
    $shortcut.TargetPath = $TargetPath
    $shortcut.WorkingDirectory = Split-Path -Parent $TargetPath
    $shortcut.IconLocation = "$TargetPath,0"
    $shortcut.Description = 'bga-JasperISO - Xbox / Xbox 360 ISO inspector and extractor'
    $shortcut.Save()
}

$StartMenuLink = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\bga-JasperISO.lnk'
$DesktopLink   = Join-Path ([Environment]::GetFolderPath('Desktop')) 'bga-JasperISO.lnk'
New-AppShortcut -LinkPath $StartMenuLink -TargetPath $ExePath
New-AppShortcut -LinkPath $DesktopLink -TargetPath $ExePath

# 4. Confirmation
$sizeMb = [Math]::Round((Get-Item $ExePath).Length / 1MB, 1)
Write-Host ''
Write-Host 'bga-JasperISO installed successfully.' -ForegroundColor Green
Write-Host "  Install path : $ExePath ($sizeMb MB)"
Write-Host "  Start Menu   : $StartMenuLink"
Write-Host "  Desktop      : $DesktopLink"
Write-Host ''
Write-Host 'Launch it from the Desktop or Start Menu shortcut, or run:' -ForegroundColor Gray
Write-Host ('  & "' + $ExePath + '"') -ForegroundColor Gray
Write-Host ''
