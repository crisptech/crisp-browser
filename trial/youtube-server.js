'use strict';
// A made-up YouTube for youtube-shell.ps1: answers that list the ads of a video, as the real one's do, cut in two at every
// place, packed, kept by the cache, in frames and behind a service worker. It is the browser's proxy, so no name is looked up and nothing leaves this PC.
// Usage: node youtube-server.js cert.pem key.pem   Prints its port; ends when stdin closes.
// http://127.0.0.1:<port>/results gives what the pages found, /clear forgets it.
const http = require('http');
const tls = require('tls');
const zlib = require('zlib');
const fs = require('fs');

let results = {}, asked = {};
const names = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
// What the page should get: the last letter of each name becomes "_", only if the whole word stands in quotes.
const renamed = t => names.reduce((a, n) => a.replace(new RegExp(`"${n}(?=["\\\\])`, 'g'), `"${n.slice(0, -1)}_`), t);
const sum = `function sum(t) { let h = 2166136261; for (let i = 0; i < t.length; i++) h = Math.imul(h ^ t.charCodeAt(i), 16777619); return String(h >>> 0); }`;
const sumOf = new Function(sum + 'return sum')();

const player = '{"videoDetails":{"title":"Ünï \\"adSlots\\" film"},"adPlacements":[{"a":1}],"adSlots" : [2,{"playerAds":3}],"playerAds":[4],"""adSlots"":0,"adSlotsX":5,"myadSlots":6,"adSlo":7,"x":"adSlots and \'adSlots\' adSlots","adBreakHeartbeatParams":"q","end":"adSlots';
const big = '{"list":[' + Array.from({ length: 3000 }, (_, i) => `{"n":${i},"adSlots":[${'1,'.repeat(i % 400)}0],"text":"${'word '.repeat(i % 97)}"}`).join(',') + ']}';
const bodies = { player, big, last: '{"a":"b","adSlots"', whole: '{"adSlots":1}', none: '{"a":1}', quotes: '"'.repeat(5000), empty: '' };

const show = `const has = o => Object.keys(o || {}).sort().join(); const say = (k, v) => fetch('/result?k=' + k, { method: 'POST', body: JSON.stringify(v) });`;
const response = `{"videoDetails":{},"adPlacements":[1],"adSlots":[1],"playerAds":[1]}`;
const watch = `<!doctype html><meta charset=utf-8><title>watch</title><script>var ytInitialPlayerResponse = ${response};</script>
<script>var inText = '${response.replace(/"/g, '\\"')}'; var unquoted = {adSlots: 1};</script><script src="/s/player.js"></script>`;

const cases = `
${sum}
const ok = async r => { const t = await r.text(); return sum(t) === r.headers.get('x-sum') ? 'ok' : sum(t) === r.headers.get('x-real') ? 'real names' : 'wrong'; };
const all = async l => { const r = await Promise.all(l), bad = r.filter(x => x !== 'ok'); return bad.length ? bad.length + ' of ' + r.length + ' ' + bad[0] : 'ok'; };
const get = (q, o) => fetch('/youtubei/v1/player?' + q, o).then(ok);
const xhr = (q, sync) => new Promise(done => { const x = new XMLHttpRequest(); x.open('POST', '/youtubei/v1/player?' + q, !sync); const end = () => done(sum(x.responseText) === x.getResponseHeader('x-sum') ? 'ok' : sum(x.responseText) === x.getResponseHeader('x-real') ? 'real names' : 'wrong'); x.onload = sync ? null : end; x.send('{}'); if (sync) end(); });
const cases = {
  whole: () => get('b=player', { method: 'POST', body: '{}' }),
  cuts: () => all(Array.from({ length: ${Buffer.byteLength(player)} }, (_, i) => get('b=player&cut=' + i))),
  bytes: () => get('b=player&bytes=1'),
  gzip: () => all(['player', 'big'].map(b => get('pack=gzip&b=' + b))),
  br: () => all(['player', 'big'].map(b => get('pack=br&b=' + b))),
  big: () => get('b=big'),
  ends: () => all(['last', 'whole', 'none', 'quotes', 'empty'].map(b => get('b=' + b))),
  xhr: () => xhr('b=player'),
  sync: async () => xhr('b=player', true),
  worker: () => new Promise(done => { const w = new Worker(URL.createObjectURL(new Blob(['onmessage = async e => { const r = await fetch(e.data); postMessage([await r.text(), r.headers.get("x-sum"), r.headers.get("x-real")]); }']))); w.onmessage = e => done(sum(e.data[0]) === e.data[1] ? 'ok' : sum(e.data[0]) === e.data[2] ? 'real names' : 'wrong'); w.postMessage(location.origin + '/youtubei/v1/player?b=player'); }),
  plainText: () => get('b=player&type=text/plain'),
};`;

