# Checks that timers and messages inside a page arrive on time instead of at the next tick of Windows'
# clock (15.6 ms), which 0.19.0 waited for. Run it hidden, about 40 seconds:
#   powershell -File trial\quiet.ps1 -Script trial\timer-shell.ps1
# -Exe runs another build as a baseline. Writes results\timer-shell.json: medians in ms.
param([string]$Exe, [string]$Out = 'timer-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$site = Join-Path $PSScriptRoot "profiles\timer-site-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force $site | Out-Null
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html><meta charset="utf-8"><title>timers</title><style>@keyframes fade { 50% { opacity: .2; } }</style><p id="t">x</p><script>
const med = a => +a.sort((x, y) => x - y)[a.length >> 1].toFixed(1), wait = ms => new Promise(r => setTimeout(r, ms));
// Work in a frame, then a timer set in the same frame: what waiting for the page to be drawn looks like to a script.
const frame = change => new Promise(r => { let a; requestAnimationFrame(() => { change(); a = performance.now(); });
  requestAnimationFrame(() => setTimeout(() => { const d = performance.now() - a; setTimeout(() => r(d), 0); }, 0)); });
const many = async (n, f) => { const o = []; for (let i = 0; i < n; i++) o.push(await f(i)); return med(o); };
const took = async f => { const a = performance.now(); await f(); return performance.now() - a; };
// Per message or timer, over a chain of them: performance.now() is rounded to 1 ms.
const chain = async (n, f) => +((await took(async () => { for (let i = 0; i < n; i++) await f(); })) / n).toFixed(2);
onload = () => setTimeout(async () => {
  const c = new MessageChannel(), r = {};
  r.frame = await many(40, () => frame(() => {}));
  r.word = await many(40, i => frame(() => { t.textContent = 'word ' + i; }));
  r.message = await chain(100, () => new Promise(done => { c.port1.onmessage = done; c.port2.postMessage(0); }));
  r.short = await chain(50, () => wait(0));
  r.ten = await many(40, () => took(() => wait(10)));
  r.fifty = await many(10, () => took(() => wait(50)));
  let early = 0; for (let i = 1; i < 40; i++) if (await took(() => wait(i)) < i - 1) early++; r.early = early;
  // A stream of messages must not hold up a timer.
  let stop = false; const p = new MessageChannel(); p.port1.onmessage = () => { if (!stop) p.port2.postMessage(0); }; p.port2.postMessage(0);
  r.busy = await many(20, () => took(() => wait(10))); stop = true;
  // Something that changes in every frame must not make the page draw as fast as it can.
  const rate = change => new Promise(done => { let n = 0; const a = performance.now(); requestAnimationFrame(function f() { change(n++); const d = performance.now() - a; if (d < 1500) requestAnimationFrame(f); else done(Math.round(n / d * 1000)); }); });
  r.textRate = await rate(n => { t.textContent = 'frame ' + n; });
  t.style.animation = 'fade 1s infinite'; r.animationRate = await rate(() => {});
  document.title = 'Timers ' + JSON.stringify(r);
}, 500);
</script>
'@)
$server = Start-Node 'serve.js' "`"$site`""
$port = $server.StandardOutput.ReadLine()
try {
  Start-Crisp $Exe "http://127.0.0.1:$port/index.html" (Join-Path $PSScriptRoot "profiles\timer-$(Get-Date -Format yyyyMMddHHmmss)")
  $title = Wait { $t = Title; if ($t -like 'Timers {*') { $t } } 60
  $r = if ($title) { ($title -replace '^Timers ' -replace ' - Crisp$') | ConvertFrom-Json }
  $limits = @(('frame', 'a frame in which nothing changes', 0, 3), ('word', 'a frame in which a word changes', 0, 5), ('message', 'a message the page sends itself', 0, 1),
    ('short', 'the shortest timer', 0, 7), ('ten', 'a 10 ms timer', 9, 12.5), ('fifty', 'a 50 ms timer', 49, 53), ('busy', 'a 10 ms timer amid a stream of messages', 9, 13), ('early', 'timers that came early, of 39', 0, 0),
    ('textRate', 'frames per second while a text changes', 50, 66), ('animationRate', 'frames per second during an animation', 50, 66))
  # A page that opens a window has to go on drawing when that window is closed. Up to 0.24.0 the clock that tells pages when to
  # draw could stop then, about once in 5 to 20 times.
  $more = Start-Node 'daily-server.js' ''; $morePort = ($more.StandardOutput.ReadLine() -split ' ')[0]
  try {
    Go "http://127.0.0.1:$morePort/moving"; Wait { (Title) -match '^frames \d\d visible' } 10 | Out-Null
    $rounds = 0; $stopped = 0
    foreach ($i in 1..30) {
      Click 100 100; if (-not (Wait { (TabCount) -eq 2 } 5)) { break }
      if ($i % 2) { Start-Sleep -Milliseconds 300 }
      Command 106; Wait { (TabCount) -eq 1 } 5 | Out-Null; $rounds++
      if (-not (Wait { (Title) -match '^frames (\d+) visible' -and [int]$Matches[1] -gt 10 } 4)) { $stopped++; break }
    }
    Check 'a page goes on drawing after its window was closed' ($rounds -eq 30 -and -not $stopped) "$rounds rounds, stopped $stopped"
  } finally { $more.StandardInput.Close() }
  foreach ($l in $limits) { $v = $r.($l[0]); Check $l[1] ($null -ne $v -and $v -ge $l[2] -and $v -le $l[3]) $(if ($null -eq $v) { 'no result' } else { "$v, at most $($l[3])" }) }
} finally { Stop-All $server }
$good = @($results.Values | Where-Object { $_ }).Count
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), (([ordered]@{ checks = $results; ms = $r } | ConvertTo-Json) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
