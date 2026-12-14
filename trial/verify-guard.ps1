# Cross-checks crisp-guard against the trial's PowerShell tools on the same live
# browser at the same moment: integrity per process, total private working set,
# and how long each tool takes. Writes results\guard-verify-<engine>.json.
param([string[]]$Engines = @('webkit', 'brave', 'servo'), [string]$Url = 'https://en.wikipedia.org/wiki/Web_browser')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$guard = Join-Path $root '..\target\release\crisp-guard.exe'
if (-not (Test-Path $guard)) { throw "build first: cargo build --release" }

foreach ($e in $Engines) {
    $pidFile = Join-Path $root "tmp\hold-$e.pid"
    Remove-Item $pidFile -ErrorAction SilentlyContinue
    $holder = Start-Process node -ArgumentList "`"$root\hold-open.js`"", $e, $Url, "`"$pidFile`"", 60 -PassThru -WindowStyle Hidden
    $deadline = (Get-Date).AddSeconds(60)
    while (-not (Test-Path $pidFile) -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500 }
    if (-not (Test-Path $pidFile)) { Write-Warning "$e did not start"; continue }
    $bpid = [int](Get-Content $pidFile)

    $g = Join-Path $root "tmp\verify-$e-guard.json"
    $s = Join-Path $root "tmp\verify-$e-sandbox.json"
    $m = Join-Path $root "tmp\verify-$e-ram.json"
    $tg = Measure-Command { & $guard inspect --pid $bpid --json $g | Out-Null }
    $ts = Measure-Command { powershell -NoProfile -ExecutionPolicy Bypass -File "$root\sandbox-check.ps1" -RootPid $bpid -OutJson $s | Out-Null }
    $tm = Measure-Command { powershell -NoProfile -ExecutionPolicy Bypass -File "$root\measure-ram.ps1" -RootPid $bpid -SettleSeconds 0 -OutJson $m | Out-Null }
    # Second guard read right after the PowerShell tools, to bracket memory drift.
    $g2 = Join-Path $root "tmp\verify-$e-guard2.json"
    & $guard inspect --pid $bpid --json $g2 | Out-Null

    node "$root\compare-guard.js" $e $bpid $g $g2 $s $m ([int]$tg.TotalMilliseconds) ([int]$ts.TotalMilliseconds) ([int]$tm.TotalMilliseconds) (Join-Path $root "results\guard-verify-$e.json")
    Wait-Process -Id $holder.Id -Timeout 90 -ErrorAction SilentlyContinue
    if (-not $holder.HasExited) { taskkill /PID $holder.Id /T /F | Out-Null }
}
