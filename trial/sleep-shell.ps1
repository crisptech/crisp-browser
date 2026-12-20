# Checks tab sleeping in the Crisp shell. With --ram-cap 1 every background tab is over the
# cap, so it sleeps at the first memory check (every 5 seconds) after 10 seconds in the
# background:
#   1. a page with two history entries, scrolled down, goes to the background;
#   2. a second tab plays a looping tone at volume 0.001 (inaudible), a third tab is shown;
#   3. the first tab's page process ends, the playing tab's does not, through 3 checks;
#   4. selecting the first tab again brings back its page, history and scroll position.
# Prints each check and the wake time; writes results\sleep-shell.json. About 40 seconds.
# Pages are served on 127.0.0.1 (serve.js); throwaway profile in trial\profiles.
param([int]$TimeoutSeconds = 20)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\sleep-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null

# first.html moves on to long.html, so the tab has two history entries. long.html scrolls to
# 2000 px on a normal visit; when it comes back from history it reports how it came back.
Set-Content -Encoding ascii "$site\first.html" "<!doctype html><title>first</title><script>setTimeout(() => location = 'long.html', 300);</script>"
Set-Content -Encoding ascii "$site\long.html" @'
<!doctype html><title>long</title><body style="margin:0"><div style="height:6000px;background:linear-gradient(#cde,#edc)"></div>
<script>
addEventListener('load', () => {
  const type = performance.getEntriesByType('navigation')[0].type;
  if (type === 'navigate') { scrollTo(0, 2000); document.title = 'long ready'; }
  else {
    // WebKit puts the scroll position back around the end of the load: wait up to 3 s for it.
    const t0 = performance.now();
    const poll = () => {
      const ms = Math.round(performance.now() - t0);
      if (scrollY > 0 || ms >= 3000) document.title = 'restored ' + type + ' y=' + Math.round(scrollY) + ' after=' + ms + ' len=' + history.length;
      else setTimeout(poll, 20);
    };
    poll();
  }
});
</script></body>
'@
Set-Content -Encoding ascii "$site\other.html" '<!doctype html><title>other</title><p>The third tab.</p>'
Copy-Item (Join-Path $root 'media\colors.mp4') $site
Set-Content -Encoding ascii "$site\sound.html" @'
<!doctype html><title>sound</title><video id="c" src="colors.mp4" width="320" loop></video>
<script>
c.volume = 0.001;
c.addEventListener('playing', () => document.title = 'playing');
c.play().catch(e => document.title = 'play refused ' + e.name);
</script>
'@
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class S {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
}
'@
function Title($h) { $sb = New-Object Text.StringBuilder 512; [S]::GetWindowText($h, $sb, 512) | Out-Null; $sb.ToString() -replace ' - Crisp$', '' }
function Child($main, $cls) { [S]::FindWindowEx($main, [IntPtr]::Zero, $cls, [NullString]::Value) }
function Command($main, $id) { [S]::PostMessage($main, 0x0111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null }
function Click($h, $x, $y) {
  $l = [IntPtr](($y -shl 16) -bor $x)
  [S]::PostMessage($h, 0x0201, [IntPtr]1, $l) | Out-Null   # WM_LBUTTONDOWN
  Start-Sleep -Milliseconds 60
  [S]::PostMessage($h, 0x0202, [IntPtr]::Zero, $l) | Out-Null # WM_LBUTTONUP
}
function PageProcesses($crisp) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$crisp AND Name='WebKitWebProcess.exe'").Count }
function WaitFor($what, [scriptblock]$test) {
  $t0 = Get-Date
  while (((Get-Date) - $t0).TotalSeconds -lt $TimeoutSeconds) {
    if (& $test) { return [int]((Get-Date) - $t0).TotalMilliseconds }
    Start-Sleep -Milliseconds 50
  }
  "  timed out waiting for $what"
  -1
}
$results = [ordered]@{}
function Check($name, $ok, $detail) { $results[$name] = [ordered]@{ ok = [bool]$ok; detail = "$detail" }; "{0,-5} {1}  ({2})" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $name, $detail }

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$base/first.html`" --profile `"$profile\Crisp`" --no-block --ram-cap 1"
$psi.UseShellExecute = $false
foreach ($k in @{ USERPROFILE = $profile; LOCALAPPDATA = "$profile\AppData\Local"; APPDATA = "$profile\AppData\Roaming"; TEMP = "$profile\Temp"; TMP = "$profile\Temp" }.GetEnumerator()) { $psi.EnvironmentVariables[$k.Key] = $k.Value }
$p = [Diagnostics.Process]::Start($psi)
try {
  $t0 = Get-Date
  while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
  $main = $p.MainWindowHandle
  $tabs = Child $main 'SysTabControl32'
  $back = Child $main 'Button'   # the first button is Back

  WaitFor 'the long page' { (Title $main) -eq 'long ready' } | Out-Null
  $before = PageProcesses $p.Id
  foreach ($page in 'sound', 'other') {
    Command $main 105                                                       # New Tab
    Start-Sleep -Milliseconds 400
    [S]::SendMessage((Child $main 'Edit'), 0x000C, [IntPtr]::Zero, "$base/$page.html") | Out-Null
    Command $main 104                                                       # Go
    WaitFor "the $page tab" { (Title $main) -eq $(if ($page -eq 'sound') { 'playing' } else { 'other' }) } | Out-Null
  }
  # The first tab sleeps; the playing tab and the shown tab keep their page processes.
  $sleepMs = WaitFor 'the first tab to sleep' { (PageProcesses $p.Id) -eq 2 }
  Check 'background tab sleeps' ($sleepMs -ge 0) "page processes for 3 tabs: $(PageProcesses $p.Id) (1 tab open: $before); after $sleepMs ms"
  Start-Sleep -Milliseconds (3 * 5000)                                      # 3 more memory checks
  $after = PageProcesses $p.Id
  Check 'playing tab stays awake' ($after -eq 2) "page processes after 3 more checks: $after (expected 2: playing tab and shown tab)"

  Click $tabs 25 10                                                         # select the first tab
  $wakeMs = WaitFor 'the first tab to wake' { (Title $main) -like 'restored*' }
  $title = Title $main
  Check 'wakes with its page' ($title -like 'restored *') "title: $title; $wakeMs ms after selecting it until the page reported (after= is how long past its load event the scroll position arrived)"
  Check 'scroll position kept' ($title -match ' y=2000 ') $title
  Check 'history kept' (($title -match ' len=2$') -and [S]::IsWindowEnabled($back)) "history entries in the title; Back button enabled: $([S]::IsWindowEnabled($back))"
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
}
$pass = @($results.Values | Where-Object { $_.ok }).Count
[ordered]@{ when = (Get-Date).ToString('o'); sleepMs = $sleepMs; wakeMs = $wakeMs; checks = $results } | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $root 'results\sleep-shell.json')
"$pass of $($results.Count) checks passed"
if ($pass -ne $results.Count) { exit 1 }
