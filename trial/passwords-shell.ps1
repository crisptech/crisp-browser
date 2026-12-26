# Checks saving and filling passwords, also against pages that try to get at them. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\passwords-shell.ps1
# Names and passwords are made up, the pages are local (passwords-server.js) and the profile is a
# throwaway folder in TEMP. About 1 minute. -Exe tests another crisp.exe (a baseline).
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $env:TEMP "crisp-passwords-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$private = Join-Path $profile 'Crisp\Private'
$server = Start-Node 'passwords-server.js' ''
$ports = $server.StandardOutput.ReadLine() -split ' '
$a = "http://127.0.0.1:$($ports[0])"; $b = "http://127.0.0.1:$($ports[1])"; $plain = "http://127.0.0.2:$($ports[2])"

function Item($id) { [U]::GetDlgItem($script:main, $id) }
# The text of the bar, or nothing while it is hidden.
function Bar { $l = Item 141; if ($l -ne [IntPtr]::Zero -and [U]::IsWindowVisible($l)) { [U]::Text($l) } else { '' } }
# The bar takes no click in its first half second.
function Press($id, $w = $script:main) { if ($id -eq 143) { Start-Sleep -Milliseconds 550 }; [U]::PostMessage([U]::GetDlgItem($w, $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 150 }
function Visit($url, $title) { Go $url; Wait { (Title) -eq "$title - Crisp" } 10 | Out-Null; Start-Sleep -Milliseconds 700 }
# Lower-case letters and digits, as key presses into the page.
function Keys($text) { $v = View; foreach ($c in $text.ToUpper().ToCharArray()) { [U]::PostMessage($v, 0x0100, [IntPtr][int]$c, [IntPtr]1) | Out-Null; [U]::PostMessage($v, 0x0101, [IntPtr][int]$c, [IntPtr]0xC0000001L) | Out-Null; Start-Sleep -Milliseconds 15 } }
function SignIn($user, $password) { Keys $user; Key (View) 9; Keys $password; Key (View) 13 }
function Entries { Command 140; $w = Window 'CrispPasswords' $null 3; if ($w -ne [IntPtr]::Zero) { $t = [U]::Text([U]::GetDlgItem($w, 330)); [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 200; $t } else { 'no window' } }
function Gone($seconds = 3) { [bool](Wait { -not (Bar) } $seconds) }

try {
  Start-Crisp $Exe "$a/other" $profile
  Wait { (Title) -eq 'other - Crisp' } 15 | Out-Null

  # Saving.
  Visit "$a/login" 'login'
  Check 'a first visit offers nothing' (-not (Bar)) "'$(Bar)'"
  SignIn 'ann' 'firstpass1'
  Wait { (Title) -eq 'home - Crisp' } 10 | Out-Null
  $said = Wait { Bar } 5
  Check 'offers to save after signing in' ($said -eq "Save this password for $a`? User name:" -and [U]::Text((Item 142)) -eq 'ann') "'$said' '$([U]::Text((Item 142)))' on '$(Title)'"
  Shot $main 'passwords-shell-save'
  Check 'nothing is saved before the click' (-not (Test-Path "$private\passwords.bin")) 'no file'
  Press 143
  Check 'saved' ((Gone) -and (Entries) -eq '1 entry') (Entries)

  # Filling.
  Visit "$a/login" 'login'
  $said = Wait { Bar } 5
  Check 'offers to fill it in' ($said -eq "There is a saved password for ann on $a.") "'$said'"
  Shot $main 'passwords-shell-fill'
  Check 'fills nothing by itself' ((Title) -eq 'login - Crisp') (Title)
  Press 143
  Check 'fills after the click' (Wait { (Title) -eq 'fields:ann/firstpass1 - Crisp' } 5) (Title)
  Check 'the bar goes after filling' (Gone) "'$(Bar)'"
  Key (View) 13
  Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null; Start-Sleep -Milliseconds 700
  Check 'Enter signs in; a saved password is not offered again' ((Title) -eq 'home - Crisp' -and -not (Bar)) "'$(Title)' '$(Bar)'"

  Command 101; Wait { (Title) -match '^(login|fields)' } 5 | Out-Null
  Check 'Back to the form offers to fill it in again' (Wait { (Bar) -match '^There is' } 5) "'$(Bar)' on '$(Title)'"

  # A new password, on the sign-in page and on a page that asks for the old one too.
  Visit "$a/login" 'login'
  SignIn 'ann' 'secondpass2'
  $said = Wait { $t = Bar; if ($t -match '^Replace') { $t } } 5
  Check 'offers to replace a changed password' ($said -eq "Replace the saved password for $a`? User name:") "'$said'"
  Press 143; Gone | Out-Null
  Visit "$a/change" 'change'
  Keys 'secondpass2'; Key (View) 9; Keys 'thirdpass3'; Key (View) 9; Keys 'thirdpass3'; Key (View) 13
  $said = Wait { $t = Bar; if ($t -match '^Replace') { $t } } 5
  Check 'a page to change it: right name, new password' ($said -and [U]::Text((Item 142)) -eq 'ann') "'$said' '$([U]::Text((Item 142)))'"
  Press 143; Gone | Out-Null
  Visit "$a/login" 'login'; Wait { Bar } 5 | Out-Null; Press 143
  Check 'the new one is filled in' (Wait { (Title) -eq 'fields:ann/thirdpass3 - Crisp' } 5) (Title)

  Visit "$a/late" 'late'; $before = Bar
  Key (View) 32; [U]::PostMessage((View), 0x0101, [IntPtr]32, [IntPtr]0xC0000001L) | Out-Null
  Check 'a form that comes after a click' (-not $before -and (Wait { (Bar) -match '^There is' } 5)) "before '$before', after '$(Bar)'"

  # Two logins: a menu asks which.
  Visit "$a/login" 'login'
  SignIn 'bob' 'bobspass4'
  Wait { (Bar) -match '^Save' } 5 | Out-Null; Press 143; Gone | Out-Null
  Visit "$a/login" 'login'
  $said = Wait { Bar } 5; Press 143
  $menu = Window '#32768' $null 5
  $names = if ($menu -ne [IntPtr]::Zero) { [U]::Menu($menu) -join ',' } else { '' }
  $picked = $menu -ne [IntPtr]::Zero -and (Pick $menu 'ann')
  Check 'with two logins a menu asks which' ($said -match '^There are 2' -and $names -eq 'bob,ann' -and $picked -and (Wait { (Title) -eq 'fields:ann/thirdpass3 - Crisp' } 5)) "'$said' '$names' '$(Title)'"

  # A PIN asked for later must not replace the password.
  Visit "$b/login" 'login'; SignIn 'ann' 'annpass8'; Wait { Bar } 5 | Out-Null; Press 143; Gone | Out-Null
  Visit "$b/pin" 'pin'; Keys '4711'; Key (View) 13; Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null
  $said = Wait { Bar } 5; $name = [U]::Text((Item 142)); Press 145
  Check 'a PIN does not replace a password' ($said -notmatch '^Replace' -and $name -ne 'ann') "'$said' '$name'"

  # Two tabs with an offer each: the bar must show the name that goes with the password.
  Visit "$b/login" 'login'; SignIn 'fay' 'faypass9'; Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null; Wait { Bar } 5 | Out-Null
  $first = [U]::Text((Item 142))
  Command 105; Start-Sleep -Milliseconds 700
  Visit "$b/login" 'login'; SignIn 'gus' 'guspass0'; Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null; Wait { (Bar) -match '^Save' } 5 | Out-Null
  $second = [U]::Text((Item 142))
  Command 106; Start-Sleep -Milliseconds 700
  Check 'each tab offers its own user name' ($first -eq 'fay' -and $second -eq 'gus' -and (Bar) -match '^Save' -and [U]::Text((Item 142)) -eq 'fay') "'$first', '$second', back to '$([U]::Text((Item 142)))'"
  Press 145
  Command 140; $w = Window 'CrispPasswords' $null 3; [U]::SetText([U]::GetDlgItem($w, 328), $ports[1]); Key ([U]::GetDlgItem($w, 320)) 0x24
  Press 323 $w; $box = Window 'CrispAsk' 'Crisp' 5; if ($box -ne [IntPtr]::Zero) { Press 1 $box }
  [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Go "$b/nag"; Wait { (Title) -eq 'nagged - Crisp' } 10 | Out-Null; Start-Sleep -Milliseconds 500
  Check 'a page cannot raise the bar by itself' ((Title) -eq 'nagged - Crisp' -and -not (Bar)) "'$(Bar)' on '$(Title)'"

  # Sign-ins without a page load or without a form.
  Visit "$b/fetch" 'fetch'
  $none = -not (Bar)
  SignIn 'cat' 'catpass5'
  $asked = [bool](Wait { (Bar) -match '^Save' -and (Title) -eq 'app - Crisp' } 5)
  Check 'sign-in with a script' ($none -and $asked) "'$(Bar)' on '$(Title)', no bar before: $none"
  Press 145
  Visit "$b/formless" 'formless'
  Keys 'cat'; Key (View) 9; Keys 'catpass5'; Key (View) 9; Key (View) 32; [U]::PostMessage((View), 0x0101, [IntPtr]32, [IntPtr]0xC0000001L) | Out-Null
  Check 'sign-in without a form' (Wait { (Bar) -match '^Save' } 5) "'$(Bar)' on '$(Title)'"
  Press 144; Gone | Out-Null
  Visit "$b/login" 'login'; SignIn 'cat' 'catpass6'; Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null; Start-Sleep -Milliseconds 800
  Check 'Never for this site' (-not (Bar) -and (Entries) -eq '3 entries') "'$(Bar)' $(Entries)"

  # Pages that must get nothing.
  $quiet = {
    param($url, $title)
    Visit $url $title; Start-Sleep -Milliseconds 500; $before = Bar
    Press 143; Start-Sleep -Milliseconds 300
    "$before|$((Title) -replace ' - Crisp$')"
  }
  $r = & $quiet "$b/login" 'login'
  Check 'another port of the same host gets nothing' ($r -eq '|login') $r
  $r = & $quiet "$a/frame" 'frame ready'
  Check 'a form in a frame gets nothing' ($r -eq '|frame ready') $r
  $r = & $quiet "$a/sandboxed" 'sandboxed'
  Check 'a sandboxed page of the site gets nothing' ($r -eq '|sandboxed') $r
  Visit "$plain/login" 'login'; SignIn 'dan' 'danpass7'; Wait { (Title) -eq 'home - Crisp' } 5 | Out-Null; Start-Sleep -Milliseconds 800
  Check 'no offer without encryption' ((Title) -eq 'home - Crisp' -and -not (Bar)) "'$(Bar)' on '$(Title)'"

  # A page of the right site that has replaced what scripts use sees nothing of Crisp's.
  Go "$a/hostile"; Wait { (Title) -match '^(hostile ready|got:)' } 10 | Out-Null; $before = Title
  $bar = Wait { Bar } 5; Press 143; $menu = Window '#32768' $null 5; if ($menu -ne [IntPtr]::Zero) { Pick $menu 'ann' | Out-Null }
  Start-Sleep -Milliseconds 700
  Check 'a hostile page cannot see or reach the script' ($before -eq 'hostile ready - Crisp' -and $bar -and (Title) -eq 'only the values - Crisp') "before '$before', after '$(Title)'"

  # Two sites that keep replacing each other while Fill is pressed: only the right one may see it.
  Command 140; $w = Window 'CrispPasswords' $null 3
  $list = [U]::GetDlgItem($w, 320); Shot $w 'passwords-shell-list'
  [U]::SetText([U]::GetDlgItem($w, 328), 'bob'); Key $list 0x24
  Press 323 $w; $box = Window 'CrispAsk' 'Crisp' 5; $said = [U]::Text([U]::GetDlgItem($box, 0xFFFF))
  if ($box -ne [IntPtr]::Zero) { Press 1 $box }
  [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Check 'delete asks first' ($said -eq "Delete the password of bob for $a`? This cannot be undone." -and (Entries) -eq '2 entries') "'$said' $(Entries)"
  Go "$a/bounce"
  $t = Get-Date; $n = 0
  while (((Get-Date) - $t).TotalSeconds -lt 20) { [U]::PostMessage((Item 143), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $n++; Start-Sleep -Milliseconds 7 }
  Visit "$a/other" 'other'
  $server.StandardInput.Close(); $saw = @($server.StandardOutput.ReadToEnd() -split "`r?`n" | Where-Object { $_ -like 'saw*' })
  $right = @($saw | Where-Object { $_ -like 'saw 0*' }).Count; $wrong = @($saw | Where-Object { $_ -notlike 'saw 0*' }).Count
  Check 'a page that comes in between gets nothing' ($right -gt 0 -and $wrong -eq 0) "$n clicks; the right site saw it $right times, the other $wrong"

  # The Passwords window shows one, and it is still there after a restart.
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $clean = $p.WaitForExit(10000) -and $p.ExitCode -eq 0
  # The network process ends a moment later and takes its scratch files with it: wait, then look at what stays.
  # A folder that goes away while it is being listed is an error, and then it looks again.
  Wait { try { -not (Get-ChildItem $profile -Recurse -File -Force -Filter '*.db-shm' -ErrorAction Stop) } catch { $false } } 10 | Out-Null
  $found = 0; $files = @(Get-ChildItem $profile -Recurse -File -Force)
  foreach ($f in $files) {
    $bytes = [IO.File]::ReadAllBytes($f.FullName)
    $text = [Text.Encoding]::GetEncoding(28591).GetString($bytes) -replace "`0", ''
    if ($text -match 'firstpass1|secondpass2|thirdpass3|bobspass4|catpass|danpass|annpass8|faypass9|guspass0') { $found++; "  found in $($f.FullName.Substring($profile.Length))" }
  }
  $bin = if (Test-Path "$private\passwords.bin") { (Get-Item "$private\passwords.bin").Length } else { 0 }
  Check 'no password is readable on disk' ($bin -gt 0 -and $found -eq 0) "$($files.Count) files searched, $found with one; passwords.bin $bin bytes"
  # Windows' own question before showing one may come up on the user's screen, so it is turned off here
  # (import-shell.ps1 checks it with the test build).
  [IO.File]::AppendAllText("$private\settings.txt", "ask-before-showing-passwords=no`n")
  Start-Crisp $Exe 'about:blank' $profile
  Command 140; $w = Window 'CrispPasswords' $null 5
  [U]::SetText([U]::GetDlgItem($w, 328), 'ann'); Key ([U]::GetDlgItem($w, 320)) 0x24; Start-Sleep -Milliseconds 200
  Press 322 $w; $box = Window 'CrispAsk' 'Saved password' 5
  $shown = "$([U]::Text([U]::GetDlgItem($box, 340)))/$([U]::Text([U]::GetDlgItem($box, 341)))"
  Check 'kept after a restart, and shown on request' ($shown -eq 'ann/thirdpass3') $shown
  if ($box -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400; Shot $box 'passwords-shell-show'; Press 2 $box }
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Check 'closes cleanly' ($clean -and $p.WaitForExit(10000) -and $p.ExitCode -eq 0) "exit code $(if ($p.HasExited) { $p.ExitCode })"
} finally {
  Stop-All $server
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($profile -like "$env:TEMP\crisp-passwords-*") { Remove-Item -LiteralPath $profile -Recurse -Force -ErrorAction SilentlyContinue }
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
