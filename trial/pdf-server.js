// The pages and PDFs of pdf-shell.ps1, on this PC only. Prints its port. /log: what was asked for since the last time.
'use strict';
const http = require('http');
const { simple, many, protectedFile, harm, pages } = require('./pdf-files.js');

let site, files;
const html = (title, body) => ({ type: 'text/html; charset=utf-8', body: `<!doctype html><title>${title}</title>${body}` });
const view = 'width:420px;height:260px;border:0;position:absolute;left:';
const make = () => {
  const plain = pages(simple(site));
  files = {
    '/start': html('Start', 'start'),
    '/landed.html': html('Landed', '<a href="/attached" style="position:absolute;left:0;top:0;width:200px;height:200px">The link was followed</a>'),
    '/long': html('Long', [...Array(100).keys()].map((i) => `<div style="height:1300px;background:hsl(${i * 37},50%,80%)">${'some words '.repeat(300)}</div>`).join('')),
    '/simple.pdf': { body: plain }, '/Report%202026.pdf': { body: plain },
    '/asked': { body: plain, more: { 'Content-Disposition': 'inline; filename="From the header.pdf"' } },
    '/attached': { body: plain, more: { 'Content-Disposition': 'attachment; filename="attached.pdf"' } },
    // The strict rules some sites send with every file.
    '/strict.pdf': { body: plain, more: { 'Content-Security-Policy': "default-src 'none'; frame-ancestors 'none'; sandbox", 'X-Frame-Options': 'DENY' } },
    '/some.pdf': { body: many(30) }, '/many.pdf': { body: many(100) }, '/most.pdf': { body: many(500) }, '/password.pdf': { body: protectedFile('open sesame') },
    '/embed': html('Embed', `<body style="margin:0;background:#ff0"><iframe src="/simple.pdf" style="${view}0;top:0"></iframe><embed src="/simple.pdf" type="application/pdf" style="${view}430px;top:0"><object data="/simple.pdf" type="application/pdf" style="${view}0;top:270px"></object>
      <iframe id="f" sandbox src="/simple.pdf" style="${view}430px;top:270px"></iframe>`),
    // A page that prints the PDF it shows, and then goes on.
    '/prints': html('Prints', `<iframe id="f" src="/simple.pdf" style="width:600px;height:400px" onload="setTimeout(() => { f.contentWindow.print(); document.title = 'went on'; }, 1500)"></iframe>`),
    // A page that tries to get at the viewer inside the PDF it shows.
    '/pokes': html('Pokes', `<iframe id="f" src="/simple.pdf" style="width:600px;height:400px" onload="setTimeout(poke, 1000)"></iframe><script>
      async function poke() { const said = []; const v = f.contentWindow[0];
        try { said.push('read ' + v.document.title); } catch (e) { said.push('no reading'); }
        try { v.postMessage({ message: 'open-pdf', data: new ArrayBuffer(9), name: 'x' }, '*'); said.push('posted'); } catch (e) { said.push('no posting'); }
        for (const a of ['webkit-pdfjs-viewer://pdf/viewer.js', 'webkit-pdfjs-viewer://pdf/fonts/arial.ttf']) { try { await fetch(a); said.push('fetched'); } catch (e) { said.push('no fetching'); } }
        const w = document.createElement('iframe'); w.src = 'webkit-pdfjs-viewer://pdf/viewer.html'; document.body.append(w); await new Promise(r => setTimeout(r, 800));
        try { said.push('own frame: ' + (w.contentDocument ? w.contentDocument.URL : 'other')); } catch (e) { said.push('own frame: error'); }
        document.title = 'poked: ' + said.join(', '); }</script>`),
  };
  for (const [name, body] of Object.entries(harm(site))) files[`/harm-${name}.pdf`] = { body: body() };
};

let log = [];
const server = http.createServer((req, res) => {
  const { pathname } = new URL(req.url, 'http://x');
  if (pathname === '/log') { res.setHeader('Content-Type', 'text/plain'); res.end(JSON.stringify(log)); log = []; return; }
  if (pathname !== '/favicon.ico') log.push(`${req.method} ${req.url}`);
  const f = files[pathname];
  if (!f) { res.writeHead(404); return res.end('no'); }
  res.writeHead(200, { 'Content-Type': f.type || 'application/pdf', 'Cache-Control': 'no-store', ...f.more });
  res.end(f.body);
});
// WebKit refuses some low ports, and Windows may give one of those.
const listen = () => server.listen(0, '127.0.0.1', () => {
  const { port } = server.address();
  if (port <= 10080) return server.close(listen);
  site = `http://127.0.0.1:${port}`; make(); console.log(port);
});
listen();
process.stdin.on('end', () => process.exit()).resume();
