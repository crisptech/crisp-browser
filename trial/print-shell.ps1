# Checks printing and "Save as PDF" (about a minute). Prints only to Windows' "Microsoft Print to PDF", into a
# file, never to a real printer. Needs the test build, which can do that without a window:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\print-shell.ps1
# Writes results\print-shell.json and results\print-shell-*.png (pages as Windows' PDF reader draws them).
param([string]$Exe, [string]$Out = 'print-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
. (Join-Path $PSScriptRoot 'pdf-render.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\automation\release\crisp.exe' }
$profile = Join-Path $env:TEMP "crisp-print-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$dir = Join-Path $profile 'files'
New-Item -ItemType Directory -Force $dir | Out-Null
$job = Join-Path $dir 'job.pdf'
$env:CRISP_TEST_PRINTER = 'Microsoft Print to PDF'; $env:CRISP_TEST_PRINT_FILE = $job
$server = Start-Node 'print-server.js' ''
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"
$pdftotext = @("$env:ProgramFiles\Git\mingw64\bin\pdftotext.exe", 'pdftotext') | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
function Info($file) { & node (Join-Path $PSScriptRoot 'pdf-info.js') $file | ConvertFrom-Json }
function Text($file) { [IO.File]::WriteAllText("$file.txt", ''); & $pdftotext -enc UTF-8 -layout $file "$file.txt"; [IO.File]::ReadAllText("$file.txt") }
function Visit($path, $title) { Go "$base$path"; Wait { (Title) -eq "$title - Crisp" } 20 | Out-Null; Start-Sleep -Milliseconds 500 }
# The file is complete when nobody writes to it any more.
function Done($file, $seconds = 40) { Wait { if ((Test-Path $file) -and (Get-Item $file).Length) { try { $f = [IO.File]::Open($file, 'Open', 'Read', 'None'); $f.Dispose(); $true } catch { $false } } } $seconds }
function Ready { Wait { [U]::IsWindowEnabled($script:main) -and [U]::Top($script:main, 'CrispAsk', $null) -eq [IntPtr]::Zero } 40 | Out-Null }
function Save-Pdf($name) {
  Command 147
  $d = Window '#32770' 'Save as PDF' 10
  if ($d -eq [IntPtr]::Zero) { return $false }
  Start-Sleep -Milliseconds 400
  $script:suggested = [U]::Text([U]::Under($d, 'Edit'))
  [U]::SetText([U]::Under($d, 'Edit'), (Join-Path $dir $name)); [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  $ok = Done (Join-Path $dir $name); Ready; $ok
}
function View-Shot { $b = $null; $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null; $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose(); $b }

$measured = [ordered]@{}
try {
  Start-Crisp $Exe "$base/doc" $profile
  Wait { (Title) -eq 'Print test - Crisp' } 20 | Out-Null; Start-Sleep 1
  $before = View-Shot

  # Save as PDF.
  $t = Get-Date; $ok = Save-Pdf 'doc.pdf'; $measured.pdfMs = [int]((Get-Date) - $t).TotalMilliseconds
  $pdf = Join-Path $dir 'doc.pdf'
  $i = if ($ok) { Info $pdf }; $text = if ($ok) { Text $pdf } else { '' }
  $measured.pdfBytes = $i.bytes; $measured.pages = $i.pages
  Check 'the PDF is on A4 or Letter' ($i.size -and ((([math]::Abs($i.size[0] - 595.28) -lt 1) -and ([math]::Abs($i.size[1] - 841.89) -lt 1)) -or ($i.size[0] -eq 612 -and $i.size[1] -eq 792))) "$($i.size -join ' x '), $($i.pages) pages, $($i.bytes) bytes"
  $missing = @(1..150 | Where-Object { $text -notmatch "Line $_ of the printed text" })
  Check 'all of its text is text' ($missing.Count -eq 0 -and $text -match 'The last line' -and $text -match "caf$([char]0xe9) and $([char]0x65e5)$([char]0x672c)") "$($missing.Count) of 150 lines missing"
  Check 'print styles are used' ($text -match 'Only on paper' -and $text -notmatch 'Only on the screen') ''
  Check 'links work' ($i.links -contains 'https://example.com/linked?a=1&b=2') ($i.links -join ', ')
  Check 'title and file name' ($i.title -match 'Print test' -and $suggested -eq 'Print test.pdf') "'$($i.title)', '$suggested'"
  Check 'marked as from the internet' ((Get-Content -LiteralPath $pdf -Stream Zone.Identifier -Raw) -match 'ZoneId=3') ''
  $a = Render-Pdf $pdf 0 1240; $a.Save((Join-Path $PSScriptRoot 'results\print-shell-pdf.png'))
  Check 'pictures are in it' ([Pix]::Count($a, 0, 0, 255, 8) -gt 15000 -and [Pix]::Count($a, 255, 0, 0, 8) -gt 15000) "blue $([Pix]::Count($a, 0, 0, 255, 8)), red $([Pix]::Count($a, 255, 0, 0, 8)) pixels"

  # On paper: the same pages, as pictures.
  $t = Get-Date; Command 146; $ok = Done $job; Ready; $measured.printMs = [int]((Get-Date) - $t).TotalMilliseconds
  $j = if ($ok) { Info $job }
  $measured.jobBytes = $j.bytes
  Check 'the printer gets every page' ($j.pages -eq $i.pages -and $j.pages -gt 2) "$($j.pages) pages in $($measured.printMs) ms, $($j.bytes) bytes"
  $b = Render-Pdf $job 0 1240; $b.Save((Join-Path $PSScriptRoot 'results\print-shell-job.png'))
  $d = [Pix]::Diff($a, $b)
  Check 'and they look like the PDF' ($d -lt 6) ('average difference {0:n2} of 255' -f $d)
  $last = Render-Pdf $job ($j.pages - 1) 1240; $lastPdf = Render-Pdf $pdf ($i.pages - 1) 1240
  Check 'up to the last page' ([Pix]::Diff($last, $lastPdf) -lt 6 -and [Pix]::Count($last, 0, 0, 0, 60) -gt 200) ('{0:n2}' -f [Pix]::Diff($last, $lastPdf))
  $colour = [Pix]::Coloured($last, 0)
  Check 'text without coloured edges' ($colour -lt 20) "$colour coloured pixels on a page of black text"
  # Each small square of each page has something in both or in neither. The first version of this script had no
  # such check, and passed while headings and the last line were missing on paper.
  $missing = for ($n = 0; $n -lt $i.pages; $n++) { $x = Render-Pdf $job $n 1240; $y = Render-Pdf $pdf $n 1240; $m = [Pix]::Missing($x, $y, 12); if ($m) { "page $($n + 1): $m" }; $x.Dispose(); $y.Dispose() }
  Check 'nothing is missing on any page' (-not $missing) ($missing -join '; ')
  if ($env:CRISP_KEEP_PRINT) { Copy-Item $job, $pdf $env:CRISP_KEEP_PRINT }
  Check 'the page hears about it' ((Title) -eq 'Printed 2 - Crisp') (Title)
  Start-Sleep -Milliseconds 500
  $after = View-Shot; $changed = [Pix]::Differ($before, $after, 0, 0, $before.Width, $before.Height, 8)
  Check 'the tab looks as before' ($changed -eq 0) "$changed pixels changed"

  # A page that prints itself.
  Remove-Item $job; Go "$base/self"
  $ok = Done $job; Ready; $said = Wait { if ((Title) -like '*wait*') { Title } } 10
  Check 'print() prints and waits' ($ok -and $said -eq 'waited - Crisp' -and (Text $job) -ne $null) "'$said'"

  Visit '/edge' 'Edge'
  $ok = Save-Pdf 'edge.pdf'; $e = Render-Pdf (Join-Path $dir 'edge.pdf') 0 600
  $corners = @($e.GetPixel(1, 1), $e.GetPixel(598, 1), $e.GetPixel(300, 400)) | ForEach-Object { '{0},{1},{2}' -f $_.R, $_.G, $_.B }
  Check 'a page can set its margins' (@($corners | Where-Object { $_ -ne '0,255,0' }).Count -eq 0) ($corners -join ' ')

  # The tab is repainted while its pages are drawn. That used to end the printing.
  Visit '/doc' 'Print test'; Command 147; $d = Window '#32770' 'Save as PDF' 10; Start-Sleep -Milliseconds 400
  $again = Join-Path $dir 'again.pdf'; $v = View; $times = 0
  [U]::SetText([U]::Under($d, 'Edit'), $again); [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  $until = (Get-Date).AddSeconds(8)
  while ((Get-Date) -lt $until -and -not ((Test-Path $again) -and (Get-Item $again).Length)) { [U]::InvalidateRect($v, [IntPtr]::Zero, $false) | Out-Null; $times++; Start-Sleep -Milliseconds 2 }
  $ok = Done $again 3; if ($ok) { Ready }; $n = if ($ok) { (Info $again).pages }
  Check 'and while the tab is repainted' ($ok -and $n -eq $i.pages) "$n pages, repainted $times times"
  if (-not $ok) { [U]::PostMessage([U]::Top($script:main, 'CrispAsk', $null), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; Ready }

  # Dark theme.
  Command 136; Visit '/doc' 'Print test'
  $ok = Save-Pdf 'dark.pdf'; $k = Render-Pdf (Join-Path $dir 'dark.pdf') 0 1240
  Check 'paper stays white in the dark theme' ([Pix]::Diff($a, $k) -lt 0.5) ('difference {0:n2}' -f [Pix]::Diff($a, $k))
  Command 135

  # Windows' own window, without a printer chosen for the test: opened and cancelled.
  taskkill /PID $script:p.Id /T /F | Out-Null; $env:CRISP_TEST_PRINTER = ''
  Start-Crisp $Exe "$base/doc" $profile
  Wait { (Title) -eq 'Print test - Crisp' } 20 | Out-Null; Start-Sleep -Milliseconds 500
  Command 146
  $d = Window '#32770' $null 15
  Check 'the print window opens' ($d -ne [IntPtr]::Zero) "'$([U]::Text($d))'"
  Shot $d 'print-shell-window'
  [U]::PostMessage($d, 0x0111, [IntPtr]2, [IntPtr]::Zero) | Out-Null; Ready
  Go "$base/app"; $ok = Wait { (Title) -eq 'App - Crisp' } 10
  Check 'Cancel goes back to browsing' ($ok -and [U]::Top($script:main, '#32770', $null) -eq [IntPtr]::Zero) (Title)
} finally { Stop-All $server }

$failed = @($results.GetEnumerator() | Where-Object { -not $_.Value }).Count
"$($results.Count - $failed) of $($results.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); passed = $results.Count - $failed; total = $results.Count; measured = $measured; checks = $results } | ConvertTo-Json -Depth 4 | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), $_) }
if ($failed) { exit 1 }
