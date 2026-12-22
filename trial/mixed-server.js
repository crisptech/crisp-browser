'use strict';
// Made-up sites for mixed-shell.ps1: what an HTTPS page gets when it asks for parts over plain HTTP.
// It is the browser's proxy, so no name is looked up and nothing leaves this PC:
//   https://secure.test, https://other.test   answered here, with the certificate given
//   http://plain.test                         HTTP only
//   http and https://both.test                the same files on both
// Usage: node mixed-server.js cert.pem key.pem   Prints its port; ends when stdin closes.
// http://127.0.0.1:<port>/log gives the requests seen as JSON, /clear forgets them.
const http = require('http');
const tls = require('tls');
const fs = require('fs');

let log = [];
const gif = Buffer.from('R0lGODlhAQABAIAAAP8AAAAAACwAAAAAAQABAAACAkQBADs=', 'base64');
const media = name => fs.readFileSync(`${__dirname}/media/${name}`);
const H = 'http://plain.test', B = 'http://both.test';
const doc = (title, body) => `<!doctype html><meta charset=utf-8><title>${title}</title><body style="margin:0;font:20px sans-serif">${body}`;
// Every way a page can ask for a part. `x` names it in the log.
const tags = (H, x, films = false) => `
<link rel=stylesheet href="${H}/${x}css.css"><link rel=icon href="${H}/${x}icon.gif"><link rel=preload as=script href="${H}/${x}preload.js"><link rel=prefetch href="${H}/${x}prefetch.js"><link rel=modulepreload href="${H}/${x}modulepreload.js">
<style>@import url(${H}/${x}import.css);@font-face{font-family:q;src:url(${H}/${x}font.woff2)}p{font-family:q;background:url(${H}/${x}background.gif)}</style><p>text</p>
<script src="${H}/${x}script.js"></script><script type=module src="${H}/${x}module.js"></script>
<img src="${H}/${x}img.gif"><img srcset="${H}/${x}srcset.gif 1x"><picture><source srcset="${H}/${x}picture.gif"><img></picture><input type=image src="${H}/${x}input.gif"><svg><image href="${H}/${x}svgimage.gif" /><use href="${H}/${x}svguse.svg#a" /></svg>
${films ? `<video src="${H}/${x}video.mp4" poster="${H}/${x}poster.gif" muted autoplay></video><audio src="${H}/${x}audio.mp4" preload=auto></audio><video muted autoplay crossorigin><source src="${H}/${x}source.mp4"><track default src="${H}/${x}track.vtt"></video>` : ''}
<iframe src="${H}/${x}frame.html"></iframe><object data="${H}/${x}object.html"></object><embed src="${H}/${x}embed.html">
<script>
const H='${H}',x='${x}';
fetch(H+'/'+x+'fetch').catch(()=>0);fetch(H+'/'+x+'nocors',{mode:'no-cors'}).catch(()=>0);
try{const r=new XMLHttpRequest;r.open('GET',H+'/'+x+'xhr');r.send()}catch{}
try{const r=new XMLHttpRequest;r.open('GET',H+'/'+x+'syncxhr',false);r.send()}catch{}
try{new WebSocket(H.replace('http','ws')+'/'+x+'socket')}catch{}
try{new EventSource(H+'/'+x+'events')}catch{}
try{navigator.sendBeacon(H+'/'+x+'beacon','secret')}catch{}
try{new Worker(URL.createObjectURL(new Blob(['fetch("'+H+'/'+x+'workerfetch").catch(()=>0);try{importScripts("'+H+'/'+x+'workerimport.js")}catch{};try{new WebSocket("'+H.replace('http','ws')+'/'+x+'workersocket")}catch{}'])))}catch{}
import(H+'/'+x+'dynamic.js').catch(()=>0);
const a=document.createElement('a');a.href='#';a.ping=H+'/'+x+'ping';document.body.append(a);a.click();
</script>`;
const inWorker = x => `fetch('${H}/${x}fetch',{mode:'no-cors'}).catch(()=>0);fetch('https://other.test/to/${x}redirect',{mode:'no-cors'}).catch(()=>0);try{new WebSocket('ws://plain.test/${x}socket')}catch{};try{importScripts('${H}/${x}import.js')}catch{}`;
const go = '<script>addEventListener("load",()=>setTimeout(()=>document.title="done "+location.pathname.slice(1),1500))</script>';
// Named only when it is drawn, frames included, so that a click after that lands.
const ready = (title, body) => doc('loading', `${body}<script>addEventListener('load',()=>requestAnimationFrame(()=>setTimeout(()=>document.title='${title}',100)))</script>`);
const esc = s => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;');
const form = (method, action, more = '') => `<form method=${method} action="${action}" ${more}><input type=hidden name=pin value=secret><button style="width:300px;height:40px">Send</button></form>`;

