#Requires -Version 7.0
param(
    [string]$Version = '0.4.0'
)

$ErrorActionPreference = 'Stop'
$ProjectRoot = Split-Path -Parent $PSScriptRoot
$ReleaseDir = Join-Path (Join-Path $ProjectRoot 'releases') "v$Version"
$ClassicExe = Join-Path $ReleaseDir 'ProxySwitch.exe'
$LiteExe = Join-Path $ReleaseDir 'ProxySwitch-Lite.exe'

if (-not (Test-Path -LiteralPath $ClassicExe) -or -not (Test-Path -LiteralPath $LiteExe)) {
    throw "Expected both $ClassicExe and $LiteExe"
}

function Get-TreeMemoryReport([int]$RootPid) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine
    $children = @{}
    foreach ($p in $all) {
        $parent = [int]$p.ParentProcessId
        if (-not $children.ContainsKey($parent)) { $children[$parent] = @() }
        $children[$parent] += $p
    }
    $visited = [System.Collections.Generic.HashSet[int]]::new()
    $queue = [System.Collections.Generic.Queue[int]]::new()
    $queue.Enqueue($RootPid)
    [void]$visited.Add($RootPid)
    while ($queue.Count -gt 0) {
        $cur = $queue.Dequeue()
        if ($children.ContainsKey($cur)) {
            foreach ($ch in $children[$cur]) {
                if ($visited.Add([int]$ch.ProcessId)) {
                    $queue.Enqueue([int]$ch.ProcessId)
                }
            }
        }
    }
    $rows = @()
    $totalPrivate = 0.0
    $totalWs = 0.0
    $wvCount = 0
    $uiChildCount = 0
    foreach ($id in $visited) {
        $proc = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $proc) { continue }
        $meta = $all | Where-Object { $_.ProcessId -eq $id } | Select-Object -First 1
        $privMb = [Math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        $wsMb = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
        $totalPrivate += $privMb
        $totalWs += $wsMb
        if ($proc.ProcessName -like '*webview2*') { $wvCount++ }
        if ($meta.CommandLine -like '*--ui-window*') { $uiChildCount++ }
        $rows += [PSCustomObject]@{
            Pid = $id
            Name = $proc.ProcessName
            PrivateMB = $privMb
            WorkingSetMB = $wsMb
            IsUiChild = ($meta.CommandLine -like '*--ui-window*')
        }
    }
    return [PSCustomObject]@{
        TotalPrivateMB = [Math]::Round($totalPrivate, 2)
        TotalWorkingSetMB = [Math]::Round($totalWs, 2)
        ProcessCount = $rows.Count
        WebView2Count = $wvCount
        UiChildCount = $uiChildCount
        Processes = $rows
    }
}

function Write-IsolatedConfig([string]$Dir) {
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    $cfg = @{
        version = 1
        lastAppliedProfileId = 'direct'
        profiles = @(
            @{
                id = 'direct'
                name = '直连（关闭代理）'
                description = 'isolated benchmark'
                color = '#64748b'
                mode = 'direct'
                manual = $null
                pac = $null
                builtinDirect = $true
                appIdentity = $null
            }
        )
        settings = @{
            theme = 'system'
            minimizeToTray = $true
            autoStart = $false
            startMinimized = $true
            pollIntervalSecs = 5
            syncEnvVars = $false
            uiMode = 'standard'
            autoUpdate = $false
            updateMirrorUrl = ''
            skippedUpdateVersion = $null
        }
    } | ConvertTo-Json -Depth 6
    Set-Content -LiteralPath (Join-Path $Dir 'config.json') -Value $cfg -Encoding UTF8
}

$TmpRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("ps_bench_" + [guid]::NewGuid().ToString('N').Substring(0, 8))
$ClassicCfg = Join-Path $TmpRoot 'classic'
$LiteCfg = Join-Path $TmpRoot 'lite'
Write-IsolatedConfig $ClassicCfg
Write-IsolatedConfig $LiteCfg

$PrevCfg = $env:PROXYSWITCH_CONFIG_DIR
$PrevKey = $env:PROXYSWITCH_INSTANCE_KEY

try {
    # 1. Classic Tauri minimized
    $env:PROXYSWITCH_CONFIG_DIR = $ClassicCfg
    $env:PROXYSWITCH_INSTANCE_KEY = 'bench_classic_' + [guid]::NewGuid().ToString('N').Substring(0, 6)
    $pClassic = Start-Process -FilePath $ClassicExe -ArgumentList '--minimized' -PassThru
    Start-Sleep -Seconds 5
    $classicIdle = Get-TreeMemoryReport $pClassic.Id
    Stop-Process -Id $pClassic.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800

    # 2. Lite daemon minimized
    $env:PROXYSWITCH_CONFIG_DIR = $LiteCfg
    $env:PROXYSWITCH_INSTANCE_KEY = 'bench_lite_' + [guid]::NewGuid().ToString('N').Substring(0, 6)
    $pLite = Start-Process -FilePath $LiteExe -ArgumentList '--minimized' -PassThru
    Start-Sleep -Seconds 3
    $liteIdle = Get-TreeMemoryReport $pLite.Id

    # 3. Trigger Lite UI open via secondary launch (tests cross-instance wake too!)
    $pWake = Start-Process -FilePath $LiteExe -PassThru -Wait
    Start-Sleep -Seconds 5
    $liteOpen = Get-TreeMemoryReport $pLite.Id

    # 4. Close the UI window and measure reclamation
    $uiProc = $liteOpen.Processes | Where-Object { $_.IsUiChild } | Select-Object -First 1
    $uiTitle = ''
    if ($uiProc) {
        $gp = Get-Process -Id $uiProc.Pid -ErrorAction SilentlyContinue
        if ($gp) {
            $uiTitle = $gp.MainWindowTitle
            [void]$gp.CloseMainWindow()
        }
    }
    Start-Sleep -Seconds 3
    $liteAfterClose = Get-TreeMemoryReport $pLite.Id

    # Cleanup
    Stop-Process -Id $pLite.Id -Force -ErrorAction SilentlyContinue
    if ($uiProc) { Stop-Process -Id $uiProc.Pid -Force -ErrorAction SilentlyContinue }

    $report = [ordered]@{
        Classic_Minimized_Idle = $classicIdle
        Lite_Minimized_Idle = $liteIdle
        Lite_With_UI_Open = $liteOpen
        Lite_UI_WindowTitle = $uiTitle
        Lite_After_UI_Close = $liteAfterClose
    }
    $report | ConvertTo-Json -Depth 6
} finally {
    if ($null -eq $PrevCfg) { Remove-Item Env:PROXYSWITCH_CONFIG_DIR -ErrorAction SilentlyContinue } else { $env:PROXYSWITCH_CONFIG_DIR = $PrevCfg }
    if ($null -eq $PrevKey) { Remove-Item Env:PROXYSWITCH_INSTANCE_KEY -ErrorAction SilentlyContinue } else { $env:PROXYSWITCH_INSTANCE_KEY = $PrevKey }
    Start-Sleep -Milliseconds 500
    Remove-Item -LiteralPath $TmpRoot -Recurse -Force -ErrorAction SilentlyContinue
}
