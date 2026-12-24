# Frames from other sites (0.23.0): each site in a process of its own, drawn in place, answering clicks,
# typing and the wheel, back after the drawing process ends, nothing stale and nothing left behind.
# The sites are a.localhost, b.localhost ... on this PC (frames-server.js). Run through quiet.ps1.
#   -Part draw    processes, places, input, 12 fresh loads, loss of the drawing process (~45 s)
#   -Part change  boxes that move while the window changes size and tabs change, compared with where the
#                 page says they are; then 150 frames that come and go while they draw (~50 s)
#   -Dpi 120      the page at 125% (needs an engine built with engine-hooks.py on)
param([ValidateSet('draw', 'change')][string]$Part = 'draw', [string]$Exe = '', [int]$Dpi = 96, [string]$More = '')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
$ownBuild = -not $Exe; if ($ownBuild) { $Exe = "$repo\target\release\crisp.exe" }
if ($Dpi -ne 96) { $env:CRISP_TEST_DPI = "$Dpi" }
$s = $Dpi / 96; $start = Get-Date; $isolated = $More -notmatch 'no-site-isolation'
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Z { [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int g, uint f); }
'@
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-frames-$Part-$(Get-Date -Format HHmmss)-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
$server = Start-Node 'frames-server.js' ''
$port = $server.StandardOutput.ReadLine()

function Kids($name) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id) AND Name='$name.exe'") }
function Grab {
  $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose(); $bmp
}
function At($bmp, $x, $y) { $px = [int][Math]::Round($x * $s); $py = [int][Math]::Round($y * $s); if ($px -lt $bmp.Width -and $py -lt $bmp.Height) { $bmp.GetPixel($px, $py).Name.Substring(2) } }
function Points { $b = Grab; $o = "top=$(At $b 20 280) b=$(At $b 100 200) a=$(At $b 450 200) c=$(At $b 70 320) d=$(At $b 120 420)"; $b.Dispose(); $o }
function Edge($bmp, $y, $color) { $row = [int]($y * $s); $a = $null; $z = $null
  for ($x = [int](40 * $s); $x -lt [int](360 * $s); $x++) { if ($bmp.GetPixel($x, $row).Name.Substring(2) -eq $color) { if ($null -eq $a) { $a = $x }; $z = $x } }; @($a, $z) }
function Tap($x, $y) { Click ([int]($x * $s)) ([int]($y * $s)) }
$blue = 'top=00a000 b=0000ff a=ffff00 c=ff00ff d=00ffff'; $red = 'top=00a000 b=ff0000 a=ffff00 c=ff00ff d=00ffff'

# Is the page of step $n on the screen: its two boxes in place, and nothing where they were before?
function Look($n) {
  $bmp = Grab; $bad = @(); $bg = if ($n % 4 -eq 3) { 'ffffcc' } else { 'ffffff' }
  $ax = ($n * 97) % 700; $ay = ($n * 61) % 400; $bx = ($n * 173) % 700; $by = ($n * 131) % 400
  if (($c = At $bmp ($bx + 30) ($by + 20)) -and $c -ne '00aa00') { $bad += "green=$c" }
  if (([Math]::Abs($ax - $bx) -gt 60 -or [Math]::Abs($ay - $by) -gt 40) -and ($c = At $bmp ($ax + 30) ($ay + 20)) -and $c -ne 'cc0000') { $bad += "red=$c" }
  for ($k = 0; $k -lt $n; $k++) {
    foreach ($q in @(@((($k * 97) % 700), (($k * 61) % 400)), @((($k * 173) % 700), (($k * 131) % 400)))) {
      $x = $q[0] + 30; $y = $q[1] + 20
      $in = { param($l, $t) $x -ge $l - 2 -and $x -le $l + 62 -and $y -ge $t - 2 -and $y -le $t + 42 }
      if ((& $in $ax $ay) -or (& $in $bx $by) -or ($x -gt 195 -and $x -lt 300 -and $y -gt 145 -and $y -lt 175)) { continue }
      if (($c = At $bmp $x $y) -and $c -ne $bg) { $bad += "left $x,$y=$c" }
    }
  }
  $corner = $bmp.GetPixel($bmp.Width - [int](10 * $s), $bmp.Height - [int](10 * $s)).Name.Substring(2)
  if ($corner -ne 'ff00ff') { $bad += "corner=$corner" }
  $bmp.Dispose(); $bad -join ' '
}
function Shown($n) { if (Wait { -not (Look $n) } 2) { '' } else { "step ${n}: $(Look $n)" } }
function Resize($w, $h) { [Z]::SetWindowPos($script:main, [IntPtr]::Zero, 0, 0, $w, $h, 6) | Out-Null }
# Clicks along the tabs until number $k is the one in front: their widths follow their titles.
function Tab($k) { $h = [U]::Under($script:main, 'SysTabControl32')
  for ($x = 25; $x -lt 900 -and [int][U]::Send($h, 0x130B, 0, 0) -ne $k; $x += 25) { Post $h 0x0201 1 $x 10; Post $h 0x0202 0 $x 10 } }
