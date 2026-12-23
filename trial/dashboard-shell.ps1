# Checks the privacy dashboard in the real window (about 1.5 minutes):
#  1. the Privacy button opens it and it shows a score, the score parts and the processes;
#  2. its score and process count match crisp-guard run from outside on the same browser;
#  3. the RAM cap set there takes effect (status text) and is saved in the profile;
#  4. Escape closes it and the button opens it again;
#  5. after a restart the saved cap is used; --ram-cap overrides it for one run without saving;
#  6. CPU cost of the 2 s readings: crisp.exe CPU per minute on a blank page, 30 s with the
#     dashboard never opened, then 30 s with it open.
# Writes results\dashboard-shell.json and results\dashboard-shell.png (the dashboard window only).
param([string]$Url = 'https://en.wikipedia.org/wiki/Web_browser')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\dash-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
# Crisp\Private from 0.17.0 on.
function Settings { $p = Join-Path $profile 'Crisp\Private\settings.txt'; if (Test-Path $p) { $p } else { Join-Path $profile 'Crisp\settings.txt' } }

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
  public static string Text(IntPtr h) { var sb = new StringBuilder(4096); SendMessageW(h, 0x000D, (IntPtr)4096, sb); return sb.ToString(); }
}
'@
[D]::SetProcessDPIAware() | Out-Null
$WM_COMMAND = 0x0111; $WM_SETTEXT = 0x000C; $LVM_GETITEMCOUNT = 0x1004
$ID_PRIVACY = 107; $ID_SCORE = 210; $ID_CATEGORIES = 211; $ID_PROCESSES = 212; $ID_CONNECTIONS = 213
$ID_MEMORY = 215; $ID_CAP = 216; $ID_APPLY = 217; $IDCANCEL = 2

