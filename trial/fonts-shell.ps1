# Variable web fonts (one file for every weight and width) must be measured and drawn at the weight and width a page asks for.
# Patch 0020 does this, and WebKit changes the code around it now and then. Run it hidden, about 5 seconds:
#   powershell -File trial\quiet.ps1 -Script trial\fonts-shell.ps1
# Uses two fonts of Windows 11, served to the page as web fonts: Segoe UI Variable (weights 300 to 700, optical sizes) and
# Bahnschrift (widths 75% to 100%; it is equally wide at every weight).
# -Exe runs another build as a baseline. Writes results\fonts-shell.json with every number, so two builds can be compared.
param([string]$Exe, [string]$Out = 'fonts-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$site = Join-Path $PSScriptRoot "profiles\fonts-site-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
New-Item -ItemType Directory -Force $site | Out-Null
Copy-Item "$env:WINDIR\Fonts\SegUIVar.ttf" "$site\font.ttf"
Copy-Item "$env:WINDIR\Fonts\bahnschrift.ttf" "$site\widths.ttf"
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html><meta charset="utf-8"><title>loading</title><style>
@font-face { font-family: Range; src: url(font.ttf); font-weight: 300 700 }
@font-face { font-family: Widths; src: url(widths.ttf); font-stretch: 75% 100% }
@font-face { font-family: Plain; src: url(font.ttf) }
@font-face { font-family: Only400; src: url(font.ttf); font-weight: 400 }
span { font-size: 40px; white-space: nowrap; position: absolute }
</style><body><script>
const text = 'Hamburgefonstiv 0123456789';
const wide = css => { const s = document.createElement('span'); s.style.cssText = css; s.textContent = text; document.body.append(s); const w = s.getBoundingClientRect().width; s.remove(); return +w.toFixed(2); };
// How much ink there is, and how far the ink of the upper half leans to the right of the lower half's.
const ink = font => { const c = document.createElement('canvas'); c.width = 700; c.height = 60; const x = c.getContext('2d'); x.font = font; x.fillText('HIHIHIHI', 10, 45);
  const d = x.getImageData(0, 0, 700, 60).data; let sum = 0, up = [0, 0], low = [0, 0];
  for (let y = 0; y < 60; y++) for (let i = 0; i < 700; i++) { const a = d[(y * 700 + i) * 4 + 3]; sum += a; const h = y < 31 ? up : low; h[0] += a; h[1] += a * i; }
  return { ink: Math.round(sum / 255), lean: +(up[1] / up[0] - low[1] / low[0]).toFixed(1) }; };
Promise.all(['300 40px Range', '700 40px Range', '400 40px Plain', '700 40px Plain', '400 40px Only400', '700 40px Only400', 'italic 40px Only400', '40px Widths'].map(f => document.fonts.load(f))).then(() => {
  const weights = [100, 300, 400, 500, 600, 700, 900], r = { width: {}, ink: {} };
  for (const w of weights) { r.width[w] = wide('font-family:Range;font-weight:' + w); r.ink[w] = ink(w + ' 40px Range').ink; }
  r.narrow = wide('font-family:Widths;font-stretch:75%'); r.between = wide('font-family:Widths;font-stretch:87.5%'); r.full = wide('font-family:Widths');
  r.unsized = wide('font-family:Range;font-optical-sizing:none');
  r.setting = wide('font-family:Range;font-variation-settings:"wght" 700'); r.plain700 = wide('font-family:Plain;font-weight:700');
  r.only400 = wide('font-family:Only400'); r.only400at700plain = wide('font-family:Only400;font-weight:700;font-synthesis:none');
  r.upright = ink('400 40px Only400'); r.thickened = ink('700 40px Only400'); r.slanted = ink('italic 400 40px Only400');
  document.title = 'Fonts ' + JSON.stringify(r);
}, e => document.title = 'Fonts failed ' + e);
</script>
'@)
$server = Start-Node 'serve.js' "`"$site`""
$port = $server.StandardOutput.ReadLine()
try {
  Start-Crisp $Exe "http://127.0.0.1:$port/index.html" (Join-Path $PSScriptRoot "profiles\fonts-$(Get-Date -Format yyyyMMddHHmmss)-$PID")
  $said = Wait { $x = Title; if ($x -like 'Fonts *') { $x } } 20
  $r = if ($said -like 'Fonts {*') { ($said -replace '^Fonts ' -replace ' - Crisp$') | ConvertFrom-Json }
  Check 'the page has its fonts' ([bool]$r) $(if ($r) { 'loaded and measured' } else { "title: $said" })
  if ($r) {
    $rises = { param($of) $v = 300, 400, 500, 600, 700 | ForEach-Object { $of."$_" }; $ok = $true; foreach ($i in 1..4) { if ($v[$i] -le $v[$i - 1]) { $ok = $false } }; $ok }
    $all = { param($of) (300, 400, 500, 600, 700 | ForEach-Object { $of."$_" }) -join ', ' }
    Check 'each weight has a width of its own' (& $rises $r.width) "300 to 700: $(& $all $r.width)"
    Check 'and is drawn with more ink than the one before' (& $rises $r.ink) "300 to 700: $(& $all $r.ink)"
    Check 'weights outside the range end at its edges' ($r.width.'100' -eq $r.width.'300' -and $r.width.'900' -eq $r.width.'700' -and $r.ink.'900' -eq $r.ink.'700') "100: $($r.width.'100'), 900: $($r.width.'900')"
    Check 'narrower widths are narrower' ($r.narrow -lt $r.between -and $r.between -lt $r.full) "75%: $($r.narrow), 87.5%: $($r.between), 100%: $($r.full)"
    Check 'the optical size follows the font size' ($r.unsized -ne $r.width.'400') "$($r.width.'400'), without it $($r.unsized)"
    Check 'a weight set by hand counts' ($r.setting -eq $r.width.'700') "$($r.setting)"
    Check 'a font without a declared range uses its own' ($r.plain700 -eq $r.width.'700') "$($r.plain700)"
    Check 'a font declared for one weight stays at it' ($r.only400 -eq $r.width.'400' -and $r.only400at700plain -eq $r.width.'400') "$($r.only400), $($r.only400at700plain)"
    Check 'and is thickened when bold is asked for' ($r.thickened.ink -gt $r.upright.ink * 1.05) "ink $($r.upright.ink) to $($r.thickened.ink)"
    Check 'and slanted when italic is asked for' ([Math]::Abs($r.upright.lean) -lt 1 -and $r.slanted.lean -gt 2) "the upper half leans $($r.upright.lean) and $($r.slanted.lean) pixels to the right"
  }
} finally { Stop-All $server }
$good = @($results.Values | Where-Object { $_ }).Count
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), (([ordered]@{ checks = $results; numbers = $r } | ConvertTo-Json -Depth 5) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
