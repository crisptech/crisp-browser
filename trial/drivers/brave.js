// Driver for Brave over its debugging port, with nothing but Node. Brave runs as installed, sandbox on,
// with a fresh throwaway profile in trial/profiles: no real profile is ever opened.
const { spawn, spawnSync } = require('child_process');
const fs = require('fs');
const path = require('path');
const PROFILES = path.resolve(__dirname, '..', 'profiles');
const BRAVE_EXE = 'C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe';

const sleep = ms => new Promise(r => setTimeout(r, ms));

class BraveDriver {
  // opts.profile: a throwaway profile to go on with. opts.updates: Brave may fetch its own block lists.
  constructor(opts = {}) {
    this.engine = 'brave';
    this.opts = opts;
    this.pages = [];
  }

  async start() {
    this.profile = this.opts.profile || path.join(PROFILES, `brave-${Date.now()}-${process.pid}`);
    fs.mkdirSync(this.profile, { recursive: true });
    // A profile that was used before still has the port of that time.
    fs.rmSync(path.join(this.profile, 'DevToolsActivePort'), { force: true });
    this.proc = spawn(BRAVE_EXE, [`--user-data-dir=${this.profile}`, '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check',
      ...(this.opts.updates ? [] : ['--disable-background-networking', '--disable-component-update']), '--disable-sync', '--disable-default-apps', '--disable-extensions',
      '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', '--disable-background-timer-throttling',
      '--window-size=1296,960', 'about:blank'], { stdio: 'ignore' });
    this.rootPid = this.proc.pid;
    const file = path.join(this.profile, 'DevToolsActivePort');
    const deadline = Date.now() + 30000;
    while (Date.now() < deadline && !this.port) {
      await sleep(100);
      try { this.port = fs.readFileSync(file, 'utf8').split('\n')[0].trim(); } catch {}
    }
    if (!this.port) throw new Error('brave did not open its debugging port');
  }

  async newTab() {
    const tab = await (await fetch(`http://127.0.0.1:${this.port}/json/new?about:blank`, { method: 'PUT' })).json();
    const ws = new WebSocket(tab.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = () => reject(new Error('brave refused the connection')); });
    const page = { ws, id: tab.id, next: 0, open: new Map(), loaded: null };
    ws.onmessage = m => {
      const d = JSON.parse(m.data);
      if (d.id) { page.open.get(d.id)?.(d); page.open.delete(d.id); }
      else if (d.method === 'Page.domContentEventFired') page.loaded?.();
    };
    ws.onclose = () => { for (const f of page.open.values()) f({ error: { message: 'tab closed' } }); page.open.clear(); };
    const i = this.pages.push(page) - 1;
    await this.send(i, 'Page.enable');
    await this.send(i, 'Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 0, mobile: false });
    await this.send(i, 'Page.bringToFront');
    return i;
  }

  send(i, method, params = {}, timeoutMs = 50000) {
    const page = this.pages[i];
    return new Promise((resolve, reject) => {
      const id = ++page.next;
      const timer = setTimeout(() => { page.open.delete(id); reject(new Error(`brave ${method}: no answer in ${timeoutMs} ms`)); }, timeoutMs);
      page.open.set(id, d => { clearTimeout(timer); d.error ? reject(new Error(`brave ${method}: ${d.error.message}`)) : resolve(d.result); });
      page.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async closeTab(i) {
    if (!this.pages[i]) return;
    try { await fetch(`http://127.0.0.1:${this.port}/json/close/${this.pages[i].id}`); } catch {}
    this.pages[i] = null;
  }

  async goto(i, url, timeoutMs) {
    let timer;
    const loaded = new Promise((resolve, reject) => {
      this.pages[i].loaded = resolve;
      timer = setTimeout(() => reject(new Error(`Timeout ${timeoutMs}ms exceeded`)), timeoutMs);
    });
    loaded.catch(() => {});
    try {
      const r = await this.send(i, 'Page.navigate', { url }, timeoutMs);
      if (r.errorText) throw new Error(r.errorText);
      await loaded;
    } finally { clearTimeout(timer); }
  }

  // fnSource is the text of a function body that returns a JSON-able value.
  async eval(i, fnSource) {
    const r = await this.send(i, 'Runtime.evaluate', { expression: `(function(){${fnSource}})()`, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  }

  async click(i, selector) {
    const ok = await this.eval(i, `const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; el.click(); return true;`);
    if (!ok) throw new Error(`no element ${selector}`);
  }

  async screenshot(i, file) {
    fs.writeFileSync(file, Buffer.from((await this.send(i, 'Page.captureScreenshot')).data, 'base64'));
  }

  async healthy() {
    try { return (await fetch(`http://127.0.0.1:${this.port}/json/version`)).ok; } catch { return false; }
  }

  async stop() {
    for (const page of this.pages) try { page?.ws.close(); } catch {}
    if (this.proc) spawnSync('taskkill', ['/PID', String(this.proc.pid), '/T', '/F'], { stdio: 'ignore' });
    await sleep(500);
  }
}

module.exports = { BraveDriver, BRAVE_EXE };
