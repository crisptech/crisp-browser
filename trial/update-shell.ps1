# Checks Crisp's updater end to end on an unpacked zip (about 20 seconds, nothing leaves this PC):
#  0. the zip's crisp.exe carries the key in crates\crisp-shell\update-key.pub and shows the
#     button (not pressed: that would ask github.com); with "none" there, it says it cannot
#     check and shows no button;
#  1. Crisp asks the server for nothing until the button is pressed;
#  2. an update file changed after signing is refused, and no zip is downloaded;
#  3. a zip that does not match the signed SHA-256 is refused, and no file changes;
#  4. a signed zip with an entry that climbs out of its folder ("..") is refused;
#  5. the real update downloads and is checked, and the running copy's files stay untouched
#     (WebKit starts new page processes from them until the restart);
#  6. "Restart now" puts it in (new crisp.exe, a filter list the user added kept) and starts the
#     new version (its dashboard says 99.0.0) on the page shown before;
#  7. the old files are removed once the old version has ended;
#  8. a downloaded update (99.0.1) also goes in when Crisp is simply closed;
#  9. with the newest Crisp, the button asks for the lists of revoked certificates, of dangerous
#     sites and of YouTube's ad fields: older ones are not offered, a list file changed after signing is refused and does not
#     keep the other list from being checked;
# 10. a list that does not match its signed SHA-256 is refused and the installed one stays;
# 11. newer lists go in while Crisp runs, and the restarted Crisp uses them;
# 12. a signed update file without a date is named as possibly old;
# 13. once a dated one was seen, an older one and one without a date are refused, also after a restart;
# 14. a date in the future is named and not remembered: the right file is taken afterwards.
# The "new version" is this crisp.exe built with CRISP_VERSION_OVERRIDE=99.0.0 (in
# target\update-test), packed like a release. Updates are signed with a throwaway key made by
# scripts\update-key.ps1 in the temporary folder and given to Crisp through
# CRISP_TEST_UPDATE_KEY (honoured only together with a 127.0.0.1 address).
# Writes results\update-shell.json. The temporary folder is removed at the end.
param([string]$Zip = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Zip) { $Zip = (Get-ChildItem (Join-Path $repo 'dist') -Filter 'crisp-*-win64.zip' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
if (-not $Zip -or -not (Test-Path $Zip)) { throw 'no zip in dist\: run scripts\package.ps1 first' }
$newExe = Join-Path $repo 'target\update-test\release\crisp.exe'
# Always build (incremental, seconds when nothing changed), so the 99.0.0 copy never lags the source.
$env:CRISP_VERSION_OVERRIDE = '99.0.0'
# cargo reports progress on stderr, which PowerShell 5.1 turns into errors under 'Stop'.
$ErrorActionPreference = 'Continue'
cargo build --manifest-path (Join-Path $repo 'Cargo.toml') --release -j 4 -p crisp-shell --target-dir (Join-Path $repo 'target\update-test') 2>&1 | Out-Null
$built = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
Remove-Item Env:\CRISP_VERSION_OVERRIDE
if ($built -ne 0) { throw 'building the 99.0.0 test copy failed' }
$realKey = (Get-Content (Join-Path $repo 'crates\crisp-shell\update-key.pub') | Where-Object { $_ -and -not $_.StartsWith('#') } | Select-Object -First 1).Trim()
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-update-test-$(Get-Date -Format yyyyMMddHHmmss)"
$home2 = Join-Path $work 'user'
New-Item -ItemType Directory -Force "$home2\AppData\Local", "$home2\AppData\Roaming", "$home2\Temp", "$work\srv", "$work\key" | Out-Null
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem, System.Core, System.Security
[IO.Compression.ZipFile]::ExtractToDirectory($Zip, $work)
$app = (Get-ChildItem $work -Directory -Filter 'crisp-*').FullName
$oldName = Split-Path $app -Leaf
$exe = Join-Path $app 'crisp.exe'
Set-Content -Encoding ascii "$app\filters\mine.txt" '||added-by-the-user.example^'

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class U {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  public static string Text(IntPtr h) { var sb = new StringBuilder(4096); SendMessageW(h, 0x000D, (IntPtr)4096, sb); return sb.ToString(); }
}
'@

# Zip a staged folder the way scripts\package.ps1 does (forward slashes), plus extra entries.
function New-Zip([string]$stage, [string]$zip, [hashtable]$extra = @{}) {
  $name = Split-Path $stage -Leaf
  $out = [IO.File]::Open($zip, [IO.FileMode]::CreateNew)
  $a = New-Object IO.Compression.ZipArchive($out, [IO.Compression.ZipArchiveMode]::Create)
  try {
    foreach ($f in Get-ChildItem $stage -Recurse -File) {
      [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($a, $f.FullName, "$name/" + $f.FullName.Substring($stage.Length + 1).Replace('\', '/'), [IO.Compression.CompressionLevel]::Fastest)
    }
    foreach ($k in $extra.Keys) {
      $w = New-Object IO.StreamWriter($a.CreateEntry($k).Open()); $w.Write($extra[$k]); $w.Dispose()
    }
  } finally { $a.Dispose(); $out.Dispose() }
}
# Signs text with the throwaway key (as scripts\sign-update.ps1 does) into crisp-update.txt/.sig.
function Write-Signed([string]$text, [string]$name = 'crisp-update') {
  $entropy = [Text.Encoding]::ASCII.GetBytes('Crisp update key 1')
  $blob = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes("$work\key\k.key"), $entropy, 'CurrentUser')
  $s = New-Object Security.Cryptography.ECDsaCng ([Security.Cryptography.CngKey]::Import($blob, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob))
  $s.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
  $bytes = [Text.Encoding]::UTF8.GetBytes($text)
  [IO.File]::WriteAllBytes("$work\srv\$name.txt", $bytes)
  [IO.File]::WriteAllText("$work\srv\$name.sig", (-join ($s.SignData($bytes) | ForEach-Object { $_.ToString('x2') })))
}
function Now { [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() }
function Hash([string]$f) { (Get-FileHash $f -Algorithm SHA256).Hash }

# The new version: same files, the 99.0.0 crisp.exe, folder crisp-99.0.0-win64.
$newName = 'crisp-99.0.0-win64'
$stage = Join-Path $work "build\$newName"
New-Item -ItemType Directory -Force (Split-Path $stage -Parent) | Out-Null
Copy-Item -Recurse $app $stage
Remove-Item "$stage\filters\mine.txt"
Copy-Item -Force $newExe "$stage\crisp.exe"
$goodZip = "$work\build\$newName.zip"
New-Zip $stage $goodZip
New-Zip $stage "$work\build\evil.zip" @{ "$newName/../escaped.txt" = 'should never be written' }
# 99.0.1: the same files plus a marker, for the update that goes in on close.
$nextName = 'crisp-99.0.1-win64'
Copy-Item -Recurse $stage "$work\build\$nextName"
Set-Content -Encoding ascii "$work\build\$nextName\marker-99.0.1.txt" 'next'
$nextZip = "$work\build\$nextName.zip"
New-Zip "$work\build\$nextName" $nextZip

& (Join-Path $repo 'scripts\update-key.ps1') -KeyFile "$work\key\k.key" -PublicOut "$work\key\pub.txt" | Out-Null
$pubHex = (Get-Content "$work\key\pub.txt" | Where-Object { $_ -and -not $_.StartsWith('#') } | Select-Object -First 1).Trim()

$log = "$work\requests.log"
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$work\srv`" `"$log`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$port = $server.StandardOutput.ReadLine()
$base = "http://127.0.0.1:$port"
New-Item -ItemType File -Force $log | Out-Null
Set-Content -Encoding ascii "$work\srv\page.html" '<!doctype html><title>Before the update</title><p>page</p>'

function Start-App([string]$url, [switch]$NoKey) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`""
  $psi.UseShellExecute = $false
  $psi.WorkingDirectory = $home2
  foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
  if (-not $NoKey) {
    $psi.EnvironmentVariables['CRISP_TEST_UPDATE_URL'] = "$base/crisp-update.txt"
    $psi.EnvironmentVariables['CRISP_TEST_UPDATE_KEY'] = $pubHex
  }
  $psi.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\Wbem"
  $psi.EnvironmentVariables['USERPROFILE'] = $home2
  $psi.EnvironmentVariables['LOCALAPPDATA'] = "$home2\AppData\Local"
  $psi.EnvironmentVariables['APPDATA'] = "$home2\AppData\Roaming"
  $psi.EnvironmentVariables['TEMP'] = "$home2\Temp"
  $psi.EnvironmentVariables['TMP'] = "$home2\Temp"
  $p = [Diagnostics.Process]::Start($psi)
  $t0 = Get-Date
  while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 50; $p.Refresh() }
  $p
}
function Open-Dash([IntPtr]$main) {
  [U]::SendMessageW($main, 0x0111, [IntPtr]107, [IntPtr]::Zero) | Out-Null
  for ($i = 0; $i -lt 50; $i++) {
    Start-Sleep -Milliseconds 100
    $h = [IntPtr]::Zero
    while (($h = [U]::FindWindowExW([IntPtr]::Zero, $h, 'CrispDashboard', [NullString]::Value)) -ne [IntPtr]::Zero) {
      $o = 0; [void][U]::GetWindowThreadProcessId($h, [ref]$o)
      $mo = 0; [void][U]::GetWindowThreadProcessId($main, [ref]$mo)
      if ($o -eq $mo) { return $h }
    }
  }
  [IntPtr]::Zero
}
function Tab-Count([IntPtr]$main) { [int][U]::SendMessageW([U]::FindWindowExW($main, [IntPtr]::Zero, 'SysTabControl32', [NullString]::Value), 0x1304, [IntPtr]::Zero, [IntPtr]::Zero) }
function Get-UpdateText($dash) { [U]::Text([U]::GetDlgItem($dash, 219)) }
# The new text comes with a message of its own, a moment after the press. Until then the answer to the press before still stands there.
function Press($dash) {
  $was = Get-UpdateText $dash
  [U]::SendMessageW($dash, 0x0111, [IntPtr]218, [U]::GetDlgItem($dash, 218)) | Out-Null
  $t0 = Get-Date
  while ((Get-UpdateText $dash) -ceq $was -and ((Get-Date) - $t0).TotalSeconds -lt 2) { Start-Sleep -Milliseconds 10 }
}
function Wait-Text($dash, [string]$pattern, [int]$seconds) {
  $t0 = Get-Date
  do { $t = Get-UpdateText $dash; if ($t -match $pattern) { break }; Start-Sleep -Milliseconds 100 } while (((Get-Date) - $t0).TotalSeconds -lt $seconds)
  [pscustomobject]@{ Text = $t; Ms = [int]((Get-Date) - $t0).TotalMilliseconds }
}
# While an update is on offer the button installs it. With its zip gone that fails, and the next press asks again.
function Drop-Offer($dash) {
  Move-Item "$work\srv\$newName.zip" "$work\srv\away.zip"
  Press $dash; [void](Wait-Text $dash 'failed' 30)
  Move-Item "$work\srv\away.zip" "$work\srv\$newName.zip"
}
function Requests { @(Get-Content $log -ErrorAction SilentlyContinue | Where-Object { $_ -ne '/page.html' -and $_ -ne '/favicon.ico' }) }
function Stop-AppFolder {
  Get-CimInstance Win32_Process -Property ProcessId, ExecutablePath | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($app, [StringComparison]::OrdinalIgnoreCase) } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

$checks = [ordered]@{}
$facts = [ordered]@{ oldZip = Split-Path $Zip -Leaf; newZipMB = [math]::Round((Get-Item $goodZip).Length / 1MB, 1) }
try {
  # 0. The built-in key, as shipped (no test key given; the button is not pressed).
  $p = Start-App "$base/page.html" -NoKey
  $dash = Open-Dash $p.MainWindowHandle
  Start-Sleep -Milliseconds 300
  $facts.builtInKeyText = Get-UpdateText $dash
  $btn = [U]::GetDlgItem($dash, 218)
  if ($realKey -eq 'none') {
    $checks.no_key_no_button = ($facts.builtInKeyText -match 'cannot check for updates') -and -not [U]::IsWindowVisible($btn)
  } else {
    $facts.builtInKey = $realKey.Substring(0, 16) + '...'
    $inExe = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains($realKey)
    $checks.built_in_key_button = $inExe -and ($facts.builtInKeyText -match 'only when you press') -and [U]::IsWindowVisible($btn) -and [U]::IsWindowEnabled($btn)
  }
  taskkill /PID $p.Id /T /F | Out-Null; Start-Sleep -Seconds 2

  # 1. Nothing is asked for before the button.
  $p = Start-App "$base/page.html"
  $oldPid = $p.Id
  $dash = Open-Dash $p.MainWindowHandle
  Start-Sleep -Seconds 3
  $facts.idleText = Get-UpdateText $dash
  $checks.nothing_asked_before_the_button = (Requests).Count -eq 0 -and $facts.idleText -match '^Crisp 0\.\d+\.\d+, built \d{4}-\d\d-\d\d\. Revoked certificates as of \d{4}-\d\d-\d\d, dangerous sites as of \d{4}-\d\d-\d\d, YouTube ads as of \d{4}-\d\d-\d\d\. Crisp checks only when you press'

  # 2. An update file changed after signing.
  Write-Signed "crisp-update 1`nversion 99.0.0`nurl $base/$newName.zip`nsize $((Get-Item $goodZip).Length)`nsha256 $((Hash $goodZip).ToLower())`nfolder $newName`nsigned $(Now)`n"
  $good = [IO.File]::ReadAllText("$work\srv\crisp-update.txt")
  [IO.File]::WriteAllText("$work\srv\crisp-update.txt", $good.Replace('version 99.0.0', 'version 99.0.1'))
  Copy-Item $goodZip "$work\srv\$newName.zip"
  Press $dash
  $r = Wait-Text $dash 'failed' 15
  $facts.changedFile = $r.Text
  $checks.changed_update_file_refused = $r.Text -match 'signature is not valid' -and -not ((Requests) -match '\.zip$')

  # 12. No date, as in the files before 0.23.4.
  $signedAt = [long]([regex]::Match($good, 'signed (\d+)').Groups[1].Value)
  function Dated($when) { if ($when) { $good.Replace("signed $signedAt", "signed $when") } else { $good.Replace("signed $signedAt`n", '') } }
  Write-Signed (Dated $null)
  Press $dash
  $facts.noDate = (Wait-Text $dash 'is available|failed' 15).Text
  $checks.no_date_is_named = $facts.noDate -match 'is available .*has no date, so it may be an old one'
  Drop-Offer $dash
  Write-Signed $good

  # 3. A zip that does not match the signed hash (one byte changed, same size).
  [IO.File]::WriteAllText("$work\srv\crisp-update.txt", $good)
  $bytes = [IO.File]::ReadAllBytes($goodZip); $bytes[1000] = $bytes[1000] -bxor 0xFF
  [IO.File]::WriteAllBytes("$work\srv\$newName.zip", $bytes)
  $before = Hash $exe
  Press $dash
  $r = Wait-Text $dash 'is available' 15
  $facts.checkMs = $r.Ms
  Press $dash
  $r = Wait-Text $dash 'failed' 60
  $facts.changedZip = $r.Text
  $checks.changed_zip_refused = $r.Text -match 'does not match the signed size and SHA-256' -and (Hash $exe) -eq $before -and -not (Test-Path "$app\.update") -and -not (Test-Path "$app\.old")

  # 4. A signed zip with an entry outside its folder.
  $evil = "$work\build\evil.zip"
  Copy-Item -Force $evil "$work\srv\$newName.zip"
  Write-Signed "crisp-update 1`nversion 99.0.0`nurl $base/$newName.zip`nsize $((Get-Item $evil).Length)`nsha256 $((Hash $evil).ToLower())`nfolder $newName`nsigned $(Now)`n"
  Press $dash
  Wait-Text $dash 'is available' 15 | Out-Null
  Press $dash
  $r = Wait-Text $dash 'failed' 60
  $facts.escapingZip = $r.Text
  $escaped = @(Get-ChildItem $work -Recurse -Filter 'escaped.txt' -ErrorAction SilentlyContinue)
  $checks.escaping_zip_refused = $r.Text -match 'outside its folder' -and $escaped.Count -eq 0 -and (Hash $exe) -eq $before

  # 13 and 14. The signed file of an hour ago, one without a date, and one from the future. An old list too, further down.
  Write-Signed (Dated ($signedAt - 3600))
  Press $dash
  $facts.olderFile = (Wait-Text $dash 'is available|failed' 15).Text
  Write-Signed (Dated $null)
  Press $dash; Start-Sleep -Milliseconds 500
  $facts.noDateLater = (Wait-Text $dash 'is available|has no date' 15).Text
  Write-Signed (Dated ($signedAt + 864000))
  Press $dash
  $facts.futureFile = (Wait-Text $dash 'is available|failed: (?!the update file has no date)' 15).Text
  Drop-Offer $dash
  $olderRefused = $facts.olderFile -match 'already seen one .*old one, refused' -and $facts.noDateLater -match 'failed: the update file has no date.*refused'

  # 5. The real update.
  Copy-Item -Force $goodZip "$work\srv\$newName.zip"
  Write-Signed (Dated (Now))  # a later date than the zip of step 4 had
  Press $dash
  Wait-Text $dash 'is available' 15 | Out-Null
  Press $dash
  $r = Wait-Text $dash 'downloaded and checked|failed' 120
  $facts.installText = $r.Text; $facts.installMs = $r.Ms
  $checks.future_date_named_not_remembered = $facts.futureFile -match 'is available .*in the future' -and $r.Text -match 'downloaded and checked'
  $checks.update_ready_files_untouched = $r.Text -match 'Crisp 99\.0\.0 is downloaded and checked' -and (Hash $exe) -eq $before -and
    -not (Test-Path "$app\.old") -and (Test-Path "$app\.update\ready")
  $facts.zipRequests = @((Requests) -match '\.zip$').Count

  # 6. Restart into the new version, with two more tabs that must come back.
  Set-Content -Encoding ascii "$work\srv\two.html" '<!doctype html><title>Another tab</title><p>page</p>'
  foreach ($page in 'two', 'page') {
    [U]::SendMessageW($p.MainWindowHandle, 0x0111, [IntPtr]105, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 800
    [U]::SendMessageW([U]::GetDlgItem($p.MainWindowHandle, 110), 0x000C, [IntPtr]::Zero, (New-Object Text.StringBuilder "$base/$page.html")) | Out-Null
    [U]::SendMessageW($p.MainWindowHandle, 0x0111, [IntPtr]104, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 1200
  }
  $facts.tabsBefore = Tab-Count $p.MainWindowHandle
  $t0 = Get-Date
  Press $dash
  $p.WaitForExit(20000) | Out-Null
  $new = $null
  for ($i = 0; $i -lt 150 -and -not $new; $i++) {
    Start-Sleep -Milliseconds 200
    $new = Get-Process crisp -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $oldPid -and $_.MainWindowHandle -ne 0 -and $_.Path -and $_.Path.StartsWith($app, [StringComparison]::OrdinalIgnoreCase) } | Select-Object -First 1
  }
  $facts.restartMs = [int]((Get-Date) - $t0).TotalMilliseconds
  $facts.oldEnded = $p.HasExited
  if ($new) {
    $t1 = Get-Date
    # Usually 0.2 s. Up to 30 s when the first browser was closed before its block lists were compiled: they are compiled again.
    do { Start-Sleep -Milliseconds 200; $new.Refresh() } while ($new.MainWindowTitle -notmatch 'Before the update' -and ((Get-Date) - $t1).TotalSeconds -lt 60)
    $facts.newTitle = $new.MainWindowTitle
    $facts.titleMs = [int]((Get-Date) - $t1).TotalMilliseconds
    if ($facts.newTitle -notmatch 'Before the update') { $facts.serverSaw = (Get-Content $log -Tail 5) -join ' '
      $facts.statusNow = [U]::Text([U]::FindWindowExW($new.MainWindowHandle, [IntPtr]::Zero, 'msctls_statusbar32', [NullString]::Value))
      $facts.processesNow = @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($app, [StringComparison]::OrdinalIgnoreCase) } |
        ForEach-Object { "$($_.Name) $($_.ProcessId) of $($_.ParentProcessId), started $([int]($_.CreationDate - $t0).TotalMilliseconds) ms, cpu $([int](($_.KernelModeTime + $_.UserModeTime) / 10000)) ms, $($_.ThreadCount) threads, $([IO.Path]::GetDirectoryName($_.ExecutablePath).Substring($app.Length))" }) }
    $facts.tabsAfter = Tab-Count $new.MainWindowHandle
    $checks.all_tabs_come_back = $facts.tabsBefore -eq 3 -and $facts.tabsAfter -eq 3
    $dash2 = Open-Dash $new.MainWindowHandle
    Start-Sleep -Milliseconds 300
    $facts.newText = Get-UpdateText $dash2
    $checks.restart_installs_new_version = $facts.oldEnded -and $facts.newText -match '^Crisp 99\.0\.0, built' -and $facts.newTitle -match 'Before the update' -and
      (Hash $exe) -eq (Hash $newExe) -and (Get-Content "$app\filters\mine.txt") -eq '||added-by-the-user.example^'
    # 7. The old files go once the old processes have ended.
    $t2 = Get-Date
    while (((Test-Path "$app\.old") -or (Test-Path "$app\.update")) -and ((Get-Date) - $t2).TotalSeconds -lt 60) { Start-Sleep -Milliseconds 250 }
    $facts.cleanupMs = [int]((Get-Date) - $t2).TotalMilliseconds
    $checks.old_files_removed = -not (Test-Path "$app\.old") -and -not (Test-Path "$app\.update")

    # 8. 99.0.1, downloaded, then Crisp is closed instead of restarted.
    Copy-Item -Force $nextZip "$work\srv\$nextName.zip"
    Write-Signed "crisp-update 1`nversion 99.0.1`nurl $base/$nextName.zip`nsize $((Get-Item $nextZip).Length)`nsha256 $((Hash $nextZip).ToLower())`nfolder $nextName`nsigned $(Now)`n"
    Press $dash2
    Wait-Text $dash2 'is available' 15 | Out-Null
    Press $dash2
    $r = Wait-Text $dash2 'downloaded and checked|failed' 120
    $facts.nextText = $r.Text
    $beforeClose = Test-Path "$app\marker-99.0.1.txt"
    [U]::SendMessageW($new.MainWindowHandle, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    $new.WaitForExit(20000) | Out-Null
    $checks.closing_installs_downloaded_update = $r.Text -match '99\.0\.1 is downloaded' -and -not $beforeClose -and $new.HasExited -and
      (Test-Path "$app\marker-99.0.1.txt") -and (Get-Content "$app\filters\mine.txt") -eq '||added-by-the-user.example^'

    # 9 to 11. The three lists. The app folder now holds the 99.0.0 crisp.exe.
    $lists = 'crisp-revoked', 'crisp-dangerous', 'crisp-youtube'
    $installed = @{}; $listBefore = @{}
    foreach ($l in $lists) { $installed[$l] = [BitConverter]::ToInt64([IO.File]::ReadAllBytes("$app\$l.bin"), 16); $listBefore[$l] = Hash "$app\$l.bin" }
    # Puts a list on the server that was made so many seconds after the installed one, signed.
    function Publish([string]$l, [long]$later) {
      $b = [IO.File]::ReadAllBytes("$app\$l.bin"); [BitConverter]::GetBytes([long]($installed[$l] + $later)).CopyTo($b, 16); [IO.File]::WriteAllBytes("$work\srv\$l.bin", $b)
      Write-Signed "$l 1`nmade $($installed[$l] + $later)`nurl $base/$l.bin`nsize $($b.Length)`nsha256 $((Hash "$work\srv\$l.bin").ToLower())`n" $l
    }
    function Unchanged { -not @($lists | Where-Object { (Hash "$app\$_.bin") -ne $listBefore[$_] }).Count }
    Write-Signed "crisp-update 1`nversion 99.0.0`nurl $base/$newName.zip`nsize 1`nsha256 $((Hash $goodZip).ToLower())`nfolder $newName`nsigned $(Now)`n"
    $p = Start-App "$base/page.html"
    $dash = Open-Dash $p.MainWindowHandle
    foreach ($l in $lists) { Publish $l -86400 }
    $newest = [IO.File]::ReadAllText("$work\srv\crisp-update.txt")
    Write-Signed ($newest -replace 'signed \d+', "signed $($signedAt - 3600)")
    Press $dash
    $facts.olderAfterRestart = (Wait-Text $dash 'is the newest version|failed' 15).Text
    $checks.older_file_refused = $olderRefused -and $facts.olderAfterRestart -match 'already seen one .*old one, refused'
    Write-Signed $newest
    Press $dash
    $facts.olderLists = (Wait-Text $dash 'is the newest version' 15).Text
    Publish 'crisp-revoked' 86400
    $text = [IO.File]::ReadAllText("$work\srv\crisp-revoked.txt")
    [IO.File]::WriteAllText("$work\srv\crisp-revoked.txt", $text.Replace("made $($installed['crisp-revoked'] + 86400)", "made $($installed['crisp-revoked'] + 99999)"))
    Press $dash
    $facts.changedListFile = (Wait-Text $dash 'could not be checked|signature checked' 15).Text
    # The list of the day before the one that was just seen.
    Publish 'crisp-dangerous' -172800
    Press $dash; Start-Sleep -Milliseconds 500
    $facts.olderList = (Wait-Text $dash 'dangerous sites could not be checked' 15).Text
    $checks.older_list_file_refused = $facts.olderList -match 'dangerous sites could not be checked: the list file is from .* old one, refused'
    $checks.older_or_changed_list_not_offered = $facts.olderLists -match 'Nothing newer than the list of revoked certificates .*, the list of dangerous sites .* and the list of YouTube ads' -and
      $facts.changedListFile -match 'Nothing newer than the list of dangerous sites .* and the list of YouTube ads .*revoked certificates could not be checked: .*signature is not valid' -and -not ((Requests) -match '\.bin$')

    foreach ($l in $lists) { Publish $l 86400 }
    $b = [IO.File]::ReadAllBytes("$work\srv\crisp-revoked.bin"); $b[5000] = $b[5000] -bxor 1; [IO.File]::WriteAllBytes("$work\srv\crisp-revoked.bin", $b)
    Press $dash
    $facts.listsOffered = (Wait-Text $dash 'signature checked' 15).Text
    Press $dash
    $facts.changedList = (Wait-Text $dash 'failed' 60).Text
    $facts.changedListLeft = "lists kept: $(Unchanged), leftovers: $(@(Get-ChildItem "$app\.update" -Force -ErrorAction SilentlyContinue).Name -join ' ')"
    $checks.changed_list_refused = $facts.listsOffered -match 'Newer: the list of revoked certificates .*, the list of dangerous sites .* and the list of YouTube ads' -and $facts.changedList -match 'does not match the signed size and SHA-256' -and
      (Unchanged) -and -not (Test-Path "$app\.update")

    foreach ($l in $lists) { Publish $l 86400 }
    Press $dash
    Wait-Text $dash 'signature checked' 15 | Out-Null
    Press $dash
    $r = Wait-Text $dash 'In place|failed' 60
    $facts.listsInstalled = $r.Text; $facts.listsInstallMs = $r.Ms
    $listsIn = -not @($lists | Where-Object { (Hash "$app\$_.bin") -ne (Hash "$work\srv\$_.bin") }).Count
    $oldPid = $p.Id
    Press $dash
    $p.WaitForExit(20000) | Out-Null
    $new = $null
    for ($i = 0; $i -lt 150 -and -not $new; $i++) {
      Start-Sleep -Milliseconds 200
      $new = Get-Process crisp -ErrorAction SilentlyContinue | Where-Object { $_.Id -ne $oldPid -and (Test-BrowserWindow $_) -and $_.Path -and $_.Path.StartsWith($app, [StringComparison]::OrdinalIgnoreCase) } | Select-Object -First 1
    }
    $dash = Open-Dash $new.MainWindowHandle
    Start-Sleep -Milliseconds 300
    $facts.listAfterRestart = Get-UpdateText $dash
    $r1, $d1, $y1 = $lists | ForEach-Object { [DateTimeOffset]::FromUnixTimeSeconds($installed[$_] + 86400).ToString('yyyy-MM-dd') }
    $t3 = Get-Date
    while ((Test-Path "$app\.old") -and ((Get-Date) - $t3).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 250 }
    $checks.newer_lists_go_in = $listsIn -and $facts.listAfterRestart -match "Revoked certificates as of $r1, dangerous sites as of $d1, YouTube ads as of $y1" -and -not (Test-Path "$app\.old")
  } else {
    $checks.restart_installs_new_version = $false
    $checks.old_files_removed = $false
    $checks.closing_installs_downloaded_update = $false
  }
} catch {
  "ERROR at line $($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)"
} finally {
  Stop-AppFolder
  $server.StandardInput.Close(); $server.WaitForExit(3000) | Out-Null
}

$passed = @($checks.Values | Where-Object { $_ }).Count
$out = [ordered]@{ passed = $passed; of = $checks.Count; checks = $checks; facts = $facts }
$json = $out | ConvertTo-Json -Depth 5
$json = $json.Replace($work.Replace('\', '\\'), '<temp>').Replace($work, '<temp>')
Set-Content -Encoding utf8 (Join-Path $root 'results\update-shell.json') $json
foreach ($k in $checks.Keys) { '{0,-34} {1}' -f $k, $(if ($checks[$k]) { 'PASS' } else { 'FAIL' }) }
$facts | ConvertTo-Json -Depth 5
"$passed of $($checks.Count) checks passed"
Start-Sleep -Seconds 1
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if (Test-Path $work) { "could not remove the temporary folder (a file is still in use)" }
