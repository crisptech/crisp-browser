# The drawing process ends itself at an exact point, twice in a row, while a page and its frames are being drawn: at its
# Nth tile, its Nth finished painting, its Nth picture. Every part of the page has to be there again afterwards.
# Needs an engine built with engine-hooks.py on, and a folder the sandboxed drawing process may write to (-Folder, see there).
# -Points t1,t2,f1,u3 picks the points. A page that is not right after -Seconds counts as stuck; the start of the browser is part of that,
# and on a busy PC 5 seconds were too few for pages that were only slow. Run through quiet.ps1, about 4 s per point.
param([string]$Exe = '', [string]$Points = 't1,t3,t5,t7,t9,f1,f3,f5,u1,u3,u5', [Parameter(Mandatory)][string]$Folder, [int]$Seconds = 15)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
if (-not $Exe) { $Exe = "$repo\target\release\crisp.exe" }
$server = Start-Node 'frames-server.js' ''
$port = $server.StandardOutput.ReadLine()
$s = [ordered]@{ top = 20, 280; b = 100, 200; a = 450, 200; c = 70, 320; d = 120, 420 }
$good = 'top=00a000 b=0000ff a=ffff00 c=ff00ff d=00ffff'
function Look {
  $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null; if ($r.Rt -le $r.L -or $r.B -le $r.T) { return '' }
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
  $o = foreach ($k in $s.Keys) { "$k=" + $bmp.GetPixel($s[$k][0], $s[$k][1]).Name.Substring(2) }; $bmp.Dispose(); $o -join ' '
}
try {
  foreach ($point in $Points -split ',') {
    $file = Join-Path $Folder "loss-$PID-$point"; $env:CRISP_TEST_LOSS = "$point;$file"
    Start-Crisp $Exe "http://a.localhost:$port/top" "$repo\trial\profiles\loss-$point-$(Get-Date -Format HHmmss)-$PID"
    $clock = [Diagnostics.Stopwatch]::StartNew(); $losses = 0; $since = 0
    # Right means: right, and the drawing process has ended for the last time at least a second ago.
    $ok = Wait { $n = if (Test-Path $file) { (Get-Item $file).Length } else { 0 }
      if ($n -ne $script:losses) { $script:losses = $n; $script:since = $clock.ElapsedMilliseconds }
      ($clock.ElapsedMilliseconds - $script:since -gt 1500) -and $n -eq 2 -and (Look) -eq $good } $Seconds
    if ($losses -lt 2 -and (Look) -eq $good) { "SKIP  $point  (only $losses losses: the page needs fewer than that)" }
    else { Check "$point, $losses losses" ($ok -and -not $script:p.HasExited) $(if ($ok) { "right after $([int]($clock.ElapsedMilliseconds - $since)) ms" } else { "still $(Look); title '$(Title)', $(@(Get-CimInstance Win32_Process -Filter "parentprocessid=$($script:p.Id)").Count) processes" }) }
    Stop-Process -Id $script:p.Id -Force -ErrorAction SilentlyContinue; $script:p.WaitForExit()
    if (Test-Path $file) { Remove-Item -LiteralPath $file }
  }
} finally { Stop-All $server }
if (-not $results.Count) { 'FAIL  the drawing process never ended itself: is this an engine with the hooks?'; exit 1 }
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
