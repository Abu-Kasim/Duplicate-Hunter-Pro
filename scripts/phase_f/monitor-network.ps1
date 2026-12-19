<#
.SYNOPSIS
Logs the TCP/UDP endpoints owned by Duplicate Hunter Pro (app + WebView2 children).

.DESCRIPTION
Owner-run script for the Phase F acceptance. It samples the connection table while
you use the application (scan, preview, export, quarantine, restore) and writes every
observed endpoint to a CSV, flagging anything that is NOT loopback as external.

This script never touches the application or its files; it only reads the network table.

.EXAMPLE
pwsh -NoProfile -File scripts/phase_f/monitor-network.ps1 -DurationSeconds 180
# keep using the app during those 3 minutes

.NOTES
- Run it on the installed A0D76EAD build.
- dhpmedia is an in-process protocol; its traffic is local and must not be counted as internet.
- Resource Monitor alternative: resmon.exe -> Network tab -> filter by the app processes.
#>
param(
    [int]$DurationSeconds = 120,
    [int]$SampleSeconds = 2,
    [string]$ProcessName = 'duplicate-hunter-pro',
    [string]$OutputCsv = (Join-Path $PSScriptRoot ('network-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.csv'))
)

$ErrorActionPreference = 'Stop'

function Get-ProcessTree {
    param([int]$RootPid)
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = [System.Collections.Generic.List[int]]::new()
    $ids.Add($RootPid)
    $changed = $true
    while ($changed) {
        $changed = $false
        foreach ($process in $all) {
            if ($ids.Contains([int]$process.ParentProcessId) -and -not $ids.Contains([int]$process.ProcessId)) {
                $ids.Add([int]$process.ProcessId)
                $changed = $true
            }
        }
    }
    return $ids
}

$app = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $app) { throw "Duplicate Hunter Pro is not running. Start the installed build first." }

$processIds = Get-ProcessTree -RootPid $app.Id
"Application PID: $($app.Id); process tree: $($processIds.Count) processes"
"Monitoring for $DurationSeconds s (sample every $SampleSeconds s). Use the app now."

$rows = [System.Collections.Generic.List[object]]::new()
$end = (Get-Date).AddSeconds($DurationSeconds)
while ((Get-Date) -lt $end) {
    $processIds = Get-ProcessTree -RootPid $app.Id   # WebView2 helpers can restart
    $connections = @()
    $connections += Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $processIds -contains [int]$_.OwningProcess }
    $connections += Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object { $processIds -contains [int]$_.OwningProcess }
    foreach ($connection in $connections) {
        $remote = ""
        if ($connection.PSObject.Properties.Name -contains 'RemoteAddress') { $remote = [string]$connection.RemoteAddress }
        $isLoopback = ($remote -eq '' -or $remote -eq '127.0.0.1' -or $remote -eq '::1' -or $remote -eq '0.0.0.0' -or $remote -eq '::')
        $rows.Add([pscustomobject]@{
            Timestamp = (Get-Date -Format 'HH:mm:ss')
            Protocol  = if ($connection.PSObject.Properties.Name -contains 'RemoteAddress' -and $connection.LocalPort) { 'TCP' } else { 'UDP' }
            LocalAddress  = [string]$connection.LocalAddress
            LocalPort     = [string]$connection.LocalPort
            RemoteAddress = $remote
            RemotePort    = [string]$connection.RemotePort
            State         = [string]$connection.State
            Pid           = [int]$connection.OwningProcess
            Classification = if ($isLoopback) { 'loopback/local' } else { 'EXTERNAL' }
        })
        if (-not $isLoopback) { "EXTERNAL: $remote`:$($connection.RemotePort) (pid $($connection.OwningProcess))" }
    }
    Start-Sleep -Seconds $SampleSeconds
}

$unique = $rows | Sort-Object Protocol, LocalPort, RemoteAddress, RemotePort -Unique
$unique | Export-Csv -Path $OutputCsv -NoTypeInformation -Encoding UTF8
$external = @($unique | Where-Object { $_.Classification -eq 'EXTERNAL' })
""
"distinct endpoints: $($unique.Count); external: $($external.Count)"
if ($external.Count -gt 0) { $external | Format-Table -AutoSize | Out-String }
"CSV: $OutputCsv"
