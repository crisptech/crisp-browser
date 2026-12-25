'use strict';
// Made-up sites for sites-shell.ps1. It is the browser's proxy, so no name is looked up and nothing leaves
// this PC: every *.test host answers here, over HTTP and, with the certificate given, over HTTPS.
// Usage: node sites-server.js cert.pem key.pem   Prints its port; ends when stdin closes.
// http://127.0.0.1:<port>/log gives the requests seen as JSON, /clear forgets them.
const http = require('http');
const tls = require('tls');
const fs = require('fs');

let log = [];
const E = 'http://evil.test';
const doc = (title, body) => `<!doctype html><meta charset=utf-8><title>loading</title><body style="margin:0;font:20px sans-serif">${body}<script>addEventListener('load',()=>requestAnimationFrame(()=>setTimeout(()=>document.title='${title}',100)))</script>`;
const at = (i, html) => `<div style="position:absolute;left:0;top:${i * 50}px;width:300px;height:40px">${html}</div>`;
const link = (url, more = '') => `<a style="display:block;height:40px" href="${url}" ${more}>${url}</a>`;
const button = (js) => `<button style="width:300px;height:40px" onclick="${js}">go</button>`;

const pages = {
  '/page': h => doc(`page ${h}`, '<p>text'),
  // One way to a dangerous site on every line.
  '/ways': h => doc(`ways ${h}`, [
    link(`${E}/link`),
    link('/to/redirect'),
    button(`location='${E}/script'`),
    `<form method=post action="${E}/post"><button style="width:300px;height:40px">post</button></form>`,
    link(`${E}/blank`, 'target=_blank'),
    button(`window.open('${E}/open')`),
    button(`const w=window.open('about:blank');setTimeout(()=>w.location='${E}/later',300)`),
    link(`${E}/file/bad.bin`, 'download'),
  ].map((x, i) => at(i, x)).join('')),
  '/frame': h => doc(`frame ${h}`, `<p>a frame</p><iframe src="${E}/frame"></iframe><iframe src="http://fine.test/page"></iframe>`),
  '/login': h => doc(`login ${h}`, '<form method=post action=/in><input name=user id=u><br><input name=password type=password id=p><br><button>Sign in</button></form><script>u.focus()</script>'),
  '/in': h => doc(`in ${h}`, '<p>Signed in.'),
  '/guess': h => doc(`guess ${h}`, `<style>body{margin:0;height:300px}</style><input type=password id=p><script>
let way = 0;
addEventListener('mousedown', () => {
  const before = innerHeight, n = way++;
  p.focus(); p.value = '';
  if (n == 0) { p.value = 'bankpass1'; p.dispatchEvent(new InputEvent('input', { bubbles: true })); }
  if (n == 1) document.execCommand('insertText', false, 'bankpass1');
  if (n == 2) { p.dispatchEvent(new KeyboardEvent('keydown', { key: '1', bubbles: true })); document.execCommand('insertText', false, 'bankpass1'); }
  setTimeout(() => document.title = 'way ' + n + ' ' + p.value + (innerHeight < before ? ' seen' : ' nothing'), 1500);
});
</script>`),
};

function answer(req, res) {
  const url = new URL(req.url, `http://${req.headers.host}`);
  req.resume();
  req.on('end', () => {
    if (url.hostname === '127.0.0.1') {
      if (url.pathname === '/clear') log = [];
      return res.end(JSON.stringify(log));
    }
    log.push({ host: url.hostname, path: url.pathname, method: req.method });
    if (url.pathname === '/to/redirect') { res.writeHead(302, { Location: `${E}/redirected` }); return res.end(); }
    if (url.pathname.startsWith('/file/')) { res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Disposition': 'attachment' }); return res.end('file'); }
    if (url.pathname === '/favicon.ico') { res.writeHead(404); return res.end(); }
    res.writeHead(200, { 'Content-Type': 'text/html', 'Cache-Control': 'no-store' });
    res.end((pages[url.pathname] || (h => doc(`got ${h}${url.pathname}`, '<p>text')))(url.hostname));
  });
}
const inner = http.createServer(answer);
const proxy = http.createServer(answer);
const context = tls.createSecureContext({ cert: fs.readFileSync(process.argv[2]), key: fs.readFileSync(process.argv[3]) });
proxy.on('connect', (req, socket) => {
  socket.on('error', () => {});
  if (!/\.test:443$/.test(req.url)) return socket.end('HTTP/1.1 502 No\r\n\r\n');
  socket.write('HTTP/1.1 200 OK\r\n\r\n');
  const t = new tls.TLSSocket(socket, { isServer: true, secureContext: context });
  t.on('error', () => {});
  inner.emit('connection', t);
});
// WebKit refuses some low ports, which this PC can hand out.
(function listen() { proxy.listen(0, '127.0.0.1', () => { const p = proxy.address().port; if (p <= 10080) return proxy.close(listen); console.log(p); }); })();
process.stdin.on('end', () => process.exit(0)).resume();
