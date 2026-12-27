# Checks "Delete browsing data": everything a page stored is there before and gone after, in the page and in the
# files on the disk, a page that never stops writing gets nothing back, and Crisp's own data stays as it was.
# Pages are local (daily-server.js), the profile is a throwaway folder.
#   powershell -File trial\quiet.ps1 -Script trial\clear-shell.ps1
# About 1 minute. -Exe tests another crisp.exe (a baseline: it has no such window, so the data stays).
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
Add-Type -AssemblyName System.Security
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\clear-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$data = "$profile\Crisp"; $private = "$data\Private"
$server = Start-Node 'daily-server.js' ''
$ports = $server.StandardOutput.ReadLine() -split ' '
$site = "http://127.0.0.1:$($ports[0])"

function Page($path, $title, $seconds = 10) {
  foreach ($try in 1, 2) { Go "$site$path"; if (Wait { (Title) -like "$title - Crisp" } $seconds) { break } }
  (Title) -replace ' - Crisp$', ''
}
function Press($id, $w) { [U]::PostMessage([U]::GetDlgItem($w, $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 150 }
function Ticked($box) { (340, 341, 342 | ForEach-Object { [U]::Send([U]::GetDlgItem($box, $_), 0x00F0, 0, 0) }) -join '' }
function Text($box) { [U]::Text([U]::GetDlgItem($box, 0xFFFF)) }
function Ask { Command 151; Window 'CrispAsk' 'Delete browsing data' 5 }
# Answers the box, waits for the report and closes it.
function Delete($box) {
  Press 1 $box; $done = Window 'CrispAsk' 'Crisp' 60
  if ($done -eq [IntPtr]::Zero) { return 'no report' }
  $t = Text $done; Press 1 $done; Wait { [U]::IsWindowEnabled($script:main) } 5 | Out-Null; $t
}
# The files, outside Crisp's own folder, that hold something the pages stored. The browser has them open.
function Holding($text) {
  $latin = [Text.Encoding]::GetEncoding(28591); $wide = $latin.GetString([Text.Encoding]::Unicode.GetBytes($text))
  @(Get-ChildItem $data -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notlike "$private*" -and $_.FullName -notlike '*\ContentRules\*' } | Where-Object {
      try { $f = [IO.File]::Open($_.FullName, 'Open', 'Read', 'ReadWrite, Delete'); $b = New-Object byte[] $f.Length; $f.Read($b, 0, $b.Length) | Out-Null; $f.Close(); $s = $latin.GetString($b); $s.Contains($text) -or $s.Contains($wide) } catch { $false }
    } | ForEach-Object { $_.FullName.Substring($data.Length + 1).Split('\')[0] } | Sort-Object -Unique)
}
function Own { (@('settings.txt', 'bookmarks.html', 'passwords.bin') | ForEach-Object { (Get-FileHash (Join-Path $private $_)).Hash.Substring(0, 8) }) -join ' ' }

try {
  Start-Crisp $Exe "$site/p/1" $profile
  Wait { (Title) -eq 'Page 1 - Crisp' } 20 | Out-Null
  # Crisp's own data: a setting, a bookmark, and a password file that must not be touched.
  Command 136; Command 131; $w = Window 'CrispAsk' $null 5; Press 1 $w; Start-Sleep -Milliseconds 300
  $sealed = [Security.Cryptography.ProtectedData]::Protect([Text.Encoding]::UTF8.GetBytes("crisp passwords 1`n"), $null, 'CurrentUser')
  [IO.File]::WriteAllBytes("$private\passwords.bin", $sealed); $own = Own

  $t = Page '/store' 'stored'; Start-Sleep -Milliseconds 500; $has = Page '/look' 'has:*'
  $all = 'has: cookie, server cookie, local storage, session storage, database, cache storage, service worker, stored copy'
  Start-Sleep -Seconds 2; $before = Holding 'crispsecret'
  Check 'the page stored something of every kind' ($t -eq 'stored' -and $has -eq $all -and $before.Count -ge 4) "$has; on the disk: $($before -join ', ')"

  $box = Ask
  if ($box -eq [IntPtr]::Zero) { Check 'browsing data can be deleted' $false 'there is no such window; the other checks are left out'; return }
  $text = Text $box
  Check 'asks what to delete, and warns' ((Ticked $box) -eq '110' -and $text -match 'cannot be undone' -and $text -match 'not sent is lost') "ticked: $(Ticked $box)"
  foreach ($look in 'dark', 'light') { if ($look -eq 'light') { Press 2 $box; Command 135; Start-Sleep -Milliseconds 500; $box = Ask }; Shot $box "clear-shell-$look" }
  # Enter goes to the button with the keyboard: Cancel.
  Key ([U]::GetDlgItem($box, 2)) 0x0D; Wait { -not [U]::IsWindowVisible($box) } 5 | Out-Null; $has = Page '/look' 'has:*'
  Check 'Enter means Cancel, and nothing is deleted' ($has -eq $all) $has
  Command 136; Start-Sleep -Milliseconds 300

  # A page in another tab that writes all the time.
  Command 105; Wait { (TabCount) -eq 2 } 5 | Out-Null; Start-Sleep -Milliseconds 500; Page '/writer' 'writing' | Out-Null
  Command 105; Wait { (TabCount) -eq 3 } 5 | Out-Null; Start-Sleep -Milliseconds 500; Page '/look' 'has:*' | Out-Null
  $t0 = Get-Date; $said = Delete (Ask); $ms = [int]((Get-Date) - $t0).TotalMilliseconds
  $has = Wait { if ((Title) -like 'has:*') { (Title) -replace ' - Crisp$', '' } } 10
  Check 'deletes it and says so' ($said -eq 'Deleted: cookies and site data, stored copies of pages.') "'$said' after $ms ms"
  Check 'the page finds nothing afterwards, though another one never stopped writing' ($has -eq 'has: nothing') $has
  Start-Sleep -Seconds 1; $after = Holding 'crispsecret'
  Check 'nothing of it is left on the disk' (-not $after) "in: $(if ($after) { $after -join ', ' } else { 'none' })"
  Check 'passwords, bookmarks and settings are as they were' ((Own) -eq $own) "$own, now $(Own)"
  Command 133; $w = Window 'CrispHistory' $null 5; $n = [U]::Text([U]::GetDlgItem($w, 330))
  Check 'history stays unless it is ticked' ($n -match '^[1-9]') "'$n'"

  # History only: site data stays then.
  Page '/store' 'stored' | Out-Null
  $box = Ask; foreach ($i in 340, 341, 342) { Press $i $box }; $ticks = Ticked $box; $said = Delete $box
  $n = Wait { $x = [U]::Text([U]::GetDlgItem($w, 330)); if ($x -match '^(0|No)') { $x } } 5; $has = Page '/look' 'has:*'
  Check 'history alone' ($ticks -eq '001' -and $said -eq 'Deleted: history and closed tabs.' -and $n -and $has -match 'cookie, server cookie') "'$said'; history: '$n'; $has"

  # After a restart, with everything ticked.
  $box = Ask; Press 342 $box; $said = Delete $box
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $ended = $p.WaitForExit(15000)
  $left = Holding 'crispsecret'
  Start-Crisp $Exe "$site/look" $profile; $has = Wait { if ((Title) -like 'has:*') { (Title) -replace ' - Crisp$', '' } } 20
  Check 'still gone after a restart' ($said -like 'Deleted: cookies*history and closed tabs.' -and $ended -and -not $left -and $has -eq 'has: nothing') "'$said'; $has; on the disk: $(if ($left) { $left -join ', ' } else { 'none' })"
} finally {
  Stop-All $server
  $n = @($results.Values | Where-Object { $_ }).Count
  "$n of $($results.Count) checks passed"
  [ordered]@{ date = (Get-Date -Format s); passed = $n; total = $results.Count; checks = $results } | ConvertTo-Json | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'results\clear-shell.json'), $_) }
  if ($n -ne $results.Count) { exit 1 }
}
