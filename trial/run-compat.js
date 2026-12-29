// Site compatibility run: node run-compat.js <brave|webkit|servo|crisp> [--only id1,id2] [--servo-args "-M -S"] [--lanes 4]
// Opens each site in sites.json in its own tab, one at a time, applies its check,
// saves a screenshot, and writes results/compat-<engine>.json. --lanes (Crisp only) shares the sites
// out over that many browsers running side by side, each with its own profile.
const fs = require('fs');
const path = require('path');
const { makeDriver } = require('./drivers');

const ROOT = __dirname;
const sleep = ms => new Promise(r => setTimeout(r, ms));
const LOAD_TIMEOUT = 30000;
const CHECK_TIMEOUT = 15000;
const VIDEO_WATCH = 10000;
const RENDER_SETTLE = 8000;

function arg(name) {
  const i = process.argv.indexOf(name);
  return i > -1 ? process.argv[i + 1] : undefined;
}

// Function bodies run inside the page. They must return JSON-able values.
const probes = {
  title: () => `return document.title || ''`,
  selector: sel => `
    const el = document.querySelector(${JSON.stringify(sel)});
    if (!el) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;`,
  videoStart: () => `
    const v = document.querySelector('video');
    if (!v) return { found: false };
    v.muted = true; v.loop = true;
    try { const p = v.play(); if (p && p.catch) p.catch(() => {}); } catch (e) {}
    return { found: true, t: v.currentTime, err: v.error ? v.error.code : null };`,
  videoState: () => `
    const v = document.querySelector('video');
    if (!v) return { found: false };
    return { found: true, t: v.currentTime, duration: isFinite(v.duration) ? v.duration : 0, paused: v.paused, readyState: v.readyState,
             err: v.error ? v.error.code : null, src: (v.currentSrc || '').slice(0, 80) };`,
  pageInfo: () => `
    return { title: document.title || '', textLen: (document.body && document.body.innerText || '').length,
             url: location.href };`,
};

async function poll(fn, timeoutMs, everyMs = 500) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    try { last = await fn(); if (last && last.ok) return last; } catch (e) { last = { ok: false, error: String(e.message || e) }; }
    await sleep(everyMs);
  }
  return last || { ok: false };
}

async function runSite(d, site, shotDir) {
  const r = { id: site.id, category: site.category, url: site.url, check: site.check };
  const t0 = Date.now();
  let tab;
  try {
    tab = await d.newTab();
    try {
      await d.goto(tab, site.url, LOAD_TIMEOUT);
    } catch (e) {
      r.loadError = String(e.message || e).split('\n')[0].slice(0, 200);
    }
    r.loadMs = Date.now() - t0;

    const c = site.check;
    if (c.type === 'title') {
      const res = await poll(async () => {
        const t = await d.eval(tab, probes.title());
        return { ok: t.toLowerCase().includes(c.value.toLowerCase()), title: t };
      }, CHECK_TIMEOUT);
      r.pass = !!res.ok; r.detail = res;
    } else if (c.type === 'selector') {
      const res = await poll(async () => ({ ok: await d.eval(tab, probes.selector(c.value)) }), CHECK_TIMEOUT);
      r.pass = !!res.ok; r.detail = res;
    } else if (c.type === 'video') {
      if (c.clickFirst) {
        // Some players (YouTube) only attach a stream after a real click on their button.
        await poll(async () => ({ ok: await d.eval(tab, probes.selector(c.clickFirst)) }), CHECK_TIMEOUT);
        // On a video that already plays by itself the button is hidden, and a click on it pauses the video.
        const now = await d.eval(tab, probes.videoState());
        if (now.found && !now.paused && now.t > 0) r.playsByItself = true;
        else try { await d.click(tab, c.clickFirst); r.clicked = true; } catch (e) { r.clickError = String(e.message || e).slice(0, 150); }
      }
      const start = await poll(async () => {
        const s = await d.eval(tab, probes.videoStart());
        return { ok: s.found, ...s };
      }, CHECK_TIMEOUT);
      if (!start.ok) { r.pass = false; r.detail = { reason: 'no <video> element', start }; }
      else {
        await sleep(2000);
        // Sum playback progress in small steps so a looping short clip wrapping
        // back to 0 still counts as playing.
        const a = await d.eval(tab, probes.videoState());
        let prev = a, played = 0;
        const end = Date.now() + VIDEO_WATCH;
        while (Date.now() < end) {
          await sleep(500);
          const s = await d.eval(tab, probes.videoState());
          const delta = s.t - prev.t;
          if (delta >= 0) played += delta;
          else if (s.duration) played += (s.duration - prev.t) + s.t; // wrapped around
          prev = s;
        }
        // At least 5 of the 10 seconds played, or 70% of a clip shorter than that.
        const need = prev.duration ? Math.min(5, prev.duration * 0.7) : 5;
        r.pass = played > need;
        r.detail = { before: a, after: prev, playedSec: +played.toFixed(2) };
      }
    }
    // Let the page finish rendering before judging it by eye: many sites set the title
    // long before content paints. Same wait for every engine.
    if (site.check.type !== 'video') await sleep(RENDER_SETTLE);
    try { r.page = await d.eval(tab, probes.pageInfo()); } catch (e) { r.pageError = String(e.message || e).slice(0, 200); }
    try { await d.screenshot(tab, path.join(shotDir, `${site.id}.png`)); r.screenshot = true; }
    catch (e) { r.screenshot = false; r.screenshotError = String(e.message || e).slice(0, 200); }
  } catch (e) {
    r.pass = false;
    r.error = String(e.message || e).split('\n')[0].slice(0, 300);
  } finally {
    r.totalMs = Date.now() - t0;
    if (tab !== undefined) await d.closeTab(tab).catch(() => {});
  }
  return r;
}

