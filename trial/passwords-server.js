// Made-up sign-in pages for passwords-shell.ps1. Two sites that differ only in their port, and one on
// 127.0.0.2, which Crisp must treat like any site without encryption. Prints the three ports, then
// one line per value that a page saw in its fields on /bounce. Ends when its input closes.
const http = require('http');

const fields = `<input id=u name=user><br><input id=p name=password type=password><br><button id=b>Sign in</button>`;
// The title says what the fields hold after an input event, which is how a page notices filling.
const watch = `<script>addEventListener('input',()=>document.title='fields:'+u.value+'/'+p.value);u.focus()</script>`;
const page = (title, body) => `<!DOCTYPE html><meta charset=utf-8><title>${title}</title>${body}`;
let ports = [];

const pages = {
  '/login': () => page('login', `<form method=post action=/do>${fields}</form>${watch}`),
  '/home': () => page('home', '<p>Signed in.'),
  '/other': () => page('other', '<p>Nothing to sign in to.'),
  // Sends with fetch and changes the page without another one loading.
  '/fetch': () => page('fetch', `<form id=f>${fields}</form>${watch}<script>f.addEventListener('submit',async(e)=>{e.preventDefault();await fetch('/other');document.body.textContent='in';document.title='app'})</script>`),
  // No form at all.
  '/formless': () => page('formless', `${fields}${watch}<script>b.onclick=()=>{document.body.textContent='in';document.title='app'}</script>`),
  // A code asked for after the password, in a field like a password's.
  '/pin': () => page('pin', `<form method=post action=/do><input id=p name=pin type=password><button>Go on</button></form><script>p.focus()</script>`),
  // Sends its form again and again without the user.
  '/nag': () => page('nag', `<form id=f method=post action=/do target=x>${fields}</form><iframe name=x></iframe><script>let n=0;setInterval(()=>{u.value='eve';p.value='nag'+n++;f.requestSubmit();document.title=n>20?'nagged':'nag'},40)</script>`),
  '/late': () => page('late', `<button id=s>Sign in here</button><script>s.focus();s.onclick=()=>{s.remove();document.body.insertAdjacentHTML('beforeend','<form method=post action=/do><input name=user><br><input name=password type=password></form>')}</script>`),
  '/change': () => page('change', `<form method=post action=/do><input id=o type=password><br><input id=n type=password><br><input id=m type=password><br><button>Change</button></form><script>o.focus()</script>`),
  '/frame': () => page('frame', `<iframe src=/login width=600 height=300></iframe><script>onload=()=>document.title='frame ready'</script>`),
  '/sandboxed': () => page('sandboxed', `<form method=post action=/do>${fields}</form>${watch}`),
  // Replaces what a script would use to read or fill fields, and looks for Crisp's own script.
  '/hostile': () => page('hostile', `<form method=post action=/do>${fields}</form><script>
    const got = [], real = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
    const report = (what) => { got.push(what); document.title = 'got:' + got.join(','); };
    Object.defineProperty(HTMLInputElement.prototype, 'value', { get() { return real.get.call(this); }, set(v) { report('setter'); real.set.call(this, v); } });
    for (const o of [String.prototype, Array.prototype]) for (const n of ['split', 'join', 'find', 'filter']) if (o[n]) { const f = o[n]; o[n] = function (...a) { report(n); return f.apply(this, a); }; }
    const then = Promise.prototype.then; Promise.prototype.then = function (...a) { report('then'); return then.apply(this, a); };
    if ('webkit' in window) report('webkit');
    for (const n of Object.getOwnPropertyNames(window)) if (/crisp/i.test(n)) report(n);
    try { webkit.messageHandlers.crisp.postMessage('form').then((v) => report('answer:' + v)); } catch {}
    setTimeout(() => { if (!got.length) document.title = 'hostile ready'; }, 1000);
    // Being filled is the one thing it may notice.
    addEventListener('input', () => { if (!got.length && real.get.call(p) === 'thirdpass3') document.title = 'only the values'; });
    u.focus()</script>`),
  // Goes back and forth between the two sites while the test keeps filling.
  '/bounce': (n) => page('bounce', `<form method=post action=/do>${fields}</form><script>
    const tell = () => { if (p.value || u.value) navigator.sendBeacon('/saw', u.value + '/' + p.value); };
    addEventListener('input', tell); addEventListener('pagehide', tell); setInterval(tell, 20);
    setTimeout(() => location = 'http://127.0.0.1:${ports[1 - n]}/bounce?' + Math.random(), 700 + Math.random() * 500)</script>`),
};

const serve = (n) => (req, res) => {
  const path = req.url.split('?')[0];
  let body = '';
  req.on('data', (d) => (body += d));
  req.on('end', () => {
    if (path === '/do') return res.writeHead(303, { Location: '/home' }).end();
    if (path === '/saw') { console.log(`saw ${n} ${body}`); return res.writeHead(204).end(); }
    const p = pages[path];
    if (!p) return res.writeHead(404).end();
    const headers = { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' };
    if (path === '/sandboxed') headers['Content-Security-Policy'] = 'sandbox allow-scripts allow-forms';
    res.writeHead(200, headers).end(p(n));
  });
};

const listen = (n, host) => new Promise((done) => {
  // Not below 10081: browsers refuse some of those ports.
  const s = http.createServer(serve(n)).on('error', () => done(listen(n, host)));
  s.listen(20000 + Math.floor(Math.random() * 30000), host, () => done(s.address().port));
});
(async () => {
  ports = [await listen(0, '127.0.0.1'), await listen(1, '127.0.0.1'), await listen(2, '127.0.0.2')];
  console.log(ports.join(' '));
})();
process.stdin.on('end', () => process.exit()).resume();
