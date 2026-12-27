# A 1080p video shown smaller than it is must neither slow the page down nor keep a processor core busy: up to 0.25.0 every
# picture took about 20 ms to scale, one pixel after the other. Run it hidden, about 25 seconds:
#   powershell -File trial\quiet.ps1 -Script trial\scaled-video-shell.ps1
# Two videos play one after the other: in a 1200 pixel wide box (scaled) and in one of its own size, cut off by the window.
# -Exe runs another build as a baseline. Writes results\scaled-video-shell.json and .png.
param([string]$Exe, [string]$Out = 'scaled-video-shell.json', [int]$Seconds = 8)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$site = Join-Path $PSScriptRoot "profiles\scaled-site-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force $site | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'media\moving-1080p.mp4') $site
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html><meta charset="utf-8"><title>video</title><body style="margin:0;overflow:hidden"><video id="v" src="moving-1080p.mp4" muted loop autoplay style="display:block"></video><script>
v.width = +location.search.slice(1); let n = 0, late = 0, last = performance.now(), start = last;
requestAnimationFrame(function f() { const t = performance.now(); n++; if (t - last > 25) late++; last = t; requestAnimationFrame(f); });
setInterval(() => { const t = performance.now(); document.title = 'Video ' + JSON.stringify({ frames: Math.round(n / (t - start) * 1000), late: Math.round(late / n * 1000), width: v.width, time: +v.currentTime.toFixed(2) });
  n = late = 0; start = t; }, 2000);
</script>
'@)
function Cpu { $o = @{}; foreach ($c in Get-CimInstance Win32_Process -Filter "parentprocessid=$($script:p.Id) or processid=$($script:p.Id)") { $o[$c.Name -replace '\.exe$'] += ($c.KernelModeTime + $c.UserModeTime) / 1e7 }; $o }
function Play($width) {
  # Twice, so that the first seconds of loading are not counted.
  foreach ($i in 1, 2) { $old = Title; Wait { $x = Title; $x -ne $old -and $x -match "^Video .*`"width`":$width," } 10 | Out-Null }
  $before = Cpu; $from = Get-Date; $seen = @(); $old = Title
  while (((Get-Date) - $from).TotalSeconds -lt $Seconds) { $x = Title; if ($x -ne $old -and $x -like 'Video {*') { $seen += (($x -replace '^Video ' -replace ' - Crisp$') | ConvertFrom-Json); $old = $x }; Start-Sleep -Milliseconds 100 }
  $after = Cpu; $s = ((Get-Date) - $from).TotalSeconds
  $moved = @($seen | ForEach-Object { $_.time } | Sort-Object -Unique).Count
  $middle = { param($of) @($seen | ForEach-Object { $_.$of } | Sort-Object)[[int][Math]::Floor($seen.Count / 2)] }
  [ordered]@{ frames = & $middle 'frames'; latePerThousand = & $middle 'late'; moving = $moved -eq $seen.Count -and $moved -gt 1
    drawingSecondsPerMinute = [Math]::Round(($after['WebKitGPUProcess'] - $before['WebKitGPUProcess']) / $s * 60, 1)
    allSecondsPerMinute = [Math]::Round((($after.Values | Measure-Object -Sum).Sum - ($before.Values | Measure-Object -Sum).Sum) / $s * 60, 1) }
}
$server = Start-Node 'serve.js' "`"$site`""
$port = $server.StandardOutput.ReadLine()
try {
  Start-Crisp $Exe "http://127.0.0.1:$port/index.html?1200" (Join-Path $PSScriptRoot "profiles\scaled-$(Get-Date -Format yyyyMMddHHmmss)-$PID")
  $scaled = Play 1200
  Shot $script:main ($Out -replace '\.json$')
  Go "http://127.0.0.1:$port/index.html?1920"; $own = Play 1920
  Check 'the page goes on drawing while a 1080p video is scaled' ($scaled.frames -ge 52) "$($scaled.frames) frames per second, at least 52"
  Check 'both videos play' ($scaled.moving -and $own.moving) 'the time goes on'
  $ratio = if ($own.drawingSecondsPerMinute) { [Math]::Round($scaled.drawingSecondsPerMinute / $own.drawingSecondsPerMinute, 2) } else { 99 }
  Check 'scaling costs little' ($ratio -gt 0 -and $ratio -le 1.4) "the drawing process takes $ratio times as long as for the same video in its own size, at most 1.4"
} finally { Stop-All $server }
$good = @($results.Values | Where-Object { $_ }).Count
"scaled:   $($scaled | ConvertTo-Json -Compress)"; "own size: $($own | ConvertTo-Json -Compress)"
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), (([ordered]@{ checks = $results; scaled = $scaled; ownSize = $own } | ConvertTo-Json) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
