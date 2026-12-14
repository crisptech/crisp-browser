// Sandbox run: node run-sandbox.js <brave|webkit|servo> [--servo-args "-M -S"]
// Loads one page, then reads every process token in the browser's tree with
// sandbox-check.ps1 (integrity level, AppContainer, restricted token).
// Writes results/sandbox-<engine>[-args].json.
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const { makeDriver } = require('./drivers');

const ROOT = __dirname;
const sleep = ms => new Promise(r => setTimeout(r, ms));
function arg(name) { const i = process.argv.indexOf(name); return i > -1 ? process.argv[i + 1] : undefined; }

async function main() {
  const engine = process.argv[2];
  const servoArgs = arg('--servo-args');
  const d = makeDriver(engine, { args: servoArgs ? servoArgs.split(' ') : [], port: 7333 });
  await d.start();
  const t = await d.newTab();
  await d.goto(t, 'https://en.wikipedia.org/wiki/Web_browser', 30000).catch(() => {});
  await sleep(5000);
  const suffix = servoArgs ? `-${servoArgs.replace(/[^a-z]/gi, '')}` : '';
  const out = path.join(ROOT, 'results', `sandbox-${engine}${suffix}.json`);
  execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(ROOT, 'sandbox-check.ps1'),
    '-RootPid', String(d.rootPid), '-OutJson', out], { stdio: 'ignore' });
  let pageOk = false;
  try { pageOk = (await d.eval(t, 'return document.title')).includes('browser'); } catch {}
  await d.stop();
  const j = JSON.parse(fs.readFileSync(out, 'utf8').replace(/^﻿/, ''));
  j.engine = engine; j.servoArgs = servoArgs || null; j.pageLoaded = pageOk;
  fs.writeFileSync(out, JSON.stringify(j, null, 2));
  console.log(engine, servoArgs || '', 'pageLoaded', pageOk, JSON.stringify(j.summary));
  for (const p of j.processes) console.log(`  ${String(p.pid).padEnd(6)} ${String(p.name).padEnd(28)} ${String(p.integrity).padEnd(10)} appContainer=${p.appContainer} restricted=${p.restricted} ${p.error || ''}`);
}

main().catch(e => { console.error(e); process.exit(1); });
