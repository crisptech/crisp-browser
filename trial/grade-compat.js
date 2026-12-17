// Apply results/visual-grades.json to results/compat-final-<engine>.json and print graded scores.
const fs = require('fs');
const path = require('path');
const R = path.join(__dirname, 'results');
const g = JSON.parse(fs.readFileSync(path.join(R, 'visual-grades.json'), 'utf8'));
const out = {};
for (const e of ['brave', 'webkit', 'servo', 'crisp']) {
  const f = JSON.parse(fs.readFileSync(path.join(R, `compat-final-${e}.json`), 'utf8'));
  const rows = f.results.filter(r => !g.excluded[r.id]).map(r => {
    const o = g[e].overrides[r.id];
    return { id: r.id, category: r.category, auto: !!r.pass, pass: o ? o.pass : !!r.pass, why: o ? o.why : (g[e].notes[r.id] || '') };
  });
  const byCategory = {};
  for (const r of rows) {
    byCategory[r.category] = byCategory[r.category] || { pass: 0, total: 0 };
    byCategory[r.category].total++;
    if (r.pass) byCategory[r.category].pass++;
  }
  out[e] = { passed: rows.filter(r => r.pass).length, total: rows.length, autoPassed: rows.filter(r => r.auto).length, byCategory, failures: rows.filter(r => !r.pass) };
  console.log(e.padEnd(7), `graded ${out[e].passed}/${out[e].total}`, `(automated said ${out[e].autoPassed})`, JSON.stringify(byCategory));
}
fs.writeFileSync(path.join(R, 'compat-graded.json'), JSON.stringify(out, null, 2));
