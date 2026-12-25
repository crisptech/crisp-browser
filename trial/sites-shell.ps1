# Checks the warning in place of a dangerous site, however a page gets there, and the note at the password box
# of a site that is not well known. The sites are made up (sites-server.js) and so are the lists, names and
# passwords; the profile is a throwaway folder. Needs the test build, whose traffic goes to that server:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\sites-shell.ps1
# -Part danger and -Part password can run side by side (under a minute each). -Exe runs another such build as a baseline. Writes results\sites-shell.json. Needs openssl
# (Git has it) and Python.
param([string]$Exe, [ValidateSet('', 'danger', 'password')][string]$Part = '', [switch]$NoLists)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\automation\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\sites-$Part-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$private = Join-Path $profile 'Crisp\Private'
New-Item -ItemType Directory -Force "$profile\Downloads" | Out-Null
$openssl = @('C:\Program Files\Git\mingw64\bin\openssl.exe', 'openssl') | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
cmd /c "`"$openssl`" req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=test -addext subjectAltName=DNS:*.test -keyout `"$profile\test.key`" -out `"$profile\test.pem`" 2>nul"
$script = Join-Path $repo 'scripts\site-lists.py'
python $script test-list dangerous "$profile\dangerous.bin" evil.test worse.test | Out-Null
python $script test-list known "$profile\known.bin" home.test bank.test shared.test '*.shared.test' | Out-Null
$lists = if ($NoLists) { '' } else { "--dangerous-sites `"$profile\dangerous.bin`" --known-sites `"$profile\known.bin`"" }
$server = Start-Node 'sites-server.js' "`"$profile\test.pem`" `"$profile\test.key`""
$port = $server.StandardOutput.ReadLine()
$env:CRISP_TEST_NET = "http://127.0.0.1:$port"
$web = New-Object Net.WebClient; $web.Proxy = $null

# What the server was asked for on dangerous sites since the last look.
function Reached { $l = @(($web.DownloadString("http://127.0.0.1:$port/log") | ConvertFrom-Json) | ForEach-Object { $_ } | Where-Object { $_.host -match '(evil|worse)\.test$' } | ForEach-Object { "$($_.method) $($_.host)$($_.path)" }); $web.DownloadString("http://127.0.0.1:$port/clear") | Out-Null; $l -join ', ' }
function Item($id) { [U]::GetDlgItem($script:main, $id) }
function Bar { $l = Item 141; if ($l -ne [IntPtr]::Zero -and [U]::IsWindowVisible($l)) { [U]::Text($l) } else { '' } }
# The second part of the status bar, which only its own process can hand out: its text goes into memory there.
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Status {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr size, uint type, uint protect);
  [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr at, IntPtr size, uint type);
  [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr size, out IntPtr n);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  public static string Note(uint pid, IntPtr bar) {
    IntPtr p = OpenProcess(0x0018, false, pid), n; if (p == IntPtr.Zero) return "no access";
    IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)8192, 0x3000, 4);
    long len = (long)SendMessageW(bar, 0x040D, (IntPtr)1, at) & 0xFFFF; var buf = new byte[Math.Min(len, 4000) * 2];
    ReadProcessMemory(p, at, buf, (IntPtr)buf.Length, out n); VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
    return Encoding.Unicode.GetString(buf);
  }
}
'@
function Note { [Status]::Note([uint32]$script:p.Id, [U]::Under($script:main, 'msctls_statusbar32')) }
# The bar takes no click in its first half second.
function Press($id, [switch]$atOnce) { if (-not $atOnce) { Start-Sleep -Milliseconds 550 }; [U]::PostMessage((Item $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 150 }
function Visit($url, $title) { foreach ($try in 1, 2) { Go $url; if (Wait { (Title) -eq "$title - Crisp" } 6) { break } }; Start-Sleep -Milliseconds 400 }
function Keys($text) { $v = View; foreach ($c in $text.ToUpper().ToCharArray()) { [U]::PostMessage($v, 0x0100, [IntPtr][int]$c, [IntPtr]1) | Out-Null; [U]::PostMessage($v, 0x0101, [IntPtr][int]$c, [IntPtr]0xC0000001L) | Out-Null; Start-Sleep -Milliseconds 15 } }
function Warned { [bool](Wait { (Title) -eq 'Not loaded: dangerous site - Crisp' -and (Bar) -like 'This site was not opened*' } 4) }
$warning = 'This site was not opened: it is on the list of dangerous sites.'
$ask = { param($h) "Crisp does not know $h. Is that the site you want to give a password to?" }

try {
  if ($Part -ne 'password') {
  Start-Crisp $Exe 'http://evil.test/first' $profile $lists
  $first = Warned
  Check 'a dangerous site as the first page is not opened' ($first -and -not ($r = Reached)) "'$(Title)' '$(Bar)' $r"
  if ($first) { Press 143; Check 'Go back with nothing to go back to shows a new tab page' (Wait { (Title) -notlike 'Not loaded*' -and -not (Bar) } 5) "'$(Title)' '$(Bar)'" } else { Check 'Go back with nothing to go back to shows a new tab page' $false 'no warning' }

  Visit 'https://home.test/page' 'page home.test'
  Check 'a well-known site opens without a word' ((Title) -eq 'page home.test - Crisp' -and -not (Bar)) "'$(Title)' '$(Bar)'"
  Go 'http://www.evil.test/typed'; $w = Warned
  Check 'an address below a dangerous name is not opened' ($w -and -not ($r = Reached)) "'$(Title)' '$(Bar)' $r"
  Shot $main 'sites-shell-warning'
  Command 103; Start-Sleep -Milliseconds 700
  Check 'Reload shows the warning again' ((Warned) -and -not ($r = Reached)) "'$(Title)' $r"
  Press 143
  Check 'Go back returns to the page before' (Wait { (Title) -eq 'page home.test - Crisp' -and -not (Bar) } 5) "'$(Title)' '$(Bar)'"

  $ways = [ordered]@{ 0 = 'a link'; 1 = 'a redirect'; 2 = 'a script'; 3 = 'a form'; 4 = 'a link to a new window'; 5 = 'a window opened by a script'; 6 = 'a window sent on later' }
  foreach ($i in 0..6) {
    Visit 'https://home.test/ways' 'ways home.test'; Reached | Out-Null; $n = TabCount
    Click 100 ($i * 50 + 20); $w = Warned; $r = Reached
    Check "not opened through $($ways[$i])" ($w -and -not $r -and (TabCount) -eq $n + [int]($i -ge 4)) "'$(Title)' '$(Bar)' $(TabCount) tabs, was $n; $r"
    if ((TabCount) -gt $n) { Command 106; Wait { (TabCount) -eq $n } 5 | Out-Null; Start-Sleep -Milliseconds 400 }
  }
  Check 'closing the tab with the warning takes the bar away' (Wait { -not (Bar) } 3) "'$(Bar)' on '$(Title)'"

  Visit 'https://home.test/frame' 'frame home.test'; $said = Note; $r = Reached; Shot $main 'sites-shell-frame'
  Check 'a dangerous frame is left out and the page says so' (-not $r -and $said -like '*Left out a part of this page: evil.test is a dangerous site*' -and -not (Bar)) "'$said' $r"
  Visit 'http://home.test/frame' 'frame home.test'; $r = Reached
  Check 'also in a page without encryption' (-not $r) "$r"

  Visit 'https://home.test/ways' 'ways home.test'
  Click 100 370; $box = Window 'CrispAsk' $null 5; $said = if ($box -ne [IntPtr]::Zero) { [U]::Text([U]::GetDlgItem($box, 0xFFFF)) } else { "no question; '$(Title)'" }
  Check 'a file from a dangerous site is not saved without a question' ($said -like '*evil.test, which is on a list of sites known for phishing*' -or ((Warned) -and -not (Reached))) "'$said'"
  if ($box -ne [IntPtr]::Zero) { [U]::PostMessage($box, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 300 }

  # The bar must be new here, so it goes away first.
  Visit 'https://home.test/page' 'page home.test'; Reached | Out-Null
  Go 'http://evil.test/anyway'; Wait { Bar } 5 | Out-Null; Press 144 -atOnce; Start-Sleep -Milliseconds 300
  Check 'a click right when the bar comes up does nothing' ((Warned) -and -not ($r = Reached)) "'$(Title)' $r"
  Press 144
  Check 'Open it anyway opens it' (Wait { (Title) -eq 'got evil.test/anyway - Crisp' -and -not (Bar) } 6) "'$(Title)' '$(Bar)'"
  Visit 'http://evil.test/more' 'got evil.test/more'
  Check 'it is not asked about again' ((Title) -eq 'got evil.test/more - Crisp' -and -not (Bar)) "'$(Title)' '$(Bar)'"
  Go 'http://worse.test/'; Check 'another dangerous site still is' (Warned) "'$(Title)' '$(Bar)'"
  Visit 'https://home.test/page' 'page home.test'
  Check 'going elsewhere takes the warning away' ((Title) -eq 'page home.test - Crisp' -and -not (Bar)) "'$(Title)' '$(Bar)'"

  }
  if ($Part -ne 'danger') {
  if ($Part) { Start-Crisp $Exe 'https://home.test/page' $profile $lists; Wait { (Title) -eq 'page home.test - Crisp' } 15 | Out-Null }
  Visit 'https://bank.test/login' 'login bank.test'
  Check 'no note at the password box of a well-known site' (-not (Bar)) "'$(Bar)'"
  Keys 'ann'; Key (View) 9; Keys 'bankpass1'; Key (View) 13
  Wait { (Title) -eq 'in bank.test - Crisp' } 8 | Out-Null; Wait { (Bar) -like 'Save this password*' } 5 | Out-Null; Press 143
  Wait { Test-Path "$private\passwords.bin" } 5 | Out-Null
  Visit 'https://stranger.test/page' 'page stranger.test'
  Check 'no note on a page without a password box' (-not (Bar)) "'$(Bar)'"
  Visit 'https://stranger.test/login' 'login stranger.test'; $said = Wait { Bar } 5
  Check 'a note at the password box of a site that is not well known' ($said -eq (& $ask 'stranger.test')) "'$said'"
  Shot $main 'sites-shell-note'
  Start-Sleep -Milliseconds 3000   # time to read it
  Keys 'bob'; Key (View) 9; Keys 'otherpass2'; Start-Sleep -Milliseconds 700
  Check 'a new password there gets no warning' ((Bar) -eq (& $ask 'stranger.test')) "'$(Bar)'"
  Key (View) 13
  Check 'the note holds nothing back' (Wait { (Title) -eq 'in stranger.test - Crisp' } 6) (Title)
  Start-Sleep -Milliseconds 500; if ((Bar) -like 'Save this*') { Press 145 }
  Visit 'https://stranger.test/login' 'login stranger.test'
  Check 'the note comes once' (-not (Wait { Bar } 2)) "'$(Bar)'"
  Keys 'ann'; Key (View) 9; Keys 'bankpass1'; $said = Wait { if ((Bar) -like 'Careful*') { Bar } } 5
  Check 'the password of another site gets a warning' ($said -eq 'Careful: this is your password for bank.test, but you are on stranger.test.') "'$said'"
  Shot $main 'sites-shell-reused'
  Keys '9'; Start-Sleep -Milliseconds 700
  Check 'the warning goes when it is another password after all' (-not (Bar)) "'$(Bar)'"
  Key (View) 8; Wait { (Bar) -like 'Careful*' } 5 | Out-Null; Press 143
  Check 'Go back leaves the page' (Wait { (Title) -eq 'in stranger.test - Crisp' } 5) "'$(Title)'"
  Visit 'http://plain.test/login' 'login plain.test'; $said = Wait { Bar } 5
  Check 'also on a page without encryption' ($said -eq (& $ask 'plain.test')) "'$said'"
  Press 145
  Check 'Close puts it away' (Wait { -not (Bar) } 3) "'$(Bar)'"
  Visit 'http://plain.test/login' 'login plain.test'
  Check 'for good' (-not (Wait { Bar } 2)) "'$(Bar)'"
  Visit 'https://guess.test/guess' 'guess guess.test'; Wait { Bar } 5 | Out-Null; Press 145; Wait { -not (Bar) } 3 | Out-Null
  $ways = 'with an event of its own', 'with a typing command', 'with a made-up key and a typing command'
  foreach ($i in 0..2) {
    Click 300 200; Wait { (Title) -like "way $i *" } 5 | Out-Null
    Check "a page cannot try out passwords $($ways[$i])" ((Title) -eq "way $i bankpass1 nothing - Crisp" -and -not (Bar)) "'$(Title)' '$(Bar)'"
  }
  Visit 'https://ann.shared.test/login' 'login ann.shared.test'; $said = Wait { Bar } 5
  Check 'a well-known host does not vouch for the sites of its users' ($said -eq (& $ask 'ann.shared.test')) "'$said'"
  Press 143; Wait { -not (Bar) } 3 | Out-Null
  $kept = if (Test-Path "$private\known-sites.txt") { (Get-Content "$private\known-sites.txt") -join ',' } else { 'no file' }
  Check 'I know it is remembered' ($kept -eq 'ann.shared.test') $kept

  # Another start.
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $script:p.WaitForExit(15000) | Out-Null
  Start-Crisp $Exe 'https://ann.shared.test/login' $profile $lists
  Wait { (Title) -eq 'login ann.shared.test - Crisp' } 15 | Out-Null
  Check 'also after a restart' ((Title) -eq 'login ann.shared.test - Crisp' -and -not (Wait { Bar } 2)) "'$(Title)' '$(Bar)'"
  Visit 'http://evil.test/again' 'x'
  Check 'Open it anyway is forgotten after a restart' (Warned) "'$(Title)' '$(Bar)'"
  }
} finally {
  Stop-All $server
  $env:CRISP_TEST_NET = $null
}
$ok = @($results.Values | Where-Object { $_ }).Count
"$ok of $($results.Count) checks passed"
if (-not $NoLists) { [IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\sites-shell$(if ($Part) { "-$Part" }).json"), (([ordered]@{ checks = $results } | ConvertTo-Json) -replace "`r", '') + "`n") }
if ($ok -ne $results.Count) { exit 1 }
