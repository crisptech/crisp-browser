# Checks that the zip (scripts\package.ps1) runs on its own (about 1.5 minutes):
#  1. it unpacks into a temporary folder outside this repo and the window opens, with PATH cut
#     down to Windows' own folders and no CRISP_WEBKIT_BIN;
#  2. an HTTPS page loads (certificates from Windows' store) and is labelled "Secure (HTTPS)";
#  3. the bundled filter lists are found and used (the dashboard's blocking line);
#  4. the page process runs in its AppContainer (the packaged crisp-guard);
#  5. every DLL the browser's processes loaded came from the unpacked folder or from Windows,
#     never from this repo or its WebKit build;
#  6. a local MP4 plays and its frames reach the page (second start, rules reused);
#  7. the profile went to the default place, %LOCALAPPDATA%\Crisp\Profile (a throwaway one);
#  8. the bundled list of revoked certificates is used: revoked.badssl.com is refused;
#  9. pages still load after program files were moved in from another folder, as an update does. Moved
#     files keep their permissions, so the sandboxed processes could not read them up to 0.18.0.
# Writes results\package-shell.json. The temporary folder is removed at the end.
param([string]$Zip = '')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Zip) { $Zip = (Get-ChildItem (Join-Path $repo 'dist') -Filter 'crisp-*-win64.zip' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
if (-not $Zip -or -not (Test-Path $Zip)) { throw 'no zip in dist\: run scripts\package.ps1 first' }
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-package-test-$(Get-Date -Format yyyyMMddHHmmss)"
$home2 = Join-Path $work 'user'
New-Item -ItemType Directory -Force "$home2\AppData\Local", "$home2\AppData\Roaming", "$home2\Temp" | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
$t = Get-Date
[IO.Compression.ZipFile]::ExtractToDirectory($Zip, $work)
$unzipMs = [int]((Get-Date) - $t).TotalMilliseconds
$app = (Get-ChildItem $work -Directory -Filter 'crisp-*').FullName
$exe = Join-Path $app 'crisp.exe'

Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class P {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  public static string Text(IntPtr h) { var sb = new StringBuilder(4096); SendMessageW(h, 0x000D, (IntPtr)4096, sb); return sb.ToString(); }
}
'@

function Start-Packaged([string]$url) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`""
  $psi.UseShellExecute = $false
  $psi.WorkingDirectory = $home2
  foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
  $psi.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot;$env:SystemRoot\System32\Wbem"
  $psi.EnvironmentVariables['USERPROFILE'] = $home2
  $psi.EnvironmentVariables['LOCALAPPDATA'] = "$home2\AppData\Local"
  $psi.EnvironmentVariables['APPDATA'] = "$home2\AppData\Roaming"
  $psi.EnvironmentVariables['TEMP'] = "$home2\Temp"
  $psi.EnvironmentVariables['TMP'] = "$home2\Temp"
  $t0 = Get-Date
  $p = [Diagnostics.Process]::Start($psi)
  while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 20; $p.Refresh() }
  $script:windowMs = [int]((Get-Date) - $t0).TotalMilliseconds
  $p
}
function Wait-Title($p, $pattern, $seconds) {
  $t0 = Get-Date
  do { Start-Sleep -Milliseconds 250; $p.Refresh(); if ($p.MainWindowTitle -match $pattern) { break } } while (((Get-Date) - $t0).TotalSeconds -lt $seconds)
  $p.MainWindowTitle
}
function Get-Tree($p) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $ids = @($p.Id); $grew = $true
  while ($grew) { $grew = $false; foreach ($x in $all) { if ($ids -contains $x.ParentProcessId -and $ids -notcontains $x.ProcessId) { $ids += $x.ProcessId; $grew = $true } } }
  $all | Where-Object { $ids -contains $_.ProcessId -and $_.Name -ne 'conhost.exe' }
}
function Stop-Packaged($p) { taskkill /PID $p.Id /T /F | Out-Null; Start-Sleep -Seconds 2 }

$checks = [ordered]@{}
$facts = [ordered]@{ zipMB = [math]::Round((Get-Item $Zip).Length / 1MB, 1); unzipMs = $unzipMs }
$files = Get-ChildItem $app -Recurse -File
$facts.files = $files.Count
$facts.unpackedMB = [math]::Round(($files | Measure-Object Length -Sum).Sum / 1MB, 1)

# Run 1: an HTTPS page.
$p = Start-Packaged 'https://en.wikipedia.org/wiki/Web_browser'
$checks.starts_from_the_zip = $p.MainWindowHandle -ne 0
$facts.windowMs = $windowMs
$title = Wait-Title $p 'Wikipedia' 30
Start-Sleep -Seconds 3
$status = [P]::FindWindowExW($p.MainWindowHandle, [IntPtr]::Zero, 'msctls_statusbar32', [NullString]::Value)
$label = [P]::Text($status)
$facts.title = $title; $facts.connection = $label
$checks.https_page_loads = ($title -match 'Wikipedia') -and ($label -eq 'Secure (HTTPS)')

# The dashboard's summary names the blocking state.
[P]::SendMessageW($p.MainWindowHandle, 0x0111, [IntPtr]107, [IntPtr]::Zero) | Out-Null
$dash = [IntPtr]::Zero
for ($i = 0; $i -lt 50 -and $dash -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $dash = [P]::FindWindowW('CrispDashboard', [NullString]::Value) }
$summary = ''
for ($i = 0; $i -lt 40 -and $summary -notmatch 'Blocking'; $i++) { Start-Sleep -Milliseconds 200; $summary = [P]::Text([P]::GetDlgItem($dash, 214)) }
$blocking = ([regex]::Match($summary, 'Blocking [\d,]+ rules')).Value
$facts.blocking = $blocking; $facts.dashboardScore = [P]::Text([P]::GetDlgItem($dash, 210))
$checks.bundled_lists_block = $blocking -ne ''

# The packaged crisp-guard on the packaged browser.
$json = Join-Path $work 'guard.json'
& (Join-Path $app 'crisp-guard.exe') inspect --pid $p.Id --json $json | Out-Null
$g = Get-Content $json -Raw | ConvertFrom-Json
$page = @($g.processes | Where-Object { $_.name -eq 'WebKitWebProcess.exe' })
$facts.guardScore = $g.score
$facts.pageProcess = if ($page) { "appContainer=$($page[0].appContainer) integrity=$($page[0].integrity)" } else { 'none' }
$checks.page_process_sandboxed = $page.Count -ge 1 -and ($page | Where-Object { -not $_.appContainer }).Count -eq 0

# Where every loaded DLL came from.
$windows = $env:SystemRoot.TrimEnd('\') + '\'
$shipped = @{}; $files | ForEach-Object { $shipped[$_.Name.ToLower()] = $true }
$fromApp = 0; $fromWindows = 0; $wrong = @(); $other = @(); $unreadable = @()
foreach ($proc in Get-Tree $p) {
  try { $mods = (Get-Process -Id $proc.ProcessId -ErrorAction Stop).Modules } catch { $unreadable += $proc.Name; continue }
  if (-not $mods) { $unreadable += $proc.Name; continue }
  foreach ($m in $mods) {
    $f = $m.FileName
    if ($f.StartsWith($app + '\', 'OrdinalIgnoreCase')) { $fromApp++ }
    elseif ($f.StartsWith($repo + '\', 'OrdinalIgnoreCase') -or $shipped.ContainsKey($m.ModuleName.ToLower())) { $wrong += "$($proc.Name): $($m.ModuleName)" }
    elseif ($f.StartsWith($windows, 'OrdinalIgnoreCase')) { $fromWindows++ }
    else { $other += "$($proc.Name): $($m.ModuleName)" }
  }
}
$facts.modules = [ordered]@{ fromZip = $fromApp; fromWindows = $fromWindows; fromBuildOrWrongPlace = $wrong.Count; otherSoftware = @($other | Sort-Object -Unique); unreadable = @($unreadable | Sort-Object -Unique) }
$checks.nothing_loaded_from_the_build = $wrong.Count -eq 0 -and $fromApp -gt 0
if ($wrong) { "loaded from the wrong place: $($wrong -join '; ')" }
Stop-Packaged $p

# A site whose certificate was revoked. The test site is sometimes too slow to answer: one retry.
foreach ($attempt in 1, 2) {
  $p = Start-Packaged 'https://revoked.badssl.com/'
  $facts.revokedSite = Wait-Title $p '\w.* - Crisp$' 35
  $facts.revokedSiteAttempts = $attempt
  Stop-Packaged $p
  if ($facts.revokedSite -notin 'Not loaded: no answer - Crisp', 'Not loaded: connection dropped - Crisp') { break }
}
$checks.revoked_site_refused = $facts.revokedSite -eq 'Not loaded: certificate revoked - Crisp'

# Run 2: a local MP4 (served on 127.0.0.1), second start of the same profile.
$site = Join-Path $work 'site'
New-Item -ItemType Directory -Force $site | Out-Null
Copy-Item (Join-Path $root 'media\colors.mp4') $site
Set-Content -Encoding ascii "$site\index.html" @'
<!doctype html><html><head><title>Video test</title></head><body>
<video id="c" src="colors.mp4" muted autoplay width="320"></video>
<script>
const colour = () => {
  const canvas = document.createElement('canvas'); canvas.width = 32; canvas.height = 24;
  const g = canvas.getContext('2d'); g.drawImage(c, 0, 0, 32, 24);
  const [r, gr, b] = g.getImageData(16, 12, 1, 1).data;
  return r > 150 && gr < 90 && b < 90 ? 'R' : b > 150 && r < 90 && gr < 90 ? 'B' : r + gr + b < 60 ? 'K' : '?';
};
let colours = '';
const sample = t => { if (c.currentTime >= t) colours += colour(); else setTimeout(() => sample(t), 50); };
c.addEventListener('playing', () => { sample(1); sample(3); }, { once: true });
setTimeout(() => document.title = 'played ' + (c.error ? 'error' + c.error.code : c.currentTime.toFixed(1)) + ' ' + (colours || '-'), 5000);
</script></body></html>
'@
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
try {
  $p = Start-Packaged "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"
  $video = Wait-Title $p '^played ' 25
  Stop-Packaged $p

  # Run 3: the same files again, unpacked elsewhere and moved in one by one.
  $again = Join-Path $work 'again'
  [IO.Compression.ZipFile]::ExtractToDirectory($Zip, $again)
  $from = (Get-ChildItem $again -Directory).FullName
  $moved = 0
  foreach ($f in Get-ChildItem $from -Recurse -File) { $to = $app + $f.FullName.Substring($from.Length); [IO.File]::Delete($to); [IO.File]::Move($f.FullName, $to); $moved++ }
  $server2 = [Diagnostics.Process]::Start($spsi)
  $p = Start-Packaged "http://127.0.0.1:$($server2.StandardOutput.ReadLine())/index.html"
  $facts.afterMovingFiles = "$moved files, '$(Wait-Title $p '^played ' 25)'"
  Stop-Packaged $p
  $server2.StandardInput.Close(); $server2.WaitForExit(3000) | Out-Null
} finally { $server.StandardInput.Close(); $server.WaitForExit(3000) | Out-Null }
$facts.video = $video
$checks.video_plays = $video -match '^played (\d+\.\d) RB' -and [double]$Matches[1] -ge 2

$checks.files_moved_in_still_load = $facts.afterMovingFiles -match "'played \d"
$checks.profile_in_localappdata = Test-Path "$home2\AppData\Local\Crisp\Profile"

$passed = @($checks.Values | Where-Object { $_ }).Count
$out = [ordered]@{ zip = (Split-Path $Zip -Leaf); passed = $passed; of = $checks.Count; checks = $checks; facts = $facts }
$out | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $root 'results\package-shell.json')
foreach ($k in $checks.Keys) { '{0,-32} {1}' -f $k, $(if ($checks[$k]) { 'PASS' } else { 'FAIL' }) }
$facts | ConvertTo-Json -Depth 5
"$passed of $($checks.Count) checks passed"
Get-Process crisp, WebKitWebProcess, WebKitNetworkProcess, WebKitGPUProcess -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($app, 'OrdinalIgnoreCase') } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if (Test-Path $work) { "could not remove the temporary folder (a file is still in use)" }
