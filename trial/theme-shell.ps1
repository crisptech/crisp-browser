# Checks Crisp's own title bar, the light and dark theme, the keyboard in the toolbar, message boxes
# and the new tab page. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\theme-shell.ps1
# Profile and pages are made up, in a throwaway folder in TEMP. About 1 minute.
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
Add-Type @'
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct INFO { public int cb, flags; public IntPtr active, focus, capture, menu, move, caret; public int l, t, r, b; }
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref INFO i);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetMenuState(IntPtr m, uint i, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetSubMenu(IntPtr m, int i);
  [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  // Brightest of 9 points of a window, 0 to 1, drawn into a small bitmap so it takes a few ms.
  public static float Peak(IntPtr h, int w, int ht) {
    using (var b = new Bitmap(w, ht)) {
      using (var g = Graphics.FromImage(b)) { var dc = g.GetHdc(); PrintWindow(h, dc, 2); g.ReleaseHdc(dc); }
      float max = 0;
      for (int y = 1; y < 4; y++) for (int x = 1; x < 4; x++) max = Math.Max(max, b.GetPixel(w * x / 4, 200 + (ht - 260) * y / 4).GetBrightness());
      return max;
    }
  }
  public static IntPtr Focus(uint tid) { var i = new INFO(); i.cb = Marshal.SizeOf(i); GetGUIThreadInfo(tid, ref i); return i.focus; }
  // Share of pixels (every third one each way) that are bright, in percent.
  public static double Bright(string file) {
    using (var b = new Bitmap(file)) {
      long n = 0, hit = 0;
      for (int y = 0; y < b.Height; y += 3) for (int x = 0; x < b.Width; x += 3) { n++; if (b.GetPixel(x, y).GetBrightness() > 0.75f) hit++; }
      return 100.0 * hit / n;
    }
  }
}
'@ -ReferencedAssemblies System.Drawing
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $env:TEMP "crisp-theme-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site | Out-Null
# The title says which colours the page is told to use, and follows a change without a reload.
[IO.File]::WriteAllText("$site\scheme.html", @'
<!DOCTYPE html><meta name="color-scheme" content="light dark"><title>?</title>
<style>:root{color-scheme:light dark}body{height:3000px;font:16px sans-serif}</style>
<p>A page that has both looks. <a href="#a" id="first">First link</a> <a href="#b" id="last">Last link</a>
<script>
const m = matchMedia('(prefers-color-scheme: dark)');
const say = () => document.title = (m.matches ? 'dark' : 'light') + (document.activeElement.id ? ' ' + document.activeElement.id : '');
m.addEventListener('change', say); document.addEventListener('focusin', say); document.addEventListener('focusout', () => setTimeout(say)); say();
</script>
'@)
[IO.File]::WriteAllText("$site\box.html", "<!DOCTYPE html><title>box</title><script>onload = () => setTimeout(() => { document.title = 'said ' + confirm('Shall we?\nReally?'); }, 200)</script>")
[IO.File]::WriteAllText("$site\plain.html", '<!DOCTYPE html><title>plain page</title><p>Nothing here.')
$server = Start-Node 'serve.js' "`"$site`""
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

function Rect($h) { $r = New-Object U+R; [U]::GetWindowRect($h, [ref]$r) | Out-Null; $r }
function Hit($h, $x, $y) { [int][U]::Send($h, 0x0084, 0, (($y -shl 16) -bor ($x -band 0xFFFF))) }
# Where a title bar button is: the middle of the points that Windows is told are that button.
function Find-Button($h, $what) {
  $r = Rect $h; $y = $r.T + 12
  if ([T]::IsZoomed($h)) { $y = $r.T + 20 }
  $xs = @(for ($x = $r.Rt - 1; $x -gt $r.Rt - 160; $x -= 2) { if ((Hit $h $x $y) -eq $what) { $x } })
  $xs.Count * 2
}
function Press-Title($h, $what) {
  [U]::PostMessage($h, 0x00A1, [IntPtr]$what, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 100
  [U]::PostMessage($h, 0x0202, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 400
}
function Focused { $q = [uint32]0; $tid = [U]::GetWindowThreadProcessId($script:main, [ref]$q); $h = [T]::Focus($tid); if ($h -eq (View)) { 'page' } else { [T]::GetDlgCtrlID($h) } }
function Press-Key($vk) { $q = [uint32]0; $tid = [U]::GetWindowThreadProcessId($script:main, [ref]$q); Key ([T]::Focus($tid)) $vk; Start-Sleep -Milliseconds 150 }
function Item($id) { [U]::GetDlgItem($script:main, $id) }
function Bright($name) { [math]::Round([T]::Bright((Join-Path $PSScriptRoot "results\$name.png")), 1) }
function Close($w) { if ($w -ne [IntPtr]::Zero) { [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 300 } }
function Shots($look) {
  $script:shares = [ordered]@{}
  foreach ($w in @(@(132, 'CrispBookmarks', 'bookmarks'), @(133, 'CrispHistory', 'history'), @(127, 'CrispDownloads', 'downloads'), @(107, 'CrispDashboard', 'dashboard'), @(131, 'CrispAsk', 'box'))) {
    Command $w[0]
    $h = Window $w[1] $null 5
    Start-Sleep -Milliseconds $(if ($w[2] -eq 'dashboard') { 3500 } else { 500 })
    $name = "theme-shell-$look-$($w[2])"
    if ($w[2] -eq 'history') { $l = [U]::GetDlgItem($h, 320); Key $l 0x24; Key $l 0x20; Start-Sleep -Milliseconds 200 }
    Shot $h $name
    $script:shares[$w[2]] = Bright $name
    if ($w[2] -eq 'box') { [U]::PostMessage($h, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null } else { Close $h }
    Start-Sleep -Milliseconds 300
  }
}

try {
  Start-Crisp $Exe "$base/scheme.html" $profile
  Wait { (Title) -match '^(light|dark) - Crisp' } 15 | Out-Null

  # The title bar.
  $r = Rect $main
  $wide = @(8, 9, 20 | ForEach-Object { Find-Button $main $_ })
  Check 'minimize, maximize and close are in the title bar' (@($wide | Where-Object { $_ -ge 18 }).Count -eq 3) "widths $($wide -join ', ')"
  $spots = @((Hit $main ($r.L + 300) ($r.T + 14)), (Hit $main ($r.L + 300) ($r.T + 1)), (Hit $main ($r.L + 2) ($r.T + 300)), (Hit $main ($r.L + 300) ($r.T + 60)))
  Check 'the bar moves the window and the edges size it' (($spots -join ' ') -eq '2 12 10 1') "bar $($spots[0]), top edge $($spots[1]), left edge $($spots[2]), below $($spots[3])"
  Press-Title $main 9
  $z = Rect $main
  $corner = Hit $main ($z.Rt - 9) ($z.T + 9)
  Check 'maximize' ([T]::IsZoomed($main) -and $corner -eq 20) "zoomed $([T]::IsZoomed($main)), corner $corner"
  Shot $main 'theme-shell-maximized'
  Press-Title $main 9
  $back = Rect $main
  Check 'restore' (-not [T]::IsZoomed($main) -and $back.L -eq $r.L -and $back.T -eq $r.T -and $back.Rt -eq $r.Rt -and $back.B -eq $r.B) "same place and size"
  Press-Title $main 8
  $min = [T]::IsIconic($main)
  [U]::PostMessage($main, 0x0112, [IntPtr]0xF120, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 400
  Check 'minimize' ($min -and -not [T]::IsIconic($main)) "minimized $min, then back"

  # Light and dark.
  Command 135
  Check 'light: the page is told' (Wait { (Title) -match '^light' } 5) (Title)
  # On the hidden desktop no window is the active one; this only makes it draw its title bar that way.
  [U]::Send($main, 0x0086, 1, 0) | Out-Null; Start-Sleep -Milliseconds 200
  Shot $main 'theme-shell-light'
  Shots 'light'
  $light = $shares
  Command 136
  Check 'dark: the page is told without a reload' (Wait { (Title) -match '^dark' } 5) (Title)
  Start-Sleep -Milliseconds 500
  Shot $main 'theme-shell-dark'
  $m = Bright 'theme-shell-dark'
  Shots 'dark'
  $worst = ($shares.Values | Measure-Object -Maximum).Maximum
  Check 'dark: no bright areas in any window' ($m -lt 4 -and $worst -lt 6) "bright pixels: main $m%, $(($shares.Keys | ForEach-Object { "$_ $($light[$_])% -> $($shares[$_])%" }) -join ', ')"
  $settings = Get-Content (Join-Path $profile 'Crisp\Private\settings.txt') -ErrorAction SilentlyContinue
  Check 'the choice is saved' ($settings -contains 'theme=dark') ($settings -join '; ')

  # Alt and the underlined letter, in a window: to a field, and pressing a button.
  Command 132; $b = Window 'CrispBookmarks' $null 5; Start-Sleep -Milliseconds 300
  $l = [U]::GetDlgItem($b, 320)
  Post $l 0x0201 1 20 60; Post $l 0x0202 0 20 60
  $from = Focused
  [U]::PostMessage($l, 0x0106, [IntPtr]0x73, [IntPtr]0x201F0001) | Out-Null; Start-Sleep -Milliseconds 300
  $to = Focused
  [U]::PostMessage([U]::GetDlgItem($b, 328), 0x0106, [IntPtr]0x69, [IntPtr]0x20170001) | Out-Null
  $d = Window '#32770' $null 5
  Check 'Alt+letter reaches fields and buttons' ($from -eq 320 -and $to -eq 328 -and $d -ne [IntPtr]::Zero) "Alt+S: $from -> $to, Alt+I: '$([U]::Text($d))'"
  Close $d; Start-Sleep -Milliseconds 500; Close $b
  # A new tab must not flash white: looked at again and again from the moment it is asked for.
  $r = Rect $main; $peaks = @(); $t = Get-Date
  Command 105
  while (((Get-Date) - $t).TotalMilliseconds -lt 1200) { $peaks += [T]::Peak($main, ($r.Rt - $r.L), ($r.B - $r.T)) }
  Check 'dark: a new tab does not flash white' (($peaks | Measure-Object -Maximum).Maximum -lt 0.5) "$($peaks.Count) looks, brightest $([math]::Round(($peaks | Measure-Object -Maximum).Maximum, 2)) of 1"
  # The find bar, and more tabs than fit.
  foreach ($i in 1..22) { Command 105; Start-Sleep -Milliseconds 40 }
  Command 120; Start-Sleep -Milliseconds 1200
  Shot $main 'theme-shell-dark-find'
  $m = Bright 'theme-shell-dark-find'
  Check 'dark: find bar and tab arrows too' ($m -lt 4) "bright pixels $m%"
  foreach ($i in 1..23) { Command 106; Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 500

  # The keyboard: from the page through the toolbar and back.
  Go "$base/plain.html"; Wait { (Title) -eq 'plain page - Crisp' } 10 | Out-Null
  Go "$base/scheme.html"; Wait { (Title) -match '^dark' } 10 | Out-Null
  Start-Sleep -Milliseconds 500
  $path = @(Focused)
  foreach ($i in 1..12) { Press-Key 9; Start-Sleep -Milliseconds 150; $path += Focused }
  Check 'Tab goes through page and toolbar' (($path -join ' ') -eq 'page page page 101 103 110 104 105 106 107 108 page page') ($path -join ' ')
  Command 105; Start-Sleep -Milliseconds 700
  Shot $main 'theme-shell-dark-newtab'
  $box = [U]::Text((Item 110)); $status = [U]::Text((Item 112))
  Check 'a new tab: empty address with the keyboard in it, no Reload' ($box -eq '' -and (Focused) -eq 110 -and -not [U]::IsWindowEnabled((Item 103)) -and (Title) -eq 'Crisp') "address '$box', focus $(Focused), Reload on $([U]::IsWindowEnabled((Item 103))), title '$(Title)'"
  # The first thing on the page after the menu button is a recent page: opening it proves the list.
  foreach ($i in 1..6) { Press-Key 9 }
  Press-Key 9
  Press-Key 13
  $opened = Wait { (Title) -match '^(plain page|dark|light)' } 5
  Check 'a new tab lists recent pages that open' ($opened -and [U]::Text((Item 110)) -like "$base/*") "'$(Title)' at '$([U]::Text((Item 110)))'"
  $can = [U]::IsWindowEnabled((Item 101))
  Check 'Back does not lead to the new tab page' (-not $can) "Back on $can"

  # The menu by keyboard.
  $q = [uint32]0; $tid = [U]::GetWindowThreadProcessId($main, [ref]$q)
  [U]::PostMessage([T]::Focus($tid), 0x0104, [IntPtr]0x79, [IntPtr]0x00440001) | Out-Null
  $menu = Window '#32768' $null 5
  $items = @([U]::Menu($menu))
  $hm = [IntPtr][U]::Send($menu, 0x01E1, 0, 0)
  $first = ([T]::GetMenuState($hm, 0, 0x400) -band 0x80) -ne 0
  $at = [array]::IndexOf($items, 'Theme')
  $sub = [T]::GetSubMenu($hm, $at)
  $marked = @(0..2 | Where-Object { [T]::GetMenuState($sub, $_, 0x400) -band 8 })
  Check 'F10 opens the menu on its first entry' ($first -and $items[0] -like 'New tab*') "'$($items[0])' chosen $first, last '$($items[-1])'"
  Check 'the menu shows the theme in use' (($marked -join ' ') -eq '2') "entry $($marked -join ' ') of 0 to 2"
  Shot $menu 'theme-shell-dark-menu'
  Key $menu 0x1B; Start-Sleep -Milliseconds 300

  # A page's question comes in Crisp's own box, with the site in its title.
  Go "$base/box.html"
  $ask = Window 'CrispAsk' $null 10
  $title = [U]::Text($ask); $text = [U]::Text([U]::GetDlgItem($ask, 0xFFFF))
  Shot $ask 'theme-shell-dark-question'
  Check 'a page question names the site' ($title -eq "Question from $($base.Substring(7))" -and $text -eq "Shall we?`r`nReally?") "title names the site, '$($text -replace '\s+', ' ')'"
  # Tab to Cancel, then Enter: presses Cancel, not OK.
  Key ([U]::GetDlgItem($ask, 1)) 9; Start-Sleep -Milliseconds 200
  Key ([U]::GetDlgItem($ask, 2)) 13
  Check 'Enter presses the button that has the keyboard' (Wait { (Title) -eq 'said false - Crisp' } 5) (Title)

  # Error page.
  Go "http://127.0.0.1:6667/"
  Check 'a refused port is explained' (Wait { (Title) -eq 'Not loaded: port not allowed - Crisp' } 10) (Title)
  Shot $main 'theme-shell-dark-error'

  # Larger text, and dark from the start.
  $size = Rect (Item 101)
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Check 'closes cleanly' ($p.WaitForExit(10000) -and $p.ExitCode -eq 0) "exit code $(if ($p.HasExited) { $p.ExitCode })"
  $env:CRISP_TEST_TEXT_SCALE = '150'
  Start-Crisp $Exe "$base/scheme.html" $profile
  Check 'still dark after a restart' (Wait { (Title) -match '^dark' } 10) (Title)
  $big = Rect (Item 101)
  $ratio = ($big.Rt - $big.L) / ($size.Rt - $size.L)
  Check 'Windows'' text size makes the controls larger' ([math]::Abs($ratio - 1.5) -lt 0.05) "150%: buttons $([math]::Round($ratio, 2)) times as wide"
  Shot $main 'theme-shell-large'
  # A bookmark in a folder, then the box again with its list of folders open.
  Command 131; $ask = Window 'CrispAsk' $null 5; Start-Sleep -Milliseconds 300
  [U]::SetText([U]::GetDlgItem($ask, 341), 'Trips / Alps')
  [U]::PostMessage($ask, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 500
  Command 131; $ask = Window 'CrispAsk' $null 5; Start-Sleep -Milliseconds 300
  $folder = [U]::GetDlgItem($ask, 341)
  $n = [U]::Send($folder, 0x0146, 0, 0)
  Check 'the folder box lists the folders there are' ($n -eq 1 -and [U]::Text($folder) -eq 'Trips / Alps') "$n folder, '$([U]::Text($folder))' chosen"
  [U]::Send($folder, 0x014F, 1, 0) | Out-Null; Start-Sleep -Milliseconds 300
  $list = [U]::Top($main, 'ComboLBox', $null)
  Shot $list 'theme-shell-large-folders'
  Shot $ask 'theme-shell-large-box'
} finally {
  Remove-Item Env:CRISP_TEST_TEXT_SCALE -ErrorAction SilentlyContinue
  Stop-All $server
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($profile -like "$env:TEMP\crisp-theme-*") { Remove-Item -LiteralPath $profile -Recurse -Force -ErrorAction SilentlyContinue }
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
