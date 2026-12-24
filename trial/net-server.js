'use strict';
// Local server for net-shell.ps1: answers that arrive at once, in pieces, packed, cut off or without an end.
// Usage: node net-server.js   Prints the port; ends when stdin closes.
const http = require('http');
const zlib = require('zlib');

// Bytes that differ everywhere, so a lost, repeated or swapped block changes the check value.
const make = (size, seed) => { const b = Buffer.alloc(size + 4); for (let i = 0, x = seed + 1; i < size; i += 4) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; b.writeUInt32LE(x, i); } return b.subarray(0, size); };
const sum = `function sum(b) { let h = 2166136261; for (let i = 0; i < b.length; i++) h = Math.imul(h ^ b[i], 16777619); return String(h >>> 0); }`;
const sumOf = new Function(sum + 'return sum')();
const bmp = (n) => { const row = n * 3 + (4 - (n * 3) % 4) % 4, b = Buffer.alloc(54 + row * n, 128); b.write('BM'); b.fill(0, 2, 54); b.writeUInt32LE(b.length, 2); b.writeUInt32LE(54, 10); b.writeUInt32LE(40, 14); b.writeInt32LE(n, 18); b.writeInt32LE(n, 22); b.writeUInt16LE(1, 26); b.writeUInt16LE(24, 28); return b; };

const page = `<!doctype html><title>Net</title><script>
${sum}
const get = async (u, o) => { const r = await fetch(u, o); const b = new Uint8Array(await r.arrayBuffer()); return { ok: sum(b) === r.headers.get('x-sum'), size: b.length, status: r.status }; };
const all = async (list) => { const r = await Promise.all(list); return r.every((x) => x.ok) ? 'ok' : r.filter((x) => !x.ok).length + ' wrong'; };
const refused = async (u) => { try { const r = await fetch(u); const b = await r.arrayBuffer(); return 'accepted ' + b.byteLength + ' bytes'; } catch (e) { return 'ok'; } };
const seq = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const cases = {
  small: () => all(seq(300, (i) => get('/data?size=' + (i * 251) % 70001 + '&seed=' + i))),
  big: () => all(seq(3, (i) => get('/data?size=20000000&seed=' + i))),
  packed: () => all(seq(6, (i) => get('/packed?seed=' + i))),
  pieces: () => all(seq(6, (i) => get('/pieces?seed=' + i))),
  noLength: () => all(seq(6, (i) => get('/nolength?seed=' + i))),
  trailers: () => all(seq(6, (i) => get('/trailers?seed=' + i))),
  redirect: () => all(seq(6, (i) => get('/redirect?seed=' + i))),
  empty: async () => { const r = [await fetch('/empty'), await fetch('/nothing'), await fetch('/data?size=5000&seed=1', { method: 'HEAD' })]; const n = await Promise.all(r.map(async (x) => (await x.arrayBuffer()).byteLength)); return r.map((x) => x.status).join() === '200,204,200' && n.join() === '0,0,0' ? 'ok' : n.join(); },
  cutEarly: async () => { const r = await Promise.all(seq(10, (i) => refused('/cut?bytes=10&n=' + i))); return r.every((x) => x === 'ok') ? 'ok' : r.join(); },
  cutLate: async () => { const r = await Promise.all(seq(4, (i) => refused('/cut?bytes=300000&n=' + i))); return r.every((x) => x === 'ok') ? 'ok' : r.join(); },
  abort: async () => { const end = await Promise.all(seq(80, async (i) => { const c = new AbortController(); setTimeout(() => c.abort(), i % 20); try { const r = await fetch('/data?size=' + (i % 2 ? 2000000 : 400) + '&seed=' + i, { signal: c.signal }); await r.arrayBuffer(); return 1; } catch (e) { return e.name === 'AbortError' ? 1 : 0; } })); const after = await get('/data?size=1000&seed=5'); return end.every((x) => x) && after.ok ? 'ok' : 'wrong'; },
  multipart: () => new Promise((done) => { const i = new Image(); i.onerror = () => done('error'); let n = 0; const t = setInterval(() => { if (i.naturalWidth === 20) { clearInterval(t); done('ok'); } else if (++n > 80) { clearInterval(t); done('width ' + i.naturalWidth); } }, 50); i.src = '/multipart'; }),
};
(async () => {
  const out = {};
  for (const k in cases) { const t = performance.now(); try { out[k] = await Promise.race([cases[k](), new Promise((r) => setTimeout(() => r('no end after 15 s'), 15000))]); } catch (e) { out[k] = 'error ' + e.message; } out[k] += ' ' + Math.round(performance.now() - t); document.title = 'Net ' + JSON.stringify(out); }
  document.title = 'Net done ' + JSON.stringify(out);
})();
</script>`;

