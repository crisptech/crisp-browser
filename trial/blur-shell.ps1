# Checks the cost and the correctness of blurred elements under a playing video (as on YouTube's
# watch page, where the video sits on a blurred copy of its thumbnail). Without compositing, every
# video frame repaints the video's area, which used to blur the backdrop under it again each time.
# A local page (served on 127.0.0.1) loops media/colors.mp4 (muted) at 640x360 over a backdrop
# with filter: blur(15px) that is 40 px larger on each side, next to a second blurred box, a
# blurred box whose child changes and one in normal flow. All blurred elements start yellow and
# turn cyan after 3 s: the window is captured (PrintWindow, this window only) before and after, and
# the yellow and cyan pixels are counted, so a blur result kept too long would show. Then the CPU time of each Crisp process is measured while the video plays.
# -Exe runs another build (e.g. dist\crisp-0.9.2-win64\crisp.exe for the before numbers).
# Throwaway profile. About 30 s.
param([int]$Seconds = 15, [string]$Exe = '', [string]$Label = 'run')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\blur-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
Copy-Item (Join-Path $root 'media\colors.mp4') $site
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html>
<html><head><title>loading</title><style>
body { margin: 0; background: white; }
.yellow { background: rgb(255, 255, 0); }
.cyan { background: rgb(0, 255, 255); }
#backdrop { position: absolute; left: 40px; top: 40px; width: 720px; height: 440px; filter: blur(15px); }
#side { position: absolute; left: 860px; top: 120px; width: 300px; height: 240px; filter: blur(6px); }
#inside { position: absolute; left: 60px; top: 580px; width: 300px; height: 120px; filter: blur(4px); }
#inside div { height: 120px; }
#flow { margin: 580px 0 0 460px; width: 300px; height: 120px; filter: blur(4px); }
video { position: absolute; left: 80px; top: 80px; width: 640px; height: 360px; background: black; }
</style></head><body>
<div id="backdrop" class="yellow"></div>
<div id="side" class="yellow"></div>
<div id="inside"><div id="child" class="yellow"></div></div>
<div id="flow" class="yellow"></div>
<video src="colors.mp4" muted loop autoplay></video>
<script>
const v = document.querySelector('video');
v.addEventListener('playing', () => {
  document.title = 'yellow';
  setTimeout(() => {
    for (const id of ['backdrop', 'side', 'child', 'flow']) document.getElementById(id).className = 'cyan';
    requestAnimationFrame(() => setTimeout(() => document.title = 'cyan', 500));
  }, 3000);
}, { once: true });
</script></body></html>
'@)
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class BW {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
# Counts pixels close to pure yellow and pure cyan in a capture of this window only.
function Measure-Colours([IntPtr]$hwnd, [string]$png) {
  $r = New-Object BW+R
  [BW]::GetWindowRect($hwnd, [ref]$r) | Out-Null
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [BW]::PrintWindow($hwnd, $dc, 2) | Out-Null
  $g.ReleaseHdc($dc); $g.Dispose()
  $yellow = 0; $cyan = 0
  $data = $bmp.LockBits((New-Object Drawing.Rectangle 0, 0, $bmp.Width, $bmp.Height), 'ReadOnly', 'Format32bppArgb')
  $bytes = New-Object byte[] ($data.Stride * $bmp.Height)
  [Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
  $bmp.UnlockBits($data)
  for ($i = 0; $i -lt $bytes.Length; $i += 8) {  # every other pixel is enough
    $b = $bytes[$i]; $gr = $bytes[$i + 1]; $rd = $bytes[$i + 2]
    if ($rd -gt 230 -and $gr -gt 230 -and $b -lt 40) { $yellow++ }
    elseif ($rd -lt 40 -and $gr -gt 230 -and $b -gt 230) { $cyan++ }
  }
  if ($png) { $bmp.Save($png) }
  $bmp.Dispose()
  @{ yellow = $yellow; cyan = $cyan }
}
function Get-Tree([int]$id) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate
  $started = @{}; foreach ($p in $all) { $started[[int]$p.ProcessId] = $p.CreationDate }
  $ids = @($id); $found = $true
  while ($found) {
    $found = $false
    foreach ($p in $all) { if ($ids -contains $p.ParentProcessId -and $ids -notcontains $p.ProcessId -and $p.CreationDate -ge $started[[int]$p.ParentProcessId]) { $ids += $p.ProcessId; $found = $true } }
  }
  $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue } | Where-Object { $_.ProcessName -ne 'conhost' }
}

$psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "`"$page`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
try {
  function Wait-Title([string]$want, [int]$timeout) {
    $t0 = Get-Date
    while (((Get-Date) - $t0).TotalSeconds -lt $timeout) {
      Start-Sleep -Milliseconds 100; $p.Refresh()
      if ($p.MainWindowTitle -clike "$want - *") { return $true }
    }
    $false
  }
  if (-not (Wait-Title 'yellow' 20)) { throw "the video did not start (title '$($p.MainWindowTitle)')" }
  Start-Sleep -Milliseconds 1000
  $before = Measure-Colours $p.MainWindowHandle ''
  if (-not (Wait-Title 'cyan' 10)) { throw "the colours did not change (title '$($p.MainWindowTitle)')" }
  $after = Measure-Colours $p.MainWindowHandle (Join-Path $root 'results\blur-shell.png')

  $procs = @(Get-Tree $p.Id)
  $a = @{}; foreach ($q in $procs) { $q.Refresh(); $a[$q.Id] = $q.TotalProcessorTime.TotalSeconds }
  $w0 = Get-Date
  Start-Sleep -Seconds $Seconds
  $min = ((Get-Date) - $w0).TotalMinutes
  $cpu = [ordered]@{}; $total = 0
  foreach ($q in $procs) {
    try { $q.Refresh(); $used = ($q.TotalProcessorTime.TotalSeconds - $a[$q.Id]) / $min } catch { $used = 0 }
    $cpu[$q.ProcessName] = [Math]::Round($used, 1); $total += $used
  }
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
}
"[$Label] $Exe"
"before the change: yellow $($before.yellow), cyan $($before.cyan) pixels (expected yellow > 0, cyan 0)"
"after the change:  yellow $($after.yellow), cyan $($after.cyan) pixels (expected yellow 0, cyan > 0)"
"CPU seconds per minute while the video plays: total $([Math]::Round($total, 1)); " + (($cpu.Keys | ForEach-Object { "$_ $($cpu[$_])" }) -join ', ')
$ok = $before.yellow -gt 1000 -and $before.cyan -eq 0 -and $after.yellow -eq 0 -and $after.cyan -gt 1000
if ($ok) { 'PASS: blurred elements show their current colour' } else { 'FAIL: a blurred element shows an old colour' }
"screenshot: results\blur-shell.png"
