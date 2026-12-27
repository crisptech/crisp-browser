'use strict';
// Local pages for fullscreen-shell.ps1, session-shell.ps1 and clear-shell.ps1. Prints two ports; the same pages
// on both, so 127.0.0.1 and localhost are two sites. Ends when stdin closes.
// /log gives the paths of the pages asked for, /clear forgets them.
const http = require('http');
const fs = require('fs');

let log = [];
let version = 0;
const doc = (title, body) => `<!doctype html><meta charset=utf-8><title>${title}</title><style>html,body{margin:0;height:100%}body{font:20px sans-serif}</style><body>${body}`;

// Full screen on a click anywhere; every state change goes into the title, for a frame through its parent.
const full = (what, then = '') => doc('loading', `<div id=box style="width:100%;height:100%;background:#205080;color:#fff">${what}</div><script>
const say = t => { if (parent === self) document.title = t; else parent.postMessage(t, '*'); };
let escapes = 0, target = document.querySelector('video') || box;
addEventListener('keydown', e => { if (e.key === 'Escape') { escapes++; say('page saw escape'); } e.preventDefault(); e.stopImmediatePropagation(); }, true);
document.addEventListener('fullscreenchange', () => {
  if (!document.fullscreenElement) return say('out ' + escapes);
  // The size settles after the event.
  setTimeout(() => { if (document.fullscreenElement) say('in ' + Math.round(innerWidth * devicePixelRatio) + 'x' + Math.round(innerHeight * devicePixelRatio)); }, 700);
  ${then}
});
const ask = () => target.requestFullscreen().catch(e => say('refused'));
addEventListener('click', ask);
addEventListener('message', e => document.title = e.data);
onload = () => requestAnimationFrame(() => setTimeout(() => say('ready'), 100));
</script>`);

const store = `<script>(async () => {
  const S = 'crispsecret';
  document.cookie = 'mine=' + S + '; max-age=864000';
  localStorage.setItem('mine', S); sessionStorage.setItem('mine', S);
  await new Promise((ok, no) => { const r = indexedDB.open('mine', 1); r.onupgradeneeded = () => r.result.createObjectStore('s'); r.onerror = no;
    r.onsuccess = () => { const t = r.result.transaction('s', 'readwrite'); t.objectStore('s').put(S, 'k'); t.oncomplete = ok; t.onerror = no; }; });
  await (await caches.open('mine')).put('/' + S, new Response(S));
  // Its own corner of the site: pages under a service worker do not use their stored copies.
  const w = (await navigator.serviceWorker.register('/worker.js', { scope: '/corner/' })).installing;
  if (w && w.state !== 'activated') await new Promise(ok => w.addEventListener('statechange', () => w.state === 'activated' && ok()));
  await (await fetch('/cached')).text();
  document.title = 'stored';
})().catch(e => document.title = 'error ' + e)</script>`;

const look = `<script>(async () => {
  const got = [];
  if (document.cookie.includes('mine=')) got.push('cookie');
  if ((await (await fetch('/cookies')).text()).includes('hidden=')) got.push('server cookie');
  if (localStorage.getItem('mine')) got.push('local storage');
  if (sessionStorage.getItem('mine')) got.push('session storage');
  if ((await indexedDB.databases()).some(d => d.name === 'mine')) got.push('database');
  if (await caches.has('mine')) got.push('cache storage');
  if ((await navigator.serviceWorker.getRegistrations()).length) got.push('service worker');
  // A stored copy leaves the number of requests as it was.
  const asked = async () => +(await (await fetch('/version')).text()), n = await asked();
  await (await fetch('/cached')).text(); if (await asked() === n) got.push('stored copy');
  document.title = 'has: ' + (got.join(', ') || 'nothing');
})().catch(e => document.title = 'error ' + e)</script>`;

// Writes all the time, and once more on its way out.
const writer = `<script>
const all = () => { const v = 'crispsecret' + Date.now(); document.cookie = 'mine=' + v + '; max-age=864000'; localStorage.setItem('mine', v);
  const r = indexedDB.open('mine', 1); r.onupgradeneeded = () => r.result.createObjectStore('s'); r.onsuccess = () => { r.result.transaction('s', 'readwrite').objectStore('s').put(v, 'k'); r.result.close(); };
  caches.open('mine').then(c => c.put('/x', new Response(v))); };
setInterval(all, 20); addEventListener('pagehide', all); addEventListener('unload', all); document.title = 'writing';
</script>`;

