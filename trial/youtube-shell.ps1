# Checks that the fields in which YouTube lists a video's ads get another name, on a made-up YouTube (youtube-server.js): names
# cut in two at every place, packed answers, pages, fetch, XHR, workers and frames, and that nothing else changes, on YouTube
# or elsewhere. Nothing leaves this PC. For the real YouTube see run-youtube.ps1. Needs the test build:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\youtube-shell.ps1
# About a minute. -Exe runs another such build as a baseline (0.28.0 renames nothing). Needs openssl (Git has it).
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\automation\release\crisp.exe' }
Copy-Item (Join-Path $repo 'data\crisp-youtube.bin') (Split-Path $Exe -Parent)
$profile = Join-Path $PSScriptRoot "profiles\youtube-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force $profile | Out-Null
[IO.File]::WriteAllText("$profile\list.txt", "/never-asked.js`n")
# Only one of the names, as a later list might have it.
$one = [Text.Encoding]::ASCII.GetBytes('CRISPYTB') + [BitConverter]::GetBytes([int]1) + [BitConverter]::GetBytes([int]1) + [BitConverter]::GetBytes([long]1798700000) + [Text.Encoding]::ASCII.GetBytes("playerAds`n")
[IO.File]::WriteAllBytes("$profile\one.bin", [byte[]]$one)
$openssl = @('C:\Program Files\Git\mingw64\bin\openssl.exe', 'openssl') | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
cmd /c "`"$openssl`" req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=test -addext subjectAltName=DNS:*.youtube.com,DNS:other.test -keyout `"$profile\test.key`" -out `"$profile\test.pem`" 2>nul"
$server = Start-Node 'youtube-server.js' "`"$profile\test.pem`" `"$profile\test.key`""
$port = $server.StandardOutput.ReadLine()
$env:CRISP_TEST_NET = "http://127.0.0.1:$port"
$web = New-Object Net.WebClient; $web.Proxy = $null
function State { $web.DownloadString("http://127.0.0.1:$port/results") | ConvertFrom-Json }
function Clear-State { $web.DownloadString("http://127.0.0.1:$port/clear") | Out-Null }
# Opens an address and gives what its page reported under a name.
function Ask($url, $key, $seconds = 15) {
  Clear-State
  foreach ($try in 1, 2) { Go $url; $r = Wait { (State).results.$key } $seconds; if ($r) { return $r } }
  [pscustomobject]@{ page = 'no answer'; data = 'no answer' }
}
function Switch-Ads($key) { Clear-State; Command 153; $r = Wait { (State).results.$key } 10; if ($r) { $r } else { [pscustomobject]@{ page = 'no answer' } } }
$real = 'adPlacements,adSlots,playerAds,videoDetails'; $new = 'adPlacement_,adSlot_,playerAd_,videoDetails'

