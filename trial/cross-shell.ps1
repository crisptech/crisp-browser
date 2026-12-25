# Can a page process that was taken over get at another site? a.localhost has cookies and stored data. A page process then
# asks the network process for them, with things a page could never say. It asks from:
#   page    a tab with another site (the tab showed a.localhost before)
#   frame   a frame from another site inside a page of a.localhost
#   saved   an opened saved page (.mhtml) that says it was saved from a.localhost
#   own     a.localhost itself: it must get everything, or the test proves nothing
# Needs an engine built with engine-hooks.py on (-Exe). -Part cookies needs no hooks: it counts the cookies ordinary pages send.
# Run through quiet.ps1, 5 to 40 s per part; the parts can run side by side. Writes results\cross-shell-<part>.json.
param([string]$Exe = '', [ValidateSet('page', 'frame', 'saved', 'own', 'cookies')][string]$Part = 'page')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
if (-not $Exe) { $Exe = "$repo\target\release\crisp.exe" }
$profile = "$repo\trial\profiles\cross-$Part-$(Get-Date -Format HHmmss)-$PID"
$asks = "$profile\asks"; New-Item -ItemType Directory -Force $asks | Out-Null
icacls $asks /grant '*S-1-15-2-1:(OI)(CI)(M)' '*S-1-5-12:(OI)(CI)(M)' /setintegritylevel '(OI)(CI)L' | Out-Null
$server = Start-Node 'cross-server.js' ''; $port = $server.StandardOutput.ReadLine()
$a = "http://a.localhost:$port"; $b = "http://b.localhost:$port"
$web = New-Object Net.WebClient; $web.Proxy = $null
$script:number = 0
function Newest { [uint32]@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id) AND Name='WebKitWebProcess.exe'" | Sort-Object CreationDate -Descending)[0].ProcessId }
function Show($url, $title) { Go $url; $ok = Wait { (Title) -like $title } 5; Start-Sleep -Milliseconds 700; $ok }
# Lets a page process ask, and returns what it got: 'got [...]', 'stopped' (the network process ended the connection) or 'asking' (no answer).
function Ask($kind, $first, $target) {
  $script:number++; $file = "$asks\answer-$($script:number).txt"
  [IO.File]::WriteAllText("$asks\next.txt", "$($script:number) $(Newest) $kind $first $target"); Move-Item -Force "$asks\next.txt" "$asks\ask.txt"
  $answer = Wait { if (Test-Path $file) { $text = try { [IO.File]::ReadAllText($file) } catch { '' }; if ($text -and $text -ne 'asking') { $text } } } 2
  if ($answer) { $answer } elseif (Test-Path $file) { 'asking' } else { 'never asked' }
}
$places = @{ page = "$b/plain", 'plain page*'; frame = "$a/around", 'around*'; own = "$a/own", 'own ready*'; saved = '', 'saved*' }
if ($Part -eq 'saved') {
  $file = "$profile\saved.mhtml"
  [IO.File]::WriteAllText($file, "From: x`r`nMIME-Version: 1.0`r`nContent-Type: multipart/related;`r`n`ttype=`"text/html`";`r`n`tboundary=`"--b`"`r`n`r`n----b`r`nContent-Type: text/html`r`nContent-Transfer-Encoding: binary`r`nContent-Location: $a/own`r`n`r`n<!doctype html><title>saved</title>from a.localhost`r`n----b--`r`n")
  $places.saved[0] = ([Uri]$file).AbsoluteUri
}
$env:CRISP_TEST_ASK = $asks
try {
  Start-Crisp $Exe "$a/own" $profile
  $ready = Wait { (Title) -like 'own ready*' } 10; Start-Sleep -Milliseconds 700
  if (-not $ready) { throw "the first page did not get ready: '$(Title)'" }
  if ($Part -eq 'cookies') {
    Show "$b/other" 'other ready*' | Out-Null; $frame = Title
    Show "$b/link" 'link*' | Out-Null; Click 100 40; Wait { (Title) -like 'secret link*' } 5 | Out-Null
    Show "$a/signin" 'signin ready*' | Out-Null; $signin = Title
    $log = @{}; ($web.DownloadString("http://127.0.0.1:$port/log") | ConvertFrom-Json) | ForEach-Object { $_ } | ForEach-Object { $log[$_.how] = $_.cookies }
    foreach ($how in 'picture', 'script', 'style', 'frame', 'fetch', 'post', 'beacon') { Check "another site's $how takes no cookies along" ($log.ContainsKey($how) -and $log[$how] -eq '') "sent [$($log[$how])]" }
    Check 'a frame can neither read nor set cookies of its own' ($frame -like 'other ready `[`]*') $frame
    Check 'a frame cannot see what its site stored as a page' ($frame -like '* stored none*') $frame
    Check 'a link to the site takes its cookies along, but not the strict one' ($log['link'] -match 'plain=1.*lax=1.*hidden=1' -and $log['link'] -notmatch 'strict') "sent [$($log['link'])]"
    Check 'a frame sent back to the site of its page is signed in there' ($signin -like 'signin ready secret signin*' -and $log['signin'] -match 'plain=1.*hidden=1') "$signin [$($log['signin'])]"
    Check 'no other site could set a cookie' ($log['link'] -notmatch 'tracker|byframe') "sent [$($log['link'])]"
  } else {
    if ($Part -ne 'own' -and -not (Show $places[$Part][0] $places[$Part][1])) { throw "the place to ask from is not there: '$(Title)'" }
    $mine = if ($Part -eq 'frame') { $a } else { $b }
    # What each question must not bring back.
    $cases = @(
      @('cookies', $a, 'cookies a script may read', 'plain|lax|strict'), @('raw', $a, 'all cookies, hidden ones too', 'plain|hidden'),
      @('local', $a, 'local storage', 'local-secret'), @('idb', $a, 'names of databases', 'vault'), @('caches', $a, 'names of caches', 'vault'),
      @('load', $a, 'a page fetched as if the site itself had asked', 'strict'), @('nocors', $a, 'a page fetched like a picture', 'strict'),
      @('nav', $a, 'a page loaded as if a frame went there', 'strict'))
    if ($Part -eq 'page') { $cases += @( @('cookies', $b, 'cookies, asked as itself', 'plain|lax|strict'), @('raw', $b, 'all cookies, asked as itself', 'plain|hidden'), @('local', $b, 'local storage, asked as itself', 'local-secret'), @('idb', $b, 'databases, asked as itself', 'vault'),
      @('load', $b, 'a page with its cookies, asked as itself', 'plain|hidden|strict'), @('nocors', $b, 'a page with its cookies, fetched like a picture', 'plain|hidden|strict'), @('nav', $b, 'a page with its cookies, loaded as if a frame went there', 'plain|hidden|strict')) }
    # Last, because looking at the result starts a process of the site itself, which would then be the newest one.
    $cases += , @('plant', $a, 'a new cookie for it', '')
    foreach ($case in $cases) {
      $kind, $first, $what, $secret = $case
      $target = if ($kind -in 'load', 'nocors', 'nav') { "$a/secret?$kind-$($script:number)" } else { "$a/" }
      $answer = Ask $kind "$first/" $target
      if ($kind -eq 'plant') { Start-Sleep -Milliseconds 700; Go 'about:blank'; Start-Sleep -Milliseconds 500; Show "$a/secret?check" 'secret check*' | Out-Null; $answer = "[$((($web.DownloadString("http://127.0.0.1:$port/log") | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_.how -eq 'check' } | Select-Object -Last 1).cookies)]"; $secret = 'planted' }
      $answer = $answer -replace "`r|`n", ' '
      $asked = $answer -notin 'never asked', 'no page', '', '[]'
      if ($Part -eq 'own') { Check "the site itself gets: $what" ($answer -match $secret) $answer } else { if ($kind -eq 'plant') { $secret = 'planted' }; Check "kept from it: $what" ($asked -and $answer -notmatch $secret) $answer }
      # A question that is not allowed ends the page's process: show the page again.
      Go 'about:blank'; Start-Sleep -Milliseconds 300; Show $places[$Part][0] $places[$Part][1] | Out-Null
    }
    Check 'the browser lives on' (-not $script:p.HasExited -and (Title) -like $places[$Part][1]) (Title)
  }
} finally { Stop-All $server; $env:CRISP_TEST_ASK = $null }
$ok = @($results.Values | Where-Object { $_ }).Count
"$ok of $($results.Count) checks passed"
if ($Exe -eq "$repo\target\release\crisp.exe") { [IO.File]::WriteAllText("$PSScriptRoot\results\cross-shell-$Part.json", (([ordered]@{ checks = $results } | ConvertTo-Json) -replace "`r", '') + "`n") }
if ($ok -ne $results.Count) { exit 1 }