const pages = {
  '/full': () => full('click'),
  '/alert': () => full('click', "setTimeout(() => alert('hello'), 1500);"),
  '/popup': () => full('click', "target.onclick = () => window.open('/p/9');"),
  '/leave': () => full('click', "setTimeout(() => location = '/p/8', 1500);"),
  '/video': () => full('<video src=/media/colors.mp4 muted loop autoplay style="width:320px"></video>'),
  '/moving': () => doc('loading', `<div id=box style="height:100%;background:#8cf"></div><script>let n = 0, last = 0; const step = () => { n++; box.textContent = n; requestAnimationFrame(step); }; step();
    setInterval(() => { document.title = 'frames ' + (n - last) + ' ' + document.visibilityState; last = n; }, 500); box.onclick = () => open('/p/6');</script>`),
  '/auto': () => full('no click') + '<script>setTimeout(() => ask(), 1500)</script>',
  '/fullform': () => doc('ready', `<form action=/p/7 method=post style="position:absolute;left:0;top:0"><input name=user autocomplete=username style="display:block;height:40px;width:300px"><input type=password name=password style="display:block;height:40px;width:300px"><button style="height:40px;width:300px">Sign in</button></form>`),
  '/store': () => doc('storing', store),
  '/look': () => doc('looking', look),
  '/writer': () => doc('starting', writer),
};

function answer(req, res) {
  const path = req.url.split('?')[0];
  const send = (type, body, more = {}) => { res.writeHead(200, { 'content-type': type, 'cache-control': 'no-store', ...more }); res.end(body); };
  if (path === '/log') return send('text/plain', log.join('\n'));
  if (path === '/clear') { log = []; return send('text/plain', 'ok'); }
  if (path === '/version') return send('text/plain', String(version));
  if (path === '/cookies') return send('text/plain', req.headers.cookie || '');
  // Only the first answer has the word that is looked for on the disk: looking for a copy stores one again.
  if (path === '/cached') return send('text/plain', ++version === 1 ? 'crispsecret copy' : 'another copy', { 'cache-control': 'max-age=86400' });
  if (path === '/worker.js') return send('text/javascript', '/* crispsecret */ addEventListener("fetch", () => {})');
  if (path === '/media/colors.mp4') {
    const data = fs.readFileSync(`${__dirname}/media/colors.mp4`);
    const m = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '');
    if (!m) return send('video/mp4', data, { 'accept-ranges': 'bytes' });
    const from = +m[1], to = m[2] ? Math.min(+m[2], data.length - 1) : data.length - 1;
    res.writeHead(206, { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-range': `bytes ${from}-${to}/${data.length}` });
    return res.end(data.subarray(from, to + 1));
  }
  const html = body => send('text/html', body, path === '/store' ? { 'set-cookie': 'hidden=crispsecret; HttpOnly; Max-Age=864000' } : {});
  log.push(req.url);
  const p = /^\/p\/(\d+)$/.exec(path);
  if (p) return html(doc(`Page ${p[1]}`, `<h1>Page ${p[1]}</h1>`));
  const f = /^\/frame-(\w+)$/.exec(path);
  if (f) return html(doc('frame', `<iframe src="http://localhost:${ports[1]}/${f[1]}" allow="fullscreen" allowfullscreen style="border:0;width:600px;height:300px"></iframe><script>addEventListener('message', e => document.title = e.data)</script>`));
  const page = pages[path];
  if (page) return html(page());
  res.writeHead(404); res.end();
}

const ports = [];
function listen() {
  const s = http.createServer(answer).listen(0, '127.0.0.1', () => {
    const port = s.address().port;
    // WebKit refuses some low ports, and this PC hands them out.
    if (port <= 10080) { s.close(); return listen(); }
    ports.push(port);
    if (ports.length < 2) listen(); else console.log(ports.join(' '));
  });
}
listen();
process.stdin.resume();
process.stdin.on('end', () => process.exit(0));