function Step($n) { Tap 300 200; Wait { (Title) -match "^step $n\b" } 5 | Out-Null }

try {
  if ($Part -eq 'draw') {
    Start-Crisp $Exe "http://a.localhost:$port/top" "$work\user" $More
    Wait { (Title) -match 'reach=' } 10 | Out-Null
    # The page and the frame of its own site share one process; b, c and d (a frame in c's frame) have their own.
    $n = @(Kids 'WebKitWebProcess').Count; $want = if ($isolated) { 4 } else { 1 }
    Check 'other sites run in other processes' ($n -eq $want) "$n page processes, $want expected"
    $ok = Wait { (Points) -eq $blue } 5; Check 'all frames in place' $ok (Points)
    $b = Grab; $e = (Edge $b 240 '0000ff') + (Edge $b 490 'ff00ff'); if ($Dpi -eq 96 -and $isolated) { $b.Save("$work\frames.png"); if ($ownBuild) { Copy-Item "$work\frames.png" "$repo\trial\results\frames-shell.png" } }; $b.Dispose()
    $w = @([int](50 * $s), ([int](350 * $s) - 1)) * 2; $far = @(0..3 | Where-Object { [Math]::Abs($e[$_] - $w[$_]) -gt 1 }).Count
    Check 'frames have the right size' ($far -eq 0) "$($e -join ' '), expected $($w -join ' ')"
    foreach ($i in 1, 2) { Tap 80 80; Start-Sleep -Milliseconds 300 }
    $ok = Wait { (Title) -match 'b.localhost:click(29|30|31),(29|30|31)\b' } 5
    Check 'a click lands where it was made' ($ok -and (Wait { (Points) -eq $red } 4)) (([regex]::Matches((Title), 'click\S+') | ForEach-Object Value) -join ' ')
    Tap 230 75; $f = [U]::Under($script:main, 'WebKit2WebViewWindowClass')
    foreach ($c in 'hi'.ToCharArray()) { [U]::PostMessage($f, 0x0102, [IntPtr][int]$c, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 80 }
    Check 'typing into a frame' (Wait { (Title) -match 'typed-hi' } 4) ''
    $r = New-Object U+R; [U]::GetWindowRect($f, [ref]$r) | Out-Null
    [U]::PostMessage($f, 0x020A, [IntPtr](-120 -shl 16), [IntPtr]((($r.T + [int](200 * $s)) -shl 16) -bor ($r.L + [int](200 * $s)))) | Out-Null
    Check 'the wheel scrolls a frame' (Wait { (Title) -match 'b.localhost:scrolled' } 4) ''
    foreach ($i in 1, 2) { Tap 130 380; Start-Sleep -Milliseconds 300 }
    Check 'a click in a frame in a frame' (Wait { (Title) -match 'd.localhost:click(29|30|31),(29|30|31)\b' } 4) ''
    $red = (Points) -replace 'a=\w+', 'a=ffff00'
    if ($isolated) {
      foreach ($i in 1, 2) {   # a third loss in a short time makes WebKit end the pages: its own limit
        $old = @(Kids 'WebKitGPUProcess')[0]; Stop-Process -Id $old.ProcessId -Force
        $new = Wait { Kids 'WebKitGPUProcess' | Where-Object ProcessId -ne $old.ProcessId } 5
        Start-Sleep -Milliseconds 1500   # until then the window may still show the picture from before
        $ok = Wait { (Points) -eq $red } 5; Check "back after the drawing process ended ($i)" ($new -and $ok) (Points)
        Start-Sleep 1
      }
    }
    $bad = @()
    foreach ($i in 1..12) {
      if ($i % 3 -eq 0) { Command 105; Start-Sleep -Milliseconds 700 }
      Go "http://a.localhost:$port/top"
      # An address typed while the new tab page still loads is put back by that page: not what is tested here.
      if (-not (Wait { (Title) -match 'reach=' } 2) -and (Title) -eq 'Crisp') { Go "http://a.localhost:$port/top"; Wait { (Title) -match 'reach=' } 5 | Out-Null }
      if (-not (Wait { (Points) -eq $blue } 4)) { $bad += "$i $(Points) [$(Title)]" }
      Go "http://a.localhost:$port/still"; Wait { (Title) -notmatch 'reach=' } 5 | Out-Null; Start-Sleep -Milliseconds 100
    }
    Check 'every frame drawn in 12 fresh loads' ($bad.Count -eq 0) ($bad -join '; ')
    Go "http://a.localhost:$port/still"; Start-Sleep 1
    while ((TabCount) -gt 1) { $n = TabCount; Command 106; Wait { (TabCount) -lt $n } 5 | Out-Null }
    $ok = Wait { @(Kids 'WebKitWebProcess').Count -eq 1 } 5; Check 'no process left without a page' $ok "$(@(Kids 'WebKitWebProcess').Count) page process(es) for one tab"
  } else {
    Start-Crisp $Exe "http://a.localhost:$port/steps" "$work\user" $More
    Wait { (Title) -match '^step 0' } 20 | Out-Null
    $b = Shown 0; Check 'first picture' (-not $b) $b
    $bad = @(foreach ($n in 1..12) { Step $n; Shown $n }) -ne ''; Check '12 changes, nothing stale' ($bad.Count -eq 0) ($bad -join '; ')
    $bad = @(foreach ($q in @(1000, 700), @(1200, 800), @(900, 650), @(1280, 860)) { Resize $q[0] $q[1]; Start-Sleep -Milliseconds 300; Shown 12 }) -ne ''; Check '4 window sizes' ($bad.Count -eq 0) ($bad -join '; ')
    $bad = @(foreach ($n in 13..16) { Tap 300 200; Resize (1000 + 40 * $n % 200) (800 + $n); Wait { (Title) -match "^step $n\b" } 5 | Out-Null; Shown $n }) -ne ''; Check 'changes while the size changes' ($bad.Count -eq 0) ($bad -join '; ')
    Command 105; Wait { (TabCount) -eq 2 } 5 | Out-Null; Start-Sleep -Milliseconds 700
    Go "http://a.localhost:$port/steps"; Wait { (Title) -match '^step 0' } 10 | Out-Null; $bad = @(Shown 0); Step 1; $bad += Shown 1
    $tabs = [U]::Under($script:main, 'SysTabControl32'); Post $tabs 0x0201 1 25 10; Post $tabs 0x0202 0 25 10
    Wait { (Title) -match '^step 16' } 5 | Out-Null; $bad += Shown 16; Step 17; $bad += Shown 17; $bad = @($bad) -ne ''
    Check 'two tabs in turn' ($bad.Count -eq 0) ($bad -join '; ')
    # 9 px outside the box, on its left and above it, and in its middle. In two tabs in turn, with one blur
    # and with three: they use the same surfaces, which once made the drawing process mix up the blurs and the page.
    function Glow($n) { $b = Grab; $ok = $true; $script:seen = @(foreach ($q in @(291, 250), @(400, 191), @(400, 250)) { $c = $b.GetPixel([int]($q[0] * $s), [int]($q[1] * $s)); $c.Name.Substring(2)
        if ($n % 2) { $ok = $ok -and $c.B -gt $c.R + 30 } else { $ok = $ok -and $c.R -gt $c.B + 30 } }) -join '/'; $b.Dispose(); $ok }
    $bad = @(foreach ($k in 0, 1) {
        Tab $k; Start-Sleep -Milliseconds 300
        Go "http://a.localhost:$port/glow?$(1 + 2 * $k)"; Wait { (Title) -match '^glow 0' } 10 | Out-Null; if (-not (Wait { Glow 0 } 3)) { "tab $k, 0: $seen" } }
      foreach ($n in 1..8) { foreach ($k in 0, 1) {
        Tab $k; Wait { (Title) -match "^glow $($n - 1)\b" } 5 | Out-Null
        Tap 100 50; Wait { (Title) -match "^glow $n\b" } 5 | Out-Null; if (-not (Wait { Glow $n } 2)) { "tab $k, ${n}: $seen" }
        if ($n -le 3) { Start-Sleep -Milliseconds 3200 } } })   # unused surfaces go after 3 s
    Check 'blurs in two tabs change with their boxes' ($bad.Count -eq 0) ($bad -join '; ')
    Go "http://a.localhost:$port/churn"
    Check '150 frames come and go' (Wait { (Title) -match '^done 150' } 25) (Title)
  }
  Check 'browser still runs' (-not $script:p.HasExited) ''
} finally { Stop-All $server }
Start-Sleep 2
$dir = [regex]::Escape((Split-Path (Resolve-Path $Exe).Path -Parent))
$engine = [regex]::Escape((Join-Path $repo 'third_party\WebKit\WebKitBuild'))
$crashes = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error'; StartTime = $start } -ErrorAction SilentlyContinue | Where-Object { $_.Message -match $dir -or $_.Message -match $engine })
Check 'no crash in the log of Windows' ($crashes.Count -eq 0) "$($crashes.Count)"
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
if ($results.Values -contains $false) { exit 1 }
