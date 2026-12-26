# Checks file uploads and the box for a page's text questions. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\upload-shell.ps1
# Every file picked is made here, inside a throwaway folder in TEMP. Screenshots: results\upload-shell-prompt.png;
# the one of the file window shows folder names and goes to profiles\.
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $env:TEMP "crisp-upload-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$dir = Join-Path $profile 'my files'
New-Item -ItemType Directory -Force $dir, "$dir\sub" | Out-Null
# 3 MB whose bytes differ everywhere, a small text with a name outside ASCII, and an empty file.
$bytes = New-Object byte[] 3000000
(New-Object Random 7).NextBytes($bytes)
[IO.File]::WriteAllBytes("$dir\big.bin", $bytes)
$accent = "caf$([char]0xE9) 1.txt"
[IO.File]::WriteAllText("$dir\$accent", 'hello upload')
[IO.File]::WriteAllText("$dir\empty.txt", '')
[IO.File]::WriteAllText("$dir\sub\inner.txt", 'inner')
[IO.File]::WriteAllText("$dir\late.txt", 'first text')
(Get-Item "$dir\big.bin").LastWriteTimeUtc = [DateTime]::new(2021, 3, 4, 5, 6, 7, [DateTimeKind]::Utc)
function Sha([byte[]]$b) { ([BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($b)) -replace '-', '').ToLower().Substring(0, 16) }
$bigSha = Sha $bytes; $textSha = Sha ([Text.Encoding]::UTF8.GetBytes('hello upload'))

