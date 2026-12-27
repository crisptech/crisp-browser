# Checks full screen: a page or video that asks for it and F11, what ends it, that Crisp always says whose page
# it is, and that the window comes back as it was. Pages are local (daily-server.js), the profile is a throwaway.
#   powershell -File trial\quiet.ps1 -Script trial\fullscreen-shell.ps1 [-Arguments '-Part page|ends']
# The two parts can run side by side, about 40 seconds each. -Exe tests another crisp.exe (a baseline).
param([string]$Exe, [ValidateSet('', 'page', 'ends')][string]$Part = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class F {
  [StructLayout(LayoutKind.Sequential)] public struct M { public int size, L, T, Rt, B, w1, w2, w3, w4; public uint flags; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr m, ref M i);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint what);
  public static M Screen(IntPtr h) { var i = new M(); i.size = Marshal.SizeOf(i); GetMonitorInfoW(MonitorFromWindow(h, 2), ref i); return i; }
}
'@
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\fullscreen-$Part-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$server = Start-Node 'daily-server.js' ''
$ports = $server.StandardOutput.ReadLine() -split ' '
$site = "http://127.0.0.1:$($ports[0])"

function Rect($h) { $r = New-Object U+R; [U]::GetWindowRect($h, [ref]$r) | Out-Null; "$($r.L),$($r.T),$($r.Rt),$($r.B)" }
$screen = $null
function Is-Full { (Rect $main) -eq $script:covers -and -not [U]::IsWindowVisible([U]::GetDlgItem($main, 110)) }
function Is-Back { (Rect $main) -eq $script:before -and [U]::IsWindowVisible([U]::GetDlgItem($main, 110)) }
function Said { [U]::Text([U]::Top($main, 'Static', $null)) }
function Page($path, $ready = 'ready') {
  foreach ($try in 1, 2) { Go "$site$path"; if (Wait { (Title) -eq "$ready - Crisp" } 6) { break } }
  Start-Sleep -Milliseconds 300
}
# Opens a page, clicks it and waits until it is full screen.
function Enter($path) { Page $path; Click 100 100; [bool](Wait { (Is-Full) -and (Title) -like 'in *' } 6) }

