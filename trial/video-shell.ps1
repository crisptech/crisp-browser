# Checks that plain video files play in the Crisp shell: a local page (served on 127.0.0.1)
# embeds the two MP4 files that played in the engine trial (MDN and w3schools, muted autoplay)
# and reports each one's playback position after a few seconds. A third, local clip
# (media/colors.mp4: red for 2 s, then blue) is drawn to a canvas at 1 s and 3 s, and again
# after it ends and seeks back to 1 s, to prove that decoded frames reach the page; and the window is captured (PrintWindow, this window only) to
# results/video-shell.png. Throwaway profile. About 20 s.
param([int]$PlaySeconds = 8)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\video-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
Copy-Item (Join-Path $root 'media\colors.mp4') $site
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html>
<html><head><title>Video test</title></head><body>
<video id="a" src="https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4" muted autoplay width="320"></video>
<video id="b" src="https://www.w3schools.com/html/mov_bbb.mp4" muted autoplay width="320"></video>
<video id="c" src="colors.mp4" muted autoplay width="320"></video>
<script>
const state = v => v.error ? 'error' + v.error.code : v.currentTime.toFixed(1);
// The colour of the frame on screen: R(ed), B(lue), K (black or nothing drawn) or ?.
const colour = () => {
  const canvas = document.createElement('canvas'); canvas.width = 32; canvas.height = 24;
  const g = canvas.getContext('2d'); g.drawImage(c, 0, 0, 32, 24);
  const [r, gr, b] = g.getImageData(16, 12, 1, 1).data;
  return r > 150 && gr < 90 && b < 90 ? 'R' : b > 150 && r < 90 && gr < 90 ? 'B' : r + gr + b < 60 ? 'K' : '?';
};
let colours = '';
const sample = t => { if (c.currentTime >= t) colours += colour(); else setTimeout(() => sample(t), 50); };
let started = false;
c.addEventListener('playing', () => { if (!started) { started = true; sample(1); sample(3); } });
// At the end: seek back into the red part and check the frame shown while paused.
c.addEventListener('ended', () => { c.addEventListener('seeked', () => colours += colour(), { once: true }); c.currentTime = 1; });
setTimeout(() => document.title = 'played ' + state(a) + ' ' + state(b) + ' ' + state(c) + ' ' + (colours || '-'), $($PlaySeconds * 1000));
</script></body></html>
"@
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$page`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
try {
  $title = ''
  $t0 = Get-Date
  while (((Get-Date) - $t0).TotalSeconds -lt ($PlaySeconds + 15)) {
    Start-Sleep -Milliseconds 250; $p.Refresh(); $title = $p.MainWindowTitle
    if ($title -clike 'played *') { break }
  }
  Add-Type -AssemblyName System.Drawing
  Add-Type @'
using System; using System.Runtime.InteropServices;
public static class VW {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
  $r = New-Object VW+R
  [VW]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
  # PrintWindow captures only this window, never other windows or the desktop.
  $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
  $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
  [VW]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null
  $g.ReleaseHdc($dc); $g.Dispose()
  $png = Join-Path $root 'results\video-shell.png'; $bmp.Save($png); $bmp.Dispose()
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
}
"title: $title"
$fields = $title -replace ' - Crisp$', '' -split ' '
$times = $fields[1..2]
$playing = @($times | Where-Object { $_ -match '^[0-9.]+$' -and [double]$_ -ge 1 }).Count
"$playing of 2 videos played (position after $PlaySeconds s: $($times -join ', '))"
"local clip: position $($fields[3]), frames drawn: $($fields[4]) (expected RBR: red at 1 s, blue at 3 s, red after seeking back to 1 s at the end)"
"screenshot: results\video-shell.png"
