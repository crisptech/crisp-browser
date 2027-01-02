# Checks Web Audio (webaudio-page.html): tones, spectrum, echo, sound files, sound from a place in space, the page's own
# sound code, nothing before the first click, videos through Web Audio, and that a page hears nothing of another site's video.
# What comes out is read from Windows' volume mixer (meter.ps1). A second browser checks that a tab that plays stays awake.
# -Part sound needs an engine built with trial\engine-hooks.py on: -Seconds of a tone are recorded on their way to the
# sound card, and the gaps and the delay counted; then the sound card is taken away. Results: results\webaudio-shell*.json.
# Throwaway profile, about 60 s. Start it through quiet.ps1. -Exe checks another copy of Crisp.
param([string]$Exe, [ValidateSet('page', 'sound', 'quiet')][string]$Part = 'page', [int]$Seconds = 60, [string]$Label = '')
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
. (Join-Path $PSScriptRoot 'meter.ps1')
$exe = if ($Exe) { $Exe } else { Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\webaudio-$PID-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'; $log = Join-Path $profile 'requests.txt'
New-Item -ItemType Directory -Force $site | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'media\*') $site; Copy-Item (Join-Path $PSScriptRoot 'webaudio-page.html') "$site\index.html"
$start = @'
<!doctype html><title>start</title><p>A quiet tone after a click.</p><script>
addEventListener('click', () => { const c = new AudioContext(), o = new OscillatorNode(c, { frequency: 440 }); o.connect(new GainNode(c, { gain: 0.001 })).connect(c.destination); o.start(); window.c = c;
  setInterval(() => document.title = `${c.state} ${c.currentTime.toFixed(1)}`, 500); });
