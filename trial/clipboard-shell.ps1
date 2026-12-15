# Checks copy and paste in a page: Ctrl+C from one text box, then Ctrl+V into another, in the
# Crisp shell with a throwaway profile. WebKit's page process opens the Windows clipboard itself,
# so this shows whether its sandbox still allows it. Keys are sent as window messages, with Ctrl
# held only in the browser's input state (no real keyboard input).
# Uses the Windows clipboard: your clipboard text is saved first and put back at the end, and the
# script stops without running if the clipboard holds anything other than text. About 15 seconds.
param([int]$Settle = 3)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'

Add-Type -AssemblyName System.Windows.Forms
$formats = @([Windows.Forms.Clipboard]::GetDataObject().GetFormats() | Where-Object { $_ -notmatch '^(System.String|UnicodeText|Text|OEMText|Locale)$' })
if ($formats.Count) { throw "The clipboard holds more than text ($($formats -join ', ')); copy some text or nothing, then run again." }
$saved = [Windows.Forms.Clipboard]::GetText()

$profile = Join-Path $root "profiles\clipboard-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
$copyToken = "crisp-copy-$(Get-Random)"
$pasteToken = "crisp-paste-$(Get-Random)"
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html>
<html><head><title>Clipboard test</title>
<style>body{margin:0;font:20px sans-serif} textarea{display:block;width:400px;height:100px;margin:0;font-size:20px}</style></head>
<body><textarea id="from">$copyToken</textarea><textarea id="to"></textarea>
<script>
const from = document.getElementById('from'), to = document.getElementById('to');
document.addEventListener('copy', () => setTimeout(() => document.title = 'copied', 0));
to.addEventListener('input', () => document.title = 'pasted:' + to.value);
</script></body></html>
"@
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class C {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr pid);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint from, uint to, bool attach);
  [DllImport("user32.dll")] public static extern bool GetKeyboardState(byte[] state);
  [DllImport("user32.dll")] public static extern bool SetKeyboardState(byte[] state);
}
'@

function Title($h) { $sb = New-Object Text.StringBuilder 512; [C]::GetWindowText($h, $sb, 512) | Out-Null; $sb.ToString() }
function View($main) {
  $h = [IntPtr]::Zero
  while (($h = [C]::FindWindowEx($main, $h, [NullString]::Value, [NullString]::Value)) -ne [IntPtr]::Zero) {
    $sb = New-Object Text.StringBuilder 256; [C]::GetClassName($h, $sb, 256) | Out-Null
    if ($sb.ToString() -like '*WebKit*' -and [C]::IsWindowVisible($h)) { return $h }
  }
  [IntPtr]::Zero
}
function Click($h, $x, $y) {
  $l = [IntPtr](($y -shl 16) -bor $x)
  [C]::PostMessage($h, 0x0200, [IntPtr]::Zero, $l) | Out-Null   # WM_MOUSEMOVE
  Start-Sleep -Milliseconds 60
  [C]::PostMessage($h, 0x0201, [IntPtr]1, $l) | Out-Null        # WM_LBUTTONDOWN
  Start-Sleep -Milliseconds 60
  [C]::PostMessage($h, 0x0202, [IntPtr]::Zero, $l) | Out-Null   # WM_LBUTTONUP
}
# Ctrl+<key> as WebKit sees it: it reads Ctrl with GetKeyState on the browser's window thread,
# so that thread's key state says Ctrl is down while the key message is handled.
function CtrlKey($view, [char]$key, [int]$scan) {
  $theirs = [C]::GetWindowThreadProcessId($view, [IntPtr]::Zero)
  $ours = [C]::GetCurrentThreadId()
  [C]::AttachThreadInput($ours, $theirs, $true) | Out-Null
  try {
    $state = New-Object byte[] 256
    [C]::GetKeyboardState($state) | Out-Null
    $state[0x11] = 0x80; [C]::SetKeyboardState($state) | Out-Null   # VK_CONTROL down
    [C]::PostMessage($view, 0x0100, [IntPtr][int]$key, [IntPtr](1 -bor ($scan -shl 16))) | Out-Null   # WM_KEYDOWN
    Start-Sleep -Milliseconds 300
    [C]::PostMessage($view, 0x0101, [IntPtr][int]$key, [IntPtr]([int64]0xC0000001 -bor ($scan -shl 16))) | Out-Null   # WM_KEYUP
    Start-Sleep -Milliseconds 200
    $state[0x11] = 0; [C]::SetKeyboardState($state) | Out-Null
  } finally {
    [C]::AttachThreadInput($ours, $theirs, $false) | Out-Null
  }
}

$results = [ordered]@{}
function Check($name, $ok, $detail) { $results[$name] = $ok; "{0,-5} {1}  ({2})" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail }

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$page`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
try {
  $t0 = Get-Date
  while ($p.MainWindowHandle -eq 0 -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
  $main = $p.MainWindowHandle
  Start-Sleep -Seconds $Settle
  Check 'loads local page' ((Title $main) -eq 'Clipboard test - Crisp') (Title $main)
  $view = View $main

  # Copy: select the first box's text and press Ctrl+C; the clipboard must then hold it.
  [Windows.Forms.Clipboard]::Clear()
  Click $view 200 50
  CtrlKey $view 'A' 0x1E
  CtrlKey $view 'C' 0x2E
  Start-Sleep -Milliseconds 500
  $got = [Windows.Forms.Clipboard]::GetText()
  Check 'copy (Ctrl+C)' ($got -eq $copyToken) "page title=$(Title $main), clipboard holds the page text: $($got -eq $copyToken)"

  # Paste: put text on the clipboard and press Ctrl+V in the second box.
  [Windows.Forms.Clipboard]::SetText($pasteToken)
  Click $view 200 150
  CtrlKey $view 'V' 0x2F
  Start-Sleep -Milliseconds 800
  Check 'paste (Ctrl+V)' ((Title $main) -eq "pasted:$pasteToken - Crisp") "page title=$(Title $main)"
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
  if ($saved) { [Windows.Forms.Clipboard]::SetText($saved) } else { [Windows.Forms.Clipboard]::Clear() }
}
$pass = @($results.Values | Where-Object { $_ }).Count
"$pass of $($results.Count) checks passed"
