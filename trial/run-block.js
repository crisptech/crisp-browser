'use strict';
// Ad blocking comparison: loads each "reading" site from sites.json in a browser behind the
// logging proxy (one launch per site) and records what reached the network.
// Usage: node run-block.js <crisp|crisp-noblock|brave> [--wait 20] [--warmup 180] [--sites id,id]
//
// crisp          target\release\crisp.exe with EasyList + EasyPrivacy (third_party\filters)
// crisp-noblock  the same with --no-block (control: what the pages fetch unfiltered)
// brave          Brave with its default Shields, in a throwaway profile kept in trial\profiles
//                so its filter lists, downloaded during --warmup, stay for the measured runs
//
// Per site: proxy connections (CONNECT tunnels plus plain HTTP requests), distinct hosts,
// bytes received, and hosts on EasyList/EasyPrivacy's plain "||host^" rules. That last count
// favours crisp (it blocks from the same lists); the other three are list-neutral.
// The browser's own background traffic (for Brave, *.brave.com) is counted apart, so the page
// columns compare only what the page itself fetched.
const { spawn, spawnSync } = require('child_process');
const net = require('net');
const fs = require('fs');
const path = require('path');

const root = __dirname;
const repo = path.dirname(root);
const engine = process.argv[2];
const arg = (name, def) => { const i = process.argv.indexOf('--' + name); return i >= 0 ? process.argv[i + 1] : def; };
const waitS = parseInt(arg('wait', '20'), 10);
const warmupS = parseInt(arg('warmup', '0'), 10);
if (!['crisp', 'crisp-noblock', 'brave'].includes(engine)) {
  console.error('usage: node run-block.js <crisp|crisp-noblock|brave> [--wait 20] [--warmup 180] [--sites id,id]');
  process.exit(2);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const resultsDir = path.join(root, 'results');
const tmpDir = path.join(root, 'tmp', 'block');
fs.mkdirSync(resultsDir, { recursive: true });
fs.mkdirSync(tmpDir, { recursive: true });

let sites = require('./sites.json').filter((s) => s.category === 'reading');
const only = arg('sites', '');
if (only) sites = sites.filter((s) => only.split(',').includes(s.id));

const lists = ['easylist.txt', 'easyprivacy.txt'].map((f) => path.join(repo, 'third_party', 'filters', f));
const crispExe = path.join(repo, 'target', 'release', 'crisp.exe');
const braveExe = 'C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe';
const profile = path.join(root, 'profiles', `block-${engine}`);

// Plain host rules ("||host^", optionally "$third-party") from both lists.
const adHosts = new Set();
for (const f of lists) {
  for (const line of fs.readFileSync(f, 'utf8').split('\n')) {
    const m = /^\|\|([a-z0-9.-]+)\^(\$third-party)?\s*$/.exec(line.trim());
    if (m) adHosts.add(m[1]);
  }
}
function isAdHost(h) {
  const parts = h.toLowerCase().split('.');
  for (let i = 0; i < parts.length - 1; i++) if (adHosts.has(parts.slice(i).join('.'))) return true;
  return false;
}

function freePort() {
  return new Promise((res) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => res(p)); });
  });
}
function killTree(pid) {
  if (pid) spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
}

function launch(url, proxyUrl) {
  fs.mkdirSync(profile, { recursive: true });
  if (engine === 'brave') {
    const args = [`--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check'];
    if (proxyUrl) args.push(`--proxy-server=${proxyUrl}`);
    return spawn(braveExe, [...args, url], { stdio: 'ignore' });
  }
  const args = [url, '--profile', path.join(profile, 'Crisp')];
  if (engine === 'crisp') for (const l of lists) args.push('--filters', l);
  else args.push('--no-block');
  const env = Object.assign({}, process.env, {
    USERPROFILE: profile, LOCALAPPDATA: path.join(profile, 'AppData', 'Local'),
    APPDATA: path.join(profile, 'AppData', 'Roaming'), TEMP: path.join(profile, 'Temp'), TMP: path.join(profile, 'Temp'),
  });
  for (const d of [env.LOCALAPPDATA, env.APPDATA, env.TEMP]) fs.mkdirSync(d, { recursive: true });
  if (proxyUrl) Object.assign(env, { http_proxy: proxyUrl, https_proxy: proxyUrl, HTTP_PROXY: proxyUrl, HTTPS_PROXY: proxyUrl });
  return spawn(crispExe, args, { stdio: 'ignore', env });
}

async function measure(site) {
  const port = await freePort();
  const proxyUrl = `http://127.0.0.1:${port}`;
  const out = path.join(tmpDir, `${engine}-${site.id}.jsonl`);
  try { fs.unlinkSync(out); } catch (e) {}
  const proxy = spawn(process.execPath, [path.join(root, 'proxy-log.js'), '--port', String(port), '--out', out], { stdio: ['pipe', 'ignore', 'ignore'] });
  await sleep(500);
  const child = launch(site.url, proxyUrl);
  await sleep(waitS * 1000);
  killTree(child.pid);
  await sleep(1000);
  try { proxy.stdin.write('quit\n'); } catch (e) {}
  await Promise.race([new Promise((r) => proxy.on('exit', r)), sleep(3000)]);
  killTree(proxy.pid);
  const rows = fs.existsSync(out) ? fs.readFileSync(out, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
  const own = (h) => engine === 'brave' && /(^|\.)brave\.com$/.test(h);
  const reqs = rows.filter((r) => !r.summary);
  const sum = rows.find((r) => r.summary) || { bytesByHost: {} };
  const bytes = sum.bytesByHost || {};
  const pageHosts = [...new Set(reqs.map((r) => r.host).filter((h) => !own(h)))];
  const ownHosts = [...new Set(reqs.map((r) => r.host).filter(own))];
  const ad = pageHosts.filter(isAdHost);
  const kB = (hs) => Math.round(hs.reduce((a, h) => a + (bytes[h] || 0), 0) / 1024);
  return {
    site: site.id, connections: reqs.filter((r) => !own(r.host)).length, hosts: pageHosts.length, adHosts: ad.length,
    kB: kB(pageHosts), ownConnections: reqs.filter((r) => own(r.host)).length, ownKB: kB(ownHosts), adHostList: ad, ownHosts,
  };
}

(async () => {
  if (warmupS > 0) {
    // Lets the browser settle its profile first (Brave downloads its Shields lists; crisp
    // compiles its rule list), outside the measured runs.
    console.log(`${engine}: warm-up ${warmupS}s`);
    const child = launch('about:blank', null);
    await sleep(warmupS * 1000);
    killTree(child.pid);
    await sleep(2000);
  }
  const results = [];
  for (const s of sites) {
    const r = await measure(s);
    results.push(r);
    console.log(`${engine} ${r.site}: ${r.connections} connections, ${r.hosts} hosts, ${r.adHosts} ad/tracker hosts, ${r.kB} kB; browser's own: ${r.ownConnections} connections, ${r.ownKB} kB`);
  }
  const total = (k) => results.reduce((a, r) => a + r[k], 0);
  const summary = { engine, waitS, sites: results.length, connections: total('connections'), hosts: total('hosts'), adHosts: total('adHosts'), kB: total('kB'), ownConnections: total('ownConnections'), ownKB: total('ownKB') };
  console.log(`${engine} total: ${summary.connections} connections, ${summary.hosts} hosts, ${summary.adHosts} ad/tracker hosts, ${summary.kB} kB; browser's own: ${summary.ownConnections} connections, ${summary.ownKB} kB`);
  fs.writeFileSync(path.join(resultsDir, `block-${engine}.json`), JSON.stringify({ summary, results }, null, 2));
})();
