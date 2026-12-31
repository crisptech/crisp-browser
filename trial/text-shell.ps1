# How text is measured, shaped and matched to fonts (patch 0057), and how long the first text of a page takes. Run it hidden, about 5 seconds:
#   powershell -File trial\quiet.ps1 -Script trial\text-shell.ps1
# Uses fonts that come with Windows. -Exe runs another build as a baseline. Writes results\text-shell.json with every number.
param([string]$Exe, [string]$Out = 'text-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$site = Join-Path $PSScriptRoot "profiles\text-site-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force $site | Out-Null
function View-Shot { $v = View; $r = New-Object U+R; [U]::GetWindowRect($v, [ref]$r) | Out-Null; $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [U]::PrintWindow($v, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose(); $b }
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html><html lang="en"><meta charset="utf-8"><title>loading</title><body><script>
const wide = (font, text, css = '') => { const s = document.createElement('span'); s.style.cssText = `position:absolute;white-space:pre;font:40px ${font};${css}`; s.textContent = text; document.body.append(s); const w = s.getBoundingClientRect().width; s.remove(); return +w.toFixed(2); };
const time = (font, text) => { const a = performance.now(); wide(font, text); return +(performance.now() - a).toFixed(1); };
// What a text looks like, as a number: two texts that look alike have the same one.
const look = (font, text) => { const c = document.createElement('canvas'); c.width = c.height = 80; const x = c.getContext('2d'); x.font = '40px ' + font; x.fillText(text, 5, 55); return x.getImageData(0, 0, 80, 80).data.reduce((h, v, i) => i % 4 == 3 ? (h * 31 + v) | 0 : h, 7); };
const r = { first: time('Arial', 'The quick brown fox'), symbol: time('Arial', '\u276f') };
r.pairs = {}; for (const f of ['Arial', 'Tahoma', 'Segoe UI', 'Times New Roman']) r.pairs[f] = [wide(`'${f}'`, 'AVAVA To We'), wide(`'${f}'`, 'AVAVA To We', 'font-kerning:none')];
r.ligatures = [wide('Calibri', 'office affluent'), wide('Calibri', 'office affluent', 'font-variant-ligatures:none')];
r.capitals = [wide('Calibri', 'small'), wide('Calibri', 'small', "font-feature-settings:'smcp'")];
r.marks = [wide('Arial', '\u00e9\u00f1'), wide('Arial', 'e\u0301n\u0303')];
r.joined = [wide('Arial', '\u0633\u0644\u0627\u0645'), [...'\u0633\u0644\u0627\u0645'].reduce((n, c) => n + wide('Arial', c), 0)];
r.nothing = [wide('Arial', 'ab'), wide('Arial', 'a\u200bb')];
const box = look('Arial', '\u{10fffd}'), signs = { check: '\u2713', arrow: '\u276f', japanese: '\u8a9e', korean: '\ud55c', chinese: '\u8bef', thai: '\u0e2a', hindi: '\u0928', tamil: '\u0ba4', khmer: '\u1797', burmese: '\u1019', emoji: '\u{1f600}', script: '\u{1d49c}', rare: '\u{20bb7}' };
r.missing = Object.keys(signs).filter(k => [box, look('Arial', '\u{10fffc}'), look('Arial', ' ')].includes(look('Arial', signs[k])));
r.wingdings = look('Wingdings', 'J') !== look('Arial', 'J') && look('Wingdings', 'J') !== box;
const s = document.createElement('span'); s.textContent = '\u05e9\u05dc\u05d5\u05dd'; document.body.append(s);
const at = i => { const g = document.createRange(); g.setStart(s.firstChild, i); g.setEnd(s.firstChild, i + 1); return g.getBoundingClientRect().left; }; r.right = [0, 1, 2, 3].map(at);
let a = performance.now(), n = 0; for (let i = 0; i < 1000; i++) n += screenX + screenY; r.window = [n, +(performance.now() - a).toFixed(1)];
// Four bands of 60 pixels with the same words. The first has plain spaces, the others what pages really have there.
s.remove(); document.body.style.margin = 0;
[' ', '\n', '\t', '\u00a0'].forEach((c, i) => { const p = document.createElement('div'), b = document.createElement('b'); p.style.cssText = `position:absolute;left:10px;top:${i * 60}px;height:60px;font:24px/60px Arial;white-space:${i == 2 ? 'normal' : ''}`;
  p.append('One' + c + 'two.' + c, b, c + 'four' + c + '\u0928' + c + '\u8a9e' + c + 'end'); b.textContent = 'three' + c + '|'; document.body.append(p); });
requestAnimationFrame(() => setTimeout(() => document.title = 'Text ' + JSON.stringify(r), 200));
</script>
'@)
$server = Start-Node 'serve.js' "`"$site`""
$port = $server.StandardOutput.ReadLine()
try {
  Start-Crisp $Exe "http://127.0.0.1:$port/index.html" (Join-Path $PSScriptRoot "profiles\text-$(Get-Date -Format yyyyMMddHHmmss)-$PID")
  $said = Wait { $x = Title; if ($x -like 'Text *') { $x } } 20
  $r = if ($said -like 'Text {*') { ($said -replace '^Text ' -replace ' - Crisp$') | ConvertFrom-Json }
  Check 'the page measured its text' ([bool]$r) $(if ($r) { 'done' } else { "title: $said" })
  if ($r) {
    $loose = @($r.pairs.PSObject.Properties | Where-Object { $_.Value[0] -ge $_.Value[1] - 5 } | ForEach-Object { $_.Name })
    Check 'letter pairs move together, and a page can turn that off' (-not $loose.Count) $(if ($loose.Count) { "not in $($loose -join ', ')" } else { ($r.pairs.PSObject.Properties | ForEach-Object { "$($_.Name) $($_.Value -join ' / ')" }) -join ', ' })
    Check 'a page can turn ligatures off' ($r.ligatures[0] -ne $r.ligatures[1]) ($r.ligatures -join ' / ')
    Check 'a page can choose features of a font' ($r.capitals[0] -ne $r.capitals[1]) ($r.capitals -join ' / ')
    Check 'letters with separate accents are as wide as whole ones' ([Math]::Abs($r.marks[0] - $r.marks[1]) -lt 0.1) ($r.marks -join ' / ')
    Check 'Arabic letters join' ([Math]::Abs($r.joined[0] - $r.joined[1]) -gt 5) ($r.joined -join ' / ')
    Check 'characters without width have none' ($r.nothing[0] -eq $r.nothing[1]) ($r.nothing -join ' / ')
    Check 'every sign has a font' (-not @($r.missing).Count) $(if (@($r.missing).Count) { "missing: $($r.missing -join ', ')" } else { '13 signs of 12 kinds' })
    Check 'symbol fonts show their symbols' $r.wingdings ''
    Check 'Hebrew runs from right to left' ($r.right[0] -gt $r.right[1] -and $r.right[1] -gt $r.right[2] -and $r.right[2] -gt $r.right[3]) ''
    Start-Sleep -Milliseconds 300
    $b = View-Shot; $ink = 0; $other = 0, 0, 0
    for ($y = 0; $y -lt 60; $y++) { for ($x = 0; $x -lt 500; $x++) { $color = $b.GetPixel($x, $y).ToArgb(); if ($color -ne -1) { $ink++ }; foreach ($i in 1..3) { if ($b.GetPixel($x, $y + 60 * $i).ToArgb() -ne $color) { $other[$i - 1]++ } } } }
    $b.Dispose()
    Check 'line breaks, tabs and fixed spaces look like spaces' ($ink -gt 500 -and -not ($other | Where-Object { $_ })) "$($other -join ', ') of 30,000 pixels differ, $ink have ink"
    Check 'the first symbol of a page is quick' ($r.symbol -lt 60) "$($r.symbol) ms, plain text before it $($r.first) ms"
    Check 'the place of the window stays private, without a wait' ($r.window[0] -eq 0 -and $r.window[1] -lt 20) "2,000 questions in $($r.window[1]) ms"
  }
} finally { Stop-All $server }
$good = @($results.Values | Where-Object { $_ }).Count
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), (([ordered]@{ checks = $results; numbers = $r } | ConvertTo-Json -Depth 5) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
