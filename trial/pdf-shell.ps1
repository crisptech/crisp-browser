# Checks PDFs in a tab. Needs the test build, which lets a script look into the viewer:
#   cargo build --release -p crisp-shell --features automation --target-dir target\automation
#   powershell -File trial\quiet.ps1 -Script trial\pdf-shell.ps1 -Arguments '-Part view'     (or paper, harm)
# All PDFs are made by pdf-files.js. Prints only into a file, through Windows' "Microsoft Print to PDF".
# Writes results\pdf-shell-<part>.json and results\pdf-shell-*.png.
param([ValidateSet('view', 'paper', 'harm')][string]$Part = 'view', [string]$Exe, [string]$Out)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
. (Join-Path $PSScriptRoot 'pdf-render.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\automation\release\crisp.exe' }
if (-not $Out) { $Out = "pdf-shell-$Part.json" }
$profile = Join-Path $env:TEMP "crisp-pdf-$Part-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$dir = Join-Path $profile 'files'
New-Item -ItemType Directory -Force $dir, "$profile\Crisp" | Out-Null
[IO.File]::WriteAllText("$profile\Crisp\settings.txt", "download-folder=$dir`ndownload-without-asking=yes`n")
$job = Join-Path $dir 'job.pdf'
$env:CRISP_TEST_PRINTER = 'Microsoft Print to PDF'; $env:CRISP_TEST_PRINT_FILE = $job
$free = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0; $free.Start(); $auto = $free.LocalEndpoint.Port; $free.Stop()
$env:CRISP_AUTOMATION_PORT = "$auto"
$server = Start-Node 'pdf-server.js' ''
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

