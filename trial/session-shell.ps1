# Checks the tabs that come back: Reopen closed tab with its history, the question after a crash, every start
# when that is chosen, and that nothing is written when history is off. Pages are local (daily-server.js), the
# profiles are throwaway folders.
#   powershell -File trial\quiet.ps1 -Script trial\session-shell.ps1 [-Arguments '-Part closed|crash|many']
# The parts can run side by side, each under a minute. The restart after an update is in update-shell.ps1.
# -Exe tests another crisp.exe (a baseline).
param([string]$Exe, [ValidateSet('', 'closed', 'crash', 'many')][string]$Part = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$base = Join-Path $PSScriptRoot "profiles\session-$Part-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$server = Start-Node 'daily-server.js' ''
$ports = $server.StandardOutput.ReadLine() -split ' '
$site = "http://127.0.0.1:$($ports[0])"
$web = New-Object Net.WebClient; $web.Proxy = $null
function Log { $t = $web.DownloadString("$site/log"); if ($t) { @($t -split "`n") } else { @() } }
function Forget { $web.DownloadString("$site/clear") | Out-Null }

$file = $null
function Use($name) { $script:profile = "$base\$name"; $script:file = "$profile\Crisp\Private\tabs.bin" }
# Without an address, as a user starts it.
function Start-Alone { Start-Crisp $Exe '' $profile }
function Page($n) {
  foreach ($try in 1, 2) { Go "$site/p/$n"; if (Wait { (Title) -eq "Page $n - Crisp" } 5) { return } }
}
function Add-Page($n) { $c = TabCount; Command 105; Wait { (TabCount) -eq $c + 1 } 5 | Out-Null; Start-Sleep -Milliseconds 500; Page $n }
# A click on a tab: the middle of its label.
function Select-Tab($i) {
  $strip = [U]::Under($script:main, 'SysTabControl32'); $r = [Strip]::Place([uint32]$script:p.Id, $strip, $i)
  Post $strip 0x0201 1 ([int](($r[0] + $r[2]) / 2)) ([int](($r[1] + $r[3]) / 2)); Post $strip 0x0202 0 ([int](($r[0] + $r[2]) / 2)) ([int](($r[1] + $r[3]) / 2))
}
function Labels { @(0..((TabCount) - 1) | ForEach-Object { [Strip]::Label([uint32]$script:p.Id, [U]::Under($script:main, 'SysTabControl32'), $_) }) }
function Bar { if ([U]::IsWindowVisible([U]::GetDlgItem($main, 143))) { [U]::Text([U]::GetDlgItem($main, 141)) } else { '' } }
function Press($id) { Start-Sleep -Milliseconds 700; [U]::PostMessage([U]::GetDlgItem($main, $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
# The browser disappears as in a crash.
function Kill-Crisp { taskkill /PID $script:p.Id /T /F | Out-Null; $script:p.WaitForExit(5000) | Out-Null; Start-Sleep -Milliseconds 300 }
function Quit { [U]::PostMessage($script:main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $script:p.WaitForExit(15000) | Out-Null; Start-Sleep -Milliseconds 300 }
function Written($more = 0) { Wait { (Test-Path $file) -and (Get-Item $file).LastWriteTime -gt $script:since } (8 + $more) }
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Strip {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr at, IntPtr size, uint type, uint protect);
  [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr at, IntPtr size, uint type);
  [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr size, out IntPtr n);
  [DllImport("kernel32.dll")] static extern bool WriteProcessMemory(IntPtr p, IntPtr at, byte[] buf, IntPtr size, out IntPtr n);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  public static int[] Place(uint pid, IntPtr strip, int i) {
    IntPtr p = OpenProcess(0x0038, false, pid), n; IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)4096, 0x3000, 4);
    SendMessageW(strip, 0x130A, (IntPtr)i, at); var b = new byte[16]; ReadProcessMemory(p, at, b, (IntPtr)16, out n);
    VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
    return new int[] { BitConverter.ToInt32(b, 0), BitConverter.ToInt32(b, 4), BitConverter.ToInt32(b, 8), BitConverter.ToInt32(b, 12) };
  }
  // The label of a tab: TCM_GETITEMW with its text in the browser's own memory.
  public static string Label(uint pid, IntPtr strip, int i) {
    IntPtr p = OpenProcess(0x0038, false, pid), n; if (p == IntPtr.Zero) return "no access";
    IntPtr at = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)4096, 0x3000, 4); long text = (long)at + 1024;
    var item = new byte[40]; BitConverter.GetBytes(1).CopyTo(item, 0); BitConverter.GetBytes(text).CopyTo(item, 16); BitConverter.GetBytes(200).CopyTo(item, 24);
    WriteProcessMemory(p, at, item, (IntPtr)40, out n); SendMessageW(strip, 0x133C, (IntPtr)i, at);
    var buf = new byte[400]; ReadProcessMemory(p, (IntPtr)text, buf, (IntPtr)400, out n); VirtualFreeEx(p, at, IntPtr.Zero, 0x8000); CloseHandle(p);
    var s = Encoding.Unicode.GetString(buf); int e = s.IndexOf('\0'); return e < 0 ? s : s.Substring(0, e);
  }
}
'@
function Processes { @(Get-CimInstance Win32_Process -Filter "name='WebKitWebProcess.exe' and parentprocessid=$($script:p.Id)").Count }

