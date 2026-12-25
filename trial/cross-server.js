// Two made-up sites on this PC for cross-shell.ps1: a.localhost has something to lose, b.localhost is somebody else.
//   /own      a.localhost: sets four cookies and puts a secret in each kind of storage
//   /secret   answers with the cookies it was sent, as only a signed-in user would see it
//   /other    b.localhost: asks a.localhost for things the way trackers do
//   /signin   a.localhost with a frame that goes to b.localhost and is sent back, as when signing in without a word
//   /around   a.localhost with a frame from b.localhost; /plain a page with nothing on it; /log all requests to /secret
const http = require('http');
let port; const log = [];
const a = () => `http://a.localhost:${port}`, b = () => `http://b.localhost:${port}`;
const page = (title, body, script) => `<!doctype html><meta charset=utf-8><title>${title}</title><body>${body}<script>${script}</script>`;
const pages = {
  '/own': () => page('waiting', 'a.localhost', `localStorage.secret='local-secret';const o=indexedDB.open('vault-db',1);o.onupgradeneeded=()=>o.result.createObjectStore('s').put('idb-secret',1);
    o.onsuccess=async()=>{o.result.close();let c='';try{await caches.open('vault-cache')}catch(e){c=' no caches'}document.title='own ready '+document.cookie.split('; ').length+c}`),
  '/other': () => page('waiting', `<img src="${a()}/secret?picture"><iframe src="${a()}/secret?frame"></iframe><script src="${a()}/secret?script"></script><link rel=stylesheet href="${a()}/secret?style">`,
    `(async()=>{const o={mode:'no-cors',credentials:'include'};await fetch('${a()}/secret?fetch',o);await fetch('${a()}/secret?post',{...o,method:'POST',body:'x'});navigator.sendBeacon('${a()}/secret?beacon','x');
    await fetch('${a()}/plant?tracker',o);const f=document.createElement('iframe');f.src='${a()}/tell';addEventListener('message',e=>{document.title='other ready '+e.data});document.body.append(f)})()`),
  '/tell': () => page('tell', '', `document.cookie='byframe=1';let k='none';try{k=localStorage.secret||'none'}catch{}parent.postMessage('['+document.cookie+'] stored '+k,'*')`),
  '/around': () => page('around', `a.localhost with a frame<iframe src="${b()}/plain?frame"></iframe>`, `localStorage.secret='local-secret'`),
  '/signin': () => page('waiting', `<iframe id=f src="${b()}/hop"></iframe>`, `f.onload=()=>{let t='closed';try{t=f.contentDocument.title}catch{}document.title='signin ready '+t}`),
  '/plain': () => page('plain page', 'nothing here', ''),
  '/link': () => page('link', `<a href="${a()}/secret?link" style="position:absolute;left:0;top:0;width:300px;height:100px;background:#cde">to a.localhost</a>`, ''),
};
const server = http.createServer((q, r) => {
  const [path, query] = q.url.split('?'); const cookies = q.headers.cookie || '';
  const h = { 'content-type': 'text/html', 'cache-control': 'no-store' };
  if (path === '/log') { r.writeHead(200, { 'content-type': 'application/json' }); return r.end(JSON.stringify(log)); }
  if (path === '/own') h['set-cookie'] = ['plain=1', 'lax=1; SameSite=Lax', 'strict=1; SameSite=Strict', 'hidden=1; HttpOnly'].map((c) => c + '; Path=/; Max-Age=9999');
  if (path === '/plant') h['set-cookie'] = `${query}=1; Path=/; Max-Age=9999`;
  if (path === '/secret') { log.push({ how: query, cookies, method: q.method }); r.writeHead(200, h); return r.end(`<title>secret ${query}</title>private page [${cookies}]`); }
  if (path === '/hop') { r.writeHead(302, { location: `${a()}/secret?signin`, 'cache-control': 'no-store' }); return r.end(); }
  const p = pages[path]; r.writeHead(p || path === '/plant' ? 200 : 404, h); r.end(p ? p() : '');
});
const listen = () => server.listen(12000 + Math.floor(Math.random() * 20000), '127.0.0.1');
server.on('error', listen); server.on('listening', () => { port = server.address().port; console.log(port); });
listen(); process.stdin.resume(); process.stdin.on('end', () => process.exit());
