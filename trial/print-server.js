'use strict';
// Local server for print-shell.ps1 and save-shell.ps1: pages to print and to save, and a log of what was
// asked for. Usage: node print-server.js   Prints its port; ends when stdin closes.
const http = require('http');
const zlib = require('zlib');

// A PNG of one colour, so that a missing or wrong picture shows.
function png(w, h, rgb) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0); body.copy(out, 4); out.writeUInt32BE(zlib.crc32(body) >>> 0, body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), ...Array(w).fill(Buffer.from(rgb))]);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(Buffer.concat(Array(h).fill(row)))), chunk('IEND', Buffer.alloc(0))]);
}

const lines = n => Array.from({ length: n }, (_, i) => `<p>Line ${i + 1} of the printed text, long enough to look like a sentence in an article.</p>`).join('\n');
const html = (title, body, head = '') => ({ type: 'text/html; charset=utf-8', body: `<!doctype html><html><head><title>${title}</title>${head}</head><body>${body}</body></html>` });

const pages = {
  '/doc': html('Print test', `<h1>Heading</h1><p class=screen>Only on the screen</p><p class=paper>Only on paper</p>
<p>A <a id=l href="https://example.com/linked?a=1&b=2">link to example.com</a>, caf\u00e9 and \u65e5\u672c.</p>
<canvas id=c width=100 height=100></canvas><img src="/red.png" width=100 height=100>
<p>\u{1F600} <b>bold</b> <i>slanted</i> <span style="text-shadow: 2px 2px #0a0">shadow</span> <span style="opacity: .5">half</span> <span style="font-size: 60px">HOATm</span></p>
${lines(150)}<p>The last line</p>
<script>const c = document.getElementById('c').getContext('2d'); c.fillStyle = '#0000ff'; c.fillRect(0, 0, 100, 100);
let n = 0; addEventListener('afterprint', () => document.title = 'Printed ' + ++n);</script>`,
  `<style>body { font: 16px sans-serif; margin: 0 } .paper { display: none } canvas, img { vertical-align: top }
@media print { .screen { display: none } .paper { display: block } }
@media (prefers-color-scheme: dark) { body { background: #000; color: #fff } }</style>`),
  // Prints itself and closes the matter: the title tells whether the call waited.
  '/self': html('Self', `<p>Printed by the page itself</p><script>onload = () => setTimeout(() => { const t = performance.now(); print(); document.title = performance.now() - t > 300 ? 'waited' : 'did not wait'; }, 300);</script>`),
  '/edge': html('Edge', '<div style="height:100vh;background:#00ff00;print-color-adjust:exact"></div>', '<style>@page { margin: 0 } body { margin: 0 }</style>'),
  // A web app with its own Ctrl+S; Ctrl+P is left to the browser.
  '/app': html('App', '<input id=i autofocus>', `<script>addEventListener('keydown', e => { if (e.ctrlKey && e.code === 'KeyS') { e.preventDefault(); document.title = 'App saved'; } else document.title = 'App got ' + e.code + ', Ctrl ' + e.ctrlKey; });</script>`),

  '/save': html('Saved: a page/with parts', `
<img src="/red.png" width=60 height=60><picture><source srcset="/green.png" type="image/png"><img src="/red.png?old" width=60 height=60></picture>
<img srcset="/blue.png 1x, /blue.png 2x" src="/red.png?low" width=60 height=60><img src="/pic.svg" width=60 height=60><img loading=lazy src="/late.png" width=60 height=60>
<div id=bg></div><div id=byrule>styled by a rule</div><div id=adopted>styled by an adopted sheet</div>
<p style="font-family: Test, monospace">Text in a web font 0123</p>
<x-card>put inside by the page</x-card><x-menu>hidden until its script has run</x-menu><p>caf\u00e9 \u65e5\u672c \u20ac</p><noscript>NO SCRIPT</noscript>
<iframe src="/frame" width=200 height=60 frameborder=0></iframe><iframe srcdoc="<body style='margin:0;background:#a0f'>" width=60 height=60 frameborder=0></iframe>
<p><a href="/next">a link</a></p>
<script>
document.querySelector('#made').sheet.insertRule('#byrule { background: #fc0; width: 200px }');
const sheet = new CSSStyleSheet(); sheet.replaceSync('#adopted { background: #0cf; width: 200px }'); document.adoptedStyleSheets = [sheet];
document.querySelector('x-card').attachShadow({ mode: 'open' }).innerHTML = '<style>div { background: #c0f; width: 200px; color: #fff }</style><div>in a shadow root</div><slot></slot>';
const inside = new CSSStyleSheet(); inside.replaceSync('div { border-left: 9px solid #0a0 }'); document.querySelector('x-card').shadowRoot.adoptedStyleSheets = [inside];
customElements.define('x-menu', class extends HTMLElement {});
document.body.append(Object.assign(document.createElement('p'), { textContent: 'written by a script' }));
</script>`, `<meta http-equiv="Content-Security-Policy" content="style-src 'self' 'unsafe-inline'"><link rel=stylesheet href="/style.css"><style id=made></style>
<style>body { font: 16px sans-serif; margin: 8px } img { background: #ddd } x-menu { display: block } x-menu:not(:defined) { display: none }</style>`),
  '/style.css': { type: 'text/css', body: '@font-face { font-family: Test; src: url(/font.ttf) } #bg { width: 60px; height: 60px; background: url(blue.png) } @import url(never.css);' },
  '/frame': html('Frame', '<body style="margin:0;background:#0a0;color:#fff">a frame<script>document.body.append(" with script")</script>'),
  '/next': html('Next', 'The link was followed'),
  '/pic.svg': { type: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#f80"/></svg>' },
  '/plain.txt': { type: 'text/plain; charset=utf-8', body: 'just caf\u00e9 text\r\nin two lines' },
  '/red.png': { type: 'image/png', body: png(20, 20, [255, 0, 0]) },
  '/green.png': { type: 'image/png', body: png(20, 20, [0, 200, 0]) },
  '/blue.png': { type: 'image/png', body: png(20, 20, [0, 0, 255]) },
  '/late.png': { type: 'image/png', body: png(20, 20, [200, 0, 200]) },
  '/font.ttf': { type: 'font/ttf', body: require('fs').readFileSync(`${process.env.SystemRoot || 'C:\\Windows'}\\Fonts\\comic.ttf`) },
  // A saved page that a site sends: a download, never shown.
  '/sent.mhtml': { type: 'multipart/related; boundary="x"; type="text/html"', body: 'MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary="x"; type="text/html"\r\n\r\n--x\r\nContent-Type: text/html\r\nContent-Location: https://bank.example/\r\n\r\n<title>Shown</title>\r\n--x--\r\n' },
};

let log = [];
const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname === '/log') { res.end(JSON.stringify(log)); log = []; return; }
  if (url.pathname !== '/favicon.ico') log.push(req.method + ' ' + req.url);
  const page = pages[url.pathname];
  if (!page) { res.writeHead(404, { 'Access-Control-Allow-Origin': '*' }); return res.end('no'); }
  res.writeHead(200, { 'Content-Type': page.type, 'Cache-Control': 'no-store', 'Set-Cookie': 'live=1' });
  res.end(page.body);
});
server.listen(0, '127.0.0.1', () => console.log(server.address().port));
process.stdin.on('end', () => process.exit()).resume();
