// Merge each engine's full compat run with its targeted rerun (results/compat-<engine>-partial.json,
// produced after harness fixes) into results/compat-final-<engine>.json, and print a table.
// A rerun result replaces the full-run result for the same site id.
const fs = require('fs');
const path = require('path');
const R = path.join(__dirname, 'results');
const load = f => (fs.existsSync(path.join(R, f)) ? JSON.parse(fs.readFileSync(path.join(R, f), 'utf8')) : null);
const sites = JSON.parse(fs.readFileSync(path.join(__dirname, 'sites.json'), 'utf8'));
const engines = ['brave', 'webkit', 'servo', 'crisp'];
const final = {};

for (const e of engines) {
  const full = load(`compat-${e}.json`);
  const part = load(`compat-${e}-partial.json`);
  const byId = Object.fromEntries(full.results.map(r => [r.id, { ...r, source: 'full run' }]));
  if (part) for (const r of part.results) byId[r.id] = { ...r, source: 'rerun' };
  const results = sites.map(s => byId[s.id]).filter(Boolean);
  const byCategory = {};
  for (const r of results) {
    byCategory[r.category] = byCategory[r.category] || { pass: 0, total: 0 };
    byCategory[r.category].total++;
    if (r.pass) byCategory[r.category].pass++;
  }
  final[e] = { engine: e, passed: results.filter(r => r.pass).length, total: results.length, byCategory, results };
  fs.writeFileSync(path.join(R, `compat-final-${e}.json`), JSON.stringify(final[e], null, 2));
}

const cell = r => (r ? (r.pass ? 'pass' : 'FAIL') : '-');
console.log(['site', 'category', ...engines].join(' | '));
for (const s of sites) console.log([s.id, s.category, ...engines.map(e => cell(final[e].results.find(r => r.id === s.id)))].join(' | '));
for (const e of engines) console.log(e, `${final[e].passed}/${final[e].total}`, JSON.stringify(final[e].byCategory));