http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x'), q = (k) => +u.searchParams.get(k) || 0, seed = q('seed');
  const head = (body, more = {}) => ({ 'Content-Type': 'application/octet-stream', 'Cache-Control': 'no-store', 'X-Sum': sumOf(body), ...more });
  switch (u.pathname) {
    case '/': res.writeHead(200, { 'Content-Type': 'text/html' }); return res.end(page);
    case '/data': { const b = make(q('size'), seed); res.writeHead(200, head(b, { 'Content-Length': b.length })); return res.end(req.method === 'HEAD' ? undefined : b); }
    case '/packed': { const b = Buffer.concat([make(1e6, seed), Buffer.alloc(2e6, 65)]); res.writeHead(200, head(b, { 'Content-Encoding': 'gzip' })); return res.end(zlib.gzipSync(b)); }
    case '/pieces': { const b = make(5e5, seed); res.writeHead(200, head(b)); let at = 0; const go = () => { if (at >= b.length) return res.end(); const n = at < 10 ? 1 : 50000; res.write(b.subarray(at, at + n)); at += n; setTimeout(go, 3); }; return go(); }
    case '/nolength': { const b = make(3e5, seed), s = req.socket; res.detachSocket ? res.detachSocket(s) : 0; const h = head(b); s.write('HTTP/1.1 200 OK\r\nConnection: close\r\n' + Object.keys(h).map((k) => `${k}: ${h[k]}\r\n`).join('') + '\r\n'); return s.end(b); }
    case '/trailers': { const b = make(2e5, seed); res.writeHead(200, head(b, { Trailer: 'X-End' })); res.write(b); res.addTrailers({ 'X-End': 'yes' }); return res.end(); }
    case '/redirect': { const b = make(1e5, 9); res.writeHead(302, { Location: '/data?size=70000&seed=' + seed, 'Content-Length': b.length }); return res.end(b); }
    case '/empty': res.writeHead(200, { 'Content-Length': 0 }); return res.end();
    case '/nothing': res.writeHead(204); return res.end();
    case '/cut': { res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': 1e6 }); return res.write(make(q('bytes'), 3), () => setImmediate(() => res.destroy())); }
    case '/multipart': { res.writeHead(200, { 'Content-Type': 'multipart/x-mixed-replace; boundary=next' }); const part = (n) => { const b = bmp(n); return Buffer.concat([Buffer.from(`--next\r\nContent-Type: image/bmp\r\nContent-Length: ${b.length}\r\n\r\n`), b, Buffer.from('\r\n')]); }; return res.end(Buffer.concat([part(10), part(20), Buffer.from('--next--\r\n')])); }
  }
  res.writeHead(404); res.end();
}).listen(0, '127.0.0.1', function heard() {
  // Browsers refuse some ports up to 10080, and Windows may hand those out.
  if (this.address().port > 10080) console.log(this.address().port); else this.close(() => this.listen(0, '127.0.0.1', heard));
});
process.stdin.on('end', () => process.exit(0));
process.stdin.on('error', () => process.exit(0));
process.stdin.resume();
