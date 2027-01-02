'use strict';
// The official Web Audio tests (web-platform-tests, as WebKit carries them) on Crisp. They are not in this repository:
// third_party/wpt-webaudio holds webaudio/ and resources/ from LayoutTests/imported/w3c/web-platform-tests of the WebKit
// commit in patches/webkit/BASE. Needs the automation build (see drivers/crisp.js). Start it through quiet.ps1:
//   node run-webaudio-tests.js [--lanes 4] [--only text] [--out results/webaudio-tests.json]
// Each test page sends its results to this script. Next to every test lies what Safari's engine gets on a Mac
// (-expected.txt), so the summary also counts the checks that pass there and fail here.
const http = require('http');
const fs = require('fs');
const path = require('path');
const { CrispDriver } = require('./drivers/crisp.js');

const ROOT = path.resolve(__dirname, '..', 'third_party', 'wpt-webaudio');
const arg = (name, other) => { const i = process.argv.indexOf(`--${name}`); return i > 0 ? process.argv[i + 1] : other; };
const LANES = +arg('lanes', 4), ONLY = arg('only', ''), OUT = path.resolve(__dirname, arg('out', 'results/webaudio-tests.json'));
const LIMIT = 30000;

const files = [];
(function walk(dir) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { if (!['resources', 'js'].includes(e.name)) walk(p); continue; }
    if (!/\.html$/.test(e.name)) continue;
    const text = fs.readFileSync(p, 'utf8');
    // Generated pages of .window.js tests hold no script: the server makes them.
    if (/testharness\.js/.test(text) || fs.existsSync(p.replace(/\.html$/, '.js'))) files.push(path.relative(ROOT, p).replace(/\\/g, '/'));
  }
})(path.join(ROOT, 'webaudio'));
const tests = files.filter(f => f.includes(ONLY)).sort();

const REPORT = `add_completion_callback((tests, status) => {
  const body = JSON.stringify({ page: location.pathname, status: status.status, message: status.message,
    tests: tests.map(t => ({ name: t.name, status: t.status, message: t.message })) });
  if (window === top) fetch('/@result', { method: 'POST', body });
});`;
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.json': 'application/json', '.wav': 'audio/wav', '.mp3': 'audio/mpeg', '.mp4': 'video/mp4', '.webm': 'video/webm', '.ogg': 'audio/ogg' };
const waiting = new Map();
const missing = new Set();