try {
  if ($Part -in '', 'closed') {
    Use 'closed'
    Start-Crisp $Exe "$site/p/1" $profile
    Wait { (Title) -eq 'Page 1 - Crisp' } 20 | Out-Null
    Add-Page 2; Page 22; Add-Page 3
    Select-Tab 1; Wait { (Title) -eq 'Page 22 - Crisp' } 5 | Out-Null
    Command 106; $closed = Wait { (TabCount) -eq 2 } 5
    Command 149; $here = Wait { (TabCount) -eq 3 -and (Title) -eq 'Page 22 - Crisp' } 8
    # While the page loads its tab shows the address, as with any page.
    Wait { ((Labels) -join '|') -eq 'Page 1|Page 22|Page 3' } 8 | Out-Null; $l = Labels
    Check 'a closed tab comes back where it was' ($closed -and $here -and ($l -join '|') -eq 'Page 1|Page 22|Page 3') ($l -join ', ')
    $can = [U]::IsWindowEnabled([U]::GetDlgItem($main, 101)); Command 101; $back = Wait { (Title) -eq 'Page 2 - Crisp' } 8
    Check 'with what Back leads to' ($can -and $back) "'$(Title)'"
    Command 105; Wait { (TabCount) -eq 4 } 5 | Out-Null; Start-Sleep -Milliseconds 500; Command 106; Wait { (TabCount) -eq 3 } 5 | Out-Null
    Command 149; Start-Sleep -Milliseconds 800
    Check 'a new tab page is not worth reopening' ((TabCount) -eq 3) "$(TabCount) tabs"
    foreach ($i in 40..51) { Add-Page $i; Command 106; Wait { (TabCount) -eq 3 } 5 | Out-Null }
    foreach ($i in 1..12) { Command 149; Start-Sleep -Milliseconds 350 }
    $all = 'Page 1|Page 2|Page 3|' + ((42..51 | ForEach-Object { "Page $_" }) -join '|')
    $c = [Diagnostics.Stopwatch]::StartNew(); Wait { ((Labels) -join '|') -eq $all } 20 | Out-Null; $l = Labels; $took = $c.ElapsedMilliseconds
    Check 'the last 10 of 12 come back' (($l -join '|') -eq $all) "$(TabCount) tabs after $took ms: $($l -join ', ')"
    foreach ($i in 1..10) { Command 106; Start-Sleep -Milliseconds 100 }; Wait { (TabCount) -eq 3 } 5 | Out-Null
    $script:since = Get-Date; Page 60; Written | Out-Null
    Command 133; $w = Window 'CrispHistory' $null 5; [U]::PostMessage([U]::GetDlgItem($w, 326), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    $box = Window 'CrispAsk' $null 5; $said = [U]::Text([U]::GetDlgItem($box, 0xFFFF)); $was = Test-Path $file
    [U]::PostMessage($box, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null; $gone = Wait { -not (Test-Path $file) } 5
    Command 149; Start-Sleep -Milliseconds 800
    Check 'Clear history forgets closed tabs and the file' ($said -match 'forgets the tabs you closed' -and $was -and $gone -and (TabCount) -eq 3) "file before: $was, gone: $gone, $(TabCount) tabs"
    Kill-Crisp
  }
  if ($Part -in '', 'crash') {
    Use 'crash'; $script:since = Get-Date
    Start-Crisp $Exe "$site/p/1" $profile
    Wait { (Title) -eq 'Page 1 - Crisp' } 20 | Out-Null
    Add-Page 2; Add-Page 3; $script:since = Get-Date; Page 33; $there = Written
    $raw = (@(Get-ChildItem "$profile\Crisp\Private" -File -Exclude *.lock | ForEach-Object { $b = [IO.File]::ReadAllBytes($_.FullName); [Text.Encoding]::ASCII.GetString($b) + [Text.Encoding]::Unicode.GetString($b) }) -join '')
    Check 'the open tabs are written down, and cannot be read' ($there -and $raw -notmatch '127\.0\.0\.1|/p/33') "file: $there"
    Kill-Crisp; Forget; Start-Crisp $Exe "$site/p/50" $profile; Wait { (Title) -eq 'Page 50 - Crisp' } 20 | Out-Null
    $said = Wait { Bar } 5; Start-Sleep -Milliseconds 500; $n = TabCount; $log = Log
    Check 'after a crash Crisp asks, and opens nothing by itself' ($said -eq 'Open the 3 tabs from last time?' -and $n -eq 1 -and ($log -join ' ') -eq '/p/50') "'$said', $n tab(s), asked for: $($log -join ' ')"
    foreach ($look in @(135, 'light'), @(136, 'dark')) { Command $look[0]; Start-Sleep -Milliseconds 500; Shot $main "session-shell-question-$($look[1])" }
    if (-not $said) { Check 'tabs come back after a crash' $false 'the other checks of this part are left out'; return }
    Forget; Press 143; $ok = Wait { (TabCount) -eq 4 -and (Title) -eq 'Page 33 - Crisp' } 8; Start-Sleep -Milliseconds 500; $l = Labels; $log = Log
    Check 'Open brings them back, and loads only the one that was shown' ($ok -and ($l -join '|') -eq 'Page 50|Page 1|Page 2|Page 33' -and ($log -join ' ') -eq '/p/33') "$($l -join ', '); asked for: $($log -join ' ')"
    $script:since = Get-Date; Page 34; Written | Out-Null; $first = [IO.File]::ReadAllBytes($file)
    # A second Crisp with the same profile.
    $one = $p; $oneMain = $main; Start-Crisp $Exe "$site/p/70" $profile; Wait { (Title) -eq 'Page 70 - Crisp' } 20 | Out-Null; Page 71; $asks = Bar; Start-Sleep -Seconds 6
    $same = -not (Compare-Object $first ([IO.File]::ReadAllBytes($file)) -SyncWindow 0)
    Check 'a second Crisp leaves the file of the first alone' ($same -and -not $asks) "the same: $same, its question: '$asks'"
    Kill-Crisp; $script:p = $one; $script:main = $oneMain; Kill-Crisp
    Start-Crisp $Exe "$site/p/50" $profile; Wait { (Title) -eq 'Page 50 - Crisp' } 20 | Out-Null
    $said = Wait { Bar } 5; Quit; $kept = Test-Path $file
    Start-Crisp $Exe "$site/p/50" $profile; Wait { (Title) -eq 'Page 50 - Crisp' } 20 | Out-Null; $again = Wait { Bar } 5
    Check 'a question without an answer is asked again' ($said -eq 'Open the 4 tabs from last time?' -and $kept -and $again -eq $said) "'$said', then '$again'"
    Press 145; Wait { -not (Bar) } 5 | Out-Null; Quit; $kept = Test-Path $file
    Start-Crisp $Exe "$site/p/50" $profile; Wait { (Title) -eq 'Page 50 - Crisp' } 20 | Out-Null; Start-Sleep -Seconds 1
    Check 'No, and closing Crisp, leave nothing' (-not $kept -and -not (Bar) -and (TabCount) -eq 1) "file: $kept, '$(Bar)'"
    Kill-Crisp
  }
  if ($Part -in '', 'many') {
    Use 'many'; $script:since = Get-Date
    Start-Crisp $Exe "$site/p/1" $profile
    Wait { (Title) -eq 'Page 1 - Crisp' } 20 | Out-Null; Command 152; Start-Sleep -Milliseconds 300
    foreach ($i in 2..20) { Add-Page $i }
    $before = Processes; Quit; $there = Test-Path $file; Forget
    $t = Get-Date; Start-Alone; $ok = Wait { (TabCount) -eq 20 -and (Title) -eq 'Page 20 - Crisp' } 15; $ms = [int]((Get-Date) - $t).TotalMilliseconds; Start-Sleep -Seconds 1
    $now = Processes; $log = Log; $l = Labels
    Check 'when chosen, every start opens the tabs of the last' ($there -and $ok -and $l[0] -eq 'Page 1' -and $l[19] -eq 'Page 20' -and -not (Bar)) "$(TabCount) tabs after $ms ms, '$(Title)'"
    Check '20 tabs do not start 20 processes' ($ok -and $now -le 2 -and $log.Count -le 1) "$before page processes before, $now after; asked for: $($log -join ' ')"
    Select-Tab 4
    Check 'a tab loads when it is chosen' (Wait { (Title) -eq 'Page 5 - Crisp' } 8) "'$(Title)'"
    Quit
    # History off: nothing on the disk.
    $set = "$profile\Crisp\Private\settings.txt"; [IO.File]::AppendAllText($set, "keep-history=no`n")
    Start-Alone; Start-Sleep -Seconds 1; Page 80; Add-Page 81; Start-Sleep -Seconds 7; $open = Test-Path $file; Quit; $after = Test-Path $file
    Check 'with history off no tabs are written down' (-not $open -and -not $after) "while open: $open, after: $after"
  }
} finally {
  Stop-All $server
  $n = @($results.Values | Where-Object { $_ }).Count
  "$n of $($results.Count) checks passed"
  [ordered]@{ date = (Get-Date -Format s); passed = $n; total = $results.Count; checks = $results } | ConvertTo-Json | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\session-shell$(if ($Part) { "-$Part" }).json"), $_) }
  if ($n -ne $results.Count) { exit 1 }
}
