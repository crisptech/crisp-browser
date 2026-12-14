'use strict';
// Idle self-initiated network traffic test.
// Usage: node run-traffic.js <brave|webkit|servo> [--seconds 300]
const { spawn, spawnSync } = require('child_process');
const net = require('net');
const fs = require('fs');
const path = require('path');

const root = __dirname;
const engine = process.argv[2];
const si = process.argv.indexOf('--seconds');
const seconds = si >= 0 ? parseInt(process.argv[si + 1], 10) : 300;
if (!['brave', 'webkit', 'servo'].includes(engine)) {
  console.error('usage: node run-traffic.js <brave|webkit|servo> [--seconds 300]');
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const stamp = new Date().toISOString().replace(/[:.]/g, '-');
const resultsDir = path.join(root, 'results');
fs.mkdirSync(resultsDir, { recursive: true });
const proxyOut = path.join(resultsDir, `traffic-${engine}-proxy.jsonl`);
const tcpOut = path.join(resultsDir, `traffic-${engine}-tcp.json`);
const finalOut = path.join(resultsDir, `traffic-${engine}.json`);
for (const f of [proxyOut, tcpOut, finalOut]) { try { fs.unlinkSync(f); } catch (e) {} }

function freePort() {
  return new Promise((res) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); });
  });
}
function killTree(pid) {
  if (pid) spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
}

(async () => {
  const port = await freePort();
  const proxyUrl = `http://127.0.0.1:${port}`;
  const proxy = spawn(process.execPath, [path.join(root, 'proxy-log.js'), '--port', String(port), '--out', proxyOut],
    { stdio: ['pipe', 'ignore', 'ignore'], windowsHide: true });
  await sleep(800);

  let rootPid, child, wsServer;
  const profile = path.join(root, 'profiles', `${engine}-traffic-${stamp}`);
  try {
    if (engine === 'brave') {
      fs.mkdirSync(profile, { recursive: true });
      child = spawn('C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe',
        [`--user-data-dir=${profile}`, `--proxy-server=${proxyUrl}`, '--no-first-run', 'about:blank'],
        { stdio: 'ignore' });
      rootPid = child.pid;
    } else if (engine === 'servo') {
      fs.mkdirSync(profile, { recursive: true });
      const env = Object.assign({}, process.env, {
        http_proxy: proxyUrl, https_proxy: proxyUrl, HTTP_PROXY: proxyUrl, HTTPS_PROXY: proxyUrl,
      });
      child = spawn(path.join(root, 'engines', 'servo', 'servo', 'servoshell.exe'),
        [`--config-dir=${profile}`, '--temporary-storage', 'about:blank'], { stdio: 'ignore', env });
      rootPid = child.pid;
    } else {
      process.env.PLAYWRIGHT_BROWSERS_PATH = path.join(root, 'engines', 'pw');
      const { webkit } = require('playwright');
      wsServer = await webkit.launchServer({ headless: false, proxy: { server: proxyUrl } });
      rootPid = wsServer.process().pid;
      const b = await webkit.connect(wsServer.wsEndpoint());
      const ctx = await b.newContext();
      const page = await ctx.newPage();
      await page.goto('about:blank');
    }
    console.log(`${engine}: root pid ${rootPid}, proxy ${proxyUrl}, idle ${seconds}s`);

    const sampler = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
      path.join(root, 'tcp-sampler.ps1'), '-RootPid', String(rootPid), '-Seconds', String(seconds), '-OutJson', tcpOut],
      { stdio: 'ignore', windowsHide: true });
    await new Promise((r) => sampler.on('exit', r));
  } finally {
    killTree(rootPid);
    if (wsServer) { try { await Promise.race([wsServer.close(), sleep(3000)]); } catch (e) {} }
    try { proxy.stdin.write('quit\n'); } catch (e) {}
    await Promise.race([new Promise((r) => proxy.on('exit', r)), sleep(3000)]);
    killTree(proxy.pid);
  }

  const lines = fs.readFileSync(proxyOut, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
  const sum = lines.find((l) => l.summary) || { uniqueHosts: [], total: 0 };
  let tcp = { uniqueRemotes: [], udpLocalPorts: [], samples: 0 };
  try { tcp = JSON.parse(fs.readFileSync(tcpOut, 'utf8').replace(/^\uFEFF/, '')); } catch (e) {}
  const remotes = [].concat(tcp.uniqueRemotes || []);
  const result = {
    engine, seconds, proxyUrl,
    proxy: { uniqueHosts: sum.uniqueHosts, total: sum.total },
    tcp: { uniqueRemotes: remotes, samples: tcp.samples },
    udp: { localPorts: [].concat(tcp.udpLocalPorts || []), count: [].concat(tcp.udpLocalPorts || []).length },
    selfInitiatedConnections: sum.uniqueHosts.length + remotes.length,
  };
  fs.writeFileSync(finalOut, JSON.stringify(result, null, 2));
  try { fs.unlinkSync(tcpOut); } catch (e) {}
  console.log(`${engine}: proxy hosts ${sum.uniqueHosts.length} (${sum.total} requests), direct TCP remotes ${remotes.length}, UDP ports ${result.udp.count}`);
  console.log(`verdict selfInitiatedConnections = ${result.selfInitiatedConnections}`);
  console.log('wrote ' + finalOut);
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
