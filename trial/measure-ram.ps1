param(
    [Parameter(Mandatory = $true)][int]$RootPid,
    [int]$SettleSeconds = 30,
    [string]$OutJson
)

# Sums private working set (what Task Manager's Memory column shows), private bytes (commit)
# and working set across a process and all its descendants.
if ($SettleSeconds -gt 0) { Start-Sleep -Seconds $SettleSeconds }

# Build parent -> children map from a single CIM call
$all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId)
$children = @{}
foreach ($p in $all) {
    $ppid = [int]$p.ParentProcessId
    if (-not $children.ContainsKey($ppid)) { $children[$ppid] = New-Object System.Collections.Generic.List[int] }
    $children[$ppid].Add([int]$p.ProcessId)
}

$seen = New-Object System.Collections.Generic.HashSet[int]
$queue = New-Object System.Collections.Generic.Queue[int]
[void]$seen.Add($RootPid)
$queue.Enqueue($RootPid)
while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    if ($children.ContainsKey($cur)) {
        foreach ($c in $children[$cur]) {
            if ($seen.Add($c)) { $queue.Enqueue($c) }
        }
    }
}

# Private working set per PID, from the same counter Task Manager uses.
$pws = @{}
foreach ($c in @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate)) {
    $pws[[int]$c.IDProcess] = [double]$c.WorkingSetPrivate
}

$rows = @()
$totPws = 0.0
$totPriv = 0.0
$totWs = 0.0
foreach ($procId in $seen) {
    try {
        $gp = Get-Process -Id $procId -ErrorAction Stop
        $priv = [math]::Round($gp.PrivateMemorySize64 / 1MB, 2)
        $ws = [math]::Round($gp.WorkingSet64 / 1MB, 2)
        $p = 0.0; if ($pws.ContainsKey($procId)) { $p = $pws[$procId] / 1MB }
        $totPws += $p
        $totPriv += $gp.PrivateMemorySize64 / 1MB
        $totWs += $gp.WorkingSet64 / 1MB
        $rows += [pscustomobject]@{ pid = $procId; name = $gp.ProcessName; privateWorkingSetMB = [math]::Round($p, 2); privateMB = $priv; workingSetMB = $ws }
    } catch {
        # process exited mid-scan, skip
    }
}

$result = [pscustomobject]@{
    rootPid         = $RootPid
    processCount    = $rows.Count
    totalPrivateWorkingSetMB = [math]::Round($totPws, 2)
    totalPrivateMB  = [math]::Round($totPriv, 2)
    totalWorkingSetMB = [math]::Round($totWs, 2)
    processes       = @($rows)
}
$json = $result | ConvertTo-Json -Depth 4
if ($OutJson) { Set-Content -Path $OutJson -Value $json -Encoding UTF8 }
$json
