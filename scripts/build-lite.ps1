#Requires -Version 7.0
$ErrorActionPreference = 'Stop'

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$PackageJsonPath = Join-Path $ProjectRoot 'package.json'
$PackageJson = Get-Content -LiteralPath $PackageJsonPath -Raw -Encoding UTF8 | ConvertFrom-Json
$Version = "$($PackageJson.version)".Trim()
if ($Version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
    throw "Invalid version in package.json: '$Version'"
}

$ReleaseDir = Join-Path (Join-Path $ProjectRoot 'releases') "v$Version"
$BuiltExe = Join-Path $ProjectRoot 'target\release\ProxySwitch-Lite.exe'
$NsisScript = Join-Path $ProjectRoot 'installer\proxyswitch-lite.nsi'

function Find-VcVars64 {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $installPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if (-not [string]::IsNullOrWhiteSpace($installPath)) {
            $candidate = Join-Path $installPath.Trim() 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path $candidate) { return $candidate }
        }
    }
    foreach ($root in @('C:\Program Files (x86)\Microsoft Visual Studio', 'C:\Program Files\Microsoft Visual Studio')) {
        if (Test-Path $root) {
            $found = Get-ChildItem -Path $root -Recurse -Filter 'vcvars64.bat' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
            if ($found) { return $found }
        }
    }
    return $null
}

function Find-MakeNsis {
    $onPath = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    foreach ($cand in @(
        (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'),
        'C:\Program Files (x86)\NSIS\makensis.exe',
        'C:\Program Files\NSIS\makensis.exe'
    )) {
        if (Test-Path -LiteralPath $cand) { return $cand }
    }
    $tauriDir = Join-Path $env:LOCALAPPDATA 'tauri'
    if (Test-Path -LiteralPath $tauriDir) {
        $found = Get-ChildItem -LiteralPath $tauriDir -Recurse -Filter 'makensis.exe' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
        if ($found) { return $found }
    }
    return $null
}

$VcVars = Find-VcVars64
if (-not $VcVars) { throw 'Could not locate vcvars64.bat' }

Write-Output "Building frontend dist/..."
Push-Location $ProjectRoot
try {
    & npm run build
    if ($LASTEXITCODE -ne 0) { throw "Frontend build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}

Write-Output "Building ProxySwitch-Lite.exe using $VcVars"
$cmdLine = "cd /d `"$ProjectRoot`" && call `"$VcVars`" >nul && cargo build --release --locked -p proxy_switch_lite"
& cmd.exe /c $cmdLine
if ($LASTEXITCODE -ne 0) { throw "ProxySwitch-Lite build failed ($LASTEXITCODE)" }

New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null
$ReleaseExe = Join-Path $ReleaseDir 'ProxySwitch-Lite.exe'
Copy-Item -Force -LiteralPath $BuiltExe -Destination $ReleaseExe
$Delivered = @($ReleaseExe)

$MakeNsis = Find-MakeNsis
if ($MakeNsis) {
    $OutSetup = Join-Path $ReleaseDir 'ProxySwitch-Lite_setup.exe'
    $IconPath = Join-Path $ProjectRoot 'src-tauri\icons\icon.ico'
    Write-Output "Building NSIS installer using $MakeNsis"
    & $MakeNsis "/DVERSION=$Version" "/DEXE_PATH=$BuiltExe" "/DICON_PATH=$IconPath" "/DOUT_FILE=$OutSetup" $NsisScript
    if ($LASTEXITCODE -ne 0) { throw "NSIS build failed ($LASTEXITCODE)" }
    $Delivered += $OutSetup
} else {
    Write-Warning 'makensis.exe not found; skipped ProxySwitch-Lite_setup.exe'
}

Write-Output ''
Write-Output '=== Delivered ProxySwitch-Lite Artifacts ==='
foreach ($file in $Delivered) {
    $item = Get-Item -LiteralPath $file
    $sizeMb = [Math]::Round($item.Length / 1MB, 2)
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    Write-Output "$($item.FullName) | ${sizeMb} MB ($($item.Length) bytes) | SHA256: $hash"
}
