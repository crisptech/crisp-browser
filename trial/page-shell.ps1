# Checks page zoom, find in page and the right-click menu. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\page-shell.ps1
# The test page reports its own state in its title: w = width in CSS pixels, y = scroll position,
# s = selected text. Nothing here touches the clipboard. Screenshots: results\page-shell-*.png.
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$repo = Split-Path $PSScriptRoot -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\shell-page-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site | Out-Null
$filler = (1..80 | ForEach-Object { "<p>Line $_ of filler.</p>" }) -join ''
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html><html><head><title>start</title>
<style>body{margin:0;font:20px sans-serif} a{position:absolute;left:0;width:300px;height:40px;line-height:40px;background:#cde} #t{position:absolute;top:100px;left:0;width:500px;height:30px}</style></head>
<body><a style="top:0" href="other.html">a link</a><a style="top:50px" href="file:///C:/Windows/win.ini">a local file</a>
<div id="t">selectable words here</div><input style="position:absolute;top:140px;left:0;width:300px;height:30px">
<div style="margin-top:200px">cat category Cat concatenate$filler<p>zebra at the bottom</p></div>
<script>
if (location.hash == '#select') getSelection().selectAllChildren(document.getElementById('t'));
setInterval(() => document.title = 'w=' + innerWidth + ' y=' + Math.round(scrollY) + ' s=' + getSelection(), 50);
</script></body></html>
"@
Set-Content -Encoding ascii "$site\other.html" '<!doctype html><title>Other page</title>other'
$server = Start-Node 'serve.js' "`"$site`""
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

function Width { if ((Title) -match '^w=(\d+)') { [int]$Matches[1] } else { 0 } }
function ScrollY { if ((Title) -match ' y=(\d+)') { [int]$Matches[1] } else { -1 } }
function Selected { if ((Title) -match ' s=(.*) - Crisp$') { $Matches[1] } else { '' } }
function Find($text) { [U]::SetText([U]::GetDlgItem($main, 128), $text) }
function Count { [U]::Text([U]::GetDlgItem($main, 130)) }

try {
  Start-Crisp $Exe "$base/index.html" $profile
  $full = Wait { Width } 20

  # Zoom: the page gets narrower in its own pixels by the zoom factor.
  Command 124; Command 124
  $w = Wait { $x = Width; if ($x -ne $full -and [math]::Abs($x - $full / 1.25) -le 2) { $x } } 5
  Check 'zoom in twice' $w "page width $full -> $(Width) at 125%"
  Shot $main 'page-shell-zoom'
  Go "$base/index.html?again"
  Start-Sleep -Seconds 2
  Check 'zoom stays on the next page' ([math]::Abs((Width) - $full / 1.25) -le 2) "width $(Width)"
  Post (View) 0x020A (((-120 -band 0xFFFF) -shl 16) -bor 8) 400 400   # Ctrl+wheel down, one step
  $w = Wait { [math]::Abs((Width) - $full / 1.10) -le 2 } 5
  Check 'ctrl+wheel' $w "width $(Width) at 110%"
  Command 126
  $w = Wait { (Width) -eq $full } 5
  Check 'actual size' $w "width $(Width)"

  # Find.
  Command 120
  $box = [U]::GetDlgItem($main, 128)
  Check 'find bar opens' (Wait { [U]::IsWindowVisible($box) } 3) "visible=$([U]::IsWindowVisible($box))"
  Find 'cat'
  $c = Wait { $x = Count; if ($x) { $x } } 5
  Check 'matches counted' ($c -eq '4 matches') "'$c' for cat, category, Cat, concatenate"
  Start-Sleep -Milliseconds 300
  Shot $main 'page-shell-find'
  Find 'categ'
  Start-Sleep -Milliseconds 500
  Check 'typing on stays near' ((Count) -eq '1 match' -and (Selected) -eq 'categ') "$(Count), selected '$(Selected)'"
  Find 'Cat'
  Start-Sleep -Milliseconds 500
  $seen = @(Selected)
  foreach ($i in 1..3) { Command 121; Start-Sleep -Milliseconds 400; $seen += (Selected) }
  Check 'next walks the matches' (($seen | Sort-Object -Unique -CaseSensitive).Count -eq 2 -and $seen.Count -eq 4) ($seen -join ', ')
  Find 'zebra'
  $y = Wait { $s = ScrollY; if ($s -gt 100) { $s } } 5
  Check 'scrolls to the match' $y "scrolled to $(ScrollY)"
  Find 'no such words'
  $c = Wait { $x = Count; if ($x -eq 'Not found') { $x } } 5
  Check 'not found' $c "'$(Count)'"
  Key $box 0x1B
  Check 'escape closes the bar' (Wait { -not [U]::IsWindowVisible($box) } 3) "visible=$([U]::IsWindowVisible($box))"
  Key (View) 0x72
  Check 'F3 in the page opens it' (Wait { [U]::IsWindowVisible($box) } 3) "visible=$([U]::IsWindowVisible($box))"
  Command 123
  Go "$base/index.html?menu"
  Start-Sleep -Seconds 2

  # The right-click menu.
  RightClick 900 160
  $m = Window '#32768'
  $items = [U]::Menu($m) -join ' | '
  Shot $m 'page-shell-menu'
  Check 'menu on the page' ($items -eq 'Back | Reload | - | Save page as... | Print... | Find in page...') $items
  Key $m 0x1B; Start-Sleep -Milliseconds 300
  RightClick 50 20
  $m = Window '#32768'
  $items = [U]::Menu($m) -join ' | '
  Check 'menu on a link' ($items -eq 'Open link in new tab | Save link as... | Copy link address') $items
  Pick $m 'Open link in new tab' | Out-Null
  $n = Wait { (TabCount) -eq 2 } 5
  Start-Sleep -Seconds 1
  Check 'link opens behind' ($n -and (Title) -like 'w=*') "tabs=$(TabCount), title=$(Title)"
  RightClick 50 70
  $m = Window '#32768'
  $items = [U]::Menu($m) -join ' | '
  Check 'local file link cannot be opened' ($items -eq 'Copy link address') $items
  Key $m 0x1B; Start-Sleep -Milliseconds 300
  RightClick 50 155
  $m = Window '#32768'
  $items = [U]::Menu($m) -join ' | '
  Check 'menu in a text box' ($items -match 'Paste' -and $items -notmatch 'Search|Spelling|Font') $items
  Key $m 0x1B; Start-Sleep -Milliseconds 300
  Go "$base/index.html?x#select"
  Start-Sleep -Seconds 2
  RightClick 30 115
  $m = Window '#32768'
  $items = [U]::Menu($m) -join ' | '
  Check 'menu on selected text' ($items -eq 'Copy') $items
  Key $m 0x1B; Start-Sleep -Milliseconds 300
  Command 108
  $m = Window '#32768'
  $items = ([U]::Menu($m) -join ' | ') -replace "`t", ' '
  Shot $m 'page-shell-menu-button'
  Check 'menu button' ($items -match 'Find in page.*Zoom in.*Downloads.*Privacy dashboard') $items
  Key $m 0x1B

  # A tab that slept comes back at its zoom level (cap 1 MB: it sleeps after 10 s behind).
  taskkill /PID $p.Id /T /F | Out-Null
  Start-Crisp $Exe "$base/index.html" "$profile-2" '--ram-cap 1'
  $full = Wait { Width } 20
  Command 124; Command 124
  Wait { (Width) -ne $full } 5 | Out-Null
  $pages = { @(Get-CimInstance Win32_Process -Filter "Name='WebKitWebProcess.exe' AND ParentProcessId=$($p.Id)").Count }
  Command 105
  Start-Sleep -Seconds 1
  $two = & $pages
  $slept = Wait { (& $pages) -lt $two } 25
  Post ([U]::Under($main, 'SysTabControl32')) 0x0201 1 25 10
  $w = Wait { [math]::Abs((Width) - $full / 1.25) -le 2 } 10
  Check 'zoom is kept through sleep' ($slept -and $w) "page processes $two -> slept=$slept, width $(Width)"
} finally { Stop-All $server }
"$(@($results.Values | Where-Object { $_ }).Count) of $($results.Count) checks passed"
