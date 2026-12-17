# CPU use of an idle Crisp with a page open (about 4 minutes): for each page, start crisp.exe
# with a throwaway profile, let the page settle, then measure CPU time over -Seconds:
#   - crisp.exe (the window and its message loop), and its busiest thread,
#   - each WebKit child process (page, GPU, network).
# Pages: blank, a static page served from 127.0.0.1, and a Wikipedia article.
# Writes results\cpu-shell.json (-Label names the run in it, e.g. "before" or "after").
param(
  [int]$Seconds = 60,
  [int]$Settle = 15,
  [string]$Label = 'run',
  [string]$Exe = ''
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-cpu-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$work\srv", "$work\user\AppData\Local", "$work\user\AppData\Roaming", "$work\user\Temp" | Out-Null

# A static page: text, a table, an image-free layout. No script, no animation.
$rows = -join (1..200 | ForEach-Object { "<tr><td>Row $_</td><td>Some text in a cell</td><td>$($_ * 3)</td></tr>" })
[IO.File]::WriteAllText("$work\srv\static.html", "<!doctype html><title>Static</title><h1>Static page</h1><p>Plain text and a table.</p><table>$rows</table>")

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$work\srv`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$port = $server.StandardOutput.ReadLine()

$pages = [ordered]@{
  blank     = ''
  static    = "http://127.0.0.1:$port/static.html"
  wikipedia = 'https://en.wikipedia.org/wiki/Web_browser'
}

function Get-Tree([int]$id) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate
  $started = @{}; foreach ($p in $all) { $started[[int]$p.ProcessId] = $p.CreationDate }
  $ids = @($id); $found = $true
  while ($found) {
    $found = $false
    # A child starts after its parent: an older process whose parent ID was reused by one of ours
    # (a Discord process was once counted here) is not ours.
    foreach ($p in $all) { if ($ids -contains $p.ParentProcessId -and $ids -notcontains $p.ProcessId -and $p.CreationDate -ge $started[[int]$p.ParentProcessId]) { $ids += $p.ProcessId; $found = $true } }
  }
  $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
}
function Snap($procs) {
  $s = @{}
  foreach ($p in $procs) {
    try {
      $p.Refresh()
      $t = @{}; foreach ($th in $p.Threads) { try { $t[$th.Id] = $th.TotalProcessorTime.TotalMilliseconds } catch {} }
      $s[$p.Id] = @{ name = $p.ProcessName; cpu = $p.TotalProcessorTime.TotalMilliseconds; threads = $t }
    } catch {}
  }
  $s
}

$results = [ordered]@{}
try {
  foreach ($name in $pages.Keys) {
    $url = $pages[$name]
    $target = if ($url) { "`"$url`" " } else { '' }
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "$target--profile `"$work\profile-$name`""
    $psi.UseShellExecute = $false
    foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
    $psi.EnvironmentVariables['USERPROFILE'] = "$work\user"
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$work\user\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$work\user\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$work\user\Temp"
    $psi.EnvironmentVariables['TMP'] = "$work\user\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    Start-Sleep -Seconds $Settle
    $p.Refresh(); $title = $p.MainWindowTitle
    $procs = @(Get-Tree $p.Id)
    $a = Snap $procs; $w0 = Get-Date
    Start-Sleep -Seconds $Seconds
    $b = Snap $procs; $min = ((Get-Date) - $w0).TotalMinutes
    $per = [ordered]@{}
    foreach ($id in $a.Keys) {
      if (-not $b.ContainsKey($id)) { continue }
      $key = if ($id -eq $p.Id) { 'crisp' } else { $a[$id].name }
      $ms = [int](($b[$id].cpu - $a[$id].cpu) / $min)
      if ($per.Contains($key)) { $per[$key] += $ms } else { $per[$key] = $ms }
    }
    $busiest = $null
    foreach ($tid in $a[$p.Id].threads.Keys) {
      if (-not $b[$p.Id].threads.ContainsKey($tid)) { continue }
      $ms = ($b[$p.Id].threads[$tid] - $a[$p.Id].threads[$tid]) / $min
      if (-not $busiest -or $ms -gt $busiest.ms) { $busiest = @{ tid = $tid; ms = [int]$ms } }
    }
    $results[$name] = [ordered]@{ title = $title; cpuMsPerMinute = $per; crispBusiestThreadMsPerMinute = $busiest.ms; crispThreads = $a[$p.Id].threads.Count }
    "{0,-10} crisp {1,6} ms/min (busiest thread {2}), children: {3}   [{4}]" -f $name, $per['crisp'], $busiest.ms, (($per.Keys | Where-Object { $_ -ne 'crisp' } | ForEach-Object { "$_ $($per[$_])" }) -join ', '), $title
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Seconds 2
  }
} finally {
  try { $server.StandardInput.Close(); $server.Kill() } catch {}
  Get-CimInstance Win32_Process -Property ProcessId, ExecutablePath | Where-Object { $_.ExecutablePath -eq $Exe } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 1
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

$out = Join-Path $root 'results\cpu-shell.json'
$all = [ordered]@{}
if (Test-Path $out) { $old = Get-Content -Raw $out | ConvertFrom-Json; foreach ($pr in $old.PSObject.Properties) { $all[$pr.Name] = $pr.Value } }
$all[$Label] = [ordered]@{ date = (Get-Date -Format s); seconds = $Seconds; settle = $Settle; pages = $results }
$all | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $out