const pages = {
  '/watch': () => `${watch}<script>${show}${cases}
(async () => { const out = { page: has(ytInitialPlayerResponse), text: has(JSON.parse(inText)), unquoted: has(unquoted), script: window.fromScript };
  if (!location.search) for (const k in cases) { try { out[k] = await Promise.race([cases[k](), new Promise(r => setTimeout(() => r('no end'), 20000))]); } catch (e) { out[k] = 'error ' + e.message; } }
  await say(location.search.slice(1) || location.hostname.replace(/^www\\./, '').split('.')[0], out); document.title = 'done ' + document.title; })();</script>`,
  // Kept by the cache for an hour, if the browser lets it.
  '/kept': () => `${watch}<script>${show} fetch('/kept.json').then(r => r.json()).then(async j => { await say('kept', { page: has(ytInitialPlayerResponse), data: has(j) }); document.title = 'done kept'; });</script>`,
  '/embed': () => `${watch}<script>${show} (async () => { const r = await (await fetch('/youtubei/v1/player?b=whole')).text(); await say('embed', { page: has(ytInitialPlayerResponse), data: r }); })();</script>`,
  '/frames': () => `<!doctype html><title>frames</title><iframe src="https://www.youtube-nocookie.com/embed"></iframe>${watch}<script>${show}(async () => { await say('frames', { page: has(ytInitialPlayerResponse) }); document.title = 'done frames'; })();</script>`,
  '/worker': () => `<!doctype html><title>worker</title><script>${show} (async () => { const r = await navigator.serviceWorker.register('/sw.js', { scope: '/behind' }); const w = r.installing || r.waiting || r.active; if (w.state !== 'activated') await new Promise(d => w.onstatechange = () => w.state === 'activated' && d()); await r.navigationPreload.enable(); location.href = '/behind?' + location.search.slice(1); })().catch(async e => { await say('behind', { error: String(e) }); document.title = 'done worker'; });</script>`,
  '/behind': () => `${watch}<script>${show} (async () => { const r = await (await fetch('/behind.json')).json(); await say('behind', { page: has(ytInitialPlayerResponse), data: has(r), controlled: !!navigator.serviceWorker.controller }); document.title = 'done behind'; })();</script>`,
};

function answer(req, res, secure) {
  const u = new URL(req.url, `http://${req.headers.host}`), q = u.searchParams, body = [];
  req.on('data', d => body.push(d)).on('end', () => {
    if (u.hostname === '127.0.0.1') {
      if (u.pathname === '/clear') { results = {}; asked = {}; }
      res.writeHead(200, { 'content-type': 'application/json' });
      return res.end(JSON.stringify({ results, asked }));
    }
    const p = u.pathname;
    asked[p] = (asked[p] || 0) + 1;
    if (p === '/result') { results[q.get('k')] = JSON.parse(Buffer.concat(body)); res.writeHead(204); return res.end(); }
    if (p === '/s/player.js') { res.writeHead(200, { 'content-type': 'text/javascript' }); return res.end('window.fromScript = Object.keys({"adSlots":1}).join();'); }
    if (p === '/sw.js') { res.writeHead(200, { 'content-type': 'text/javascript' }); return res.end(`onfetch = e => e.respondWith((async () => (await e.preloadResponse) || fetch(e.request))());`); }
    if (p === '/kept.json' || p === '/behind.json') { res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'max-age=3600' }); return res.end(response); }
    if (p === '/youtubei/v1/player') {
      const text = bodies[q.get('b')], data = Buffer.from(text), type = q.get('type') || 'application/json; charset=UTF-8';
      const head = { 'content-type': type, 'cache-control': 'no-store', 'x-real': sumOf(text), 'x-sum': sumOf(type.startsWith('application/json') ? renamed(text) : text) };
      if (q.get('pack')) { res.writeHead(200, { ...head, 'content-encoding': q.get('pack') }); return res.end(q.get('pack') === 'br' ? zlib.brotliCompressSync(data) : zlib.gzipSync(data)); }
      res.writeHead(200, { ...head, 'content-length': data.length });
      if (q.has('cut')) { res.write(data.subarray(0, +q.get('cut'))); return setTimeout(() => res.end(data.subarray(+q.get('cut'))), 15); }
      if (q.has('bytes')) { let i = 0; const go = () => i < data.length ? (res.write(data.subarray(i, ++i)), setTimeout(go, 1)) : res.end(); return go(); }
      return res.end(data);
    }
    const page = pages[p];
    res.writeHead(page ? 200 : 404, { 'content-type': 'text/html; charset=utf-8', ...(p === '/kept' ? { 'cache-control': 'max-age=3600' } : {}) });
    res.end(page ? page() : '');
  });
}

const inner = http.createServer((req, res) => answer(req, res, true));
const proxy = http.createServer((req, res) => answer(req, res, false));
const context = tls.createSecureContext({ cert: fs.readFileSync(process.argv[2]), key: fs.readFileSync(process.argv[3]) });
proxy.on('connect', (req, socket) => {
  socket.on('error', () => {});
  if (!/^(www\.youtube(-nocookie)?\.com|youtube\.com|notyoutube\.com|other\.test):443$/.test(req.url)) return socket.end('HTTP/1.1 502 No\r\n\r\n');
  socket.write('HTTP/1.1 200 OK\r\n\r\n');
  const t = new tls.TLSSocket(socket, { isServer: true, secureContext: context });
  t.on('error', () => {});
  inner.emit('connection', t);
});
proxy.listen(0, '127.0.0.1', function heard() {
  if (this.address().port > 10080) console.log(this.address().port); else this.close(() => this.listen(0, '127.0.0.1', heard));
});
process.stdin.on('end', () => process.exit()).resume();