const pages = {
  '/clean': () => doc('clean', '<img src=/own.gif>' + go),
  '/direct': () => doc('direct', tags(H, 'a-', true) + go),
  '/plain': () => doc('plain', tags(H, 'p-', true) + go),
  // The same through a redirect from HTTPS.
  '/redirect': () => doc('redirect', tags('https://other.test/to', 'r-', true) + go),
  '/both': () => doc('both', tags(B, 'b-', true) + go),
  // Documents that have no address of their own.
  '/srcdoc': () => doc('srcdoc', `<iframe srcdoc="${esc(tags(H, 's-'))}"></iframe>` + go),
  '/sandbox': () => doc('sandbox', `<iframe sandbox="allow-scripts" src=/direct-x></iframe>` + go),
  '/direct-x': () => doc('x', tags(H, 'x-')),
  '/direct-n': () => doc('n', tags(H, 'n-')),
  '/direct-h': () => doc('h', tags(H, 'h-')),
  '/data': () => doc('data', `<iframe src="data:text/html,${encodeURIComponent(tags(H, 'd-'))}"></iframe>` + go),
  '/blob': () => doc('blob', `<iframe id=f></iframe><script>f.src=URL.createObjectURL(new Blob([${JSON.stringify(tags(H, 'l-')).replace(/<\/script/g, '<\\/script')}],{type:'text/html'}))</script>` + go),
  '/blank': () => doc('blank', `<iframe id=f></iframe><script>const d=f.contentDocument;d.open();d.write(${JSON.stringify(tags(H, 'k-')).replace(/<\/script/g, '<\\/script')});d.close()</script>` + go),
  '/nested': () => doc('nested', `<iframe src="https://other.test/direct-n"></iframe>` + go),
  // A page of a plain site that holds a secure one, which asks for plain parts.
  '/plainparent': () => doc('plainparent', `<iframe src="https://secure.test/direct-h"></iframe>` + go),
  '/frameform': () => doc('frameform', form('post', H + '/post-frame', 'target=n id=q') + '<iframe name=n></iframe><script>q.submit()</script>' + go),
  // Sends data on its way out; the plain address comes in an answer that arrives when it is gone.
  '/leave': () => doc('leave', `<script>
    const S='https://other.test/slow/z-';
    onload=()=>setTimeout(()=>{navigator.sendBeacon(S+'beacon','secret');fetch(S+'keepalive',{method:'POST',body:'secret',keepalive:true,mode:'no-cors'}).catch(()=>0);
      const a=document.createElement('a');a.href='#';a.ping=S+'ping';document.body.append(a);a.click();new Image().src=S+'img.gif';setTimeout(()=>location='/left',150)},100)</script>`),
  '/upgrade': () => doc('upgrade', `<img src="https://other.test/up/u-img.gif"><video src="https://other.test/up/u-video.mp4" muted autoplay></video>
    <script>fetch('https://other.test/up/u-manual',{redirect:'manual'}).then(r=>fetch('/manual-'+r.type),()=>fetch('/manual-failed'))</script>` + go),
  // The same as /leave from a page whose own header takes its origin away.
  '/leave-sandboxed': () => doc('leave', `<script>onload=()=>setTimeout(()=>{fetch('https://other.test/slow/y-keepalive',{method:'POST',body:'secret',keepalive:true,mode:'no-cors'}).catch(()=>0);setTimeout(()=>location='/left',150)},100)</script>`),
  '/left': () => doc('left', '<script>setTimeout(()=>document.title="done left",2500)</script>'),
  // Workers that outlive the page or serve several.
  '/workers': () => doc('workers', `<script>navigator.serviceWorker.register('/service.js').catch(()=>0);try{new SharedWorker('/shared.js')}catch{}</script>` + go),
  '/form-post': () => ready('form post', form('post', H + '/post')),
  '/form-get': () => ready('form get', form('get', H + '/get')),
  '/form-redirect': () => ready('form redirect', form('post', 'https://other.test/to/post-307')),
  '/form-script': () => ready('form script', form('post', H + '/post-script', 'id=q') + '<script>onload=()=>setTimeout(()=>q.submit(),300)</script>'),
  '/form-new': () => ready('form new', form('post', H + '/post-new', 'target=_blank')),
  // Into a window the page opened itself, and from a secure frame in a plain page to the whole tab.
  '/form-popup': () => ready('form popup', form('post', H + '/post-popup', 'target=w onsubmit="window.open(\'\',\'w\')"')),
  '/form-top': () => ready('form top', '<iframe src="https://secure.test/form-inner" style="position:absolute;left:0;top:0;border:0"></iframe>'),
  '/form-inner': () => doc('inner', form('post', H + '/post-top', 'target=_top')),
  '/form-agree': () => ready('form agree', form('post', H + '/to/post-agree307')),
  '/form-sandboxed': () => ready('form sandboxed', '<iframe sandbox="allow-scripts allow-forms allow-popups" src="/form-popup2" style="position:absolute;left:0;top:0;border:0"></iframe>'),
  '/form-popup2': () => doc('inner', form('post', H + '/post-sandboxed', 'target=v onsubmit="window.open(\'\',\'v\')"')),
  '/form-secure': () => ready('form secure', form('post', 'https://other.test/post-secure')),
  // Signs in over HTTPS and is then sent to a plain page: nothing that was typed goes there.
  '/form-after': () => ready('form after', form('post', 'https://other.test/to/post-after')),
  '/form-plain': () => ready('form plain', form('post', H + '/post-plain')),
  '/downloads': () => ready('downloads', ['http://plain.test/file/one.bin', 'https://other.test/to/file/two.bin', 'https://other.test/hop/file/three.bin', '/to/file/four.bin" download="', 'https://other.test/file/five.bin', 'http://plain.test/hop/file/six.bin']
    .map((u, i) => `<div style="position:absolute;left:0;top:${i * 50}px;width:300px;height:40px"><a style="display:block;height:40px" href="${u}">${i}</a></div>`).join('')),
};

