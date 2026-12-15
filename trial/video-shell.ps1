# Checks that plain video files play in the Crisp shell: a local page (served on 127.0.0.1)
# embeds the two MP4 files that played in the engine trial (MDN and w3schools, muted autoplay)
# and reports each one's playback position after a few seconds. Throwaway profile. About 20 s.
param([int]$PlaySeconds = 8)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\video-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html>
<html><head><title>Video test</title></head><body>
<video id="a" src="https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4" muted autoplay width="320"></video>
<video id="b" src="https://www.w3schools.com/html/mov_bbb.mp4" muted autoplay width="320"></video>
<script>
const state = v => v.error ? 'error' + v.error.code : v.currentTime.toFixed(1);
setTimeout(() => document.title = 'played ' + state(a) + ' ' + state(b), $($PlaySeconds * 1000));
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
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
}
"title: $title"
$times = ($title -replace ' - Crisp$', '' -split ' ')[1..2]
$playing = @($times | Where-Object { $_ -match '^[0-9.]+$' -and [double]$_ -ge 1 }).Count
"$playing of 2 videos played (position after $PlaySeconds s: $($times -join ', '))"
