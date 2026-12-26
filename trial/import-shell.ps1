# Checks bringing passwords into Crisp from a file, writing them out again, and that Windows is asked
# before one is shown. Run it hidden:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\import-shell.ps1
# Windows' real question wants the user's own password and may come up on their screen, so only the test
# build is used: it takes the answer from the file in CRISP_TEST_VERIFY. Names and passwords are
# made up, the pages are local (passwords-server.js) and both profiles are throwaway folders in TEMP.
# About 1 minute. -Exe tests another crisp.exe (a baseline).
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\automation\release\crisp.exe' }
$latin = [Text.Encoding]::GetEncoding(28591)
function Holds($file, $text) { $latin.GetString([IO.File]::ReadAllBytes($file)).Contains($text) }
if ((Holds $Exe 'CredUIPromptForWindowsCredentialsW') -and -not (Holds $Exe 'CRISP_TEST_VERIFY')) { throw 'this crisp.exe would open Windows'' real question: use the test build' }
$base = Join-Path $env:TEMP "crisp-import-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$first = "$base\one"; $second = "$base\two"
New-Item -ItemType Directory -Force $base | Out-Null
$answer = "$base\answer.txt"; $log = "$answer.log"; $env:CRISP_TEST_VERIFY = $answer
$server = Start-Node 'passwords-server.js' ''
$ports = $server.StandardOutput.ReadLine() -split ' '
$a = "http://127.0.0.1:$($ports[0])"; $b = "http://127.0.0.1:$($ports[1])"

