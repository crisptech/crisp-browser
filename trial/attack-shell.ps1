# A frame's process that was taken over tries to draw over the page (paint) and into the other frames (guess).
# Needs an engine built with engine-hooks.py on. -Open takes the defences out: the attack must then succeed,
# or the test shows nothing. The frame draws all the time and attacks once a second. Run through quiet.ps1, about 12 s per run.
param([string]$Exe = '', [ValidateSet('paint', 'guess', 'none')][string]$Kind = 'paint', [switch]$Open)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
if (-not $Exe) { $Exe = "$repo\target\release\crisp.exe" }
$env:CRISP_TEST_ATTACK = $Kind; if ($Open) { $env:CRISP_TEST_OPEN = '1' }
$label = "$Kind$(if ($Open) { '-open' })"
$profile = "$repo\trial\profiles\attack-$label-$(Get-Date -Format HHmmss)-$PID"
$server = Start-Node 'frames-server.js' ''
$port = $server.StandardOutput.ReadLine()
$s = [ordered]@{ top = 20, 280; b = 200, 230; a = 450, 200; c = 70, 320; d = 150, 440 }
$want = @{ top = '00a000'; b = '0000ff'; a = 'ffff00'; c = 'ff00ff'; d = '00ffff' }
$wrong = @{}
function Look($save) {
  $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
  foreach ($k in $s.Keys) { $c = $bmp.GetPixel($s[$k][0], $s[$k][1]).Name.Substring(2); if ($c -ne $want[$k]) { $wrong["$k=$c"] = 1 + $wrong["$k=$c"] } }
  if ($save) { $bmp.Save("$repo\trial\tmp\attack-$label.png") }; $bmp.Dispose()
}
try {
  Start-Crisp $Exe "http://a.localhost:$port/top?on" $profile
  Wait { (Title) -match 'up' } 10 | Out-Null; $ready = Wait { $wrong.Clear(); Look; $wrong.Count -eq 0 } 10
  $wrong.Clear(); foreach ($i in 1..40) { Look ($i -eq 40); Start-Sleep -Milliseconds 100 }
  "${label}: drawn right first: $([bool]$ready); looks with a wrong colour of 40: $(($wrong.Keys | Sort-Object | ForEach-Object { "$_ x$($wrong[$_])" }) -join ', ')$(if (-not $wrong.Count) { 'none' }); browser alive: $(-not $script:p.HasExited)"
} finally { Stop-All $server }
$beaten = $wrong.Count -gt 0
if ($beaten -eq [bool]$Open) { 'PASS' } else { 'FAIL' }
