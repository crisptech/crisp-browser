'use strict';
// Reads what the print checks need from a PDF: number of pages, their size in points, links and title.
// Usage: node pdf-info.js <file>   Prints one line of JSON.
const zlib = require('zlib');
const raw = require('fs').readFileSync(process.argv[2]);
const text = raw.toString('latin1');
let all = text;
for (const m of text.matchAll(/stream\r?\n/g)) {
  const start = m.index + m[0].length;
  const end = text.indexOf('endstream', start);
  if (text.startsWith('endstream', m.index - 3) || end < 0) continue;
  try { all += '\n' + zlib.inflateSync(raw.subarray(start, end), { finishFlush: zlib.constants.Z_SYNC_FLUSH }).toString('latin1'); } catch { /* not compressed */ }
}
const box = all.match(/\/MediaBox\s*\[\s*([\d.\s-]+)\]/);
console.log(JSON.stringify({
  bytes: raw.length,
  pages: (all.match(/\/Type\s*\/Page\b(?!s)/g) || []).length,
  size: box ? box[1].trim().split(/\s+/).slice(2).map(Number) : null,
  links: [...new Set([...all.matchAll(/\/URI\s*\(((?:\\.|[^)\\])*)\)/g)].map(m => m[1]))],
  fonts: new Set([...all.matchAll(/\/BaseFont\s*\/([\w+-]+)/g)].map(m => m[1])).size,
  title: (all.match(/\/Title\s*\(((?:\\.|[^)\\])*)\)/) || [])[1] || '',
}));