function Answer($text) { [IO.File]::WriteAllText($answer, $text) }
function Asked { if (Test-Path $log) { @([IO.File]::ReadAllLines($log)).Count } else { 0 } }
function Put($name, $text) { [IO.File]::WriteAllText("$base\$name", $text, (New-Object Text.UTF8Encoding $false)); "$base\$name" }
function Press($id, $w = $script:w) { [U]::PostMessage([U]::GetDlgItem($w, $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 150 }
function Close-Window($h) { [U]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
function List { Command 140; $script:w = Window 'CrispPasswords' $null 5 }
function Entries { [U]::Text([U]::GetDlgItem($script:w, 330)) }
# What a box says, after answering it: 1 is the first button, 2 the second. Nothing when no box comes.
function Reply($button, $seconds = 5, $title = 'Crisp') {
  $box = Window 'CrispAsk' $title $seconds
  if ($box -eq [IntPtr]::Zero) { return '' }
  $said = [U]::Text([U]::GetDlgItem($box, 0xFFFF)); Press $button $box
  Wait { -not [U]::IsWindowVisible($box) } 5 | Out-Null
  $said
}
function FileWindow($path) {
  $d = Window '#32770' $null 5
  if ($d -eq [IntPtr]::Zero) { return $false }
  Start-Sleep -Milliseconds 500
  [U]::SetText([U]::Under($d, 'Edit'), $path); [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  [bool](Wait { -not [U]::IsWindowVisible($d) } 5)
}
function Import($path) { Press 324; FileWindow $path | Out-Null }
# User name and password as the Passwords window shows them for one site, or nothing when no box comes.
function Show($search, $seconds = 5) {
  [U]::SetText([U]::GetDlgItem($w, 328), $search); Key ([U]::GetDlgItem($w, 320)) 0x24; Start-Sleep -Milliseconds 200
  Press 322; $box = Window 'CrispAsk' 'Saved password' $seconds
  $shown = ''
  if ($box -ne [IntPtr]::Zero) { $shown = "$([U]::Text([U]::GetDlgItem($box, 340)))/$([U]::Text([U]::GetDlgItem($box, 341)))"; Press 2 $box; Wait { -not [U]::IsWindowVisible($box) } 5 | Out-Null }
  [U]::SetText([U]::GetDlgItem($w, 328), ''); $shown
}
function Ticked { [U]::Send([U]::GetDlgItem($script:w, 331), 0x00F0, 0, 0) -eq 1 }
function Quit { Close-Window $script:main; $script:p.WaitForExit(10000) -and $script:p.ExitCode -eq 0 }

$columns = 'name,url,username,password,note'
$hard = 'q"uote, and comma'; $quoted = '"q""uote, and comma"'
try {
  Answer 'no'
  Start-Crisp $Exe 'about:blank' $first
  List
  Check 'an empty list offers Import, not Export' ([U]::IsWindowEnabled([U]::GetDlgItem($w, 324)) -and -not [U]::IsWindowEnabled([U]::GetDlgItem($w, 325))) (Entries)
  if ([U]::GetDlgItem($w, 324) -eq [IntPtr]::Zero) { Check 'asks Windows first' ([U]::GetDlgItem($w, 331) -ne [IntPtr]::Zero) 'no such question, and nothing to import or export with: the other checks are left out'; return }
  Check 'the question is on at first' (Ticked) "ticked: $(Ticked)"

  # Files that are refused.
  Import (Put 'other.csv' "site,name`r`nx,y`r`n"); $said = Reply 1
  Check 'another kind of file is refused' ($said -match 'first line has to name the columns' -and (Entries) -eq '0 entries') "'$said'"
  Import (Put 'cut.csv' "$columns`r`nA,$a/login,ann,cutpass1,`r`nB,$b/login,bob,`"cutpa"); $said = Reply 1
  Check 'a cut-off file is refused as a whole' ($said -match '^Line 3 .*Nothing was imported' -and $said -notmatch 'cutpa' -and (Entries) -eq '0 entries') "'$said'"

  # Bringing them in.
  $file = Put 'one.csv' "$columns`r`nA,$a/login?next=1,ann,importpass1,`r`nB,$b/,bob,$quoted,my note`r`nApp,android://key@app.example/,ann,apppass1,`r`nOld,http://old.example/,ann,oldpass1,`r`nC,https://shop.example/x,,importpass3,`r`n"
  Import $file; $said = Reply 2
  Check 'imports, and says what is left out' ($said -match '^3 passwords were added\. Left out: 1 for apps, 1 for sites without encryption \(http\)\. Notes and one-time codes stay in the file') "'$(($said -split "`n")[0])'"
  Check 'the file stays unless told otherwise' ((Test-Path $file) -and (Entries) -eq '3 entries') (Entries)
  foreach ($look in @(135, 'light'), @(136, 'dark')) { Command $look[0]; Start-Sleep -Milliseconds 500; Shot $w "import-shell-list-$($look[1])" }

  # Windows' question before showing one.
  $n = Asked; $shown = Show 'shop' 2
  Check 'the answer No shows nothing' ($shown -eq '' -and (Asked) -eq $n + 1) "'$shown', asked $((Asked) - $n) time(s)"
  Answer 'failed'; $n = Asked; [U]::SetText([U]::GetDlgItem($w, 328), 'shop'); Key ([U]::GetDlgItem($w, 320)) 0x24; Press 322; $said = Reply 1; $box = Window 'CrispAsk' 'Saved password' 1
  Check 'no way to ask shows nothing, and says so' ($said -match 'could not ask' -and $box -eq [IntPtr]::Zero) "'$said'"
  Answer 'yes'; $n = Asked; $shown = Show 'shop'; $again = Show $ports[1]
  Check 'the answer Yes shows it, and the next one without asking' ($shown -eq '/importpass3' -and $again -eq "bob/$hard" -and (Asked) -eq $n + 1) "'$shown' '$again', asked $((Asked) - $n) time(s)"
  Close-Window $w; Wait { [U]::Top($main, 'CrispPasswords', $null) -eq [IntPtr]::Zero } 5 | Out-Null
  Answer 'no'; List; $n = Asked; $shown = Show 'shop' 2
  Check 'a closed window asks again' ($shown -eq '' -and (Asked) -eq $n + 1) "'$shown', asked $((Asked) - $n) time(s)"

  # The same logins with other passwords.
  $file = Put 'two.csv' "url,username,password`n$a/login,ann,otherpass2`n$b/,bob,$quoted`n"
  Import $file; $said = Reply 2; $done = Reply 2; $hint = $done -match 'still need what is only in the file'
  Answer 'yes'; $kept = Show $ports[0]
  Check 'asks which password to keep; mine stays' ($said -match '^1 login in the file is in Crisp already, with another password' -and $done -match '1 password was there already\. For 1 login Crisp kept' -and $hint -and $kept -eq 'ann/importpass1') "'$said' '$kept', hint before deleting: $hint"
  Import $file; Reply 1 | Out-Null; $box = Window 'CrispAsk' 'Crisp' 5; [IO.File]::AppendAllText($file, "$a/x,new,newpass4`n"); Reply 1 | Out-Null; $said = Reply 1
  Check 'a file that changed meanwhile is not deleted' ($said -match 'has changed since' -and (Test-Path $file)) "'$said'"
  $now = Show $ports[0]
  Check 'the password of the file when chosen' ($now -eq 'ann/otherpass2') "'$now'"
  Import $file; $said = Reply 1; $gone = Wait { -not (Test-Path $file) } 5
  Check 'deletes the file when told to, and only that' ($said -match 'cannot be undone' -and $gone -and (Test-Path "$base\one.csv") -and (Entries) -eq '4 entries') "$(Entries); file there: $(Test-Path $file)"

  # Writing them out.
  $out = "$base\out.csv"
  Answer 'no'; $n = Asked; Press 325; $box = Window 'CrispAsk' 'Crisp' 2
  Check 'export asks each time, and stops at No' ((Asked) -eq $n + 1 -and $box -eq [IntPtr]::Zero) "asked $((Asked) - $n) time(s) right after one was shown"
  Answer 'yes'; Press 325; $said = Reply 2; $d = Window '#32770' $null 2
  Check 'export warns, and Cancel stops it' ($said -match 'plain text' -and $d -eq [IntPtr]::Zero) "'$said'"
  Press 325; Reply 1 | Out-Null; FileWindow $out | Out-Null; Wait { Test-Path $out } 5 | Out-Null; Start-Sleep -Milliseconds 300
  $rows = if (Test-Path $out) { @(Import-Csv $out -Encoding UTF8) } else { @() }
  $bob = @($rows | Where-Object username -eq 'bob')[0]
  Check 'the exported file has all of them' ($rows.Count -eq 4 -and $bob.password -eq $hard -and $bob.url -eq "$b/" -and -not (Test-Path "$out.new")) "$($rows.Count) rows"

  # The tick box.
  Answer 'no'; Press 331; Start-Sleep -Milliseconds 300
  Check 'turning the question off needs a Yes' (Ticked) "ticked: $(Ticked)"
  Answer 'yes'; Press 331; Start-Sleep -Milliseconds 300; $off = -not (Ticked); Answer 'no'; $n = Asked; $shown = Show 'shop'
  Check 'turned off, one is shown without it' ($off -and $shown -eq '/importpass3' -and (Asked) -eq $n) "'$shown', asked $((Asked) - $n) time(s)"
  Press 331; Start-Sleep -Milliseconds 300; $on = Ticked; $asked = (Asked) - $n; $shown = Show 'shop' 2
  Check 'turned on again at once' ($on -and $asked -eq 0 -and $shown -eq '') "ticked: $on, then '$shown'"

  # What stays on the disk.
  $clean = Quit
  Wait { try { -not (Get-ChildItem $first -Recurse -File -Force -Filter '*.db-shm' -ErrorAction Stop) } catch { $false } } 10 | Out-Null
  $files = @(Get-ChildItem $first -Recurse -File -Force); $found = 0
  foreach ($f in $files) { if (($latin.GetString([IO.File]::ReadAllBytes($f.FullName)) -replace "`0", '') -match 'importpass|otherpass|newpass4|apppass|oldpass|cutpa|q"uote|q""uote') { $found++; "  found in $($f.FullName.Substring($first.Length))" } }
  Check 'no password is readable in the profile' ($clean -and (Test-Path "$first\Crisp\Private\passwords.bin") -and $found -eq 0) "$($files.Count) files searched, $found with one"

  # Into another Crisp, and onto a page. Large text, for the look of the window.
  $env:CRISP_TEST_TEXT_SCALE = '150'; Start-Crisp $Exe "$a/other" $second; $env:CRISP_TEST_TEXT_SCALE = $null
  Wait { (Title) -eq 'other - Crisp' } 15 | Out-Null
  List; Import $out; $said = Reply 2; $n = Entries; Shot $w 'import-shell-list-large'
  Check 'another Crisp takes the exported file' ($said -match '^4 passwords were added\.' -and $said -notmatch 'Left out|only in the file' -and $n -eq '4 entries') "'$(($said -split "`n")[0])' $n"
  Close-Window $w; $n = Asked
  Go "$b/login"; Wait { (Title) -eq 'login - Crisp' } 10 | Out-Null
  $bar = Wait { $l = [U]::GetDlgItem($main, 141); if ($l -ne [IntPtr]::Zero -and [U]::IsWindowVisible($l)) { [U]::Text($l) } } 5
  Start-Sleep -Milliseconds 550; Press 143 $main
  $filled = Wait { (Title) -eq "fields:bob/$hard - Crisp" } 5
  Check 'an imported one is filled in, without the question' ($bar -match 'saved password for bob' -and $filled -and (Asked) -eq $n) "'$bar' '$(Title)'"
  Check 'closes cleanly' (Quit) "exit code $(if ($p.HasExited) { $p.ExitCode })"
  $shipped = Join-Path $repo 'target\release\crisp.exe'
  Check 'the shipped crisp.exe has no made-up answers' (-not (Holds $shipped 'CRISP_TEST_VERIFY')) 'searched for CRISP_TEST_VERIFY'
} finally {
  Stop-All $server
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($base -like "$env:TEMP\crisp-import-*") { Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue }
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
