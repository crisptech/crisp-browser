# Checks that Crisp finds and fills the sign-in forms of real sites. A throwaway profile gets a
# made-up login for each site; each page is opened once, "Fill in" is pressed and the fields are read
# back. Nothing is submitted. Needs the test build with the control port:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\passwords-sites.ps1 -Cpu 30
# About 1 minute. Writes results\passwords-sites.json. -Only github,gitlab opens just those and lists
# every input field they have.
param([int]$Port = 7131, [string]$Only = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
Add-Type -AssemblyName System.Security
$Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\automation\release\crisp.exe'
$urls = 'https://github.com/login', 'https://gitlab.com/users/sign_in', 'https://codeberg.org/user/login', 'https://news.ycombinator.com/login',
  'https://en.wikipedia.org/wiki/Special:UserLogin', 'https://stackoverflow.com/users/login', 'https://pypi.org/account/login/', 'https://www.npmjs.com/login',
  'https://mastodon.social/auth/sign_in', 'https://www.linkedin.com/login', 'https://www.facebook.com/login/', 'https://archive.org/account/login', 'https://lobste.rs/login', 'https://www.openstreetmap.org/login'
if ($Only) { $urls = @($urls | Where-Object { $u = $_; @($Only -split ',' | Where-Object { $u -like "*$_*" }).Count }) }
# Wikipedia signs in on another host, so that is where a password belongs.
function Site($url) { if ($url -like '*wikipedia*') { 'https://auth.wikimedia.org' } else { ([uri]$url).GetLeftPart('Authority') } }
$user = 'crisp-test-name'; $password = 'crisp-made-up-7'
$profile = Join-Path $env:TEMP "crisp-passwords-sites-$(Get-Date -Format yyyyMMddHHmmss)"

function Seal([byte[]]$data) { [Security.Cryptography.ProtectedData]::Protect($data, $null, 'CurrentUser') }
# The file format of passwords.rs.
function Logins {
  $hex = -join (Seal ([Text.Encoding]::UTF8.GetBytes($password)) | ForEach-Object { $_.ToString('x2') })
  $text = "crisp passwords 1`n" + (-join ($urls | ForEach-Object { "login`t$(Site $_)`t$user`t1`t$hex`n" })) + "end`n"
  [IO.File]::WriteAllBytes("$profile\Crisp\Private\passwords.bin", (Seal ([Text.Encoding]::UTF8.GetBytes($text))))
}
function Ask($command, $body = '') {
  $c = New-Object Net.Sockets.TcpClient '127.0.0.1', $Port
  try {
    $s = $c.GetStream(); $s.ReadTimeout = 40000
    $b = [Text.Encoding]::UTF8.GetBytes($body); $h = [Text.Encoding]::ASCII.GetBytes("$command $($b.Length)`n")
    $s.Write($h, 0, $h.Length); $s.Write($b, 0, $b.Length)
    $line = ''; while (($x = $s.ReadByte()) -ne 10 -and $x -ge 0) { $line += [char]$x }
    $n = [int]($line -split ' ')[1]; $buf = New-Object byte[] $n; $at = 0
    while ($at -lt $n) { $r = $s.Read($buf, $at, $n - $at); if ($r -le 0) { break }; $at += $r }
    [Text.Encoding]::UTF8.GetString($buf, 0, $at)
  } finally { $c.Close() }
}
function Bar { $l = [U]::GetDlgItem($script:main, 141); if ($l -ne [IntPtr]::Zero -and [U]::IsWindowVisible($l)) { [U]::Text($l) } else { '' } }

$idle = [Diagnostics.Process]::Start((New-Object Diagnostics.ProcessStartInfo 'cmd', '/c pause' -Property @{ UseShellExecute = $false; RedirectStandardInput = $true; RedirectStandardOutput = $true }))
$rows = @()
try {
  $env:CRISP_AUTOMATION_PORT = $Port
  Start-Crisp $Exe 'about:blank' $profile
  Wait { Test-Path "$profile\Crisp\Private" } 10 | Out-Null
  Wait { try { (Ask 'PING') -eq 'ready' } catch { $false } } 30 | Out-Null
  Logins
  foreach ($url in $urls) {
    [U]::SetText([U]::GetDlgItem($main, 110), $url); Command 104
    $t = Get-Date
    $bar = Wait { $b = Bar; if ($b -like "*on $((Site $url).Substring(8)).") { $b } } 12
    $took = [int]((Get-Date) - $t).TotalMilliseconds
    $has = Ask 'EVAL' '[...document.querySelectorAll("input[type=password]")].filter(e=>e.getBoundingClientRect().height>1).length.toString()'
    $filled = ''
    if ($bar) {
      Start-Sleep -Milliseconds 550   # the bar takes no click in its first half second
      [U]::PostMessage([U]::GetDlgItem($main, 143), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 700
      $filled = Ask 'EVAL' "[...document.querySelectorAll('input')].map(e=>e.value==='$user'?'name':e.value==='$password'?'password':'').filter(Boolean).join('+')"
    }
    if ($Only) { Ask 'EVAL' "location.href.split('?')[0]+'\n'+document.body.innerText.slice(0,300)+'\n'+[...document.querySelectorAll('input')].filter(e=>e.type!='hidden').map(e=>{const r=e.getBoundingClientRect();return [e.type,e.name,e.id,e.autocomplete,Math.round(r.x)+','+Math.round(r.y)+' '+Math.round(r.width)+'x'+Math.round(r.height),getComputedStyle(e).visibility,e.value==='$user'?'NAME':e.value==='$password'?'PASSWORD':e.value?'other':''].join(' | ')}).join('\n')" }
    $title = (Title) -replace ' - Crisp$'
    $rows += [ordered]@{ url = $url; password_fields = $has; bar = [bool]$bar; bar_ms = $took; filled = $filled; title = $title }
    '{0,-50} fields {1}  bar {2,-5} {5,5} ms  filled {3,-14} {4}' -f $url, $has, [bool]$bar, $filled, $title, $took
  }
} finally {
  Stop-All $idle
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($profile -like "$env:TEMP\crisp-passwords-sites-*") { Remove-Item -LiteralPath $profile -Recurse -Force -ErrorAction SilentlyContinue }
}
if (-not $Only) { $rows | ConvertTo-Json | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'results\passwords-sites.json'), $_) } }
"$(@($rows | Where-Object { $_.filled -match 'name' -and $_.filled -match 'password' }).Count) of $($rows.Count) forms filled"
