// RAM run: node run-ram.js <brave|webkit|servo> [--servo-args "-M"] [--settle 20]
// Opens the same 20 pages one tab at a time and measures the whole process tree
// (measure-ram.ps1) at 0, 1, 5, 10 and 20 live tabs. Then it closes the 17 oldest tabs,
// leaving 3 live, to model the planned RAM cap: hibernated tabs keep only a title and
// URL in the shell and cost the engine nothing. Writes results/ram-<engine>.json.
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const { makeDriver } = require('./drivers');

const ROOT = __dirname;
const sleep = ms => new Promise(r => setTimeout(r, ms));
function arg(name, dflt) { const i = process.argv.indexOf(name); return i > -1 ? process.argv[i + 1] : dflt; }

// Fixed list for every engine: all reading and web-app sites plus two sign-in pages.
const sites = JSON.parse(fs.readFileSync(path.join(ROOT, 'sites.json'), 'utf8'));
// npr-news is left out because it freezes Servo outright (see compat results), which
// would make the RAM run measure a hung engine instead of 20 tabs.
const URLS = [
  ...sites.filter(s => s.category === 'reading' && s.id !== 'npr-news'),
  ...sites.filter(s => s.category === 'webapps'),
  ...sites.filter(s => ['github-login', 'reddit-login', 'microsoft-login'].includes(s.id)),
].slice(0, 20).map(s => ({ id: s.id, url: s.url }));

function measure(pid, settle, label, engine) {
  const out = path.join(ROOT, 'tmp', `ram-${engine}-${label}.json`);
  execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(ROOT, 'measure-ram.ps1'),
    '-RootPid', String(pid), '-SettleSeconds', String(settle), '-OutJson', out], { stdio: 'ignore' });
  const j = JSON.parse(fs.readFileSync(out, 'utf8').replace(/^﻿/, ''));
  return { label, processCount: j.processCount, privateWorkingSetMB: j.totalPrivateWorkingSetMB, privateMB: j.totalPrivateMB, workingSetMB: j.totalWorkingSetMB };
}

async function main() {
  const engine = process.argv[2];
  const settle = Number(arg('--settle', 20));
  const servoArgs = arg('--servo-args');
  const d = makeDriver(engine, { args: servoArgs ? servoArgs.split(' ') : [], port: 7222 });
  await d.start();
  console.log(`${engine} pid ${d.rootPid}, ${URLS.length} pages, settle ${settle}s`);

  const steps = [];
  const loaded = [];
  const record = label => { const m = measure(d.rootPid, settle, label, engine); steps.push(m); console.log(JSON.stringify(m)); };

  // Baseline: one blank tab (Servo's first window, or a fresh Playwright page).
  const blank = await d.newTab();
  await d.goto(blank, 'about:blank', 10000).catch(() => {});
  record('blank');

  const tabs = [];
  for (let i = 0; i < URLS.length; i++) {
    let t;
    if (i === 0) t = blank;
    else {
      // A slow page in another tab can make opening a tab time out (seen on Servo); retry.
      for (let attempt = 1; attempt <= 3 && t === undefined; attempt++) {
        try { t = await d.newTab(); } catch (e) { console.log(`  newTab attempt ${attempt} failed: ${String(e.message).slice(0, 100)}`); await sleep(5000); }
      }
      if (t === undefined) { loaded.push({ id: URLS[i].id, tabOpenFailed: true }); continue; }
    }
    let ok = true;
    try { await d.goto(t, URLS[i].url, 30000); } catch { ok = false; }
    tabs.push(t);
    loaded.push({ id: URLS[i].id, loadedWithoutError: ok });
    const n = i + 1;
    if ([1, 5, 10, 20].includes(n)) record(`${n}-live`);
  }

  // Hibernation model: keep the 3 most recent tabs, discard the rest.
  for (const t of tabs.slice(0, tabs.length - 3)) await d.closeTab(t).catch(() => {});
  record('20-tabs-3-live');

  await d.stop();
  const result = { engine, servoArgs: servoArgs || null, when: new Date().toISOString(), settleSeconds: settle, steps, loaded };
  const suffix = servoArgs ? `-${servoArgs.replace(/[^a-z]/gi, '')}` : '';
  fs.writeFileSync(path.join(ROOT, 'results', `ram-${engine}${suffix}.json`), JSON.stringify(result, null, 2));
}

main().catch(e => { console.error(e); process.exit(1); });
