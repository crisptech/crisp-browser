# Checks bookmarks, history and address bar suggestions. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\library-shell.ps1
# Profile, pages and the bookmarks file to import are made up, in a throwaway folder in TEMP. About 1 minute.
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $env:TEMP "crisp-library-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
$private = Join-Path $profile 'Crisp\Private'
New-Item -ItemType Directory -Force $site | Out-Null
foreach ($name in 'alpha', 'beta', 'gamma') {
  [IO.File]::WriteAllText("$site\$name.html", "<!DOCTYPE html><title>$name page</title><p>The $name page.")
}
$import = Join-Path $profile 'exported by another browser.html'
[IO.File]::WriteAllText($import, @'
<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks</H1>
<DL><p>
    <DT><H3 ADD_DATE="1700000000">Bookmarks bar</H3>
    <DL><p>
        <DT><A HREF="https://news.example/" ADD_DATE="1700000001">News &amp; more</A>
        <DT><H3>Shops</H3>
        <DL><p>
            <DT><A HREF="https://shop.example/a?b=1&amp;c=2" ADD_DATE="1700000002">Shop</A>
        </DL><p>
        <DT><A HREF="javascript:alert(1)">A script</A>
    </DL><p>
    <DT><A HREF="https://wiki.example/caf%C3%A9">Caf&#233; wiki</A>
</DL><p>
'@)
$log = Join-Path $profile 'requests.txt'
$server = Start-Node 'serve.js' "`"$site`" `"$log`""
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

function Library($cls) { Window $cls $null 5 }
function Count($w) { if ($w -eq [IntPtr]::Zero) { '' } else { [U]::Text([U]::GetDlgItem($w, 330)) } }
function Press($w, $id) { [U]::PostMessage([U]::GetDlgItem($w, $id), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
function Box { Window 'CrispAsk' 'Crisp' 5 }
function Said($box) { if ($box -eq [IntPtr]::Zero) { '' } else { [U]::Text([U]::GetDlgItem($box, 0xFFFF)) } }
function Ok($box) { [U]::PostMessage([U]::GetDlgItem($box, 1), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Wait { -not [U]::IsWindowVisible($box) } 5 | Out-Null }
function Close($w) { if ($w -ne [IntPtr]::Zero) { [U]::PostMessage($w, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Start-Sleep -Milliseconds 300 } }
function FileWindow($path) {
  $d = Window '#32770' $null 5
  if ($d -eq [IntPtr]::Zero) { return $false }
  Start-Sleep -Milliseconds 500
  [U]::SetText([U]::Under($d, 'Edit'), $path)
  [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  $true
}
function Visit($url, $title) { Go $url; Wait { (Title) -eq "$title - Crisp" } 10 | Out-Null; Start-Sleep -Milliseconds 300 }
function Restart {
  [U]::PostMessage($script:main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  $script:p.WaitForExit(10000) | Out-Null
  Start-Crisp $Exe "$base/gamma.html" $profile
  Wait { (Title) -eq 'gamma page - Crisp' } 10 | Out-Null
}
function Address { [U]::GetDlgItem($script:main, 110) }
function Suggestions { [U]::Top($script:main, 'ListBox', $null) }
function Enter-Address($text) {
  $a = Address
  Post $a 0x0201 1 5 5; Post $a 0x0202 0 5 5   # a click gives it the focus
  [U]::SetText($a, $text)
  Start-Sleep -Milliseconds 400
}

try {
  Start-Crisp $Exe "$base/alpha.html" $profile
  Wait { (Title) -eq 'alpha page - Crisp' } 15 | Out-Null
  Visit "$base/beta.html" 'beta page'

  # History.
  Command 133
  $h = Library 'CrispHistory'
  Check 'history lists the pages seen' ((Count $h) -eq '2 pages') "'$(Count $h)'"
  [U]::SetText([U]::GetDlgItem($h, 328), 'BETA')
  Check 'history search' ((Count $h) -eq '1 page') "'$(Count $h)'"
  [U]::SetText([U]::GetDlgItem($h, 328), '')
  Visit "$base/alpha.html" 'alpha page'
  Check 'a page seen again is listed once' ((Count $h) -eq '2 pages') "'$(Count $h)'"
  Shot $h 'library-shell-history'

  # Suggestions come from history and bookmarks only, and nothing typed is sent.
  Enter-Address 'bet'
  $s = Suggestions
  $n = if ($s -ne [IntPtr]::Zero) { [U]::Send($s, 0x018B, 0, 0) } else { 0 }
  Check 'suggestions while typing' ($n -eq 1) "$n suggestion(s)"
  # Enter only with the list open: without one it would search the web for the text.
  if ($n -ge 1) { Key (Address) 0x28; Key (Address) 0x0D }
  Check 'a suggestion opens with Down and Enter' (Wait { (Title) -eq 'beta page - Crisp' } 10) (Title)
  Enter-Address 'zzsecretword'
  Start-Sleep -Milliseconds 500
  $sent = @(Get-Content $log | Where-Object { $_ -match 'zzsecret|bet' -and $_ -notmatch 'beta\.html' })
  Check 'nothing typed is sent' ((Suggestions) -eq [IntPtr]::Zero -and $sent.Count -eq 0) "$($sent.Count) requests with typed text, list shown=$((Suggestions) -ne [IntPtr]::Zero)"
  Key (Address) 0x1B; Key (Address) 0x1B

  # Bookmark this page (Ctrl+D), then change it.
  Command 131
  $ask = Window 'CrispAsk' $null 5
  $name = if ($ask -ne [IntPtr]::Zero) { [U]::Text([U]::Under($ask, 'Edit')) } else { '' }
  Check 'Ctrl+D offers the page title' ([U]::Text($ask) -eq 'Bookmark this page' -and $name -eq 'beta page') "'$([U]::Text($ask))', '$name'"
  if ($ask -ne [IntPtr]::Zero) { [U]::PostMessage($ask, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
  Start-Sleep -Milliseconds 500
  Command 131
  $ask = Window 'CrispAsk' $null 5
  Check 'a second Ctrl+D changes it' ([U]::Text($ask) -eq 'Change bookmark') "'$([U]::Text($ask))'"
  if ($ask -ne [IntPtr]::Zero) { [U]::PostMessage($ask, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null }

  Command 132
  $b = Library 'CrispBookmarks'
  Check 'the bookmarks window lists it' ((Count $b) -eq '1 bookmark') "'$(Count $b)'"

  # Import a file another browser exported: 3 new, 1 script left out.
  Press $b 324
  $picked = FileWindow $import
  $box = Box
  $said = Said $box
  Check 'import from another browser' ($picked -and $said -eq '3 bookmarks were added. 1 was left out because Crisp cannot open it.' -and (Count $b) -eq '4 bookmarks') "'$said', '$(Count $b)'"
  Close $box
  Press $b 324
  FileWindow $import | Out-Null
  $box = Box; $said = Said $box; Close $box
  Check 'importing twice adds nothing' ($said -match '^0 bookmarks were added\. 3 were already there\.' -and (Count $b) -eq '4 bookmarks') "'$said'"
  [U]::SetText([U]::GetDlgItem($b, 328), 'shops')
  Check 'folders are kept and searched' ((Count $b) -eq '1 bookmark') "'$(Count $b)'"
  [U]::SetText([U]::GetDlgItem($b, 328), '')
  Shot $b 'library-shell-bookmarks'

  # Export, then delete one (it asks first).
  $out = Join-Path $profile 'exported.html'
  Press $b 325
  FileWindow $out | Out-Null
  $exported = Wait { if (Test-Path $out) { [IO.File]::ReadAllText($out) } } 5
  Check 'export' ($exported -match 'NETSCAPE-Bookmark-file-1' -and $exported -match 'shop\.example/a\?b=1&amp;c=2' -and $exported -match '<H3[^>]*>Shops</H3>') "$("$exported".Length) characters"
  $list = [U]::GetDlgItem($b, 320)
  Key $list 0x24
  Key $list 0x2E
  $box = Box
  $said = Said $box
  if ($box -ne [IntPtr]::Zero) { Ok $box }
  Check 'delete asks first' ($said -match '^Delete the bookmark ".+"\? This cannot be undone\.$' -and (Count $b) -eq '3 bookmarks') "'$said', '$(Count $b)'"

  # Turned off, no page is kept.
  Press $h 327
  Start-Sleep -Milliseconds 300
  Visit "$base/gamma.html" 'gamma page'
  $settings = Get-Content "$private\settings.txt" -ErrorAction SilentlyContinue
  Check 'history can be turned off' ((Count $h) -eq '2 pages' -and ($settings -contains 'keep-history=no')) "'$(Count $h)', $($settings -join '; ')"
  Press $h 327
  Start-Sleep -Milliseconds 300

  # The sandboxed network process cannot read or write the private folder, but can use the profile.
  $net = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='WebKitNetworkProcess.exe'" | Select-Object -First 1
  $json = Join-Path $profile 'probe.json'
  & $guard probe --pid $net.ProcessId --browser $p.Id --dir $private --json $json | Out-Null
  $r = @((Get-Content $json -Raw | ConvertFrom-Json).results)
  & $guard probe --pid $net.ProcessId --browser $p.Id --dir (Join-Path $profile 'Crisp') --json $json | Out-Null
  $c = @((Get-Content $json -Raw | ConvertFrom-Json).results)
  Check 'the network process cannot open the private folder' ($r[0].allowed -eq $false -and $r[1].allowed -eq $false -and $c[0].allowed -and $c[1].allowed) "private: write $($r[0].allowed), read $($r[1].allowed); profile: write $($c[0].allowed), read $($c[1].allowed)"

  # Kept on disk: history sealed with Windows' own encryption, and both still there after a restart.
  Restart
  $bytes = if (Test-Path "$private\history.bin") { [IO.File]::ReadAllBytes("$private\history.bin") } else { New-Object byte[] 0 }
  $plain = [Text.Encoding]::UTF8.GetString($bytes) + [Text.Encoding]::Unicode.GetString($bytes)
  Check 'history is not plain text' ($bytes.Length -gt 0 -and $plain -notmatch 'alpha|beta|127\.0\.0\.1') "$($bytes.Length) bytes"
  Command 133; $h = Library 'CrispHistory'
  Command 132; $b = Library 'CrispBookmarks'
  Check 'kept after a restart' ((Count $h) -eq '3 pages' -and (Count $b) -eq '3 bookmarks') "'$(Count $h)', '$(Count $b)'"

  # Clear history (it asks first).
  Press $h 326
  $box = Box
  $said = Said $box
  if ($box -ne [IntPtr]::Zero) { Ok $box }
  Check 'clear history' ($said -match 'Cookies' -and (Count $h) -eq '0 pages' -and -not (Test-Path "$private\history.bin")) "'$(Count $h)'"

  # Escape closes the windows; closing the browser closes them too.
  Key ([U]::GetDlgItem($b, 328)) 0x1B
  Check 'Escape closes a window' (Wait { (Window 'CrispBookmarks' $null 0) -eq [IntPtr]::Zero } 3) 'closed'
  $alive = -not $p.HasExited
  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Check 'closes cleanly' ($alive -and $p.WaitForExit(10000) -and $p.ExitCode -eq 0) "exit code $(if ($p.HasExited) { $p.ExitCode })"
} finally {
  Stop-All $server
  Start-Sleep -Milliseconds 500
  # Only the folder made above.
  if ($profile -like "$env:TEMP\crisp-library-*") { Remove-Item -LiteralPath $profile -Recurse -Force -ErrorAction SilentlyContinue }
}
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