try {
  $script:filters = "$profile\list.txt"
  Start-Crisp $Exe 'https://other.test/watch?start' $profile
  $r = Wait { (State).results.start } 30
  Check 'the made-up sites work' ($r.page -eq $real) "$($r.page)"
  $y = Ask 'https://www.youtube.com/watch' 'youtube' 40
  Check 'the page finds no ad fields' ($y.page -eq $new) "$($y.page)"
  Check 'nor in a text inside a script' ($y.text -eq $new) "$($y.text)"
  Check 'the page''s own scripts stay as they are' ($y.unquoted -eq 'adSlots' -and $y.script -eq 'adSlots') "$($y.unquoted) $($y.script)"
  foreach ($c in ([ordered]@{ whole = 'an answer to the player'; cuts = 'names cut in two, at every place'; bytes = 'one byte at a time'; gzip = 'packed with gzip'; br = 'packed with Brotli'
      big = '3,000 names in 1 MB'; ends = 'names at the very end, empty answers'; xhr = 'XMLHttpRequest'; sync = 'the same without waiting'; worker = 'from a worker'; plainText = 'other kinds of text are left alone' }).GetEnumerator()) {
    Check $c.Value ($y.($c.Key) -eq 'ok') "$($y.($c.Key))"
  }
  $o = Ask 'https://other.test/watch' 'other' 40; $n = Ask 'https://notyoutube.com/watch' 'notyoutube' 40
  Check 'other sites keep these names' ($o.page -eq $real -and $o.whole -eq 'real names' -and $n.page -eq $real -and $n.whole -eq 'real names') "$($o.page) $($o.whole), $($n.page) $($n.whole)"
  $plain = Ask 'http://www.youtube.com/watch?plain' 'plain'
  Check 'plain HTTP is left alone' ($plain.page -eq $real) "$($plain.page)"
  $f = Ask 'https://other.test/frames' 'embed'
  Check 'a video in another site''s page' ($f.page -eq $new -and $f.data -eq '{"adSlot_":1}' -and (State).results.frames.page -eq $real) "$($f.page) $($f.data), around it $((State).results.frames.page)"
  $off = Switch-Ads 'embed'
  Check 'not where that site may show ads' ($off.page -eq $real) "$($off.page)"
  $w = Ask 'https://www.youtube.com/worker?1' 'behind'
  Check 'behind a service worker' ($w.page -eq $new -and $w.data -eq $new -and $w.controlled) "$($w.page) $($w.data) $($w.controlled) $($w.error)"
  $workerOff = Switch-Ads 'behind'; $workerOn = Switch-Ads 'behind'
  Check 'the switch works for such a page too' ($workerOff.page -eq $real -and $workerOn.page -eq $new) "off $($workerOff.page), its data $($workerOff.data); on $($workerOn.page)"
  $k = Ask 'https://www.youtube.com/kept' 'kept'; $off = Switch-Ads 'kept'; $on = Switch-Ads 'kept'
  Check '"Block ads on this site" off gives the real names' ($off.page -eq $real -and $off.data -eq $real) "$($off.page) $($off.data)"
  Check 'and on again takes them away, also from the cache' ($k.page -eq $new -and $on.page -eq $new -and $on.data -eq $new) "$($k.page), $($on.page) $($on.data)"
  if (-not $script:p.HasExited) { taskkill /PID $script:p.Id /T /F | Out-Null }

  Clear-State; $script:filters = $null
  Start-Crisp $Exe 'https://www.youtube.com/watch?noblock' "$profile\2"
  $r = Wait { (State).results.noblock } 30
  Check '--no-block leaves the ads' ($r.page -eq $real) "$($r.page)"
  if (-not $script:p.HasExited) { taskkill /PID $script:p.Id /T /F | Out-Null }

  Clear-State; $script:filters = "$profile\list.txt"
  Start-Crisp $Exe 'https://www.youtube.com/watch?one' "$profile\3" "--youtube-fields `"$profile\one.bin`""
  $r = Wait { (State).results.one } 30
  Check 'the names come from the list' ($r.page -eq 'adPlacements,adSlots,playerAd_,videoDetails') "$($r.page)"
  if (-not $script:p.HasExited) { taskkill /PID $script:p.Id /T /F | Out-Null }

  # A copy of crisp.exe with a damaged file next to it. WebKit stays where it is.
  Clear-State; New-Item -ItemType Directory "$profile\damaged" | Out-Null
  Copy-Item $Exe "$profile\damaged\crisp.exe"
  $bytes = [IO.File]::ReadAllBytes((Join-Path $repo 'data\crisp-youtube.bin')); [IO.File]::WriteAllBytes("$profile\damaged\crisp-youtube.bin", [byte[]]$bytes[0..($bytes.Count - 6)])
  $beside = Split-Path $Exe -Parent
  $env:CRISP_WEBKIT_BIN = if (Test-Path "$beside\WebKit2.dll") { $beside } else { Join-Path $repo 'third_party\WebKit\WebKitBuild\Release\bin' }
  Start-Crisp "$profile\damaged\crisp.exe" 'https://www.youtube.com/watch?damaged' "$profile\4"
  $r = Wait { (State).results.damaged } 30
  Check 'with a damaged list Crisp still works, with the ads' ($r.page -eq $real) "$($r.page)"
} catch {
  Check 'the script ran to its end' $false "line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally { Stop-All $server; $env:CRISP_TEST_NET = $null; $env:CRISP_WEBKIT_BIN = $null }

$passed = @($results.Values | Where-Object { $_ }).Count
"$passed of $($results.Count) checks passed"
if ($repo -and $Exe -like "$repo\target\*") { [ordered]@{ passed = $passed; of = $results.Count; checks = $results } | ConvertTo-Json | Out-File -Encoding utf8 (Join-Path $PSScriptRoot 'results\youtube-shell.json') }
exit ($results.Count - $passed)