$server = Start-Node 'upload-server.js' ''
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"
function Got { $c = New-Object Net.WebClient; $c.Encoding = [Text.Encoding]::UTF8; $c.DownloadString("$base/got") | ConvertFrom-Json }
function Reset { (New-Object Net.WebClient).DownloadString("$base/reset") | Out-Null }
function Has($name, $seconds = 10) { Wait { $g = Got; if ($g.PSObject.Properties.Name -contains $name) { $g } } $seconds }
function Dialog($seconds = 10) { Window '#32770' $null $seconds }
# Opens the folder first (the name box takes a folder too), then names the files in it.
function Choose($dialog, $names) {
  $edit = [U]::Under($dialog, 'Edit')
  [U]::SetText($edit, $dir)
  [U]::PostMessage($dialog, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  # Windows empties the box when it has opened the folder; a name typed before that is lost.
  Wait { [U]::Text($edit) -ne $dir } 4 | Out-Null
  Start-Sleep -Milliseconds 400
  [U]::SetText($edit, $names)
  [U]::PostMessage($dialog, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
}
function Cancel($dialog) { [U]::PostMessage($dialog, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Wait { (Dialog 0) -eq [IntPtr]::Zero } 5 | Out-Null }

try {
  Start-Crisp $Exe "$base/" $profile
  Wait { (Title) -eq 'Uploads - Crisp' } 20 | Out-Null
  Start-Sleep -Seconds 1

  # Two files at once, read and sent in every way.
  Click 50 20
  $d = Dialog
  Start-Sleep -Milliseconds 500
  Shot $d 'upload-shell-dialog' -private
  Check 'the window names the site' ([U]::Text($d) -match '127\.0\.0\.1') "'$([U]::Text($d))'"
  Choose $d "`"big.bin`" `"$accent`""
  $g = Has 'done' 40
  $files = @($g.files); $big = $files | Where-Object name -eq 'big.bin'; $txt = $files | Where-Object name -eq $accent
  Check 'two files arrive in the page' ($files.Count -eq 2 -and $big.size -eq 3000000 -and $txt.size -eq 12 -and $txt.type -eq 'text/plain') (($files | ForEach-Object { "$($_.size) bytes $($_.type)" }) -join ', ')
  Check 'the page does not learn the folder' ("$($g.value)" -match '^C:\\fakepath\\' -and -not ($files | Where-Object { $_.path })) "value=$($g.value)"
  Check 'the date is the file''s own' ($big.modified -eq 1614834367000) "$($big.modified)"
  $r = $g."read:big.bin"; Check 'read by the page' ($r.sha -eq $bigSha) "$($r.size) bytes, $($r.sha)"
  $r = $g."halves:big.bin"; Check 'two parts read at once' ($r.sha -eq $bigSha) "$($r.size) bytes, $($r.sha)"
  $r = $g."sent:big.bin"; Check 'sent whole' ($r.sha -eq $bigSha) "$($r.size) bytes, $($r.sha)"
  $want = Sha ([byte[]]$bytes[500..899]); $r = $g."part:big.bin"
  Check 'sent in part' ($r.sha -eq $want) "$($r.size) bytes, $($r.sha)"
  $want = Sha ([byte[]]$bytes[2999900..2999999]); $r = $g."tail:big.bin"
  Check 'the last bytes sent' ($r.sha -eq $want) "$($r.size) bytes, $($r.sha)"
  $f = @($g.formdata)
  Check 'sent as form data' ($f.Count -eq 3 -and $f[0].sha -eq (Sha ([Text.Encoding]::ASCII.GetBytes('kept'))) -and $f[1].sha -eq $bigSha -and $f[2].sha -eq $textSha -and $f[2].file -eq $accent) (($f | ForEach-Object { "$($_.name) $($_.size)" }) -join ', ')
  Check 'kept in the page''s database' ("$($g.database)" -match '^big\.bin \d+$') "$($g.database)"

  Reset
  Click 50 20
  Cancel (Dialog)
  Check 'cancel' (Has 'cancelled') 'the page is told'
  Click 50 20
  $d = Dialog
  Check 'can be opened again after a cancel' ($d -ne [IntPtr]::Zero) "window=$($d -ne [IntPtr]::Zero)"
  Choose $d 'empty.txt'
  $g = Has 'done' 20
  $f = @($g.files)[0]
  Check 'an empty file' (@($g.files).Count -eq 1 -and $f.size -eq 0 -and @($g.formdata)[1].file -eq 'empty.txt') "$($f.name) $($f.size) bytes"

  # What the page asks for is what the window shows first.
  Click 50 70
  $d = Dialog
  $combos = @(0x470 | ForEach-Object { [U]::GetDlgItem($d, $_) })
  $kind = if ($combos[0] -ne [IntPtr]::Zero) { [U]::Text($combos[0]) } else { '' }
  Check 'shows the kinds asked for' ($kind -match '\*\.txt' -and $kind -match '\*\.png') "'$kind'"
  Choose $d $accent
  $g = Has 'kinds'
  Check 'one file where one is asked for' ("$($g.kinds)" -eq $accent) "$(@($g.kinds).Count) file"

  # A plain form that loads the next page.
  Click 50 120
  Choose (Dialog) 'big.bin'
  $g = Has 'form' 20
  $f = @($g.form)
  Check 'sent with a form' ($f.Count -eq 2 -and $f[1].file -eq 'big.bin' -and $f[1].sha -eq $bigSha) (($f | ForEach-Object { "$($_.name) $($_.size)" }) -join ', ')
  Check 'the next page loads' (Wait { (Title) -eq 'Form arrived - Crisp' } 10) (Title)

  # Folder uploads are off in WebKit on Windows (DirectoryUploadEnabled), so a folder input is a plain
  # file input. upload.rs refuses a folder window if an update turns them on.
  # The form's page writes its own address into the box when it is done, over one typed in the same moment.
  Wait { [U]::Text([U]::GetDlgItem($main, 110)) -like '*/form' } 10 | Out-Null; Start-Sleep -Milliseconds 300
  Go "$base/"; Wait { (Title) -eq 'Uploads - Crisp' } 10 | Out-Null; Start-Sleep -Milliseconds 800
  Reset
  Click 50 170
  $d = Dialog
  $said = if ($d -ne [IntPtr]::Zero) { [U]::Text($d) } else { '' }
  if ($d -ne [IntPtr]::Zero) { Cancel $d }
  $g = Has 'folder' 5
  Check 'a folder input asks for files' ($said -match '^Upload to 127\.0\.0\.1' -and $g.folder -eq 'cancelled') "window '$said', page got '$($g.folder)'"

  # A page cannot open the window by itself.
  Go "$base/?pushy"
  Has 'pushed' | Out-Null
  Start-Sleep -Seconds 1
  $d = Dialog 0
  Check 'no window without a click' ($d -eq [IntPtr]::Zero) "window=$($d -ne [IntPtr]::Zero)"
  if ($d -ne [IntPtr]::Zero) { Cancel $d }

  # A file that changes after it was picked is not sent as if nothing had happened.
  Go "$base/"; Start-Sleep -Seconds 2
  Click 50 270
  Choose (Dialog) 'late.txt'
  Has 'late' | Out-Null
  Start-Sleep -Milliseconds 1100
  [IO.File]::WriteAllText("$dir\late.txt", 'a longer second text')
  Go "$base/#late"
  $g = Has 'late-read'
  Check 'a changed file is refused' ("$($g.'late-read')" -match '^error') "$($g.'late-read')"
  $moved = try { Move-Item -LiteralPath "$dir\late.txt" "$dir\moved.txt"; $true } catch { $false }
  Check 'the file stays free to move' $moved "moved=$moved"

  # The box for prompt().
  Reset
  Go "$base/?prompt"; Wait { (Title) -eq 'Uploads - Crisp' } 10 | Out-Null; Start-Sleep -Seconds 1
  Click 50 220
  $d = Window 'CrispAsk' $null 5
  $edit = [U]::Under($d, 'Edit')
  $first = [U]::Text($edit)
  Shot $d 'upload-shell-prompt'
  Check 'prompt shows the site and the suggestion' ([U]::Text($d) -match '127\.0\.0\.1' -and $first -eq 'a "dozen"') "'$([U]::Text($d))', '$first'"
  [U]::SetText($edit, "tw$([char]0xF6)lf")
  [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  $g = Has 'prompt'
  Check 'prompt answer arrives' ($g.prompt -eq "tw$([char]0xF6)lf") "$("$($g.prompt)".Length) characters"
  Reset
  Click 50 220
  $d = Window 'CrispAsk' $null 5
  [U]::PostMessage($d, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null
  $g = Has 'prompt'
  Wait { (Title) -match 'null' } 4 | Out-Null
  Check 'prompt cancelled' ($d -ne [IntPtr]::Zero -and $g -and $null -eq $g.prompt -and (Title) -match 'null') (Title)
  $alive = -not $p.HasExited
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Check 'closes cleanly' ($alive -and $p.WaitForExit(10000)) "exit code $(if ($p.HasExited) { $p.ExitCode })"
} finally {
  Stop-All $server
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($profile -like "$env:TEMP\crisp-upload-*") { Remove-Item -LiteralPath $profile -Recurse -Force -ErrorAction SilentlyContinue }
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
