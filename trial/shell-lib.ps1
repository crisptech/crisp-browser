# Shared by page-shell.ps1 and downloads-shell.ps1: starts crisp.exe with a throwaway profile and
# drives it with window messages only (no real mouse or keyboard). Run those scripts through quiet.ps1.
. (Join-Path $PSScriptRoot 'window.ps1')
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public static class U {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool InvalidateRect(IntPtr h, IntPtr rect, bool erase);
  [DllImport("user32.dll")] static extern bool EnumThreadWindows(uint tid, Each f, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Each f, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, StringBuilder l, uint flags, uint ms, out IntPtr r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, string l, uint flags, uint ms, out IntPtr r);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint i, StringBuilder sb, int n, uint flags);
  public static string Class(IntPtr h) { var sb = new StringBuilder(128); GetClassName(h, sb, 128); return sb.ToString(); }
  public static long Send(IntPtr h, uint msg, long w, long l) { IntPtr r; SendMessageTimeoutW(h, msg, (IntPtr)w, (IntPtr)l, 2, 5000, out r); return (long)r; }
  public static string Text(IntPtr h) { var sb = new StringBuilder(2048); IntPtr r; SendMessageTimeoutW(h, 0x000D, (IntPtr)2048, sb, 2, 5000, out r); return sb.ToString(); }
  public static void SetText(IntPtr h, string s) { IntPtr r; SendMessageTimeoutW(h, 0x000C, IntPtr.Zero, s, 2, 5000, out r); }
  // Top-level windows of the browser's window thread, by class (menus and dialogs included).
  public static IntPtr Top(IntPtr main, string cls, string title) {
    uint pid; uint tid = GetWindowThreadProcessId(main, out pid); IntPtr found = IntPtr.Zero;
    EnumThreadWindows(tid, (h, l) => { if (h != main && IsWindowVisible(h) && Class(h) == cls && (string.IsNullOrEmpty(title) || Text(h) == title)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static IntPtr Under(IntPtr h, string cls) { IntPtr found = IntPtr.Zero; EnumChildWindows(h, (c, l) => { if (IsWindowVisible(c) && Class(c) == cls) { found = c; return false; } return true; }, IntPtr.Zero); return found; }
  // The name box of Windows' Save window: the text box that has a text (a search box comes later).
  public static IntPtr NameBox(IntPtr h) { IntPtr found = IntPtr.Zero; EnumChildWindows(h, (c, l) => { if (Class(c) == "Edit" && Text(c) != "") { found = c; return false; } return true; }, IntPtr.Zero); return found; }
  public static string[] Menu(IntPtr w) {
    IntPtr m = (IntPtr)Send(w, 0x01E1, 0, 0); var o = new List<string>();
    for (uint i = 0; i < GetMenuItemCount(m); i++) { var sb = new StringBuilder(256); GetMenuStringW(m, i, sb, 256, 0x400); o.Add(sb.Length == 0 ? "-" : sb.ToString()); }
    return o.ToArray();
  }
}
'@
[U]::SetProcessDPIAware() | Out-Null

$results = [ordered]@{}
function Check($name, $ok, $detail) { $results[$name] = [bool]$ok; "{0,-5} {1}  ({2})" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail }
# Waits until the block gives something true (or the time is up) and returns what it gave last.
# Ends as soon as it happens. Limits of 5 seconds and more are for things that should happen: they get three times as long,
# because a busy PC gives hidden windows little time. Shorter ones are mostly for things that should not.
function Wait([scriptblock]$what, [int]$seconds = 10) {
  $t = Get-Date; if ($seconds -ge 5) { $seconds *= 3 }
  while ($true) { $v = & $what; if ($v -or ((Get-Date) - $t).TotalSeconds -gt $seconds) { return $v }; Start-Sleep -Milliseconds 100 }
}
# `private` ones show folder names of this PC and go to profiles\, which git ignores.
function Shot($h, $name, [switch]$private) {
  if (-not $h -or $h -eq [IntPtr]::Zero) { return }
  $r = New-Object U+R; [U]::GetWindowRect($h, [ref]$r) | Out-Null
  if ($r.Rt -le $r.L -or $r.B -le $r.T) { return }
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [U]::PrintWindow($h, $dc, 2) | Out-Null   # this window only
  $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save((Join-Path $PSScriptRoot "$(if ($private) { 'profiles' } else { 'results' })\$name.png")); $bmp.Dispose()
}
function Window($cls, $title = $null, $seconds = 10) { $h = Wait { $w = [U]::Top($script:main, $cls, $title); if ($w -ne [IntPtr]::Zero) { $w } } $seconds; if ($h) { $h } else { [IntPtr]::Zero } }
# What has the keyboard in the browser: 'page', 'frame' or the number of a control. And what the user holds down, which reaches hidden windows too.
Add-Type 'using System; using System.Runtime.InteropServices; public static class Keyb { [StructLayout(LayoutKind.Sequential)] struct G { public int cb, flags; public IntPtr active, focus, capture, menu, move, caret; public int l, t, r, b; } [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref G g); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p); [DllImport("user32.dll")] static extern short GetAsyncKeyState(int k); public static IntPtr Focus(IntPtr w) { var g = new G(); g.cb = Marshal.SizeOf(g); GetGUIThreadInfo(GetWindowThreadProcessId(w, IntPtr.Zero), ref g); return g.focus; } public static string Held() { var s = ""; for (int k = 8; k < 255; k++) if (GetAsyncKeyState(k) < 0) s += k + " "; return s; } [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h); }'
function Keyboard { $h = [Keyb]::Focus($script:main); if ($h -eq (View)) { 'page' } elseif ($h -eq $script:main) { 'frame' } else { "control $([Keyb]::GetDlgCtrlID($h))" } }
function View { [U]::Under($script:main, 'WebKit2WebViewWindowClass') }
function Title { [U]::Text($script:main) }
# The second part of the status bar, which only its own process can hand out: its text goes into memory there.
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Status {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr size, uint type, uint protect);
  [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr at, IntPtr size, uint type);
  [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr size, out IntPtr n);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  public static string Note(uint pid, IntPtr bar) {
    IntPtr p = OpenProcess(0x0018, false, pid), n; if (p == IntPtr.Zero) return "no access";
    IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)8192, 0x3000, 4);
    long len = (long)SendMessageW(bar, 0x040D, (IntPtr)1, at) & 0xFFFF; var buf = new byte[Math.Min(len, 4000) * 2];
    ReadProcessMemory(p, at, buf, (IntPtr)buf.Length, out n); VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
    return Encoding.Unicode.GetString(buf);
  }
}
'@
function Note { [Status]::Note([uint32]$script:p.Id, [U]::Under($script:main, 'msctls_statusbar32')) }
function TabCount { [int][U]::Send([U]::Under($script:main, 'SysTabControl32'), 0x1304, 0, 0) }
function Command($id) { [U]::PostMessage($script:main, 0x0111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null }
function Post($h, $msg, $w, $x, $y) { [U]::PostMessage($h, $msg, [IntPtr]$w, [IntPtr](($y -shl 16) -bor $x)) | Out-Null; Start-Sleep -Milliseconds 60 }
function Click($x, $y) { $v = View; Post $v 0x0200 0 $x $y; Post $v 0x0201 1 $x $y; Post $v 0x0202 0 $x $y }
function RightClick($x, $y) { $v = View; Post $v 0x0200 0 $x $y; Post $v 0x0204 2 $x $y; Post $v 0x0205 0 $x $y }
function Key($h, $vk) { [U]::PostMessage($h, 0x0100, [IntPtr]$vk, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 60 }
# Opens an address in the active tab through the address bar.
function Go($url) { [U]::SetText([U]::GetDlgItem($script:main, 110), $url); Command 104 }
# Picks an entry of the open menu with the arrow keys and Enter.
function Pick($menu, $entry) {
  $items = @([U]::Menu($menu) | Where-Object { $_ -ne '-' })
  $at = [array]::IndexOf($items, $entry)
  if ($at -lt 0) { Key $menu 0x1B; return $false }
  for ($i = 0; $i -le $at; $i++) { Key $menu 0x28 }
  Key $menu 0x0D
  $true
}
# Without ad blocking, unless the script sets $filters to a filter list.
function Start-Crisp($exe, $url, $profile, $more = '') {
  New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
  $blocking = if ($script:filters) { "--filters `"$script:filters`"" } else { '--no-block' }
  $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$profile\Crisp`" $blocking $more"
  $psi.UseShellExecute = $false
  $psi.EnvironmentVariables['USERPROFILE'] = $profile
  $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
  $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
  $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
  $script:p = [Diagnostics.Process]::Start($psi)
  Wait { Test-BrowserWindow $script:p } 30 | Out-Null
  $script:main = $script:p.MainWindowHandle
}
function Start-Node($script, $arguments) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $PSScriptRoot $script)`" $arguments"
  $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
  [Diagnostics.Process]::Start($psi)
}
function Stop-All($server) {
  if (-not $script:p.HasExited) { taskkill /PID $script:p.Id /T /F | Out-Null }
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { try { $server.Kill() } catch { } }
}