document.title = 'click me';
</script>
'@
Set-Content -Encoding ascii "$site\tone.html" $start
Set-Content -Encoding ascii "$site\quiet.html" "<!doctype html><title>start</title><script>addEventListener('click', () => { window.c = new AudioContext(); setTimeout(() => document.title = c.state, 1000); }); document.title = 'click me';</script>"
Set-Content -Encoding ascii "$site\other.html" '<!doctype html><title>other</title><p>Another tab.</p>'
$server = Start-Node 'serve.js' "`"$site`" `"$log`""; $port = $server.StandardOutput.ReadLine()
$second = Start-Node 'serve.js' "`"$site`""; $otherPort = $second.StandardOutput.ReadLine()
function PageProcesses { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id) AND Name='WebKitWebProcess.exe'").Count }
function Stop-Crisp { if (-not $script:p.HasExited) { taskkill /PID $script:p.Id /T /F | Out-Null } }
$peak = @{}
# Reads the meter until the title is one of the given ones, and keeps the loudest value for each title.
function Listen([string[]]$until, [int]$limit) {
  $t0 = Get-Date
  while (((Get-Date) - $t0).TotalSeconds -lt $limit) {
    $now = (Title) -replace ' - Crisp$', ''; $value = [AudioMeter]::Peaks()[[uint32]$script:p.Id]
    if ($now -eq ((Title) -replace ' - Crisp$', '')) { $peak[$now] = [Math]::Max([double]$peak[$now], [double]$value) }
    if ($until -contains $now) { return $now }
    Start-Sleep -Milliseconds 20
  }
  "time is up at '$now'"
}
try {
  if ($Part -eq 'page') {
    Start-Crisp $exe "http://127.0.0.1:$port/index.html?other=$otherPort" "$profile\one"
    $at = Listen 'click me' 120
    Start-Sleep -Milliseconds 300
    $peak['before the click'] = ($peak.Values | Measure-Object -Maximum).Maximum
    Click 40 60
    $end = Listen 'done' 120
    Shot $script:main "webaudio-shell$Label"
    Stop-Crisp
    $said = @{}
    foreach ($line in Get-Content $log) { if ($line -match '^/r/([^/]+)/(ok|no)/(.*)$') { $said[$Matches[1]] = @(($Matches[2] -eq 'ok'), [Uri]::UnescapeDataString($Matches[3])) } }
    foreach ($name in 'tone', 'spectrum', 'echo', 'file-wav', 'file-mp3', 'file-m4a', 'file-flac', 'file-ogg', 'file-vorbis', 'file-webm', 'file-broken', 'files-damaged', 'space', 'worklet', 'no-click', 'click', 'same-for-all', 'video', 'video-mse', 'element-whole', 'other-site', 'other-site-redirect', 'other-site-allowed', 'own-site-redirect', 'many') {
      if ($said[$name]) { Check $name $said[$name][0] $said[$name][1] } else { Check $name $false "no answer ($at, $end)" }
    }
    $f = { param($key) ([double]$peak[$key]).ToString('0.00000', [Globalization.CultureInfo]::InvariantCulture) }
    Check 'mixer-silent-before' ($end -eq 'done' -and $peak['before the click'] -eq 0) "loudest value before the click $(& $f 'before the click')"
    Check 'mixer-tone' ([Math]::Abs([double]$peak['tone'] - 0.001) -lt 0.0001) "a tone of 0.001 arrives as $(& $f 'tone')"
    Check 'mixer-video' ($peak['video'] -gt 0.001 -and $peak['video'] -lt 0.002) "the video's 0.13 to 0.16 at a hundredth: $(& $f 'video')"
    Check 'mixer-many' ($peak['many'] -gt 0.0005 -and $peak['many'] -le 0.0101) "20 tones of 0.0005 together: $(& $f 'many')"
    Check 'mixer-silent-after' ($end -eq 'done' -and $peak['done'] -eq 0) "loudest value at the end $(& $f 'done')"

    # A tab that plays stays awake with any memory limit.
    Start-Crisp $exe "http://127.0.0.1:$port/tone.html" "$profile\two" '--ram-cap 1'
    Wait { (Title) -like 'click me*' } 20 | Out-Null; Start-Sleep -Milliseconds 300; Click 40 60
    Wait { (Title) -like 'running*' } 5 | Out-Null; $running = Title
    Command 105; Wait { (TabCount) -eq 2 } 5 | Out-Null; Start-Sleep -Milliseconds 800
    Go "http://127.0.0.1:$port/other.html"; Wait { (Title) -like 'other*' } 10 | Out-Null
    Start-Sleep -Seconds 25
    $awake = PageProcesses; $playing = [AudioMeter]::Peaks()[[uint32]$script:p.Id]
    Check 'tab-stays-awake' ($running -like 'running*' -and $awake -eq 2 -and $playing -gt 0.0008) "$awake page processes for 2 tabs 25 s after leaving it, still at $(([double]$playing).ToString('0.00000', [Globalization.CultureInfo]::InvariantCulture))"
  }
  if ($Part -eq 'sound') {
    $dump = Join-Path $profile 'dump'
    $env:CRISP_TEST_SOUND = $dump
    Start-Crisp $exe "http://127.0.0.1:$port/tone.html" "$profile\one"
    Wait { (Title) -like 'click me*' } 20 | Out-Null; Start-Sleep -Milliseconds 500; Click 40 60
    Wait { (Title) -like 'running*' } 5 | Out-Null
    $web = @(Get-Process -Id (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id)").ProcessId; $script:p); $cpu0 = ($web | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum; $at = Get-Date
    $before = @{}; $web | ForEach-Object { $before[$_.Id] = $_.TotalProcessorTime.TotalSeconds }
    Start-Sleep -Seconds $Seconds
    $web | ForEach-Object { $_.Refresh() }; $used = 100 * (($web | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum - $cpu0) / ((Get-Date) - $at).TotalSeconds
    $each = ($web | Sort-Object -Descending { $_.TotalProcessorTime.TotalSeconds - $before[$_.Id] } | ForEach-Object { "$($_.ProcessName) $([Math]::Round(100 * ($_.TotalProcessorTime.TotalSeconds - $before[$_.Id]) / ((Get-Date) - $at).TotalSeconds, 2))" }) -join ', '
    Stop-Crisp; $env:CRISP_TEST_SOUND = $null
    $seen = & node (Join-Path $PSScriptRoot 'sound-dump.js') $dump | ConvertFrom-Json
    Check 'gaps' ($seen.gaps -eq 0 -and $seen.seconds -ge $Seconds - 2) "$($seen.gaps) breaks in $($seen.seconds) s of a 440 Hz tone, the card ran dry $($seen.dry) times"
    Check 'delay' ($seen.p99 -le 50) "page to sound card: median $($seen.median) ms, 99% below $($seen.p99) ms, longest $($seen.longest) ms"
    Check 'processor' ($used -lt 2) "$([Math]::Round($used, 2))% of one core for all processes together ($each)"
    $env:CRISP_TEST_NODEVICE = '1'
    Start-Crisp $exe "http://127.0.0.1:$port/tone.html" "$profile\two"
    Wait { (Title) -like 'click me*' } 20 | Out-Null; Start-Sleep -Milliseconds 500; Click 40 60
    Wait { (Title) -like 'running*' } 5 | Out-Null; Start-Sleep -Seconds 2
    $a = [double]((Title) -replace '[^0-9.]'); $t0 = Get-Date; Start-Sleep -Seconds 6; $b = [double]((Title) -replace '[^0-9.]'); $rate = ($b - $a) / ((Get-Date) - $t0).TotalSeconds
    $env:CRISP_TEST_NODEVICE = $null
    Check 'no-sound-card' ([Math]::Abs($rate - 1) -lt 0.12) "without one the page's sound clock goes on at $([Math]::Round($rate, 2)) of real time"
  }
  if ($Part -eq 'quiet') {
    # A page that opened the sound but plays nothing: after 30 seconds the sound card is let go.
    Start-Crisp $exe "http://127.0.0.1:$port/quiet.html" "$profile\three"
    Wait { (Title) -like 'click me*' } 20 | Out-Null; Start-Sleep -Milliseconds 500; Click 40 60
    Wait { (Title) -like 'running*' } 5 | Out-Null; Start-Sleep -Seconds 34
    $web = @(Get-Process -Id (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id)").ProcessId; $script:p); $cpu0 = ($web | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum; $at = Get-Date
    Start-Sleep -Seconds 15; $web | ForEach-Object { $_.Refresh() }; $idle = 100 * (($web | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum - $cpu0) / ((Get-Date) - $at).TotalSeconds
    $open = [AudioMeter]::Peaks().ContainsKey([uint32]$script:p.Id); $still = Title; Stop-Crisp
    Check 'silent-page' ($idle -lt 1 -and $still -like 'running*') "a page with nothing to play uses $([Math]::Round($idle, 2))% of one core (entry in the mixer: $open)"
  }
} finally {
  $second.StandardInput.Close(); if (-not $second.WaitForExit(3000)) { $second.Kill() }
  Stop-All $server
}
$pass = @($results.Values | Where-Object { $_ }).Count
[ordered]@{ when = (Get-Date).ToString('o'); checks = $results } | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $PSScriptRoot "results\webaudio-shell$(if ($Part -ne 'page') { "-$Part" })$Label.json")
"$pass of $($results.Count) checks passed"
if ($pass -ne $results.Count) { exit 1 }
