// Responsiveness test: startup, page load, Speedometer 3.1.
// Usage: node run-speed.js <brave|webkit|servo> [--skip-speedometer]
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const { makeDriver } = require('./drivers');

const engine = process.argv[2];
const skipSpeedo = process.argv.includes('--skip-speedometer');
if (!engine) { console.error('usage: node run-speed.js <brave|webkit|servo> [--skip-speedometer]'); process.exit(1); }

const URLS = [
  'https://en.wikipedia.org/wiki/Web_browser',
  'https://en.wikipedia.org/wiki/Main_Page',
  'https://www.bbc.com/news',
  'https://developer.mozilla.org/en-US/docs/Web/HTML',
  'https://docs.python.org/3/',
  'https://news.ycombinator.com/',
  'https://github.com/login',
  'https://www.amazon.com/',
];
const ROUNDS = 3;
const SPEEDO_URL = 'https://browserbench.org/Speedometer3.1/?startAutomatically';
const sleep = ms => new Promise(r => setTimeout(r, ms));
const median = a => {
  const v = a.filter(x => typeof x === 'number').sort((x, y) => x - y);
  if (!v.length) return null;
  const m = v.length >> 1;
  return v.length % 2 ? v[m] : Math.round((v[m - 1] + v[m]) / 2);
};
const mk = () => makeDriver(engine, { port: 7555 });

// Total CPU seconds across the process tree rooted at rootPid.
function treeCpu(rootPid) {
  const ps = `
$all = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId
$ids = New-Object System.Collections.Generic.HashSet[int]
[void]$ids.Add(${rootPid})
$grew = $true
while ($grew) { $grew = $false; foreach ($p in $all) { if ($ids.Contains([int]$p.ParentProcessId) -and -not $ids.Contains([int]$p.ProcessId)) { [void]$ids.Add([int]$p.ProcessId); $grew = $true } } }
$sum = 0.0
foreach ($i in $ids) { $q = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($q -and $q.CPU) { $sum += $q.CPU } }
[math]::Round($sum, 3)`;
  const r = spawnSync('powershell', ['-NoProfile', '-Command', ps], { encoding: 'utf8' });
  const n = parseFloat((r.stdout || '').trim());
  return Number.isNaN(n) ? null : n;
}

async function startup() {
  const runs = [];
  for (let k = 0; k < 3; k++) {
    const d = mk();
    const t0 = Date.now();
    let ms = null;
    try {
      await d.start();
      const i = await d.newTab();
      await d.goto(i, 'about:blank', 30000);
      const dl = Date.now() + 30000;
      while (Date.now() < dl) {
        let s = null;
        try { s = await d.eval(i, 'return document.readyState'); } catch {}
        if (s === 'complete') { ms = Date.now() - t0; break; }
        await sleep(20);
      }
    } catch (e) { console.log('  startup error: ' + e.message); }
    await d.stop();
    runs.push(ms);
    console.log(`  startup run ${k + 1}: ${ms} ms`);
    await sleep(2000);
  }
  return {
    runs_ms: runs, median_ms: median(runs),
    note: 'Playwright/WebDriver connection overhead is included for every engine.',
  };
}

async function pageLoad(d) {
  let i = await d.newTab();
  let restarts = 0;
  let cpuBanked = 0; // CPU of browser instances that were restarted
  const results = [];
  let cpuStart = treeCpu(d.rootPid) || 0;
  const tPhase = Date.now();
  for (let round = 1; round <= ROUNDS; round++) {
    for (const url of URLS) {
      let ms = null, nav = null, err = null;
      const t0 = Date.now();
      try {
        await d.goto(i, url, 30000);
        const dl = t0 + 30000;
        while (Date.now() < dl) {
          let s = null;
          try { s = await d.eval(i, 'return document.readyState'); } catch {}
          if (s === 'complete') { ms = Date.now() - t0; break; }
          await sleep(100);
        }
        if (ms !== null) {
          try {
            nav = await d.eval(i, `var n = performance.getEntriesByType && performance.getEntriesByType('navigation')[0];
              return n ? { domContentLoadedEventEnd: n.domContentLoadedEventEnd, loadEventEnd: n.loadEventEnd } : null;`);
          } catch {}
        }
      } catch (e) { err = String(e.message).slice(0, 150); }
      results.push({ url, round, phase: round === 1 ? 'cold' : 'warm', ms, nav, err });
      console.log(`  r${round} ${ms === null ? 'TIMEOUT/ERR' : ms + ' ms'}  ${url}${err ? '  (' + err + ')' : ''}`);
      if (ms === null && !(await d.healthy())) {
        // hung or crashed engine: bank its CPU, restart, and carry on with the next URL
        console.log('  engine unhealthy, restarting browser');
        const c = treeCpu(d.rootPid); if (c) cpuBanked += c - cpuStart;
        try { await d.stop(); } catch {}
        d = mk(); await d.start(); i = await d.newTab(); restarts++;
        cpuStart = treeCpu(d.rootPid) || 0;
      }
    }
  }
  const cpuEnd = treeCpu(d.rootPid);
  const wallS = (Date.now() - tPhase) / 1000;
  await d.goto(i, 'about:blank', 15000).catch(() => {});
  pageLoad.driver = d;
  const perUrl = {};
  for (const u of URLS) {
    const rs = results.filter(r => r.url === u);
    perUrl[u] = {
      cold_ms: rs.find(r => r.round === 1)?.ms ?? null,
      warm_median_ms: median(rs.filter(r => r.round > 1).map(r => r.ms)),
    };
  }
  return {
    results, per_url: perUrl,
    cold_median_ms: median(results.filter(r => r.round === 1).map(r => r.ms)),
    warm_median_ms: median(results.filter(r => r.round > 1).map(r => r.ms)),
    timeouts: results.filter(r => r.ms === null).length,
    cpu_seconds: cpuEnd !== null ? Math.round((cpuBanked + cpuEnd - cpuStart) * 100) / 100 : null,
    browser_restarts: restarts,
    cpu_note: 'Sum of Get-Process CPU over the process tree at rootPid, after minus before. Processes that exited in between are not counted.',
    phase_wall_s: Math.round(wallS * 10) / 10,
  };
}