const server = http.createServer((req, res) => {
  const url = new URL(req.url, `http://${req.headers.host}`);
  const send = (code, type, body, more = {}) => { res.writeHead(code, { 'Content-Type': type, 'Cache-Control': 'no-store', ...more }); res.end(body); };
  if (url.pathname === '/@result') {
    const parts = []; req.on('data', d => parts.push(d)); req.on('end', () => {
      const r = JSON.parse(Buffer.concat(parts).toString()); send(200, 'text/plain', '');
      const done = waiting.get(r.page); if (done) done(r);
    });
    return;
  }
  const name = decodeURIComponent(url.pathname).replace(/^\/+/, '');
  if (name === 'resources/testharnessreport.js') return send(200, types['.js'], REPORT);
  const file = path.resolve(ROOT, name);
  const script = file.replace(/\.html$/, '.js');
  if (name.endsWith('.html') && /\.window\.js$/.test(script) && fs.existsSync(script)) {
    const meta = [...fs.readFileSync(script, 'utf8').matchAll(/^\/\/ META: script=(.*)$/gm)].map(m => `<script src="${m[1].trim()}"></script>`).join('\n');
    return send(200, types['.html'], `<!doctype html>\n<meta charset=utf-8>\n<script src="/resources/testharness.js"></script>\n<script src="/resources/testharnessreport.js"></script>\n${meta}\n<div id=log></div>\n<script src="/${name.replace(/\.html$/, '.js')}"></script>`);
  }
  if (!file.startsWith(ROOT + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) { missing.add(name); return send(404, 'text/plain', 'not found'); }
  const more = {};
  const headers = `${file}.headers`;
  if (fs.existsSync(headers)) for (const line of fs.readFileSync(headers, 'utf8').split(/\r?\n/)) { const i = line.indexOf(':'); if (i > 0) more[line.slice(0, i).trim()] = line.slice(i + 1).trim(); }
  let body = fs.readFileSync(file);
  if (/\.sub\./.test(name)) body = body.toString().replace(/\{\{GET\[(\w+)\]\}\}/g, (_, k) => url.searchParams.get(k) || '').replace(/\{\{host\}\}/g, '127.0.0.1').replace(/\{\{ports\[\w+\]\[\d\]\}\}|\{\{location\[port\]\}\}/g, server.address().port);
  send(200, types[path.extname(file)] || 'application/octet-stream', body, more);
});

// "PASS name" and "FAIL name message" lines of what WebKit expects on a Mac.
function expected(test) {
  const file = path.join(ROOT, test.replace(/\.html$/, '-expected.txt'));
  const text = fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '';
  return { pass: (text.match(/^PASS /gm) || []).length, fail: (text.match(/^(FAIL|TIMEOUT|NOTRUN) /gm) || []).length, lines: new Set(text.split(/\r?\n/).filter(l => l.startsWith('PASS ')).map(l => l.slice(5).trim())) };
}

(async () => {
  await new Promise(r => server.listen(0, '127.0.0.1', r));
  const { port } = server.address();
  const queue = [...tests], results = {};
  const t0 = Date.now();
  await Promise.all(Array.from({ length: Math.min(LANES, tests.length) }, async (_, lane) => {
    const start = async () => { const d = new CrispDriver({ port: 7140 + lane, filters: false, env: { CRISP_TEST_FREE_SOUND: '1' } }); await d.start(); await new Promise(r => setTimeout(r, 2000)); return d; }; // the new tab page finishes first
    let driver = await start();
    for (let test; (test = queue.shift());) {
      const key = `/${test}`;
      const result = new Promise(r => { waiting.set(key, r); setTimeout(() => r(null), LIMIT); });
      try { await driver.request('LOAD', `http://127.0.0.1:${port}${key}`); } catch { /* seen below */ }
      const r = await result; waiting.delete(key);
      const want = expected(test);
      if (!r) {
        const alive = await driver.healthy();
        results[test] = { state: alive ? 'no answer' : 'browser gone', passed: 0, failed: [], expected: want.pass };
        await driver.stop(); driver = await start();
        continue;
      }
      const failed = r.tests.filter(t => t.status !== 0);
      results[test] = {
        state: ['ok', 'error', 'timeout', 'precondition failed'][r.status], passed: r.tests.length - failed.length,
        failed: failed.map(t => ({ name: t.name, message: (t.message || '').slice(0, 300), mac: want.lines.has(t.name.trim()) })),
        expected: want.pass, ...(r.message ? { message: r.message.slice(0, 300) } : {}),
      };
    }
    await driver.stop();
  }));
  const all = Object.entries(results).sort();
  const passed = all.reduce((n, [, r]) => n + r.passed, 0), failed = all.reduce((n, [, r]) => n + r.failed.length, 0);
  const whole = all.filter(([, r]) => r.state === 'ok' && !r.failed.length && r.passed).length;
  const worse = all.reduce((n, [, r]) => n + r.failed.filter(f => f.mac).length, 0);
  const silent = all.filter(([, r]) => r.state !== 'ok').map(([t, r]) => `${r.state}: ${t}`);
  const summary = { pages: all.length, pagesAllPassed: whole, checks: passed + failed, passed, percent: +(100 * passed / (passed + failed || 1)).toFixed(1), passOnMacFailHere: worse, pagesNotFinished: silent.length, seconds: Math.round((Date.now() - t0) / 1000) };
  fs.writeFileSync(OUT, JSON.stringify({ date: new Date().toISOString(), summary, missing: [...missing].sort(), results: Object.fromEntries(all) }, null, 1) + '\n');
  for (const [t, r] of all) for (const f of r.failed) console.log(`${f.mac ? 'WORSE' : 'fail '} ${t.replace('webaudio/the-audio-api/', '')} | ${f.name.slice(0, 90)} | ${f.message.slice(0, 120).replace(/\n/g, ' ')}`);
  silent.forEach(s => console.log(s));
  console.log(JSON.stringify(summary));
  server.close(); process.exit(0);
})();
