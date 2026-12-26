# Checks downloads. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\downloads-shell.ps1
# Files only ever go to a folder inside the throwaway profile, which is set as the download folder
# before the browser starts. Screenshots: results\downloads-shell-*.png, and the ones
# that show folder names in profiles\.
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
# In TEMP: the paths shown in the screenshots then do not name this project.
$profile = Join-Path $env:TEMP "crisp-downloads-$(Get-Date -Format yyyyMMddHHmmss)"
$dir = Join-Path $profile 'files'
$outside = Join-Path $profile 'outside'
New-Item -ItemType Directory -Force $dir, $outside, "$profile\Crisp" | Out-Null
# 0.17.0 keeps settings in Crisp\Private and moves an older settings.txt there on the first start, which
# the first Set-Asking below (before that start) exercises. Older builds use the old place.
function Settings { if (Test-Path "$profile\Crisp\Private") { "$profile\Crisp\Private\settings.txt" } else { "$profile\Crisp\settings.txt" } }
function Set-Asking([bool]$ask) { [IO.File]::WriteAllText((Settings), "download-folder=$dir`n" + $(if ($ask) { '' } else { "download-without-asking=yes`n" })) }
Set-Asking $false

$openssl = @("$env:ProgramFiles\Git\usr\bin\openssl.exe", "$env:ProgramFiles\Git\mingw64\bin\openssl.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$cert = ''
if ($openssl) {
  $ErrorActionPreference = 'Continue'
  & $openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj '/CN=127.0.0.1' -keyout "$profile\key.pem" -out "$profile\cert.pem" 2>$null
  $ErrorActionPreference = 'Stop'
  $cert = "`"$profile\cert.pem`" `"$profile\key.pem`""
}
$server = Start-Node 'download-server.js' $cert
$port, $tlsPort = $server.StandardOutput.ReadLine() -split ' '
$base = "http://127.0.0.1:$port"

function File($name) { Join-Path $dir $name }
function Saved($name, $seconds = 10) { Wait { (Test-Path -LiteralPath (File $name)) } $seconds }
function Parts { @(Get-ChildItem -LiteralPath $dir -Filter '*.crisp-part').Count }
function Mark($name) { try { (Get-Content -LiteralPath (File $name) -Stream Zone.Identifier -Raw -ErrorAction Stop) } catch { '' } }
function Dialog($seconds = 10) { Window '#32770' 'Save as' $seconds }
# Without asking, a second file within 2 seconds of the last is asked about.
function Pause { Start-Sleep -Milliseconds 2300 }
# Types a full path into the Save As dialog and presses Save, as save-shell.ps1 does: the window is ready when the
# suggested name is in its box, and a name set while it still opens is lost.
function Save-As($dialog, $path) {
  $e = Wait { $b = [U]::NameBox($dialog); if ($b -ne [IntPtr]::Zero) { $b } } 10; if (-not $e) { return }
  Start-Sleep -Milliseconds 400
  foreach ($try in 1..10) {
    [U]::SetText($e, $path.Substring(0, $path.Length - 1)); [U]::Send($e, 0x00B1, $path.Length, $path.Length) | Out-Null
    [U]::Send($e, 0x0102, [int]$path[-1], 1) | Out-Null; Start-Sleep -Milliseconds 100
    if ([U]::Text($e) -eq $path) { break }
  }
  [U]::PostMessage($dialog, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
}
function Cancel($dialog) { [U]::PostMessage($dialog, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Wait { (Dialog 0) -eq [IntPtr]::Zero } 5 | Out-Null }

try {
  Start-Crisp $Exe "$base/" $profile
  Wait { (Title) -eq 'Downloads - Crisp' } 20 | Out-Null
  Start-Sleep -Seconds 1

  Click 50 20
  $ok = Saved 'report.bin'
  Check 'attachment is saved' ($ok -and [IO.File]::ReadAllText((File 'report.bin')) -eq 'hello files' -and (Title) -eq 'Downloads - Crisp') "saved=$ok, the page stays: $(Title)"
  Check 'marked as from the internet' ((Mark 'report.bin') -match 'ZoneId=3' -and (Mark 'report.bin') -notmatch '127\.0\.0\.1') ((Mark 'report.bin') -replace '\s+', ' ')
  Pause
  Click 50 20
  Check 'same name gets a number' (Saved 'report (1).bin') ((Get-ChildItem $dir).Name -join ', ')
  Pause
  Click 50 70
  $ok = Wait { Get-ChildItem $dir -Filter '*evil*' } 10
  $away = @(Get-ChildItem $profile -Recurse -Filter '*evil*' | Where-Object { $_.DirectoryName -ne $dir }).Count
  Check 'hostile name stays in the folder' ($ok -and $away -eq 0 -and $ok.Name -notmatch '\.lnk$') "saved as $($ok.Name)"
  Pause
  Click 50 120
  $ok = Saved 'from-script.txt'
  Check 'file made by a script' ($ok -and [IO.File]::ReadAllText((File 'from-script.txt')) -eq 'made by a script') "saved=$ok"
  Pause
  Click 50 170
  $ok = Saved 'from-data.txt'
  Check 'data link' ($ok -and [IO.File]::ReadAllText((File 'from-data.txt')) -eq 'hello data') "saved=$ok"
  Pause
  Click 50 220
  $ok = Saved 'blank.bin'
  $one = Wait { (TabCount) -eq 1 } 5
  Check 'no empty tab is left' ($ok -and $one -and (Title) -eq 'Downloads - Crisp') "saved=$ok, tabs=$(TabCount)"
  Pause
  Click 50 420
  Check 'link with a download attribute' (Saved 'page.html') "title=$(Title)"
  Pause
  Click 50 470
  Check 'a type that cannot be shown' (Wait { Get-ChildItem $dir -Filter 'unknown*' } 10) ((Get-ChildItem $dir -Filter 'unknown*').Name)
  Pause

  $t = Get-Date
  Click 50 370
  $ok = Saved 'big.bin' 60
  $s = ((Get-Date) - $t).TotalSeconds
  $sha = if ($ok) { (Get-FileHash (File 'big.bin')).Hash } else { '' }
  # SHA-256 of the 40 MB the server makes (see download-server.js).
  $want = & node -e "const b=Buffer.alloc(40e6);for(let i=0,x=1;i<b.length;i+=4){x=(Math.imul(x,1664525)+1013904223)>>>0;b.writeUInt32LE(x,i)};console.log(require('crypto').createHash('sha256').update(b).digest('hex'))"
  Check '40 MB arrive unchanged' ($sha -eq $want) ('{0:n1} s, {1}' -f $s, $sha.Substring(0, [math]::Min(16, $sha.Length)))
  Pause

  Click 50 320
  $began = Wait { Parts } 10
  $gone = Wait { (Parts) -eq 0 } 15
  Check 'a file cut off is not kept' ($began -and $gone -and -not (Test-Path (File 'cut.bin'))) "started=$began, left over=$(Parts)"
  Pause

  # The Downloads window: progress, then Stop.
  Click 50 270
  Wait { Parts } 10 | Out-Null
  Start-Sleep -Seconds 2
  Command 127
  $w = Window 'CrispDownloads'
  Start-Sleep -Milliseconds 800
  $list = [U]::GetDlgItem($w, 310); $stop = [U]::GetDlgItem($w, 311)
  $rows = [U]::Send($list, 0x1004, 0, 0)
  Shot $main 'downloads-shell-progress'
  Key $list 0x23   # End: selects the last row
  Wait { [U]::IsWindowEnabled($stop) } 3 | Out-Null
  Shot $w 'downloads-shell-window' -private
  # Asked of the open file: the folder's listing is only updated when it is closed.
  $size = 0
  if (Parts) { $f = [IO.File]::Open((File 'slow.bin.crisp-part'), 'Open', 'Read', 'ReadWrite, Delete'); $size = $f.Length; $f.Close() }
  $before = Parts
  [U]::PostMessage($w, 0x0111, [IntPtr]311, $stop) | Out-Null
  $gone = Wait { (Parts) -eq 0 } 5
  Check 'stop deletes the incomplete file' ($before -eq 1 -and $size -gt 1e6 -and $gone -and -not (Test-Path (File 'slow.bin'))) "$rows rows, $size bytes so far, then $(Parts) files left"
  [U]::PostMessage($w, 0x0111, [IntPtr]313, [U]::GetDlgItem($w, 313)) | Out-Null
  $empty = Wait { [U]::Send($list, 0x1004, 0, 0) -eq 0 } 5
  Check 'clear list keeps the files' ($empty -and (Test-Path (File 'report.bin'))) "rows=$([U]::Send($list, 0x1004, 0, 0)), files=$(@(Get-ChildItem $dir).Count)"
  [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Pause

  # One click gives one file without asking; a second one right after is asked about.
  Click 50 570
  $ok = Saved 'stay.bin'
  $d = Dialog
  Check 'second file from one click is asked about' ($ok -and $d -ne [IntPtr]::Zero) "dialog=$($d -ne [IntPtr]::Zero)"
  Cancel $d
  Check 'cancel leaves nothing' (-not (Test-Path (File 'second.bin')) -and (Parts) -eq 0) "left over=$(Parts)"
  Pause

  # A download refused for its certificate, through the menu (a click would show the error page).
  if ($tlsPort -ne '0') {
    $n = @(Get-ChildItem $dir).Count
    RightClick 50 520
    $picked = Pick (Window '#32768') 'Save link as...'
    Start-Sleep -Seconds 4
    Command 127
    $w = Window 'CrispDownloads'; Start-Sleep -Milliseconds 500
    Shot $w 'downloads-shell-certificate' -private
    Check 'bad certificate saves nothing' ($picked -and (Dialog 0) -eq [IntPtr]::Zero -and @(Get-ChildItem $dir).Count -eq $n) "rows=$([U]::Send([U]::GetDlgItem($w, 310), 0x1004, 0, 0)), files $n -> $(@(Get-ChildItem $dir).Count)"
    [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  }

  # Right-click, Save link as.
  RightClick 50 20
  $picked = Pick (Window '#32768') 'Save link as...'
  Check 'save link as' ($picked -and (Saved 'report (2).bin')) ((Get-ChildItem $dir -Filter 'report*').Name -join ', ')

  # A page that starts a download by itself is asked about, and after Cancel gets no more.
  Go "$base/pushy"
  $d = Dialog
  Shot $d 'downloads-shell-dialog' -private
  Check 'page-started download is asked about' ($d -ne [IntPtr]::Zero) "dialog=$($d -ne [IntPtr]::Zero)"
  Cancel $d
  Wait { (Title) -eq 'Pushy again - Crisp' } 10 | Out-Null; $again = Dialog 3
  Check 'after cancel it cannot ask again' ($again -eq [IntPtr]::Zero -and (Title) -eq 'Pushy again - Crisp') "dialog=$($again -ne [IntPtr]::Zero), title=$(Title)"

  # What a browser shows must not turn into a download.
  $n = @(Get-ChildItem $dir).Count
  $saved = foreach ($k in 'json', 'text', 'svg', 'xml', 'png', 'mp4', 'script', 'error', 'notype', 'nothing') {
    Go "$base/show/$k"
    $d = Dialog 1
    if ($d -ne [IntPtr]::Zero) { $k; Cancel $d }
    if ($k -eq 'notype') { $typeless = Title }
  }
  # An empty answer leaves the page that was there.
  $kept = Title
  Go "$base/show/typeless.zip"
  $d = Dialog 5
  Check 'answers without a type or content' ($typeless -eq 'no type - Crisp' -and $kept -eq $typeless -and $d -ne [IntPtr]::Zero) "page shown: $typeless; after an empty answer: $kept; file offered: $($d -ne [IntPtr]::Zero)"
  if ($d -ne [IntPtr]::Zero) { Cancel $d }
  Check 'pages and media are shown' (-not $saved -and @(Get-ChildItem $dir).Count -eq $n) "10 kinds of answers, offered to save: $(if ($saved) { $saved -join ', ' } else { 'none' })"

  # Asking: the dialog, another folder, and the question before a file is replaced.
  Set-Asking $true
  Go "$base/"
  Wait { (Title) -eq 'Downloads - Crisp' } 10 | Out-Null
  Start-Sleep -Seconds 1
  Click 50 20
  $d = Dialog
  Save-As $d "$outside\chosen.bin"
  $ok = Wait { Test-Path "$outside\chosen.bin" } 10
  Check 'saved where the dialog says' $ok "saved=$ok; remembered: $((Get-Content (Settings)) -match 'download-folder=.*outside' -ne $null)"
  [IO.File]::WriteAllText("$outside\mine.txt", 'my own file')
  Start-Sleep -Milliseconds 500
  Click 50 20
  $d = Dialog
  Save-As $d "$outside\mine.txt"
  $q = Wait { $x = [U]::Top($main, '#32770', $null); if ($x -ne [IntPtr]::Zero -and $x -ne $d) { $x } } 8
  $kept = [IO.File]::ReadAllText("$outside\mine.txt") -eq 'my own file'
  Check 'asks before replacing a file' ($q -and $kept) "question='$(if ($q) { [U]::Text($q) })', file kept=$kept"
  # No. Windows uses a task dialog here (TDM_CLICK_BUTTON), in older styles a message box.
  if ($q) { foreach ($m in 0x0466, 0x0111) { [U]::PostMessage($q, $m, [IntPtr]7, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Seconds 1 }
  $d = Dialog 2; if ($d -ne [IntPtr]::Zero) { Cancel $d }

  # The 40 MB keep coming while the dialog is open: Crisp keeps the first part and then makes the server wait.
  Pause
  Click 50 370
  $d = Dialog
  Start-Sleep -Seconds 2
  Save-As $d "$outside\big.bin"
  # While it closes, Windows' window makes a file of that name for a moment to see whether it may.
  Wait { -not [U]::IsWindowVisible($d) } 10 | Out-Null; Start-Sleep -Milliseconds 300
  $sha = if (Wait { Test-Path "$outside\big.bin" } 30) { (Get-FileHash "$outside\big.bin").Hash } else { 'not saved' }
  Check '40 MB after a slow answer to the dialog' ($sha -eq $want) $sha.Substring(0, [math]::Min(16, $sha.Length))

  # The network process dying: the download ends and leaves nothing.
  Set-Asking $false
  Pause
  Click 50 270
  $began = Wait { Parts } 10
  Get-CimInstance Win32_Process -Filter "Name='WebKitNetworkProcess.exe' AND ParentProcessId=$($p.Id)" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
  $gone = Wait { (Parts) -eq 0 } 8
  Check 'network process dying leaves nothing' ($began -and $gone -and -not $p.HasExited -and -not (Test-Path (File 'slow.bin'))) "started=$began, left over=$(Parts)"
  Start-Sleep -Seconds 1

  # Closing the tab, then the browser, in the middle of a download.
  Set-Asking $false
  Command 105
  Wait { (TabCount) -eq 2 } 5 | Out-Null
  Start-Sleep -Milliseconds 500   # the tab exists before it is shown with its empty address
  Go "$base/"
  Wait { (Title) -eq 'Downloads - Crisp' } 10 | Out-Null
  Start-Sleep -Seconds 2
  Click 50 270
  Wait { Parts } 10 | Out-Null
  Command 106
  Wait { (TabCount) -eq 1 } 5 | Out-Null
  Start-Sleep -Seconds 1
  Check 'closing the tab keeps it going' ((TabCount) -eq 1 -and (Parts) -eq 1) "tabs=$(TabCount), incomplete files=$(Parts)"
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $q = Window 'CrispAsk' 'Crisp'
  Shot $q 'downloads-shell-close'
  Check 'closing asks first' ($q -ne [IntPtr]::Zero -and -not $p.HasExited) "question=$($q -ne [IntPtr]::Zero)"
  [U]::PostMessage($q, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Seconds 1
  Check 'cancel keeps it going' (-not $p.HasExited -and (Parts) -eq 1) "running=$(-not $p.HasExited), incomplete files=$(Parts)"
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $q = Window 'CrispAsk' 'Crisp'
  [U]::PostMessage($q, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  $ended = $p.WaitForExit(10000)
  Check 'closing leaves nothing behind' ($ended -and (Parts) -eq 0) "ended=$ended, incomplete files=$(Parts)"
} finally {
  Stop-All $server
  # Only the folder this script made.
  Remove-Item -Recurse -Force $profile -ErrorAction SilentlyContinue
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
