'use strict';
// Counts the ads that stay visible: opens each "reading" site of sites.json, scrolls through the first screens and counts
// the elements that EasyList would hide on that site and that still take up space (outermost ones only). It also keeps the
// text of the page, to see whether something was hidden that is no ad, and takes three pictures.
// Usage: node run-ads.js <crisp|brave> <label> [--part 1/2] [--port 7301] [--profile dir]
// TRIAL_CRISP_EXE picks another build. Start it through quiet.ps1 (see run-ads.ps1).
const fs = require('fs');
const path = require('path');
const { makeDriver } = require('./drivers');
const [engine, label] = process.argv.slice(2);
const arg = (name, def) => { const i = process.argv.indexOf('--' + name); return i >= 0 ? process.argv[i + 1] : def; };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const out = path.join(__dirname, 'tmp', 'ads');
fs.mkdirSync(out, { recursive: true });
const [part, parts] = arg('part', '1/1').split('/').map(Number);
const only = arg('sites', '');
const sites = require('./sites.json').filter(s => only ? only.split(',').includes(s.id) : s.category === 'reading').filter((s, i) => i % parts === part - 1);

// What EasyList hides, as written there: [names, not on, selector].
const rules = [], exceptions = [], quiet = [];
for (const line of fs.readFileSync(path.join(__dirname, '..', 'third_party', 'filters', 'easylist.txt'), 'utf8').split('\n')) {
  const m = /^([^#\/!|@]*)#(@?)#(?!\+js)(.+?)\s*$/.exec(line);
  if (m) {
    const names = m[1].split(',').filter(Boolean);
    (m[2] ? exceptions : rules).push([names.filter(n => n[0] !== '~'), names.filter(n => n[0] === '~').map(n => n.slice(1)), m[3]]);
  } else if (/^@@\|\|.*\$(.*,)?generichide/.test(line)) quiet.push(/^@@\|\|([a-z0-9.-]+)/.exec(line)?.[1]);
}
const under = (host, name) => host === name || host.endsWith('.' + name) || (name.endsWith('.*') && new RegExp(`(^|\\.)${name.slice(0, -2).replace(/\./g, '\\.')}\\.[a-z.]+$`).test(host));
const onAny = (host, names) => names.some(n => under(host, n));
function selectorsFor(host) {
  const off = new Set(exceptions.filter(([n]) => !n.length || onAny(host, n)).map(e => e[2]));
  const general = !onAny(host, quiet.filter(Boolean));
  return rules.filter(([on, not, s]) => (on.length ? onAny(host, on) : general) && !onAny(host, not) && !off.has(s)).map(r => r[2]);
}

const count = selectors => `
  const all = ${JSON.stringify(selectors)}, hit = new Set(), by = new Map();
  const ask = list => { try { for (const e of document.querySelectorAll(list.join(','))) hit.add(e); return true; } catch { return false; } };
  let refused = 0;
  const go = list => { if (ask(list)) return; if (list.length === 1) { refused++; return; } go(list.slice(0, list.length >> 1)); go(list.slice(list.length >> 1)); };
  for (let i = 0; i < all.length; i += 2000) go(all.slice(i, i + 2000));
  const seen = e => { const r = e.getBoundingClientRect(); return r.width > 1 && r.height > 1 && getComputedStyle(e).visibility === 'visible' ? r.width * r.height : 0; };
  const shown = [...hit].filter(e => seen(e)).filter((e, i, l) => !l.some(o => o !== e && o.contains(e)));
  const text = (document.body?.innerText || '').split('\\n').map(t => t.trim()).filter(Boolean);
  return { url: location.href, title: document.title, matched: hit.size, refused, visible: shown.length, area: Math.round(shown.reduce((a, e) => a + seen(e), 0)),
    what: shown.slice(0, 30).map(e => { const r = e.getBoundingClientRect(); return e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\\s+/).slice(0, 3).join('.') : '') + ' ' + Math.round(r.width) + 'x' + Math.round(r.height) + ' ' + (e.innerText || '').trim().slice(0, 60).replace(/\\s+/g, ' '); }),
    height: document.documentElement.scrollHeight, text };`;

(async () => {
  const driver = makeDriver(engine, { port: +arg('port', '7301'), profile: arg('profile', undefined), updates: true });
  const results = [];
  await driver.start();
  try {
    const tab = await driver.newTab();
    if (arg('warmup', '')) { await sleep(+arg('warmup') * 1000); return; }
    for (const site of sites) {
      const r = { site: site.id };
      try {
        await driver.goto(tab, site.url, 40000);
        await sleep(5000);
        for (const y of [1, 2, 3, 4]) { await driver.eval(tab, `scrollTo(0, innerHeight * ${y}); return 1`); await sleep(700); }
        await sleep(1500);
        const host = await driver.eval(tab, 'return location.hostname');
        for (const shot of [0, 1, 2]) {
          await driver.eval(tab, `scrollTo(0, innerHeight * ${shot} * 0.95); return 1`); await sleep(500);
          await driver.screenshot(tab, path.join(out, `${label}-${site.id}-${shot}.png`));
        }
        await driver.eval(tab, 'scrollTo(0, 0); return 1');
        Object.assign(r, await driver.eval(tab, count(selectorsFor(host))));
      } catch (e) { r.error = String(e.message || e).slice(0, 200); }
      results.push(r);
      console.log(`${label} ${site.id}: ${r.error || `${r.visible} visible of ${r.matched} matches, ${r.area} px, ${r.text.length} lines of text, ${r.refused} selectors refused`}`);
    }
  } finally {
    if (results.length) fs.writeFileSync(path.join(out, `${label}-${part}.json`), JSON.stringify(results, null, 1));
    await driver.stop();
  }
})().then(() => process.exit(0), e => { console.error(e); process.exit(1); });
