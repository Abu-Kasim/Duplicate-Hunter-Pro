<#
.SYNOPSIS
Measures Duplicate Hunter Pro memory (app + WebView2 children) across manual preview cycles.

.DESCRIPTION
Owner-run script for the Phase F acceptance. Keep the application open and, for every
cycle, open a preview in the app, wait until it loads, close it, then press Enter here.
Each Enter records one sample: timestamp, cycle number, working set and private bytes
for the app process and for its WebView2 (msedgewebview2) children, plus the totals.

This script never touches the application or the files; it only reads process memory.

.EXAMPLE
pwsh -NoProfile -File scripts/phase_f/measure-preview-memory.ps1 -Cycles 25
# then a second run for the 50-cycle check (or -Cycles 50 in one run)

.NOTES
- Run it on the installed A0D76EAD build.
- The CSV is written next to the script (or to -OutputCsv) with timestamps.
- Judge a leak by comparing the 25-cycle and 50-cycle totals, never by one dip.
#>
param(
    [int]$Cycles = 25,
    [string]$ProcessName = 'duplicate-hunter-pro',
    [string]$OutputCsv = (Join-Path $PSScriptRoot ('preview-memory-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.csv'))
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

function Measure-Memory {
    param([int]$RootPid)
    $ids = Get-ProcessTree -RootPid $RootPid
    $appWs = 0; $appPrivate = 0; $webWs = 0; $webPrivate = 0
    foreach ($id in $ids) {
        $process = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $process) { continue }
        if ($id -eq $RootPid) {
            $appWs += $process.WorkingSet64
            $appPrivate += $process.PrivateMemorySize64
        } else {
            $webWs += $process.WorkingSet64
            $webPrivate += $process.PrivateMemorySize64
        }
    }
    [pscustomobject]@{
        Timestamp        = (Get-Date -Format 'HH:mm:ss')
        AppWorkingSetMB  = [Math]::Round($appWs / 1MB, 1)
        AppPrivateMB     = [Math]::Round($appPrivate / 1MB, 1)
        WebViewWsMB      = [Math]::Round($webWs / 1MB, 1)
        WebViewPrivateMB = [Math]::Round($webPrivate / 1MB, 1)
        TotalWorkingSetMB = [Math]::Round(($appWs + $webWs) / 1MB, 1)
        TotalPrivateMB   = [Math]::Round(($appPrivate + $webPrivate) / 1MB, 1)
    }
}

$app = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if (-not $app) { throw "Duplicate Hunter Pro is not running. Start the installed build first." }

$label = -join (0x0627, 0x0644, 0x0639, 0x0631, 0x0628, 0x064A, 0x0629 | ForEach-Object { [char]$_ })
"Application PID: $($app.Id)  (UI language currently: $label or English)"
"Cycles requested: $Cycles"

$baseline = Measure-Memory -RootPid $app.Id
$rows = [System.Collections.Generic.List[object]]::new()
$baseline | Add-Member -NotePropertyName Cycle -NotePropertyValue 0
$rows.Add($baseline)
"Baseline: total WS $($baseline.TotalWorkingSetMB) MB / private $($baseline.TotalPrivateMB) MB"

for ($cycle = 1; $cycle -le $Cycles; $cycle++) {
    Read-Host "Cycle $cycle/$Cycles - open a preview, close it, then press Enter" | Out-Null
    $sample = Measure-Memory -RootPid $app.Id
    $sample | Add-Member -NotePropertyName Cycle -NotePropertyValue $cycle
    $rows.Add($sample)
    "cycle $cycle : total WS $($sample.TotalWorkingSetMB) MB / private $($sample.TotalPrivateMB) MB"
}

$rows | Select-Object Cycle, Timestamp, AppWorkingSetMB, AppPrivateMB, WebViewWsMB, WebViewPrivateMB, TotalWorkingSetMB, TotalPrivateMB |
    Export-Csv -Path $OutputCsv -NoTypeInformation -Encoding UTF8

$after25 = $rows | Where-Object { $_.Cycle -eq [Math]::Min(25, $Cycles) } | Select-Object -First 1
$last = $rows[$rows.Count - 1]
""
"Baseline private: $($baseline.TotalPrivateMB) MB"
"After 25 private: $($after25.TotalPrivateMB) MB"
"After $Cycles private: $($last.TotalPrivateMB) MB"
"CSV: $OutputCsv"
""
"Interpretation (do not skip): a bounded cache may grow; compare 25 vs 50 cycles."
"If the total private memory keeps rising linearly after 25 cycles, record it as a possible leak."
