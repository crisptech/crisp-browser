# Checks what an HTTPS page gets when it asks for parts over plain HTTP, which anyone on the network can
# read and change: scripts, pictures, frames, sockets, forms, downloads and more, asked for directly,
# through a redirect, from a worker and from frames without an address of their own.
# Needs the test build, whose traffic goes to the made-up sites of mixed-server.js:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\mixed-shell.ps1
# -Part parts checks the parts of pages, -Part asks the questions about forms and downloads; the two can run
# side by side (about a minute each). -Exe runs another such build as a baseline. Writes
# results\mixed-shell-<part>.json. Needs openssl (Git has it).
param([string]$Exe, [ValidateSet('', 'parts', 'asks')][string]$Part = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\automation\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\mixed-$Part-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force "$profile\Downloads" | Out-Null
$openssl = @('C:\Program Files\Git\mingw64\bin\openssl.exe', 'openssl') | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
cmd /c "`"$openssl`" req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=test -addext subjectAltName=DNS:*.test,DNS:secure.test,DNS:other.test,DNS:both.test -keyout `"$profile\test.key`" -out `"$profile\test.pem`" 2>nul"
$server = Start-Node 'mixed-server.js' "`"$profile\test.pem`" `"$profile\test.key`""
$port = $server.StandardOutput.ReadLine()
$env:CRISP_TEST_NET = "http://127.0.0.1:$port"

$web = New-Object Net.WebClient; $web.Proxy = $null
function Log { @(($web.DownloadString("http://127.0.0.1:$port/log") | ConvertFrom-Json) | ForEach-Object { $_ }) }
function Plain { @(Log | Where-Object { $_.host -and -not $_.secure -and -not $_.refused }) }
function Label { [U]::Text([U]::Under($script:main, 'msctls_statusbar32')) }
function Names($list) { ($list | ForEach-Object { "$($_.method) $($_.host)$($_.path)" }) -join ', ' }

try {
  Start-Crisp $Exe 'https://secure.test/clean' $profile
  Wait { (Title) -eq 'done clean - Crisp' } 20 | Out-Null
  Check 'the made-up secure site works' ((Title) -eq 'done clean - Crisp' -and (Label) -like 'Secure*') "'$(Title)' '$(Label)'"
  if ($Part -ne 'asks') {
  # Every page names its parts differently, and they are counted at the end: a late one still counts.
  $cases = [ordered]@{ a = 'direct', 'asked for directly'; r = 'redirect', 'through a redirect'; s = 'srcdoc', 'from a frame written in the page'; x = 'sandbox', 'from a sandboxed frame'; d = 'data', 'from a data: frame'
    l = 'blob', 'from a blob: frame'; k = 'blank', 'from a frame filled by a script'; n = 'nested', 'from a secure frame of another site' }
  $labels = @{}
  function Visit($url, $name) { Go $url; $script:loaded = Wait { (Title) -eq "done $name - Crisp" } 20; Label }
  $labels['p'] = Visit 'http://plain.test/plain' 'plain'; $ready = @{ p = $loaded }
  foreach ($k in $cases.Keys) { $labels[$k] = Visit "https://secure.test/$($cases[$k][0])" $cases[$k][0]; $ready[$k] = $loaded }
  Visit 'http://plain.test/plainparent' 'plainparent' | Out-Null; $ready['h'] = $loaded
  Visit 'https://secure.test/both' 'both' | Out-Null; $ready['b'] = $loaded
  Visit 'https://secure.test/frameform' 'frameform' | Out-Null
  Visit 'https://secure.test/workers' 'workers' | Out-Null; $ready['v'] = $loaded
  Visit 'https://secure.test/upgrade' 'upgrade' | Out-Null; $ready['u'] = $loaded
  Visit 'https://secure.test/leave' 'left' | Out-Null
  Go 'https://secure.test/clean'; Wait { (Title) -eq 'done clean - Crisp' } 15 | Out-Null
  Visit 'https://secure.test/leave-sandboxed' 'left' | Out-Null
  }
  if ($Part -ne 'parts') {
  function Question { Wait { $w = [U]::Top($script:main, 'CrispAsk', $null); if ($w -ne [IntPtr]::Zero) { $w } elseif ((Title) -like 'got*') { 'sent' } } 10 }
  function Said($box) { if ($box -is [IntPtr]) { [U]::Text([U]::GetDlgItem($box, 0xFFFF)) } else { "$box" } }
  function Answer($box, $id) { if ($box -is [IntPtr]) { [U]::PostMessage($box, 0x0111, [IntPtr]$id, [IntPtr]::Zero) | Out-Null; Wait { [U]::Top($script:main, 'CrispAsk', $null) -eq [IntPtr]::Zero -and [U]::IsWindowEnabled($script:main) } 5 | Out-Null } }
  $forms = [ordered]@{}
  foreach ($f in 'post', 'get', 'redirect', 'script', 'new', 'popup', 'top', 'agree', 'secure', 'after', 'sandboxed') {
    # A page that finishes loading puts its address back in the box, also over one that this script just wrote: twice if need be.
    foreach ($try in 1, 2) { Go "$(if ($f -eq 'top') { 'http://plain.test' } else { 'https://secure.test' })/form-$f"; if (Wait { (Title) -eq "form $f - Crisp" } 8) { break } }
    if ($f -ne 'script') { Start-Sleep -Milliseconds 300; Click 100 20 }
    $box = Question; $forms[$f] = Said $box
    if ($f -eq 'post' -and $box -is [IntPtr]) { Shot $box 'mixed-shell-form' }
    if (-not $box) { $forms[$f] = "no question, '$(Title)' $(Names (Log | Where-Object { $_.path -like '*post*' }))" }
    Answer $box $(if ($f -eq 'agree') { 1 } else { 2 })
    if ($f -eq 'agree') { $agreed = Wait { (Title) -like 'got post-agree307*' } 10 }
  }
  Go 'http://plain.test/form-plain'; Wait { (Title) -eq 'form plain - Crisp' } 15 | Out-Null; Start-Sleep -Milliseconds 300; Click 100 20; $forms['plain'] = Said (Question)
  # The window that a sandboxed frame opened may not save files: go on in another tab.
  $n = TabCount; Command 105; Wait { (TabCount) -gt $n } 5 | Out-Null; Start-Sleep -Milliseconds 600
  $saved = [ordered]@{}
  # 0 to 5: clicks; 6 and 7: "Save link as..." in the right-click menu, 7 right after a refused plain file.
  foreach ($i in 0..7) {
    Go 'https://secure.test/clean'; Wait { (Title) -eq 'done clean - Crisp' } 15 | Out-Null
    Go 'https://secure.test/downloads'; Wait { (Title) -eq 'downloads - Crisp' } 15 | Out-Null
    if ($i -eq 7) { Click 100 20; Answer (Question) 2; Start-Sleep -Milliseconds 300 }
    if ($i -ge 6) { RightClick 100 $(if ($i -eq 6) { 270 } else { 220 }); Pick (Window '#32768') 'Save link as...' | Out-Null } else { Click 100 (($i % 5) * 50 + 20) }
    if ($i -eq 5) { Answer (Question) 2; Start-Sleep -Milliseconds 300; Click 100 20 }
    $w = Wait { foreach ($c in 'CrispAsk', '#32770') { $w = [U]::Top($script:main, $c, $null); if ($w -ne [IntPtr]::Zero) { return $w } } } 10
    $asked = $w -is [IntPtr] -and [U]::Class($w) -eq 'CrispAsk'
    $saved["$i"] = if ($asked) { Said $w } elseif ($w) { 'dialog' } else { '' }
    if ($i -eq 0 -and $asked) { Shot $w 'mixed-shell-download' }
    if ($asked) {
      Answer $w $(if ($i -eq 3) { 1 } else { 2 })
      $d = Wait { $w = [U]::Top($script:main, '#32770', $null); if ($w -ne [IntPtr]::Zero) { $w } } $(if ($i -eq 3) { 25 } else { 1 })
      $saved["$i"] += $(if ($d) { ' -> dialog' } else { ' -> nothing' }); $w = $d
    }
    if ($w) { [U]::PostMessage($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Wait { [U]::Top($script:main, '#32770', $null) -eq [IntPtr]::Zero } 5 | Out-Null }
  }
  }
  $plain = Plain
  function Of($k) { @($plain | Where-Object { $_.path -like "/$k-*" }) }
  if ($Part -ne 'asks') {
  $script:kinds = @(Of 'p' | ForEach-Object { $_.path } | Sort-Object -Unique)
  Check 'a plain page gets its plain parts' ($ready['p'] -and $kinds.Count -ge 28 -and $labels['p'] -like 'Not secure*') "$($kinds.Count) kinds, '$($labels['p'])'"
  foreach ($k in $cases.Keys) { $o = Of $k; Check "plain parts, $($cases[$k][1])" ($ready[$k] -and $o.Count -eq 0) "$($o.Count) sent; label '$($labels[$k])' $(Names $o)" }
  $o = Of 'h'; Check 'plain parts, from a secure frame in a plain page' ($ready['h'] -and $o.Count -eq 0) "$($o.Count) sent $(Names $o)"
  $o = Of 'b'; $up = @(Log | Where-Object { $_.secure -and $_.path -like '/b-*' } | ForEach-Object { $_.path } | Sort-Object -Unique)
  Check 'pictures and video come over HTTPS when the site has it' ($ready['b'] -and $o.Count -eq 0 -and $up.Count -ge 8) "$($up.Count) kinds over HTTPS, $($o.Count) plain"
  $o = Of 'y'; Check 'the same from a page without an origin' ((Log | Where-Object { $_.path -eq '/slow/y-keepalive' }) -and $o.Count -eq 0) "$($o.Count) sent $(Names $o)"
  $o = Of 'u'; $up = @(Log | Where-Object { $_.secure -and $_.host -eq 'both.test' -and $_.path -like '/u-*' } | ForEach-Object { $_.path } | Sort-Object -Unique); $manual = (Log | Where-Object { $_.path -like '/manual-*' }).path
  Check 'pictures and video whose address moved to plain come over HTTPS' ($ready['u'] -and $o.Count -eq 0 -and $up -contains '/u-img.gif' -and $up -contains '/u-video.mp4' -and $manual -eq '/manual-opaqueredirect') "over HTTPS: $($up -join ' '), plain: $(Names $o), $manual"
  $o = Of 'z'; Check 'data sent while leaving, plain address in the answer' ($o.Count -eq 0) "$($o.Count) sent $(Names $o)"
  $o = @(Of 'v') + @(Of 'w'); Check 'plain parts, from service and shared workers' ($ready['v'] -and $o.Count -eq 0) "$($o.Count) sent $(Names $o)"
  }
  if ($Part -ne 'parts') {
  $sent = @($plain | Where-Object { $_.path -match '^/(post|get)' } | ForEach-Object { $_.path })
  foreach ($f in @(('post', 'a form'), ('get', 'a form in the address'), ('redirect', 'a form sent on by a secure site'), ('script', 'a form a script sends'), ('new', 'a form for a new tab'), ('popup', 'a form for a window the page opened'), ('top', 'a form in a secure frame of a plain page'), ('sandboxed', 'a form of a sandboxed frame for a window it opened'))) {
    $path = switch ($f[0]) { 'get' { '/get' } 'redirect' { '/post-307' } 'post' { '/post' } default { "/post-$_" } }
    Check "$($f[1]): asks, and No sends nothing" ($forms[$f[0]] -like '*secure.test*plain.test*without encryption*' -and $sent -notcontains $path) "'$($forms[$f[0]])'$(if ($sent -contains $path) { ' sent' })"
  }
  Check 'Yes sends the form, asked once though the site sends it on' ($forms['agree'] -like '*without encryption*' -and $agreed -and $sent -contains '/post-agree307') "'$(Title)'"
  Check 'no question for a secure form, a later plain page, or a plain page''s form' ($forms['secure'] -eq 'sent' -and $forms['after'] -eq 'sent' -and $forms['plain'] -eq 'sent') "'$($forms['secure'])' '$($forms['after'])' '$($forms['plain'])'"
  foreach ($d in @((0, 'a plain file', 'nothing'), (1, 'a file a secure site sends on', 'nothing'), (2, 'a secure file by way of a plain site', 'nothing'), (3, 'a link that saves, sent on; Yes saves', 'dialog'), (6, 'Save link as, plain address sent on to a secure one', 'nothing'))) {
    Check "$($d[1]): asks first" ($saved["$($d[0])"] -like "*plain.test without encryption*-> $($d[2])") "'$($saved["$($d[0])"])'"
  }
  Check 'no question for a secure file' ($saved['4'] -eq 'dialog' -and $saved['7'] -eq 'dialog') "'$($saved['4'])', saved from the menu after a refused plain one '$($saved['7'])'"
  Check 'asked again after No and another click' ($saved['5'] -like '*without encryption*') "'$($saved['5'])'"
  }
} finally { Stop-All $server; Remove-Item Env:CRISP_TEST_NET }
$good = @($results.Values | Where-Object { $_ }).Count
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\mixed-shell$(if ($Part) { "-$Part" }).json"), (([ordered]@{ checks = $results } | ConvertTo-Json) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