function Ask($command, $body = '') {
  try { $c = New-Object Net.Sockets.TcpClient '127.0.0.1', $auto } catch { return 'no connection' }
  try {
    $s = $c.GetStream(); $s.ReadTimeout = 40000
    $b = [Text.Encoding]::UTF8.GetBytes($body); $h = [Text.Encoding]::ASCII.GetBytes("$command $($b.Length)`n")
    $s.Write($h, 0, $h.Length); $s.Write($b, 0, $b.Length)
    $line = ''; while (($x = $s.ReadByte()) -ne 10 -and $x -ge 0) { $line += [char]$x }
    $n = [int]($line -split ' ')[1]; $buf = New-Object byte[] $n; $at = 0
    while ($at -lt $n) { $r = $s.Read($buf, $at, $n - $at); if ($r -le 0) { break }; $at += $r }
    [Text.Encoding]::UTF8.GetString($buf, 0, $at)
  } finally { $c.Close() }
}
# Whole numbers that a script gives, with commas between them; none when it gives something else.
function Numbers($text) { if ($text -match '^-?\d+(,-?\d+)*$') { @($text -split ',' | ForEach-Object { [int]$_ }) } else { @() } }
# The value of a JavaScript expression in the viewer, as a text.
function See($what) { Ask 'VIEW' "return String($what)" }
# A script in a viewer that is just being replaced never answers, so wait for the new document first.
# Two addresses without a pause between them can lose the second one: the first page puts its own back.
function Visit($path) {
  if ((Title) -ne 'Landed - Crisp') { Go "$base/landed.html"; Wait { (Title) -eq 'Landed - Crisp' } 8 | Out-Null }
  Start-Sleep -Milliseconds 100
  Go "$base$path"; Wait { (Title) -ne 'Landed - Crisp' } 8 | Out-Null
}
# Opens a PDF and waits until its first page is drawn and its words are there.
function Open($path, $seconds = 10) {
  Visit $path
  $name = [Uri]::UnescapeDataString(($path -split '/')[-1])
  [bool](Wait { (See "name === '$name' && !!pages[0]?.drawn && pages[0].words !== undefined") -eq 'true' } $seconds)
}
function Log { (Invoke-WebRequest "$base/log" -UseBasicParsing).Content }
function View-Shot {
  $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null
  $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc()
  [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose(); $b
}
# The colour in the view at a place given in the viewer's own pixels.
function Colour($b, $x, $y) { $c = $b.GetPixel($x, $y); "$($c.R),$($c.G),$($c.B)" }
function Same-Bytes($a, $b) { (Get-FileHash -LiteralPath $a).Hash -eq (Get-FileHash -LiteralPath $b).Hash }
function Complete($file, $seconds = 30) { Wait { if ((Test-Path -LiteralPath $file) -and (Get-Item -LiteralPath $file).Length) { try { $f = [IO.File]::Open($file, 'Open', 'Read', 'None'); $f.Dispose(); $true } catch { $false } } } $seconds }
function Ready { Wait { [U]::IsWindowEnabled($script:main) -and [U]::Top($script:main, 'CrispAsk', $null) -eq [IntPtr]::Zero } 40 | Out-Null }
function Memory {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, PrivatePageCount; $ids = @($script:p.Id); $sum = 0
  for ($i = 0; $i -lt $ids.Count; $i++) { $all | ForEach-Object { if ($_.ProcessId -eq $ids[$i]) { $sum += $_.PrivatePageCount } elseif ($_.ParentProcessId -eq $ids[$i]) { $ids += $_.ProcessId } } }
  $sum / 1MB
}
function Find($text) { [U]::SetText([U]::GetDlgItem($main, 128), $text) }
function Count { [U]::Text([U]::GetDlgItem($main, 130)) }

$measured = [ordered]@{}
$original = Join-Path $dir 'original.pdf'
Invoke-WebRequest "$base/simple.pdf" -UseBasicParsing -OutFile $original
try {
  Start-Crisp $Exe "$base/start" $profile
  if (-not (Wait { (Title) -eq 'Start - Crisp' } 7)) { throw "The browser does not show its first page: '$(Title)'" }
  Start-Sleep 1

  if ($Part -eq 'view') {
    $ok = Open '/simple.pdf'
    Check 'a PDF opens in the tab' ($ok -and (See 'pages.length') -eq '3') "$(See 'pages.length') pages"
    if (-not $ok) { Shot $main 'pdf-shell'; throw 'No PDF is shown, so there is nothing more to check.' }
    Check 'the tab has its name' ((Title) -eq 'simple.pdf - Crisp') (Title)
    Start-Sleep -Milliseconds 500; Shot $main 'pdf-shell'
    $corner = '(() => { const r = pages[0].box.getBoundingClientRect(); return [r.left + 9, r.top + 9, r.right - 9, r.top + 9].map(Math.round).join(); })()'
    $at = Numbers (See $corner)
    $b = View-Shot; $seen = if ($at.Count -eq 4) { "$(Colour $b $at[0] $at[1]) $(Colour $b $at[2] $at[3])" }
    Check 'its page is drawn' ($seen -eq '255,0,0 0,153,0') "corners: $seen"

    # Zoom belongs to the viewer: pages are drawn anew, pixel for pixel.
    $sharp = "pages[0].whole.width + ' ' + Math.round(pages[0].box.getBoundingClientRect().width * devicePixelRatio) + ' ' + Math.round(scale / FULL * 100)"
    Command 125; $z = Wait { $w = (See $sharp) -split ' '; if ($w[0] -eq $w[1] -and $w[2] -eq '110') { $w -join ' ' } } 5
    Check 'Ctrl+minus draws it smaller and sharp' $z "drawn, shown, percent: $(See $sharp)"
    Command 124; Command 124; $z = Wait { $w = (See $sharp) -split ' '; if ($w[0] -eq $w[1] -and $w[2] -eq '150') { $w -join ' ' } } 5
    Check 'Ctrl+plus draws it larger and sharp' $z "drawn, shown, percent: $(See $sharp)"
    Ask 'VIEW' 'setZoom(5); return ""' | Out-Null
    $z = Wait { (See '(() => { const t = [...pages[0].tiles.values()][0]; return !work && t && Math.abs(t.getBoundingClientRect().width * devicePixelRatio - t.width) < 1; })()') -eq 'true' } 5
    Check 'sharp at 500% too' $z "$(See 'pages[0].tiles.size') tiles"
    Command 126; $z = Wait { (See 'Math.round(scale / FULL * 100)') -eq '125' } 5
    Check 'Ctrl+0 goes back' $z "$(See 'Math.round(scale / FULL * 100)')%"
    Ask 'VIEW' 'scrollTo(0, 0); $("turn").click(); return ""' | Out-Null; Start-Sleep -Milliseconds 700
    $at = Numbers (See $corner); $b = View-Shot; $seen = if ($at.Count -eq 4) { "$(Colour $b $at[0] $at[1]) $(Colour $b $at[2] $at[3])" }
    Check 'Rotate turns it to the right' ($seen -eq '0,0,255 255,0,0') "corners: $seen"
    Ask 'VIEW' 'turned = 0; setZoom("auto"); return ""' | Out-Null; Start-Sleep -Milliseconds 300

    # Words.
    $text = Ask 'VIEW' 'getSelection().selectAllChildren(pages[0].words); const t = String(getSelection()); getSelection().removeAllRanges(); return t'
    Check 'its words can be selected' ($text -match 'The quick brown fox jumps over the lazy dog\.' -and $text -match 'Crisp test file') ($text -replace '\s+', ' ')
    Command 120; Find 'walrus'
    $c = Wait { $x = Count; if ($x -and (See 'scrollY > 300') -eq 'true') { $x } } 6
    Check 'Ctrl+F finds a word on page 2' ($c -eq '1 match') "'$(Count)', scrolled to $(See 'scrollY'), page $(See '$("page").value')"
    Start-Sleep -Milliseconds 300; Shot $main 'pdf-shell-find'
    Command 123

    # Links.
    Ask 'VIEW' 'scrollTo(0, 0); return ""' | Out-Null
    $links = See '[...document.querySelectorAll(".words a")].map((a) => a.getAttribute("href")).join(" ")'
    Check 'only links to pages and sites' ($links -eq "#page=3 $base/landed.html") $links
    $middle = { param($n) Numbers (See "(() => { const r = document.querySelectorAll('.words a')[$n].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2].map(Math.round).join(); })()") }
    $a = & $middle 0; if ($a.Count -eq 2) { Click $a[0] $a[1] }
    $z = Wait { (See '$("page").value') -eq '3' } 5
    Check 'a link inside goes to its page' $z "page $(See '$("page").value')"
    Ask 'VIEW' 'scrollTo(0, 0); return ""' | Out-Null; Start-Sleep -Milliseconds 300
    $a = & $middle 1; if ($a.Count -eq 2) { Click $a[0] $a[1] }
    Check 'a link to a site opens it' (Wait { (Title) -eq 'Landed - Crisp' } 8) (Title)
    Command 101
    Check 'Back shows the PDF again' (Wait { (See '!!pages[0]?.drawn') -eq 'true' } 8) (Title)

    # Names.
    Open '/Report%202026.pdf' | Out-Null; $one = Title; Go "$base/asked"; Wait { (Title) -like 'From*' } 8 | Out-Null
    Check 'names come from the address or the site' ($one -eq 'Report 2026.pdf - Crisp' -and (Title) -eq 'From the header.pdf - Crisp') "$one; $(Title)"
    Visit "/simple.pdf#page=2"; $z = Wait { (See '$("page").value') -eq '2' } 8
    Check '#page=2 opens page 2' $z "page $(See '$("page").value')"

    Check 'rules a site sends with the file do not empty the viewer' (Open '/strict.pdf' 5) (Title)

    # A password.
    Visit "/password.pdf"; $z = Wait { (See '!$("ask").hidden') -eq 'true' } 8
    Check 'a protected PDF asks for its password' $z ''
    Ask 'VIEW' '$("password").value = "wrong"; $("ask").requestSubmit(); return ""' | Out-Null
    $z = Wait { (See '!$("ask").hidden && $("wrong").textContent') -eq 'That password does not open it.' } 5
    Check 'a wrong one is refused' $z ''
    Ask 'VIEW' '$("password").value = "open sesame"; $("ask").requestSubmit(); return ""' | Out-Null
    $z = Wait { (See 'pages[0]?.words?.textContent') -eq 'The secret is out' } 5
    Check 'the right one opens it' $z "$(See 'pages[0]?.words?.textContent')"

    # Saving.
    Open '/simple.pdf' | Out-Null
    $a = Numbers (See '(() => { const r = $("download").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2].map(Math.round).join(); })()')
    if ($a.Count -eq 2) { Click $a[0] $a[1] }
    $f = Join-Path $dir 'simple.pdf'; $ok = Complete $f 10
    Check 'Download saves the same file' ($ok -and (Same-Bytes $f $original)) "saved: $([bool]$ok)"
    Check 'marked as from the internet' ($ok -and (Get-Content -LiteralPath $f -Stream Zone.Identifier -Raw -ErrorAction SilentlyContinue) -match 'ZoneId=3') ''
    Command 148; $d = Window '#32770' 'Save page' 10; $f = Join-Path $dir 'by-key.pdf'
    if ($d -ne [IntPtr]::Zero) {
      $e = Wait { $x = [U]::NameBox($d); if ($x -ne [IntPtr]::Zero) { $x } } 10; Start-Sleep -Milliseconds 400; $offered = [U]::Text($e)
      foreach ($try in 1..10) { [U]::SetText($e, $f.Substring(0, $f.Length - 1)); [U]::Send($e, 0x00B1, $f.Length, $f.Length) | Out-Null; [U]::Send($e, 0x0102, [int]$f[-1], 1) | Out-Null; Start-Sleep -Milliseconds 100; if ([U]::Text($e) -eq $f) { break } }
      [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null
    }
    $ok = Complete $f
    Check 'Ctrl+S saves the same file' ($ok -and $offered -eq 'simple.pdf' -and (Same-Bytes $f $original)) "offered as '$offered'"
    Visit '/start'; Go "$base/landed.html"; Wait { (Title) -eq 'Landed - Crisp' } 8 | Out-Null; Start-Sleep -Milliseconds 500; Click 100 100; $ok = Complete (Join-Path $dir 'attached.pdf') 10
    Check 'a PDF sent as a download is downloaded' ($ok -and (Title) -eq 'Landed - Crisp') (Title)
    $local = Join-Path $dir 'On this PC.pdf'; Copy-Item $original $local; Go ([Uri]$local).AbsoluteUri
    Check 'a PDF on this PC opens' (Wait { (Title) -eq 'On this PC.pdf - Crisp' -and (See '!!pages[0]?.drawn') -eq 'true' } 8) (Title)

    # Dark around it, white paper.
    Command 136; Open '/simple.pdf' | Out-Null; Start-Sleep -Milliseconds 500; $b = View-Shot
    $at = Numbers (See $corner)
    $seen = if ($at.Count -eq 4) { "$(Colour $b 3 18) $(Colour $b ($at[0] + 200) ($at[1] + 20))" }
    Check 'dark bar, white paper' ($seen -eq '43,43,43 255,255,255') $seen
    Shot $main 'pdf-shell-dark'; Command 135

    # Inside a page.
    Go "$base/embed"; Wait { (Title) -eq 'Embed - Crisp' } 8 | Out-Null; $n = Wait { $b = View-Shot; $n = @(@(0, 0), @(430, 0), @(0, 270), @(430, 270) | ForEach-Object { $q = $b.Clone((New-Object Drawing.Rectangle $_[0], $_[1], 420, 260), $b.PixelFormat); [Pix]::Count($q, 255, 0, 0, 8) -gt 200 -and [Pix]::Count($q, 0, 153, 0, 8) -gt 200 } | Where-Object { $_ }).Count; if ($n -eq 4) { $n } } 8
    Shot $main 'pdf-shell-embed'
    Check 'frames, embed and object show one' ($n -eq 4) "$n of 4"
    Go "$base/pokes"; $z = Wait { if ((Title) -like 'poked*') { Title } } 10
    Check 'the page around it cannot reach in' ($z -like 'poked: no reading, posted, no fetching, no fetching, own frame: *' -and $z -notmatch 'webkit-pdfjs') "$z"

    # Long files. From here on it is about time and memory.
    Ask 'VIEW' '' | Out-Null
    Visit "/many.pdf"; Wait { (See 'pages.length === 100 && !work && unread === 100') -eq 'true' } 20 | Out-Null
    $first = See 'Math.round(firstPage)'; $measured.firstPageMs = $first
    Check 'first page within 0.5 s of the file' ([int]($first -replace '\D', '9') -le 500) "$first ms"
    $next = Ask 'VIEW' 'const t = []; for (let i = 5; i < 45; i++) { const a = performance.now(); goTo(i); while (!pages[i].drawn) await new Promise((r) => setTimeout(r, 1)); t.push(performance.now() - a); } t.sort((a, b) => a - b); return [t[20], t[39]].map(Math.round).join(" ")'
    $measured.nextPageMs = $next
    Check 'other pages within 0.15 s' ($next -match '^\d+ \d+$' -and [int]($next -split ' ')[1] -le 150) "middle, longest of 40: $next ms"
    Visit "/most.pdf"; $z = Wait { (See 'pages.length === 500 && unread === 500') -eq 'true' } 20
    $missing = Ask 'VIEW' 'const all = new Set(pages.flatMap((p) => [...p.words.children].flatMap((s) => s.textContent.split(" ")))); let n = 0; for (let i = 0; i < 200000; i++) if (!all.has(`w${i.toString(36)}x`)) n++; return String(n)'
    Check 'all 200,000 words of 500 pages are there' ($missing -eq '0') "$missing missing"
    Command 120; $wrong = @()
    foreach ($i in 1, 99999, 150001, 199998) {
      $s = ''; $k = $i; do { $s = '0123456789abcdefghijklmnopqrstuvwxyz'[$k % 36] + $s; $k = [math]::Floor($k / 36) } while ($k)
      # Short words are also part of longer ones, so two of them for page 1.
      $page = [math]::Floor($i / 400); Find $(if ($i -eq 1) { ' w1x w2x' } else { "w${s}x" })
      if (-not (Wait { (Count) -eq '1 match' -and (See "inView(0).includes($page)") -eq 'true' } 4)) { $wrong += "w${s}x: $(Count), on screen: $(See 'inView(0).map((i) => i + 1)') instead of $($page + 1)" }
    }
    Check 'Ctrl+F finds them from page 1 to 500' (-not $wrong) ($wrong -join '; ')
  }

  if ($Part -eq 'paper') {
    # Here, because the browser has shown nothing else yet.
    Go "$base/landed.html"; Wait { (Title) -eq 'Landed - Crisp' } 8 | Out-Null; Start-Sleep 2; $empty = Memory
    Open '/many.pdf' | Out-Null; Start-Sleep 2; $more = [math]::Round((Memory) - $empty); $measured.memoryMB = $more
    Ask 'VIEW' 'for (let i = 5; i < 100; i++) { goTo(i); while (!pages[i].drawn) await new Promise((r) => setTimeout(r, 1)); } return ""' | Out-Null
    Start-Sleep 2; $measured.memoryAfterAllPagesMB = [math]::Round((Memory) - $empty)
    Check '100 pages take at most 150 MB' ($more -le 150) "$more MB more than the empty tab; $($measured.memoryAfterAllPagesMB) after rushing through all of them"
    # An ordinary page of 100 screens: what scrolled away must be given back (patch 0065).
    Go "$base/long"; Wait { (Title) -eq 'Long - Crisp' } 8 | Out-Null; Start-Sleep 2; $empty = Memory
    Ask 'EVAL' "(() => { let n = 0; const t = setInterval(() => { scrollTo(0, ++n * 1300); if (n === 80) clearInterval(t); }, 35); return ''; })()" | Out-Null
    Start-Sleep 5; $more = [math]::Round((Memory) - $empty); $measured.longPageMB = $more
    Check 'a long page gives back what scrolled away' ($more -le 150) "$more MB more after 80 screens"
    $ok = Open '/simple.pdf'; $before = View-Shot
    $t = Get-Date; Command 146; $ok = Complete $job; Ready; $measured.printMs = [int]((Get-Date) - $t).TotalMilliseconds
    $pages = if ($ok) { (& node (Join-Path $PSScriptRoot 'pdf-info.js') $job | ConvertFrom-Json).pages } else { 0 }
    Check 'the printer gets every page' ($pages -eq 3) "$pages pages in $($measured.printMs) ms"
    $paper = if ($ok) { 0..($pages - 1) | ForEach-Object { , (Render-Pdf $job $_ 1240) } }
    # Red, green and blue corners, and as much black as Windows' own reader draws for the same page.
    $wrong = for ($n = 0; $n -lt $pages; $n++) {
      $w = Render-Pdf $original $n 1240; $x = $paper[$n]
      $c = @(@(255, 0, 0), @(0, 153, 0), @(0, 0, 255) | ForEach-Object { [Pix]::Count($x, $_[0], $_[1], $_[2], 12) }); $ink = [Pix]::Count($x, 0, 0, 0, 60) / [math]::Max(1, [Pix]::Count($w, 0, 0, 0, 60))
      if (@($c | Where-Object { $_ -lt 4000 }).Count -or $ink -lt 0.7 -or $ink -gt 1.3) { "page $($n + 1): $($c -join ' '), black {0:n2}" -f $ink }; $w.Dispose()
    }
    Check 'and they are the pages of the PDF' ($ok -and -not $wrong) ($wrong -join '; ')
    if ($paper) { $paper[0].Save((Join-Path $PSScriptRoot 'results\pdf-shell-paper.png')); $paper | ForEach-Object { $_.Dispose() } }
    Start-Sleep -Milliseconds 500; $after = View-Shot
    Check 'the tab looks as before' ([Pix]::Differ($before, $after, 0, 0, $before.Width, $before.Height, 8) -eq 0) "$([Pix]::Differ($before, $after, 0, 0, $before.Width, $before.Height, 8)) pixels changed"
    Remove-Item $job -ErrorAction SilentlyContinue
    Go "$base/prints"; $ok = Complete $job; Ready
    $pages = if ($ok) { (& node (Join-Path $PSScriptRoot 'pdf-info.js') $job | ConvertFrom-Json).pages } else { 0 }
    Check 'a page can print the PDF it shows' ($pages -eq 3 -and (Title) -eq 'went on - Crisp') "$pages pages, '$(Title)'"
    Remove-Item $job -ErrorAction SilentlyContinue
    # How long the browser is busy; what Windows needs to make a file of it comes on top.
    Open '/some.pdf' | Out-Null; $t = Get-Date; Command 146; Start-Sleep -Milliseconds 500; Ready; $measured.print30Ms = [int]((Get-Date) - $t).TotalMilliseconds; $ok = Complete $job 90; $measured.print30FileMs = [int]((Get-Date) - $t).TotalMilliseconds
    $pages = if ($ok) { (& node (Join-Path $PSScriptRoot 'pdf-info.js') $job | ConvertFrom-Json).pages } else { 0 }
    Check '30 pages print too' ($pages -eq 30) "$pages pages in $($measured.print30Ms) ms, Windows' file after $($measured.print30FileMs) ms"
    # "Save as PDF" of a PDF is the file itself.
    Open '/simple.pdf' | Out-Null; Command 147; $d = Window '#32770' 'Save as PDF' 10; $f = Join-Path $dir 'as-pdf.pdf'
    if ($d -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 500; [U]::SetText([U]::Under($d, 'Edit'), $f); [U]::PostMessage($d, 0x0111, [IntPtr]1, [IntPtr]::Zero) | Out-Null }
    $ok = Complete $f
    Check 'Save as PDF gives the file itself' ($ok -and (Same-Bytes $f $original)) ''
  }

  if ($Part -eq 'harm') {
    # A tab beside it goes on working, the window always answers, and nothing in a file runs or calls home.
    $programs = { @(Get-Process calc, CalculatorApp, win32calc -ErrorAction SilentlyContinue).Count }; $was = & $programs
    Log | Out-Null; $state = 'JSON.stringify({ n: pages.length, bad: pages.map((p) => +!!p.bad).join(""), busy: !!work || opening, note: $("note").textContent })'
    $expect = [ordered]@{ 'asks' = '0'; 'bomb-page' = '010'; 'bomb-image' = '010'; 'laughs' = '010'; 'program' = '010'; 'itself' = '000'; 'tiles' = '000'; 'huge-page' = '00'; 'cut' = '0'; 'pages-loop' = ''; 'nonsense' = '' }
    foreach ($name in $expect.Keys) {
      Visit "/harm-$name.pdf"; Wait { (See "name") -eq "harm-$name.pdf" } 8 | Out-Null
      $t = Get-Date; $slow = 0; $s = $null
      while (((Get-Date) - $t).TotalSeconds -lt 40) {
        $a = Get-Date; $raw = See $state; [U]::Text($main) | Out-Null; $slow = [math]::Max($slow, ((Get-Date) - $a).TotalMilliseconds)
        try { $s = $raw | ConvertFrom-Json } catch { $s = $null }
        # Look at every page, so that every page is drawn.
        if ($s -and $s.n) { Ask 'VIEW' "goTo($([int](((Get-Date) - $t).TotalSeconds * 4) % $s.n)); return ''" | Out-Null }
        if ($s -and -not $s.busy -and (($s.note -and $s.note -notlike 'Opening*') -or ($s.n -and (See 'pages.every((p) => p.bad || p.words !== undefined)') -eq 'true' -and ((Get-Date) - $t).TotalSeconds -gt 1.5))) { break }
        Start-Sleep -Milliseconds 100
      }
      $said = if ($expect[$name]) { $s -and $s.bad -eq $expect[$name] } else { $s -and $s.note -eq 'This PDF is damaged and cannot be shown. Download saves it as it came.' }
      Check "harm-${name}: contained" ($said -and $slow -lt 1000) ("{0:n1} s, slowest answer {1:n0} ms, bad pages '{2}' {3}" -f ((Get-Date) - $t).TotalSeconds, $slow, $s.bad, $s.note)
    }
    $log = Log
    Check 'nothing was asked for by a file' ($log -match '/harm-asks\.pdf' -and $log -notmatch '/ran' -and $log -notmatch '/script') "$(@($log -split '\s+' | Where-Object { $_ }).Count) requests in the log, all by the test"
    Check 'no program was started' ((& $programs) -eq $was) ''
    Check 'an ordinary PDF still opens' (Open '/simple.pdf') ''
  }
} finally { Stop-All $server }

$failed = @($results.GetEnumerator() | Where-Object { -not $_.Value }).Count
"$($results.Count - $failed) of $($results.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); passed = $results.Count - $failed; total = $results.Count; measured = $measured; checks = $results } | ConvertTo-Json -Depth 4 | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), $_) }
if ($failed) { exit 1 }
