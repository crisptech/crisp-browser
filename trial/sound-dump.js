'use strict';
// Reads what an engine with test hooks (CRISP_TEST_SOUND, trial/engine-hooks.py) gave to the sound card while a page played
// one 440 Hz tone: breaks in the tone, and how long a sample waited between the page and the card.
const fs = require('fs');
const base = process.argv[2];
let best = null;
for (let n = 1; fs.existsSync(`${base}.${n}.txt`); n++) {
  const lines = fs.readFileSync(`${base}.${n}.txt`, 'utf8').trim().split('\n');
  const [, rate, , channels] = lines.shift().split(' ').map(Number);
  const bytes = fs.readFileSync(`${base}.${n}.f32`);
  const all = new Float32Array(bytes.buffer, bytes.byteOffset, bytes.length >> 2);
  const left = new Float32Array(Math.floor(all.length / channels)); for (let i = 0; i < left.length; i++) left[i] = all[i * channels];
  let from = 0; while (from < left.length && Math.abs(left[from]) < 1e-4) from++;
  from += 4800; // it starts softly
  const height = left.subarray(from, from + 4800).reduce((m, v) => Math.max(m, Math.abs(v)), 0), k = 2 * Math.cos(2 * Math.PI * 440 / rate);
  let gaps = 0, last = -1e9;
  // Each sample of a sine follows from the two before it. Nearby breaks count once.
  for (let i = from + 2; i < left.length; i++) if (Math.abs(left[i] - (k * left[i - 1] - left[i - 2])) > height * 0.002) { if (i - last > 480) gaps++; last = i; }
  const rows = lines.map(l => l.split(' ').map(Number)).slice(20), waits = rows.map(r => (r[2] + r[3]) * 1000 / rate).sort((a, b) => a - b);
  const at = q => +waits[Math.min(waits.length - 1, Math.floor(q * waits.length))].toFixed(1);
  const result = { rate, channels, seconds: +(left.length / rate).toFixed(1), height, gaps, dry: rows.length ? rows.at(-1)[4] : 0, median: at(0.5), p99: at(0.99), longest: at(1) };
  if (!best || result.seconds > best.seconds) best = result;
}
console.log(JSON.stringify(best || { seconds: 0, gaps: -1, p99: 1e9 }));
