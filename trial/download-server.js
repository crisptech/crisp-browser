'use strict';
// Local server for downloads-shell.ps1: files with friendly, hostile, endless and broken answers.
// Usage: node download-server.js [cert.pem key.pem]   Prints "<http port> <https port or 0>"; ends
// when stdin closes.
const http = require('http');
const https = require('https');
const fs = require('fs');

// 40 MB whose bytes differ everywhere, so a lost or repeated block changes the hash.
const big = Buffer.alloc(40e6);
for (let i = 0, x = 1; i < big.length; i += 4) { x = (Math.imul(x, 1664525) + 1013904223) >>> 0; big.writeUInt32LE(x, i); }

const button = (top, html) => `<div style="position:absolute;left:0;top:${top}px;width:300px;height:40px">${html}</div>`;
const link = (top, href, text, more = '') => button(top, `<a style="display:block;height:40px;background:#cde" href="${href}" ${more}>${text}</a>`);
const page = `<!doctype html><title>Downloads</title><body style="margin:0;font:20px sans-serif">
${link(0, '/file/report.bin', 'attachment')}
${link(50, '/hostile', 'hostile name')}
${link(100, '#', 'blob', 'id=b download="from-script.txt"')}
${link(150, 'data:text/plain,hello%20data', 'data', 'download="from-data.txt"')}
${link(200, '/file/blank.bin', 'new tab', 'target=_blank')}
${link(250, '/slow', 'slow')}
${link(300, '/cut', 'cut off')}
${link(350, '/big', 'big')}
${link(400, '/plain.html', 'a page, saved', 'download="page.html"')}
${link(450, '/unknown', 'a type WebKit cannot show')}
${link(500, process.argv[2] ? 'https://127.0.0.1:HTTPS/file/secret.bin' : '#', 'bad certificate')}
${link(550, '/file/stay.bin', 'two at once', 'onclick="setTimeout(() => { const a = document.createElement(\'a\'); a.href = \'/file/second.bin\'; a.click(); }, 300)"')}
<script>document.getElementById('b').href = URL.createObjectURL(new Blob(['made by a script']));</script>`;

let httpsPort = 0;
const handler = (req, res) => {
  const path = new URL(req.url, 'http://x').pathname;
  const attach = (name, more = {}) => ({ 'Content-Type': 'application/octet-stream', 'Content-Disposition': `attachment; filename="${name}"`, ...more });
  if (path === '/') { res.writeHead(200, { 'Content-Type': 'text/html' }); return res.end(page.replace('HTTPS', httpsPort)); }
  // Starts a download by itself, twice, without a click.
  if (path === '/pushy') {
    res.writeHead(200, { 'Content-Type': 'text/html' });
    return res.end(`<!doctype html><title>Pushy</title><script>setTimeout(() => location = '/file/pushed.bin', 300); setInterval(() => { document.title = 'Pushy again'; location = '/file/pushed.bin?' + Math.random(); }, 2500);</script>`);
  }
  if (path.startsWith('/file/')) { res.writeHead(200, attach(path.slice(6), { 'Content-Length': 11 })); return res.end('hello files'); }
  if (path === '/hostile') { res.writeHead(200, attach('..\\\\..\\\\..\\\\evil.lnk')); return res.end('not a link'); }
  // Answers a browser shows, or ignores: never a download.
  if (path.startsWith('/show/')) {
    const kinds = {
      json: ['application/json', '{"a":1}'], text: ['text/plain', 'text'], svg: ['image/svg+xml', '<svg xmlns="http://www.w3.org/2000/svg"/>'],
      xml: ['application/xml', '<a/>'], png: ['image/png', Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')],
      mp4: ['video/mp4', fs.readFileSync(require('path').join(__dirname, 'media', 'colors.mp4'))], script: ['text/javascript', 'x'], error: ['text/html', 'gone'],
      notype: [null, '<!doctype html><title>no type</title>'], nothing: [null, ''], 'typeless.zip': [null, 'PK'],
    };
    const [type, body] = kinds[path.slice(6)];
    res.writeHead({ nothing: 204, error: 404 }[path.slice(6)] || 200, type ? { 'Content-Type': type } : {});
    return res.end(body);
  }
  if (path === '/plain.html') { res.writeHead(200, { 'Content-Type': 'text/html' }); return res.end('<p>hi'); }
  if (path === '/unknown') { res.writeHead(200, { 'Content-Type': 'application/zip' }); return res.end('PK'); }
  if (path === '/big') { res.writeHead(200, attach('big.bin', { 'Content-Length': big.length })); return res.end(big); }
  if (path === '/cut') { res.writeHead(200, attach('cut.bin', { 'Content-Length': 1e6 })); res.write(Buffer.alloc(1e5)); return setTimeout(() => res.destroy(), 1000); }
  if (path === '/slow') {
    res.writeHead(200, attach('slow.bin', { 'Content-Length': 100e6 }));
    const t = setInterval(() => res.write(Buffer.alloc(1e6)), 100);
    return res.on('close', () => clearInterval(t));
  }
  res.writeHead(404); res.end('not found');
};
const listen = (server, done) => {
  // Browsers refuse some ports up to 10080, and Windows may hand those out.
  const go = () => server.listen(0, '127.0.0.1', () => (server.address().port > 10080 ? done(server.address().port) : server.close(go)));
  go();
};
listen(http.createServer(handler), (port) => {
  if (!process.argv[2]) return console.log(`${port} 0`);
  const tls = { cert: fs.readFileSync(process.argv[2]), key: fs.readFileSync(process.argv[3]) };
  listen(https.createServer(tls, handler), (p) => { httpsPort = p; console.log(`${port} ${p}`); });
});
process.stdin.on('end', () => process.exit(0));
process.stdin.on('error', () => process.exit(0));
process.stdin.resume();