try {
  Start-Crisp $Exe "$site/full" $profile
  Wait { (Title) -eq 'ready - Crisp' } 20 | Out-Null; Start-Sleep -Milliseconds 300
  $before = Rect $main; $m = [F]::Screen($main); $covers = "$($m.L),$($m.T),$($m.Rt),$($m.B)"; $size = "$($m.Rt - $m.L)x$($m.B - $m.T)"

  if ($Part -ne 'ends') {
  Page '/auto'; $t = Wait { if ((Title) -match '^(refused|in )') { Title } } 5
  Check 'a page cannot do it without a click' ($t -like 'refused*' -and (Is-Back)) "'$t'"
  $on = Enter '/full'; $said = Said; $note = [U]::Top($main, 'Static', $null)
  Check 'a click fills the screen' ($on -and (Title) -eq "in $size - Crisp") "window $(Rect $main), screen $covers, page '$(Title)'"
  Check 'Crisp says whose page it is, above the page' ($said -eq "127.0.0.1:$($ports[0]) is full screen. Press Esc to leave." -and [F]::GetWindow($note, 4) -eq $main) "'$said'"
  Shot $main 'fullscreen-shell-page'; Shot $note 'fullscreen-shell-note'
  if (-not $on) { Check 'full screen works' $false 'the other checks are left out'; return }
  Post (View) 0x0200 0 400 300
  $gone = Wait { [U]::Top($main, 'Static', $null) -eq [IntPtr]::Zero } 8
  Post (View) 0x0200 0 400 0
  Check 'the note goes, and comes back at the top of the screen' ($gone -and (Wait { Said } 3)) "gone: $gone, then '$(Said)'"
  Key (View) 0x1B; $back = Wait { Is-Back } 5; $t = Wait { if ((Title) -like 'out *') { Title } } 5
  Check 'Esc ends it, and the page never sees the key' ($back -and $t -eq 'out 0 - Crisp' -and [U]::Top($main, 'Static', $null) -eq [IntPtr]::Zero) "window $(Rect $main), was $before, page '$t'"
  Click 100 100; Check 'the same page can ask again' (Wait { (Is-Full) -and (Title) -like 'in *' } 6) "'$(Title)'"
  Key (View) 0x1B; Wait { Is-Back } 5 | Out-Null

  [F]::ShowWindow($main, 3) | Out-Null; Start-Sleep -Milliseconds 500; $big = Rect $main
  $on = Enter '/full'; Key (View) 0x1B; Wait { (Rect $main) -eq $big } 5 | Out-Null
  $same = [F]::IsZoomed($main) -and (Rect $main) -eq $big
  [F]::ShowWindow($main, 9) | Out-Null; Start-Sleep -Milliseconds 300
  Check 'a maximized window comes back maximized' ($on -and $same -and (Is-Back)) "$big, then $(Rect $main)"

  $on = Enter '/video'; Start-Sleep -Milliseconds 500; Shot $main 'fullscreen-shell-video'; Key (View) 0x1B
  Check 'a video fills the screen' ($on -and (Wait { Is-Back } 5)) "in: $on"
  Page '/frame-full'; Click 100 100; $on = Wait { (Is-Full) -and (Title) -like 'in *' } 6; $t = Title; Shot $main 'fullscreen-shell-frame'
  Key (View) 0x1B; $back = Wait { Is-Back } 5; $over = Wait { (Title) -like 'out *' } 5
  Check 'so does a frame of another site' ($on -and $t -eq "in $size - Crisp" -and $back -and $over) "'$t', then '$(Title)'"

  }
  if ($Part -eq 'page') { return }
  # What must end it.
  $on = Enter '/alert'; $box = Window 'CrispAsk' $null 6
  Check 'a message of the page ends it first' ($on -and $box -ne [IntPtr]::Zero -and (Wait { Is-Back } 3)) "window $(Rect $main)"
  if ($box -ne [IntPtr]::Zero) { [U]::PostMessage($box, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
  $on = Enter '/leave'; $t = Wait { (Title) -eq 'Page 8 - Crisp' } 6
  Check 'so does the next page' ($on -and $t -and (Wait { Is-Back } 5)) "'$(Title)' $(Rect $main)"
  $on = Enter '/popup'; Click 200 200; $two = Wait { (TabCount) -eq 2 } 5
  Check 'and a window the page opens' ($on -and $two -and (Wait { Is-Back } 5)) "$(TabCount) tabs"
  Command 106; Wait { (TabCount) -eq 1 } 5 | Out-Null
  $ends = foreach ($c in @(105, 'new tab', ''), @(133, 'History', 'CrispHistory'), @(107, 'dashboard', 'CrispDashboard'), @(120, 'find bar', ''), @(108, 'menu', '#32768')) {
    $on = Enter '/full'; Command $c[0]; $ok = $on -and (Wait { Is-Back } 5); if (-not $ok) { "$($c[1]) (entered: $on, '$(Title)', window enabled: $([U]::IsWindowEnabled($main)))" }
    if ($c[0] -eq 105) { Command 106 }
    if ($c[2]) {
      $h = Window $c[2] $null 5; if ($c[0] -eq 108) { Key $h 0x1B } else { [U]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
      Wait { [U]::Top($main, $c[2], $null) -eq [IntPtr]::Zero } 5 | Out-Null
    }
    Command 123; Start-Sleep -Milliseconds 300
  }
  Check 'and a new tab, History, the dashboard, the find bar and the menu' (-not $ends) "not ended by: $(if ($ends) { $ends -join ', ' } else { 'none' })"

  # F11.
  Page '/full'; Key (View) 0x7A; $on = Wait { Is-Full } 5; $said = Wait { Said } 5
  Check 'F11 fills the screen with any page' ($on -and $said -like '127.0.0.1*Press Esc to leave.') "'$said'"
  Go "http://localhost:$($ports[1])/p/5"; Wait { (Title) -eq 'Page 5 - Crisp' } 8 | Out-Null
  $said = Wait { $s = Said; if ($s -like 'localhost*') { $s } } 5
  Check 'and names the next site too' ($said -and (Is-Full)) "'$said'"
  Key (View) 0x7A; Check 'F11 again ends it' (Wait { Is-Back } 5) "window $(Rect $main)"
  Page '/full'; Key (View) 0x7A; Wait { Is-Full } 5 | Out-Null; Click 100 100; Wait { (Title) -like 'in *' } 5 | Out-Null; Key (View) 0x1B
  $one = Wait { Is-Back } 5; $t = Wait { (Title) -like 'out *' } 5
  Check 'one Esc ends both' ($one -and $t) "'$(Title)'"

  # A password typed and sent over the whole screen: the bar that offers to save it must not be missed.
  Page '/fullform'; Key (View) 0x7A; Wait { Is-Full } 5 | Out-Null
  Click 100 20; foreach ($c in 'ann'.ToCharArray()) { Post (View) 0x0102 ([int]$c) 1 0 }
  Click 100 60; foreach ($c in 'madeup123'.ToCharArray()) { Post (View) 0x0102 ([int]$c) 1 0 }
  Click 100 100; Wait { (Title) -eq 'Page 7 - Crisp' } 8 | Out-Null
  $bar = Wait { [U]::IsWindowVisible([U]::GetDlgItem($main, 143)) } 5
  Check 'the password bar ends it' ($bar -and (Is-Back)) "bar: $bar, '$([U]::Text([U]::GetDlgItem($main, 141)))'"
} finally {
  Stop-All $server
  $n = @($results.Values | Where-Object { $_ }).Count
  "$n of $($results.Count) checks passed"
  [ordered]@{ date = (Get-Date -Format s); passed = $n; total = $results.Count; checks = $results } | ConvertTo-Json | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\fullscreen-shell$(if ($Part) { "-$Part" }).json"), $_) }
  if ($n -ne $results.Count) { exit 1 }
}