async function speedometer() {
  const d = mk();
  const out = { url: SPEEDO_URL, completed: false };
  const t0 = Date.now();
  try {
    await d.start();
    const i = await d.newTab();
    await d.goto(i, SPEEDO_URL, 60000).catch(e => { out.goto_note = String(e.message).slice(0, 150); });
    const cap = Date.now() + 15 * 60 * 1000;
    let lastErr = null, fails = 0;
    while (Date.now() < cap) {
      await sleep(10000);
      if (!(await d.healthy())) { out.reason = 'engine unresponsive/crashed (healthy() false)'; break; }
      let st = null;
      try {
        st = await d.eval(i, `var s = document.getElementById('summary');
          var r = document.getElementById('result-number');
          var c = document.getElementById('confidence-number');
          return { cls: s ? s.className : null, score: r ? r.textContent : null, conf: c ? c.textContent : null, hash: location.hash };`);
        fails = 0;
      } catch (e) { lastErr = String(e.message).slice(0, 150); fails++; if (fails >= 6) { out.reason = 'eval failing for 60s: ' + lastErr; break; } continue; }
      console.log(`  speedometer t=${Math.round((Date.now() - t0) / 1000)}s ${JSON.stringify(st)}`);
      if (st && st.cls === 'invalid') { out.reason = 'Speedometer reported Error'; break; }
      if (st && st.cls === 'valid' && st.score) {
        out.completed = true; out.score = parseFloat(st.score); out.score_text = st.score; out.confidence = st.conf;
        break;
      }
    }
    if (!out.completed && !out.reason) out.reason = 'timeout after 15 minutes';
    out.elapsed_s = Math.round((Date.now() - t0) / 1000);
  } catch (e) {
    out.reason = 'error: ' + String(e.message).slice(0, 200);
  }
  await d.stop();
  return out;
}

(async () => {
  const out = { engine, date: new Date().toISOString() };
  console.log(`== ${engine}: startup ==`);
  out.startup = await startup();

  console.log(`== ${engine}: page load ==`);
  const d = mk();
  await d.start();
  try { out.page_load = await pageLoad(d); } catch (e) { out.page_load = { error: String(e.message) }; }
  await (pageLoad.driver || d).stop();
  await sleep(2000);

  if (!skipSpeedo) {
    console.log(`== ${engine}: Speedometer 3.1 ==`);
    out.speedometer = await speedometer();
  } else out.speedometer = { skipped: true };

  fs.mkdirSync(path.join(__dirname, 'results'), { recursive: true });
  fs.writeFileSync(path.join(__dirname, 'results', `speed-${engine}.json`), JSON.stringify(out, null, 2));
  const pl = out.page_load || {};
  console.log('\n== SUMMARY ' + engine + ' ==');
  console.log(`startup runs: ${out.startup.runs_ms.join(', ')} ms, median ${out.startup.median_ms} ms`);
  console.log(`page load: cold median ${pl.cold_median_ms} ms, warm median ${pl.warm_median_ms} ms, timeouts ${pl.timeouts}, CPU ${pl.cpu_seconds} s`);
  for (const [u, v] of Object.entries(pl.per_url || {})) console.log(`  ${String(v.cold_ms).padStart(6)} cold ${String(v.warm_median_ms).padStart(6)} warm  ${u}`);
  console.log('speedometer: ' + JSON.stringify(out.speedometer));
  process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
