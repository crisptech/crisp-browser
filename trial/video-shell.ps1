# Checks that plain video files play in the Crisp shell: a local page (served on 127.0.0.1)
# embeds the two MP4 files that played in the engine trial (MDN and w3schools, muted autoplay)
# and reports each one's playback position after a few seconds. A third, local clip
# (media/colors.mp4: red for 2 s, then blue) is drawn to a canvas at 1 s and 3 s, and again
# after it ends and seeks back to 1 s, to prove that decoded frames reach the page. A fourth clip,
# media/colors.webm (the same colours, VP9 video and Opus sound), is checked the same way, and the page
# reports what canPlayType says for codecs Windows has (VP9 + Opus), for one it has no decoder for
# (H.266/VVC in MP4), and for a type without codecs, plus how long the first answer took. A fifth
# video plays the same colours through Media Source Extensions, as YouTube does: fragmented MP4
# (media/colors-v.mp4, H.264 with B-frames, and media/colors-a.mp4, AAC) fetched and appended in
# 4 KB pieces to two SourceBuffers, then started with play(); it is checked the same way, and the page reports what
# MediaSource.isTypeSupported says for H.264, AAC and H.266. The window is captured (PrintWindow,
# this window only) to results/video-shell.png. Throwaway profile. About 20 s.
param([int]$PlaySeconds = 8, [string]$Exe = '')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\video-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
Copy-Item (Join-Path $root 'media\colors.mp4'), (Join-Path $root 'media\colors.webm'), (Join-Path $root 'media\colors-v.mp4'), (Join-Path $root 'media\colors-a.mp4') $site
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html>
<html><head><title>Video test</title><script>
// Before any video element exists, so the first answer includes finding the decoders.
const t0 = performance.now();
const probe = document.createElement('video');
const can = t => probe.canPlayType(t) || 'no';
const answers = [can('video/webm; codecs="vp9, opus"'), can('video/mp4; codecs="vvc1.1.L51.CQA.O1+3"'), can('video/webm')];
const firstAnswerMs = (performance.now() - t0).toFixed(1);
</script></head><body>
<video id="a" src="https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4" muted autoplay width="320"></video>
<video id="b" src="https://www.w3schools.com/html/mov_bbb.mp4" muted autoplay width="320"></video>
<video id="c" src="colors.mp4" muted autoplay width="320"></video>
<video id="d" src="colors.webm" muted autoplay width="320"></video>
<video id="e" muted width="320"></video>
<script>
// Media Source: the page fetches the segments and appends them itself, in small pieces.
const mseTypes = ['video/mp4; codecs="avc1.4D400D"', 'audio/mp4; codecs="mp4a.40.2"', 'video/mp4; codecs="vvc1.1.L51.CQA.O1+3"'];
let mse = typeof MediaSource === 'undefined' ? 'none' : mseTypes.map(t => MediaSource.isTypeSupported(t) ? 'yes' : 'no').join(',');
if (typeof MediaSource !== 'undefined') {
  const source = new MediaSource();
  e.src = URL.createObjectURL(source);
  source.addEventListener('sourceopen', async () => {
    const feed = async (type, url) => {
      const buffer = source.addSourceBuffer(type);
      const data = new Uint8Array(await (await fetch(url)).arrayBuffer());
      for (let i = 0; i < data.length; i += 4096) {
        buffer.appendBuffer(data.subarray(i, i + 4096));
        await new Promise((resolve, reject) => { buffer.addEventListener('updateend', resolve, { once: true }); buffer.addEventListener('error', reject, { once: true }); });
      }
    };
    try {
      await Promise.all([feed(mseTypes[0], 'colors-v.mp4'), feed(mseTypes[1], 'colors-a.mp4')]);
      source.endOfStream();
      // Started from script, as YouTube does: with autoplay, the readyState climb after the seek
      // back from the end would start it again (the autoplay flag stays set after 'ended').
      e.play();
    } catch (error) { mse += ',append-failed'; }
  }, { once: true });
}
const state = v => v.error ? 'error' + v.error.code : v.currentTime.toFixed(1);
// The colour of the frame on screen: R(ed), B(lue), K (black or nothing drawn) or ?.
const colour = v => {
  const canvas = document.createElement('canvas'); canvas.width = 32; canvas.height = 24;
  const g = canvas.getContext('2d'); g.drawImage(v, 0, 0, 32, 24);
  const [r, gr, b] = g.getImageData(16, 12, 1, 1).data;
  return r > 150 && gr < 90 && b < 90 ? 'R' : b > 150 && r < 90 && gr < 90 ? 'B' : r + gr + b < 60 ? 'K' : '?';
};
const colours = { c: '', d: '', e: '' };
const watch = v => {
  const sample = t => { if (v.currentTime >= t) colours[v.id] += colour(v); else setTimeout(() => sample(t), 50); };
  let started = false;
  v.addEventListener('playing', () => { if (!started) { started = true; sample(1); sample(3); } });
  // At the end: seek back into the red part and check the frame shown while paused.
  v.addEventListener('ended', () => { v.addEventListener('seeked', () => colours[v.id] += colour(v), { once: true }); v.currentTime = 1; });
};
watch(c); watch(d); watch(e);
setTimeout(() => document.title = 'played ' + state(a) + ' ' + state(b) + ' ' + state(c) + ' ' + (colours.c || '-') + ' ' + state(d) + ' ' + (colours.d || '-')
  + ' ' + answers.join(' ') + ' ' + firstAnswerMs + ' ' + state(e) + ' ' + (colours.e || '-') + ' ' + mse, $($PlaySeconds * 1000));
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
"local WebM (VP9 + Opus): position $($fields[5]), frames drawn: $($fields[6]) (expected RBR)"
"canPlayType: WebM VP9 + Opus '$($fields[7])', MP4 H.266 '$($fields[8])', WebM without codecs '$($fields[9])' (3 answers in $($fields[10]) ms)"
"Media Source (H.264 + AAC, appended in 4 KB pieces): position $($fields[11]), frames drawn: $($fields[12]) (expected RBR); isTypeSupported H.264,AAC,H.266: $($fields[13]) (expected yes,yes,no)"
"screenshot: results\video-shell.png"
