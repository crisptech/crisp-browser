# RAM run for the Crisp shell, matching run-ram.js: the same 20 pages opened one tab at a
# time (New Tab, address bar, Go), whole process tree measured with measure-ram.ps1 after a
# settle, then the 17 oldest tabs closed so 3 stay live. Throwaway profile in trial\profiles.
# About 4 minutes. Writes results\ram-shell.json.
# -RamCap MB passes --ram-cap (0 keeps every tab awake, as before tab sleeping) and writes
# results\ram-shell-cap<MB>.json; without it the browser's default cap applies. -Exe and -Out measure another version and name its file.
param([int]$Settle = 20, [int]$LoadWait = 6, [int]$RamCap = -1, [string]$Exe = '', [string]$Out = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\shell-ram-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

# Same list and order as run-ram.js.
$sites = Get-Content (Join-Path $root 'sites.json') -Raw | ConvertFrom-Json
$urls = @(
  $sites | Where-Object { $_.category -eq 'reading' -and $_.id -ne 'npr-news' }
  $sites | Where-Object { $_.category -eq 'webapps' }
  $sites | Where-Object { @('github-login', 'reddit-login', 'microsoft-login') -contains $_.id }
) | Select-Object -First 20 | ForEach-Object { $_.url }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
}
'@
function Child($main, $cls) { [W]::FindWindowEx($main, [IntPtr]::Zero, $cls, [NullString]::Value) }
function Command($main, $id) { [W]::PostMessage($main, 0x0111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null }
function TabCount($main) { [int][W]::SendMessage((Child $main 'SysTabControl32'), 0x1304, [IntPtr]::Zero, [IntPtr]::Zero) }

$capArg = if ($RamCap -ge 0) { " --ram-cap $RamCap" } else { '' }
$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "about:blank --profile `"$profile\Crisp`"$capArg"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
$t0 = Get-Date
while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
$main = $p.MainWindowHandle

$steps = @()
function Get-TreeRam($label) {
  $tmp = Join-Path $env:TEMP "ram-shell-$PID-$label.json"
  & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'measure-ram.ps1') -RootPid $p.Id -SettleSeconds $Settle -OutJson $tmp | Out-Null
  $m = Get-Content $tmp -Raw | ConvertFrom-Json
  Remove-Item $tmp
  $pages = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='WebKitWebProcess.exe'").Count
  $script:steps += [pscustomobject]@{ label = $label; tabs = (TabCount $main); pageProcesses = $pages; privateWsMB = $m.totalPrivateWorkingSetMB; processes = $m.processCount }
  "{0,-22} tabs={1,-3} page processes={2,-3} {3,6} MB  ({4} processes)" -f $label, (TabCount $main), $pages, $m.totalPrivateWorkingSetMB, $m.processCount
}

Get-TreeRam 'blank'
$edit = Child $main 'Edit'
for ($i = 0; $i -lt $urls.Count; $i++) {
  if ($i -gt 0) { Command $main 105; Start-Sleep -Milliseconds 400 }   # New Tab
  [W]::SendMessage($edit, 0x000C, [IntPtr]::Zero, $urls[$i]) | Out-Null  # WM_SETTEXT
  Command $main 104                                                     # Go
  Start-Sleep -Seconds $LoadWait
  if (@(1, 5, 10, 20) -contains ($i + 1)) { Get-TreeRam "$($i + 1) live" }
}

# Close the 17 oldest: select the first tab, then Close Tab (the next one slides into place).
$tabs = Child $main 'SysTabControl32'
[W]::PostMessage($tabs, 0x0201, [IntPtr]1, [IntPtr]((10 -shl 16) -bor 25)) | Out-Null
[W]::PostMessage($tabs, 0x0202, [IntPtr]::Zero, [IntPtr]((10 -shl 16) -bor 25)) | Out-Null
Start-Sleep -Milliseconds 500
for ($i = 0; $i -lt 17; $i++) { Command $main 106; Start-Sleep -Milliseconds 300 }
Get-TreeRam '20 open, 3 live'

taskkill /PID $p.Id /T /F | Out-Null
$out = Join-Path $root $(if ($Out) { "results\$Out" } elseif ($RamCap -ge 0) { "results\ram-shell-cap$RamCap.json" } else { 'results\ram-shell.json' })
[pscustomobject]@{ engine = 'crisp-shell (WebKit Cairo build)'; when = (Get-Date).ToString('o'); ramCapMB = $(if ($RamCap -ge 0) { $RamCap } else { 'default 1000' }); settleSeconds = $Settle; urls = $urls; steps = $steps } | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 $out
"wrote $out"
