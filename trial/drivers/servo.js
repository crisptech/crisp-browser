// Driver for Servo via its built-in W3C WebDriver server (servoshell --webdriver=PORT).
// Tabs map to WebDriver window handles.
const { spawn, spawnSync } = require('child_process');
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');
const SERVO_EXE = path.join(ROOT, 'engines', 'servo', 'servo', 'servoshell.exe');

const sleep = ms => new Promise(r => setTimeout(r, ms));

class ServoDriver {
  constructor(opts = {}) {
    this.port = opts.port || 7111;
    this.extraArgs = opts.args || [];
    this.handles = [];
  }

  async wd(method, p, body) {
    const res = await fetch(`http://127.0.0.1:${this.port}${p}`, {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(45000), // a hung engine must not stall the whole run
    });
    const json = await res.json().catch(() => ({}));
    if (!res.ok || (json.value && json.value.error)) {
      const v = json.value || {};
      throw new Error(`webdriver ${method} ${p}: ${v.error || res.status} ${v.message || ''}`.trim());
    }
    return json.value;
  }

  async start() {
    const configDir = path.join(ROOT, 'profiles', `servo-${Date.now()}`);
    fs.mkdirSync(configDir, { recursive: true });
    const args = [
      `--webdriver=${this.port}`,
      `--config-dir=${configDir}`,
      '--temporary-storage',
      '--window-size=1280x800',
      ...this.extraArgs,
      'about:blank',
    ];
    this.proc = spawn(SERVO_EXE, args, { stdio: 'ignore', windowsHide: false });
    this.rootPid = this.proc.pid;
    const deadline = Date.now() + 30000;
    while (Date.now() < deadline) {
      try {
        await this.wd('GET', '/status');
        break;
      } catch { await sleep(500); }
    }
    const s = await this.wd('POST', '/session', { capabilities: { alwaysMatch: {} } });
    this.sid = s.sessionId;
    this.handles = [await this.wd('GET', `/session/${this.sid}/window`)];
    this.firstFree = true; // the startup window can be reused as tab 0
  }

  async newTab() {
    if (this.firstFree) { this.firstFree = false; return 0; }
    const w = await this.wd('POST', `/session/${this.sid}/window/new`, { type: 'tab' });
    this.handles.push(w.handle);
    return this.handles.length - 1;
  }

  async focus(i) {
    if (this.current !== i) {
      await this.wd('POST', `/session/${this.sid}/window`, { handle: this.handles[i] });
      this.current = i;
    }
  }

  async closeTab(i) {
    if (!this.handles[i]) return;
    const open = this.handles.filter(Boolean).length;
    if (open <= 1) { // keep the session alive: blank the last tab instead of closing it
      await this.focus(i);
      await this.wd('POST', `/session/${this.sid}/url`, { url: 'about:blank' }).catch(() => {});
      return;
    }
    await this.focus(i);
    await this.wd('DELETE', `/session/${this.sid}/window`).catch(() => {});
    this.handles[i] = null;
    this.current = undefined;
    // WebDriver has no current window after a close; switch to a surviving one.
    const next = this.handles.findIndex(Boolean);
    if (next > -1) await this.focus(next).catch(() => {});
  }

  async goto(i, url, timeoutMs) {
    await this.focus(i);
    await this.wd('POST', `/session/${this.sid}/timeouts`, { pageLoad: timeoutMs }).catch(() => {});
    await this.wd('POST', `/session/${this.sid}/url`, { url });
  }

  async eval(i, fnSource) {
    await this.focus(i);
    return this.wd('POST', `/session/${this.sid}/execute/sync`, { script: fnSource, args: [] });
  }

  // True if the engine still answers WebDriver promptly (a frozen engine does not).
  async healthy() {
    try {
      const res = await fetch(`http://127.0.0.1:${this.port}/session/${this.sid}/window/handles`, { signal: AbortSignal.timeout(10000) });
      return res.ok;
    } catch { return false; }
  }

  async click(i, selector) {
    await this.focus(i);
    const el = await this.wd('POST', `/session/${this.sid}/element`, { using: 'css selector', value: selector });
    const id = Object.values(el)[0];
    await this.wd('POST', `/session/${this.sid}/element/${id}/click`, {});
  }

  async screenshot(i, file) {
    await this.focus(i);
    const b64 = await this.wd('GET', `/session/${this.sid}/screenshot`);
    fs.writeFileSync(file, Buffer.from(b64, 'base64'));
  }

  async stop() {
    try { await this.wd('DELETE', `/session/${this.sid}`); } catch {}
    await sleep(500);
    // In multiprocess mode content processes outlive the parent, so kill the whole tree.
    try { spawnSync('taskkill', ['/PID', String(this.proc.pid), '/T', '/F'], { stdio: 'ignore' }); } catch {}
  }
}

module.exports = { ServoDriver, SERVO_EXE };
