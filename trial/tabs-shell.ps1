# Drives the Crisp shell through tabs, a target=_blank link, a page alert and the address
# bar, using window messages only (no real mouse or keyboard). Throwaway profile in
# trial\profiles. Prints each check and writes screenshots to results\tabs-shell-*.png.
# The test pages are written into the profile and served on 127.0.0.1 (serve.js), so the
# screenshots show no local file paths.
param([int]$Settle = 3)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\shell-tabs-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null

Set-Content -Encoding ascii "$site\index.html" @'
<!doctype html>
<html><head><title>Shell test</title>
<style>body{margin:0;font:20px sans-serif} a,button{display:block;width:400px;height:100px;margin:0;font-size:20px}
a{background:#cde;line-height:100px;text-align:center} button{position:absolute;top:150px;left:0}</style></head>
<body><a href="popup.html" target="_blank">open in new tab</a>
<button onclick="alert('hello from the page'); document.title='alert done'">alert</button></body></html>
'@
Set-Content -Encoding ascii "$site\popup.html" '<!doctype html><html><head><title>Popup page</title></head><body style="background:#efe;font:24px sans-serif">This page opened in a new tab.</body></html>'
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
[W]::SetProcessDPIAware() | Out-Null

function Shot($h, $name) {
  if ($h -eq [IntPtr]::Zero) { return }
  $r = New-Object W+R; [W]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [W]::PrintWindow($h, $dc, 2) | Out-Null   # this window only
  $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save((Join-Path $root "results\tabs-shell-$name.png")); $bmp.Dispose()
}
function Title($h) { $sb = New-Object Text.StringBuilder 512; [W]::GetWindowText($h, $sb, 512) | Out-Null; $sb.ToString() }
function Child($main, $cls) { [W]::FindWindowEx($main, [IntPtr]::Zero, $cls, [NullString]::Value) }
function View($main) {
  $h = [IntPtr]::Zero
  while (($h = [W]::FindWindowEx($main, $h, [NullString]::Value, [NullString]::Value)) -ne [IntPtr]::Zero) {
    $sb = New-Object Text.StringBuilder 256; [W]::GetClassName($h, $sb, 256) | Out-Null
    if ($sb.ToString() -like '*WebKit*' -and [W]::IsWindowVisible($h)) { return $h }
  }
  [IntPtr]::Zero
}
function TabCount($main) { [int][W]::SendMessage((Child $main 'SysTabControl32'), 0x1304, [IntPtr]::Zero, [IntPtr]::Zero) }
function Click($h, $x, $y) {
  $l = [IntPtr](($y -shl 16) -bor $x)
  [W]::PostMessage($h, 0x0200, [IntPtr]::Zero, $l) | Out-Null   # WM_MOUSEMOVE
  Start-Sleep -Milliseconds 60
  [W]::PostMessage($h, 0x0201, [IntPtr]1, $l) | Out-Null   # WM_LBUTTONDOWN
  Start-Sleep -Milliseconds 60
  [W]::PostMessage($h, 0x0202, [IntPtr]::Zero, $l) | Out-Null # WM_LBUTTONUP
}
function Command($main, $id) { [W]::PostMessage($main, 0x0111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null }

$results = [ordered]@{}
function Check($name, $ok, $detail) { $results[$name] = $ok; "{0,-5} {1}  ({2})" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail }

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$page`" --profile `"$profile\Crisp`""
$psi.UseShellExecute = $false
foreach ($k in 'USERPROFILE') { $psi.EnvironmentVariables[$k] = $profile }
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
$t0 = Get-Date
while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
$main = $p.MainWindowHandle
Start-Sleep -Seconds $Settle
Check 'loads local page' ((Title $main) -eq 'Shell test - Crisp') (Title $main)

# 1. alert() shows a message box; OK lets the page continue.
Click (View $main) 100 200
$box = [IntPtr]::Zero; $t1 = Get-Date
while ($box -eq [IntPtr]::Zero -and ((Get-Date) - $t1).TotalSeconds -lt 10) { Start-Sleep -Milliseconds 100; $box = [W]::FindWindow('CrispAsk', [NullString]::Value) }
$boxTitle = Title $box
if ($box -ne [IntPtr]::Zero) { Shot $box 'alert'; [W]::PostMessage($box, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
Start-Sleep -Seconds 1
Check 'alert box' ($boxTitle -like 'Message from 127.0.0.1:*' -and (Title $main) -eq 'alert done - Crisp') "box=$box, title=$(Title $main)"

# 2. target=_blank link opens a new, active tab.
$v = View $main
Click $v 100 50
Start-Sleep -Seconds $Settle
Shot $main 'popup'
Check 'link opens new tab' ((TabCount $main) -eq 2 -and (Title $main) -eq 'Popup page - Crisp') "tabs=$(TabCount $main), title=$(Title $main)"

# 3. Close Tab returns to the first page.
Command $main 106
Start-Sleep -Seconds 1
Check 'close tab' ((TabCount $main) -eq 1 -and (Title $main) -eq 'alert done - Crisp') "tabs=$(TabCount $main), title=$(Title $main)"

# 4. New Tab, type an address, Go.
Command $main 105
Start-Sleep -Milliseconds 500
[W]::SendMessage((Child $main 'Edit'), 0x000C, [IntPtr]::Zero, 'example.com') | Out-Null  # WM_SETTEXT
Command $main 104
Start-Sleep -Seconds ($Settle + 2)
Shot $main 'address'
Check 'new tab + address bar' ((TabCount $main) -eq 2 -and (Title $main) -eq 'Example Domain - Crisp') "tabs=$(TabCount $main), title=$(Title $main)"

# 5. Clicking the first tab in the tab strip switches back to it.
Click (Child $main 'SysTabControl32') 25 10
Start-Sleep -Seconds 1
Shot $main 'switch'
Check 'switch tab' ((Title $main) -eq 'alert done - Crisp') "title=$(Title $main)"

& $guard inspect --pid $p.Id --json (Join-Path $root 'results\tabs-shell.json') | Select-String 'memory:'
taskkill /PID $p.Id /T /F | Out-Null
$server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
$pass = @($results.Values | Where-Object { $_ }).Count
"$pass of $($results.Count) checks passed"
