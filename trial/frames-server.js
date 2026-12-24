// Made-up sites on this PC for frames from other sites: a.localhost, b.localhost, c.localhost ...
const http = require('http');
const page = (body, script = '') => `<!doctype html><meta charset=utf-8><style>*{margin:0;box-sizing:border-box}body{font:16px Arial}iframe{border:0;position:absolute}</style>${body}<script>${script}</script>`;
const report = `const tell=(m)=>top.postMessage(location.hostname+':'+m,'*');`;
let port;
const mouse = `for(const n of ['mousemove','mousedown','mouseup','focus'])addEventListener(n,e=>tell(n+(e.clientX??'')),true);`;
const pages = {
  '/top': (q) => page(`<body style="background:#00a000;height:600px"><p>top page of a.localhost</p>
<iframe style="left:50px;top:50px;width:300px;height:200px" src="http://b.localhost:${port}/frame?0000ff${q ? '&on' : ''}"></iframe>
<iframe style="left:400px;top:50px;width:300px;height:200px" src="http://a.localhost:${port}/frame?ffff00"></iframe>
<iframe style="left:50px;top:300px;width:300px;height:200px" src="http://c.localhost:${port}/nest"></iframe>`,
  mouse.replace('tell(','postMessage("top:"+') .replace("??'')","??'')") + `const got=new Set();const show=()=>document.title=[...got].sort().join(' ');addEventListener('message',e=>{got.add(e.data);show()});
   let reach='';setTimeout(()=>{for(const f of document.querySelectorAll('iframe')){try{f.contentDocument.body;reach+='y'}catch{reach+='n'}}got.add('reach='+reach);show()},1500)`),
  '/frame': (q) => page(`<body style="background:#${q.split('&')[0]};height:1000px"><button style="position:absolute;left:0;top:0;width:100px;height:50px">x</button>
<input style="position:absolute;left:120px;top:0;width:150px;height:50px"><div id=d style="position:absolute;left:200px;top:100px;width:50px;height:50px;background:#fff"></div>`,
  report + mouse + `tell('up');document.querySelector('button').onclick=e=>{document.body.style.background='#ff0000';tell('click'+e.clientX+','+e.clientY)};
   document.querySelector('input').oninput=e=>tell('typed-'+e.target.value);addEventListener('scroll',()=>scrollY>20&&tell('scrolled'));
   let n=0;const t=performance.now();const f=()=>{n++;if(performance.now()-t<2000)requestAnimationFrame(f);else{tell('fps'+(n>80?'ok':n));${q.endsWith('&on') ? 'const g=()=>{d.style.opacity=(n++%9+1)/9;requestAnimationFrame(g)};g()' : ''}}};requestAnimationFrame(f)`),
  '/layers': () => page(`<style>.b{position:absolute;width:140px;height:90px}</style><body style="background:#eef;height:3000px">
<div class=b style="left:20px;top:20px;background:#c33;will-change:transform">will-change</div>
<div class=b style="left:180px;top:20px;background:#3c3;transform:translateZ(0) rotate(8deg)">rotated</div>
<div class=b style="left:340px;top:20px;background:#33c;opacity:.5;will-change:opacity">half</div>
<div class=b style="left:500px;top:20px;background:linear-gradient(90deg,red,blue);filter:blur(3px)">blur</div>
<div style="position:absolute;left:660px;top:20px;perspective:300px"><div class=b style="position:static;background:#cc3;transform:rotateY(40deg)">3D</div></div>
<canvas class=b id=c style="left:820px;top:20px" width=140 height=90></canvas><canvas class=b id=g style="left:980px;top:20px" width=140 height=90></canvas>
<iframe style="left:20px;top:150px;width:300px;height:200px" src="http://b.localhost:${port}/still"></iframe>
<div class=b style="left:250px;top:250px;background:rgba(255,128,0,.8)">over the frame</div>
<iframe style="left:360px;top:150px;width:300px;height:200px;transform:rotate(5deg);opacity:.8" src="http://c.localhost:${port}/still"></iframe>
<iframe style="left:700px;top:150px;width:300px;height:200px;border-radius:40px;border:4px solid #000" src="http://d.localhost:${port}/still#end"></iframe>
<div style="position:absolute;left:20px;top:380px;width:300px;height:150px;overflow:hidden"><iframe style="left:-50px;top:-50px;width:300px;height:300px" src="http://e.localhost:${port}/still"></iframe></div>
<iframe style="left:360px;top:400px;width:300px;height:150px;background:transparent" src="http://f.localhost:${port}/clear"></iframe>
<iframe style="left:700px;top:400px;width:300px;height:150px" srcdoc="<body style='background:#fff'>written in the page"></iframe>
<div style="position:fixed;right:10px;bottom:10px;width:120px;height:50px;background:#0aa">fixed</div>`,
  `const x=c.getContext('2d');x.fillStyle='#808';x.fillRect(0,0,140,90);x.fillStyle='#fff';x.fillText('canvas',20,40);
   const w=g.getContext('webgl');if(w){w.clearColor(1,.5,0,1);w.clear(w.COLOR_BUFFER_BIT)}
   let n=0;addEventListener('message',e=>{n++;document.title='frames '+n})`),
  '/still': () => page(`<body style="background:#fff;height:900px"><h2>${'frame text '.repeat(8)}</h2><p style="color:#00c">a line of blue text<div style="position:sticky;top:0;background:#ff0">sticky</div><div style="height:500px"></div><p id=end>the end`, report + `tell('up')`),
  '/clear': () => page(`<body><h2 style="color:#090">clear frame</h2>`, report + `tell('up')`),
  '/nest': () => page(`<body style="background:#ff00ff"><iframe style="left:50px;top:50px;width:200px;height:100px" src="http://d.localhost:${port}/frame?00ffff"></iframe>`, report + mouse + `tell('up')`),
};
pages['/churn'] = () => page(`<body style="background:#eef">`, `let n=0,up=0;addEventListener('message',e=>{if(String(e.data).endsWith(':up'))up++});
  const names='bcdefg';const add=()=>{const f=document.createElement('iframe');f.src='http://'+names[n%6]+'.localhost:${port}/moving';f.style='width:200px;height:150px;left:'+(n%6)*190+'px;top:'+(n%4)*160+'px';document.body.append(f);n++;
  const all=document.querySelectorAll('iframe');if(all.length>5)all[n%5].remove();if(n%7==0)all[all.length-1].src='http://'+names[(n+2)%6]+'.localhost:${port}/moving'};
  const t=setInterval(()=>{add();document.title='churn '+n+' up '+up;if(n==150){clearInterval(t);setTimeout(()=>document.title='done '+n+' up '+up,1000)}},130)`);
