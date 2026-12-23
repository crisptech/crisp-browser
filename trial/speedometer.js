// Speedometer 3.1 (browserbench.org) in one engine: the score, and how long scripts (sync) and the work after
// them (async: style, layout, painting, timers) take. About 40 seconds at 10 iterations. Run it hidden:
//   powershell -File trial\quiet.ps1 -Script trial\speedometer.ps1 -Cpu 40 -Arguments "-Engine crisp"
// node speedometer.js <crisp|brave> <iterations> <label> [suite,suite]: writes tmp\speedometer\<label>.json.
const fs = require('fs'), path = require('path');
const { makeDriver } = require('./drivers');
const [engine, iterations, label, suites] = process.argv.slice(2);
const sleep = ms => new Promise(r => setTimeout(r, ms));
(async () => {
  const d = makeDriver(engine, { port: 7461 });
  let result = null;
  await d.start();
  try {
    const tab = await d.newTab(), t0 = Date.now();
    await d.goto(tab, `https://browserbench.org/Speedometer3.1/?iterationCount=${iterations}&startAutomatically${suites ? '&suites=' + suites : ''}`, 60000);
    while (!result && Date.now() - t0 < 400000) {
      await sleep(3000);
      result = await d.eval(tab, `const s = document.getElementById('summary'), c = globalThis.benchmarkClient;
        if (!s || !/valid/.test(s.className) || !document.getElementById('result-number').textContent.trim()) return null;
        const all = c._metrics || c.metrics || {}, ms = {};
        for (const k in all) ms[k] = all[k].mean;
        return { score: document.getElementById('result-number').textContent, spread: document.getElementById('confidence-number').textContent, ms };`).catch(() => null);
    }
  } finally { await d.stop(); }
  if (!result) { console.log(`${label}: no result`); process.exit(1); }
  const sum = end => Math.round(Object.keys(result.ms).filter(k => k.includes('/') && k.endsWith(end)).reduce((t, k) => t + result.ms[k], 0));
  const out = path.join(__dirname, 'tmp', 'speedometer');
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, label + '.json'), JSON.stringify({ engine, iterations: +iterations, ...result }, null, 1));
  console.log(`${label}: score ${result.score} ${result.spread}, scripts ${sum('/Sync')} ms, after them ${sum('/Async')} ms`);
  process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
