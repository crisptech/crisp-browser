'use strict';
// Local server for upload-shell.ps1: a page that reads and sends the files picked for it in every way
// a site can, and a record of what arrived. GET /got returns that record as JSON.
// Usage: node upload-server.js   Prints the port; ends when stdin closes.
const http = require('http');
const crypto = require('crypto');

const sha = (b) => crypto.createHash('sha256').update(b).digest('hex').slice(0, 16);
let got = {};

const row = (top, html) => `<div style="position:absolute;left:0;top:${top}px">${html}</div>`;
const size = 'style="width:300px;height:40px;display:block;background:#cde"';
const page = `<!doctype html><meta charset="utf-8"><title>Uploads</title><body style="margin:0;font:20px sans-serif">
${row(0, `<input type="file" id="many" multiple ${size}>`)}
${row(50, `<input type="file" id="kinds" accept=".txt,image/png" ${size}>`)}
${row(100, `<form method="post" enctype="multipart/form-data" action="/form"><input type="hidden" name="word" value="before"><input type="file" name="file" id="inform" ${size}></form>`)}
${row(150, `<input type="file" id="folder" webkitdirectory ${size}>`)}
${row(200, `<button id="ask" ${size}>prompt</button>`)}
${row(250, `<input type="file" id="late" ${size}>`)}
<script>
const $ = (id) => document.getElementById(id);
const tell = (what, value) => fetch('/note?' + what, { method: 'POST', body: JSON.stringify(value === undefined ? null : value) });
const text = (e) => e.name + ': ' + e.message;
const attempt = async (f) => { try { return await f(); } catch (e) { return 'error ' + text(e); } };
$('many').onchange = async (e) => {
  const files = [...e.target.files];
  await tell('files', files.map((f) => ({ name: f.name, size: f.size, type: f.type, modified: f.lastModified, path: f.webkitRelativePath })));
  await tell('value', e.target.value);
  for (const f of files) {
    // Read by the page itself, whole and in two overlapping halves at the same time.
    await attempt(async () => fetch('/raw?read:' + f.name, { method: 'POST', body: await f.arrayBuffer() }));
    await attempt(async () => {
      const [a, b] = await Promise.all([f.slice(0, f.size / 2 | 0).arrayBuffer(), f.slice(f.size / 2 | 0).arrayBuffer()]);
      return fetch('/raw?halves:' + f.name, { method: 'POST', body: new Blob([a, b]) });
    });
    // Sent without reading it: the network process takes it from the file.
    await attempt(() => fetch('/raw?sent:' + f.name, { method: 'POST', body: f }));
    if (f.size > 1000) {
      await attempt(() => fetch('/raw?part:' + f.name, { method: 'POST', body: f.slice(500, 900) }));
      await attempt(() => fetch('/raw?tail:' + f.name, { method: 'POST', body: f.slice(-100) }));
    }
  }
  const form = new FormData();
  form.append('word', 'kept');
  for (const f of files) form.append('files', f);
  await attempt(() => fetch('/raw?formdata', { method: 'POST', body: form }));
  // Kept by the page and read back.
  await tell('database', await attempt(() => new Promise((ok, no) => {
    const open = indexedDB.open('files', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('s');
    open.onerror = () => no(open.error);
    open.onsuccess = () => {
      const t = open.result.transaction('s', 'readwrite');
      t.objectStore('s').put(files[0], 'k');
      t.onerror = t.onabort = () => no(t.error || new Error('aborted'));
      t.oncomplete = () => { const r = open.result.transaction('s').objectStore('s').get('k'); r.onerror = () => no(r.error); r.onsuccess = async () => ok([r.result.name, await attempt(() => r.result.text().then((x) => x.length))]); };
    };
  })));
  await tell('done');
  document.title = 'Sent ' + files.length;
};
$('many').addEventListener('cancel', () => tell('cancelled'));
$('folder').addEventListener('cancel', () => tell('folder', 'cancelled'));
$('folder').onchange = (e) => tell('folder', [...e.target.files].map((f) => f.webkitRelativePath + ' ' + f.size));
$('kinds').onchange = (e) => tell('kinds', [...e.target.files].map((f) => f.name));
$('inform').onchange = (e) => e.target.form.submit();
$('late').onchange = (e) => { window.late = e.target.files[0]; tell('late', window.late.name); document.title = 'Holding'; };
window.sendLate = async () => tell('late-read', await attempt(() => window.late.text()));
addEventListener('hashchange', () => { if (location.hash === '#late') sendLate(); });
$('ask').onclick = () => { const r = prompt('Line one\\nHow many?', 'a "dozen"'); tell('prompt', r); document.title = 'Prompt gave ' + r; };
// No click: the browser must not open anything for this.
if (location.search === '?pushy') setTimeout(() => { $('many').click(); tell('pushed'); }, 300);
</script>`;

const parts = (body, type) => {
  // Enough of multipart for this test: name, file name and bytes of each part.
  const mark = Buffer.from('--' + /boundary=(.+)$/.exec(type)[1]);
  const out = [];
  let at = body.indexOf(mark);
  while (at >= 0) {
    const next = body.indexOf(mark, at + mark.length);
    if (next < 0) break;
    const piece = body.subarray(at + mark.length + 2, next - 2);
    const head = piece.indexOf('\r\n\r\n');
    const info = piece.subarray(0, head).toString();
    const data = piece.subarray(head + 4);
    const file = /filename="([^"]*)"/.exec(info);
    out.push({ name: /name="([^"]*)"/.exec(info)[1], file: file ? file[1] : null, type: (/Content-Type: (.+)/i.exec(info) || [])[1] || null, size: data.length, sha: sha(data) });
    at = next;
  }
  return out;
};

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  const key = decodeURIComponent(url.search.slice(1));
  if (req.method === 'GET') {
    if (url.pathname === '/got') { res.writeHead(200, { 'Content-Type': 'application/json' }); return res.end(JSON.stringify(got)); }
    if (url.pathname === '/reset') { got = {}; return res.end('ok'); }
    if (url.pathname !== '/') { res.writeHead(404); return res.end(); }
    res.writeHead(200, { 'Content-Type': 'text/html' });
    return res.end(page);
  }
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('aborted', () => { got['aborted:' + key] = true; });
  req.on('end', () => {
    const body = Buffer.concat(chunks);
    const type = req.headers['content-type'] || '';
    if (url.pathname === '/note') got[key] = JSON.parse(body.toString() || 'null');
    else if (type.startsWith('multipart/')) got[url.pathname === '/form' ? 'form' : key] = parts(body, type);
    else got[key] = { size: body.length, sha: sha(body), said: Number(req.headers['content-length'] || -1) };
    res.writeHead(200, { 'Content-Type': 'text/html' });
    res.end('<!doctype html><title>Form arrived</title>');
  });
});
const go = () => server.listen(0, '127.0.0.1', () => (server.address().port > 10080 ? console.log(server.address().port) : server.close(go)));
go();
process.stdin.on('end', () => process.exit(0));
process.stdin.on('error', () => process.exit(0));
process.stdin.resume();