pages['/moving'] = () => page(`<style>@keyframes m{to{transform:translateX(100px)}}div{width:50px;height:50px;background:#c0f;animation:m .5s infinite alternate}</style><body style="background:#fff"><div></div>`, report + `tell('up');setInterval(()=>document.body.style.background='rgb(255,255,'+(Math.random()*255|0)+')',30)`);
// Every click moves two boxes far apart and changes the colour now and then; the title says which step it is.
pages['/steps'] = () => page(`<title>step 0</title><style>.b{position:absolute;width:60px;height:40px}</style><body style="background:#fff;height:300px"><div class=b id=a style="background:#c00"></div>
<div class=b id=b style="background:#0a0;will-change:transform"></div><p id=t style="position:absolute;left:200px;top:150px">text 0</p><div style="position:fixed;right:0;bottom:0;width:30px;height:30px;background:#f0f"></div>`,
  `let n=0;const draw=()=>{a.style.left=(n*97)%700+'px';a.style.top=(n*61)%400+'px';b.style.transform='translate('+(n*173)%700+'px,'+(n*131)%400+'px)';t.textContent='text '+n*n;document.body.style.background=n%4==3?'#ffc':'#fff'};draw();
  addEventListener('mousedown',()=>{n++;draw();requestAnimationFrame(()=>requestAnimationFrame(()=>document.title='step '+n))})`);
// A blurred box: its glow shows outside its own edges and has to change with it.
pages['/glow'] = (q) => page(`<title>glow 0</title><body style="background:#fff">${[...Array(+(q || 1))].map((_, i) => `<div style="position:absolute;left:${300 + 300 * i}px;top:200px;width:200px;height:100px;filter:blur(20px);will-change:transform,filter"><div class=g style="width:200px;height:100px;background:#f00"></div></div>`).join('')}`,
  `let n=0;addEventListener('mousedown',()=>{n++;for(const g of document.querySelectorAll('.g'))g.style.background=n%2?'#00f':'#f00';requestAnimationFrame(()=>requestAnimationFrame(()=>document.title='glow '+n))})`);
const server = http.createServer((q, r) => {
  const [path, query] = q.url.split('?');
  const p = pages[path];
  r.writeHead(p ? 200 : 404, { 'content-type': 'text/html', 'cache-control': 'no-store' });
  r.end(p ? p(query) : '');
});
const listen = () => { server.listen(12000 + Math.floor(Math.random() * 20000), '127.0.0.1'); };
server.on('error', listen); server.on('listening', () => { port = server.address().port; console.log(port); });
listen(); process.stdin.resume(); process.stdin.on('end', () => process.exit());