function answer(req, res, secure) {
  const url = new URL(req.url, `${secure ? 'https' : 'http'}://${req.headers.host}`);
  let body = '';
  req.on('data', d => { body += d; });
  req.on('end', () => {
    if (url.hostname === '127.0.0.1') {
      if (url.pathname === '/clear') log = [];
      return res.end(JSON.stringify(log));
    }
    log.push({ secure, host: url.hostname, path: url.pathname, method: req.method, secret: (body + url.search).includes('secret') });
    const p = url.pathname, cors = { 'Access-Control-Allow-Origin': '*' };
    // Answers after the page that asked has been left.
    if (p.startsWith('/slow/')) return setTimeout(() => { res.writeHead(302, { Location: `${H}/${p.slice(6)}`, ...cors }); res.end(); }, 1500);
    // A picture or video whose address moved to a plain one of a site that has HTTPS too.
    if (p.startsWith('/up/')) { res.writeHead(302, { Location: `${B}/${p.slice(4)}`, ...cors }); return res.end(); }
    if (p.startsWith('/hop/')) { res.writeHead(302, { Location: secure ? `${H}${p}` : `https://other.test/${p.slice(5)}` }); return res.end(); }
    if (p.startsWith('/to/')) { res.writeHead(p.includes('307') ? 307 : 302, { Location: `${H}/${p.slice(4)}`, ...cors }); return res.end(); }
    if (p.startsWith('/file/')) { res.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Disposition': 'attachment' }); return res.end('hello files'); }
    const type = { css: 'text/css', js: 'text/javascript', gif: 'image/gif', mp4: 'video/mp4', html: 'text/html', svg: 'image/svg+xml', vtt: 'text/vtt' }[p.split('.')[1]] || 'text/html';
    if (p === '/leave-sandboxed') res.setHeader('Content-Security-Policy', 'sandbox allow-scripts');
    res.writeHead(200, { 'Content-Type': type, 'Cache-Control': 'no-store', ...cors });
    if (p === '/service.js') return res.end(`oninstall=e=>{skipWaiting();${inWorker('v-')}}`);
    if (p === '/shared.js') return res.end(inWorker('w-'));
    if (pages[p]) return res.end(pages[p]());
    res.end(type === 'image/gif' ? gif : type === 'video/mp4' ? media('colors.mp4') : type === 'text/html' ? doc('got ' + p.slice(1), 'got it') : '');
  });
}

const upgrade = secure => (req, socket) => { const u = new URL(req.url, `http://${req.headers.host}`); log.push({ secure, host: u.hostname, path: u.pathname, method: 'SOCKET' }); socket.destroy(); };
const inner = http.createServer((req, res) => answer(req, res, true)).on('upgrade', upgrade(true));
const proxy = http.createServer((req, res) => answer(req, res, false)).on('upgrade', upgrade(false));
const context = tls.createSecureContext({ cert: fs.readFileSync(process.argv[2]), key: fs.readFileSync(process.argv[3]) });
proxy.on('connect', (req, socket) => {
  const [host, port] = req.url.split(':');
  socket.on('error', () => {});
  // A tunnel to the plain port is how a proxy is asked for ws://.
  if (port === '80') { socket.write('HTTP/1.1 200 OK\r\n\r\n'); return proxy.emit('connection', socket); }
  if (!/^(secure|other|both)\.test$/.test(host)) { log.push({ refused: true, host }); return socket.end('HTTP/1.1 502 No\r\n\r\n'); }
  socket.write('HTTP/1.1 200 OK\r\n\r\n');
  const t = new tls.TLSSocket(socket, { isServer: true, secureContext: context });
  t.on('error', () => {});
  inner.emit('connection', t);
});
proxy.listen(0, '127.0.0.1', () => console.log(proxy.address().port));
process.stdin.on('end', () => process.exit()).resume();
