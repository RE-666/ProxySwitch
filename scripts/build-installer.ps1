#Requires -Version 7.0
param(
    [switch]$IncludeMsi
)

$ErrorActionPreference = 'Stop'

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PackageJsonPath = Join-Path $ProjectRoot 'package.json'
if (-not (Test-Path -LiteralPath $PackageJsonPath)) {
    throw "package.json not found at $PackageJsonPath"
}
$PackageJson = Get-Content -LiteralPath $PackageJsonPath -Raw -Encoding UTF8 | ConvertFrom-Json
$Version = "$($PackageJson.version)".Trim()
if ($Version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
    throw "Invalid version in package.json: '$Version' (expected X.Y.Z)"
}
$ReleaseDir = Join-Path (Join-Path $ProjectRoot 'releases') "v$Version"
$NsisDir = Join-Path $ProjectRoot 'src-tauri\target\release\bundle\nsis'
$MsiDir = Join-Path $ProjectRoot 'src-tauri\target\release\bundle\msi'
$BuiltExe = Join-Path $ProjectRoot 'src-tauri\target\release\ProxySwitch.exe'
$TauriCmd = Join-Path $ProjectRoot 'node_modules\.bin\tauri.cmd'

if (-not (Test-Path $TauriCmd)) {
    throw "Tauri CLI not found at $TauriCmd. Run npm install first."
}

function Find-VcVars64 {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if (-not [string]::IsNullOrWhiteSpace($installPath)) {
            $candidate = Join-Path $installPath.Trim() 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path $candidate) {
                return $candidate
            }
        }
    }

    $roots = @(
        'C:\Program Files (x86)\Microsoft Visual Studio',
        'C:\Program Files\Microsoft Visual Studio'
    )
    foreach ($root in $roots) {
        if (Test-Path $root) {
            $found = Get-ChildItem -Path $root -Recurse -Filter 'vcvars64.bat' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
            if ($found) {
                return $found
            }
        }
    }

    return $null
}

$VcVars = Find-VcVars64
if (-not $VcVars) {
    throw 'Could not locate vcvars64.bat (Visual Studio C++ Build Tools).'
}

Write-Output "Using MSVC environment: $VcVars"
$Bundles = if ($IncludeMsi) { 'nsis,msi' } else { 'nsis' }
$cmdLine = "cd /d `"$ProjectRoot`" && call `"$VcVars`" >nul && `"$TauriCmd`" build --bundles $Bundles"
& cmd.exe /c $cmdLine
if ($LASTEXITCODE -ne 0) {
    throw "Tauri installer build failed with exit code $LASTEXITCODE"
}

$NsisInstaller = Get-ChildItem -Path $NsisDir -Filter '*-setup.exe' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1
if (-not $NsisInstaller) {
    throw "NSIS installer (*-setup.exe) not found in $NsisDir"
}

if (-not (Test-Path $ReleaseDir)) {
    New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null
}

$OutExe = Join-Path $ReleaseDir 'ProxySwitch_setup.exe'
Copy-Item -Force -Path $NsisInstaller.FullName -Destination $OutExe

$ReleaseExe = Join-Path $ReleaseDir 'ProxySwitch.exe'
Copy-Item -Force -LiteralPath $BuiltExe -Destination $ReleaseExe -ErrorAction Stop
Write-Output "Synced standalone executable: $ReleaseExe"

$Delivered = @($OutExe, $ReleaseExe)

$OutMsi = $null
if ($IncludeMsi) {
    $MsiInstaller = Get-ChildItem -Path $MsiDir -Filter '*.msi' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending |
        Select-Object -First 1
    if (-not $MsiInstaller) {
        throw "MSI installer (*.msi) not found in $MsiDir"
    }
    $OutMsi = Join-Path $ReleaseDir 'ProxySwitch_setup.msi'
    Copy-Item -Force -Path $MsiInstaller.FullName -Destination $OutMsi
    $Delivered += $OutMsi
}

Write-Output ''
Write-Output '=== Delivered Installers ==='
foreach ($file in $Delivered) {
    $item = Get-Item $file
    $sizeMb = [Math]::Round($item.Length / 1MB, 2)
    $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash
    Write-Output "$($item.FullName) | ${sizeMb} MB ($($item.Length) bytes) | SHA256: $hash"
}
