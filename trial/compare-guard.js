// node compare-guard.js <engine> <pid> <guard.json> <guard2.json> <sandbox.json> <ram.json> <msGuard> <msSandbox> <msRam> <out.json>
const fs = require('fs');
const rd = f => JSON.parse(fs.readFileSync(f, 'utf8').replace(/^﻿/, ''));
const [engine, pid, gf, g2f, sf, mf, msG, msS, msM, outF] = process.argv.slice(2);
const g = rd(gf), g2 = rd(g2f), s = rd(sf), m = rd(mf);

const ps = Object.fromEntries(s.processes.map(p => [p.pid, p]));
let compared = 0, same = 0;
const mismatches = [];
for (const p of g.processes) {
  const q = ps[p.pid];
  if (!q || !p.integrity || q.error) continue;
  compared++;
  if (q.integrity === p.integrity && !!q.appContainer === !!p.appContainer && !!q.restricted === !!p.restricted) same++;
  else mismatches.push({ pid: p.pid, name: p.name, guard: [p.integrity, p.appContainer, p.restricted], powershell: [q.integrity, q.appContainer, q.restricted] });
}
const lo = Math.min(g.totalPrivateWorkingSetMB, g2.totalPrivateWorkingSetMB);
const hi = Math.max(g.totalPrivateWorkingSetMB, g2.totalPrivateWorkingSetMB);
const psMB = m.totalPrivateWorkingSetMB;
const out = {
  engine, rootPid: Number(pid),
  processes: { guard: g.processes.length, powershell: s.processes.length },
  token: { compared, matching: same, mismatches },
  privateWorkingSetMB: { guardBefore: g.totalPrivateWorkingSetMB, powershell: psMB, guardAfter: g2.totalPrivateWorkingSetMB,
    powershellVsGuardMeanPct: +(100 * (psMB - (lo + hi) / 2) / ((lo + hi) / 2)).toFixed(2) },
  score: g.score,
  categories: g.categories.map(c => `${c.name}: ${c.measured ? `${c.points.toFixed(1)}/${c.max}` : 'not measured'}`),
  connections: g.connections.length,
  ms: { guardProcess: Number(msG), guardInternal: g.inspectMs, sandboxCheckPs1: Number(msS), measureRamPs1: Number(msM) },
};
fs.writeFileSync(outF, JSON.stringify(out, null, 2));
console.log(JSON.stringify(out));