# The filter lists the ad blocking tests use, when they are present.
$lists = ''
foreach ($f in 'easylist.txt', 'easyprivacy.txt') {
  $l = Join-Path $repo "third_party\filters\$f"
  if (Test-Path $l) { $lists += " --filters `"$l`"" }
}

function Start-Crisp([string]$extra, [string]$page = $Url) {
  $target = if ($page) { "`"$page`" " } else { '' }
  $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "$target--profile `"$profile\Crisp`"$lists $extra"
  $psi.UseShellExecute = $false
  $psi.EnvironmentVariables['USERPROFILE'] = $profile
  $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
  $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
  $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
  $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
  $p = [Diagnostics.Process]::Start($psi)
  $t0 = Get-Date
  while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
  $p
}
function Stop-Crisp($p) { taskkill /PID $p.Id /T /F | Out-Null; Start-Sleep -Seconds 2 }
function Find-Dashboard($p) {
  for ($i = 0; $i -lt 50; $i++) {
    $h = [D]::FindWindowW('CrispDashboard', [NullString]::Value)
    if ($h -ne [IntPtr]::Zero) { $owner = 0; [D]::GetWindowThreadProcessId($h, [ref]$owner) | Out-Null; if ($owner -eq $p.Id) { return $h } }
    Start-Sleep -Milliseconds 100
  }
  [IntPtr]::Zero
}
function Open-Dashboard($p) {
  [D]::SendMessageW($p.MainWindowHandle, $WM_COMMAND, [IntPtr]$ID_PRIVACY, [IntPtr]::Zero) | Out-Null
  Find-Dashboard $p
}
function Item-Count($dash, $id) { [int][D]::SendMessageW([D]::GetDlgItem($dash, $id), $LVM_GETITEMCOUNT, [IntPtr]::Zero, [IntPtr]::Zero) }
function Wait-Text($dash, $id, $pattern, $seconds = 30) {
  $t0 = Get-Date
  do { $t = [D]::Text([D]::GetDlgItem($dash, $id)); if ($t -match $pattern) { return $t }; Start-Sleep -Milliseconds 200 } while (((Get-Date) - $t0).TotalSeconds -lt $seconds)
  $t
}
function Cpu-Ms($p) { $p.Refresh(); $p.TotalProcessorTime.TotalMilliseconds }

$checks = [ordered]@{}
$facts = [ordered]@{}

# 1 and 2: open, read, compare with crisp-guard from outside.
$p = Start-Crisp ''
# A first start compiles the block lists before it opens the page (about 10 s of processor time).
$t0 = Get-Date
do { Start-Sleep -Milliseconds 500; $p.Refresh() } while ($p.MainWindowTitle -notlike '?* - Crisp' -and ((Get-Date) - $t0).TotalSeconds -lt 60)
Start-Sleep -Seconds 5
$dash = Open-Dashboard $p
$checks.opens = $dash -ne [IntPtr]::Zero
if (-not $checks.opens) { Stop-Crisp $p; throw 'the dashboard did not open' }
$score = Wait-Text $dash $ID_SCORE '^\d+ / 100$'
$memory = Wait-Text $dash $ID_MEMORY 'Cap 1000 MB'
$json = Join-Path $env:TEMP "dash-guard-$PID.json"
& $guard inspect --pid $p.Id --ram-cap-mb 1000 --json $json | Out-Null
$g = Get-Content $json -Raw | ConvertFrom-Json
Remove-Item $json
$score = [D]::Text([D]::GetDlgItem($dash, $ID_SCORE))
$facts.score = $score; $facts.guardScore = $g.score
$facts.memoryLine = $memory
$facts.rows = [ordered]@{ parts = (Item-Count $dash $ID_CATEGORIES); processes = (Item-Count $dash $ID_PROCESSES); connections = (Item-Count $dash $ID_CONNECTIONS) }
$guardProcs = @($g.processes | Where-Object { -not $_.ignored }).Count
$facts.guardProcesses = $guardProcs
$checks.shows_score_parts_processes = ($score -match '^\d+ / 100$') -and $facts.rows.parts -eq 5 -and $facts.rows.processes -ge 2 -and $facts.rows.connections -ge 1
$checks.matches_crisp_guard = ($score -eq "$($g.score) / 100") -and ($facts.rows.processes -eq $guardProcs)

# Screenshot of the dashboard window only.
$r = New-Object D+R
[D]::GetWindowRect($dash, [ref]$r) | Out-Null
$bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
$gr = [Drawing.Graphics]::FromImage($bmp); $dc = $gr.GetHdc()
[D]::PrintWindow($dash, $dc, 2) | Out-Null
$gr.ReleaseHdc($dc); $gr.Dispose()
$png = Join-Path $root 'results\dashboard-shell.png'; $bmp.Save($png); $bmp.Dispose()

# 3: set the cap to 500 MB.
[D]::SendMessageW([D]::GetDlgItem($dash, $ID_CAP), $WM_SETTEXT, [IntPtr]::Zero, '500') | Out-Null
[D]::SendMessageW($dash, $WM_COMMAND, [IntPtr]$ID_APPLY, [IntPtr]::Zero) | Out-Null
$memory = Wait-Text $dash $ID_MEMORY 'Cap 500 MB'
Start-Sleep -Milliseconds 500
$saved = if (Test-Path (Settings)) { (Get-Content (Settings)) -join ' ' } else { '' }
$facts.afterApply = $memory; $facts.settingsFile = $saved
$checks.cap_applies_and_saves = ($memory -match 'Cap 500 MB') -and ($saved -match 'ram-cap-mb=500')

# 4: Escape closes, the button opens again.
[D]::SendMessageW($dash, $WM_COMMAND, [IntPtr]$IDCANCEL, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 300
$closed = -not [D]::IsWindow($dash)
$dash = Open-Dashboard $p
$checks.closes_and_reopens = $closed -and $dash -ne [IntPtr]::Zero
Stop-Crisp $p

# 5 and 6: the saved cap is used after a restart (blank page, which also measures the CPU cost
# of the readings); --ram-cap wins for one run and is not saved.
$p = Start-Crisp '' ''
Start-Sleep -Seconds 10
$c0 = Cpu-Ms $p; $w0 = Get-Date; Start-Sleep -Seconds 30
$closedCpu = ((Cpu-Ms $p) - $c0) / ((Get-Date) - $w0).TotalMinutes
$dash = Open-Dashboard $p
$restart = Wait-Text $dash $ID_MEMORY 'Cap 500 MB'
$c0 = Cpu-Ms $p; $w0 = Get-Date; Start-Sleep -Seconds 30
$openCpu = ((Cpu-Ms $p) - $c0) / ((Get-Date) - $w0).TotalMinutes
$facts.blankPageCpuMsPerMinute = [ordered]@{ dashboardNeverOpened = [int]$closedCpu; dashboardOpen = [int]$openCpu }
Stop-Crisp $p
$p = Start-Crisp '--ram-cap 700'
Start-Sleep -Seconds 4
$dash = Open-Dashboard $p
$override = Wait-Text $dash $ID_MEMORY 'Cap 700 MB'
Stop-Crisp $p
$saved = (Get-Content (Settings)) -join ' '
$facts.afterRestart = $restart; $facts.withOverride = $override
$checks.saved_cap_used_and_override_not_saved = ($restart -match 'Cap 500 MB') -and ($override -match 'Cap 700 MB') -and ($saved -match 'ram-cap-mb=500')

$passed = @($checks.Values | Where-Object { $_ }).Count
$out = [ordered]@{ passed = $passed; of = $checks.Count; checks = $checks; facts = $facts }
$out | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $root 'results\dashboard-shell.json')
foreach ($k in $checks.Keys) { '{0,-40} {1}' -f $k, $(if ($checks[$k]) { 'PASS' } else { 'FAIL' }) }
$facts | ConvertTo-Json -Depth 5
"$passed of $($checks.Count) checks passed; screenshot: $png"
Remove-Item -Recurse -Force $profile -ErrorAction SilentlyContinue