async function main() {
  const engine = process.argv[2];
  const only = arg('--only');
  const servoArgs = arg('--servo-args');
  let sites = JSON.parse(fs.readFileSync(path.join(ROOT, 'sites.json'), 'utf8'));
  if (only) sites = sites.filter(s => only.split(',').includes(s.id));

  const shotDir = path.join(ROOT, 'results', 'screens', engine);
  fs.mkdirSync(shotDir, { recursive: true });

  const lanes = engine === 'crisp' ? Math.max(1, +arg('--lanes') || 1) : 1;
  const queue = [...sites];
  const byId = new Map();
  await Promise.all(Array.from({ length: lanes }, (_, i) => runLane(i)));
  const results = sites.map(s => byId.get(s.id));

  async function runLane(lane) {
    const d = makeDriver(engine, { args: servoArgs ? servoArgs.split(' ') : [], ...(lanes > 1 ? { port: 7112 + lane } : {}) });
    await d.start();
    console.log(`${engine} started, root pid ${d.rootPid}`);

    for (let site; (site = queue.shift());) {
      let r;
      try { r = await runSite(d, site, shotDir); }
      catch (e) { r = { id: site.id, category: site.category, pass: false, error: String(e) }; }
      byId.set(site.id, r);
      console.log(`${r.pass ? 'PASS' : 'FAIL'}  ${site.category.padEnd(8)} ${site.id.padEnd(20)} ${r.totalMs}ms ${r.error || r.loadError || ''}`);
      // If the browser died, restart it so one crash does not fail every later site.
      const dead = r.error && /closed|ECONNREFUSED|fetch failed|Target page/i.test(r.error);
      if (dead || !(await d.healthy())) {
        console.log('  browser crashed or froze, restarting');
        r.crashed = true;
        r.pass = false;
        await d.stop().catch(() => {});
        await d.start();
      }
    }
    await d.stop();
  }

  const byCat = {};
  for (const r of results) {
    byCat[r.category] = byCat[r.category] || { pass: 0, total: 0 };
    byCat[r.category].total++;
    if (r.pass) byCat[r.category].pass++;
  }
  const summary = { engine, when: new Date().toISOString(), passed: results.filter(r => r.pass).length, total: results.length, byCategory: byCat };
  const out = path.join(ROOT, 'results', `compat-${engine}${only ? '-partial' : ''}.json`);
  fs.writeFileSync(out, JSON.stringify({ summary, results }, null, 2));
  console.log(JSON.stringify(summary));
}

main().catch(e => { console.error(e); process.exit(1); });
