// Driver for Crisp itself, through the test-only control port of a crisp.exe built with
// `cargo build --release -p crisp-shell --features automation --target-dir target\automation`
// (crates/crisp-shell/src/automation.rs). Release builds and the zip have no such port.
// Crisp runs with a throwaway profile and the filter lists the zip ships (third_party\filters),
// so pages are blocked as a user's would be. One tab: each site loads in it, then about:blank.
const { spawn, spawnSync } = require('child_process');
const net = require('net');
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');
const REPO = path.resolve(ROOT, '..');
// TRIAL_CRISP_EXE runs another such build, for comparisons (it uses the WebKit next to it).
const CRISP_EXE = process.env.TRIAL_CRISP_EXE || path.join(REPO, 'target', 'automation', 'release', 'crisp.exe');

const sleep = ms => new Promise(r => setTimeout(r, ms));

class CrispDriver {
  constructor(opts = {}) {
    this.filters = opts.filters !== false;
    this.port = opts.port || +process.env.TRIAL_CRISP_PORT || 7112;
    this.env = opts.env || {};
    this.stdio = opts.stdio || 'ignore';
  }

  async start() {
    if (!fs.existsSync(CRISP_EXE)) throw new Error(`no ${CRISP_EXE}: build it with --features automation (see trial/drivers/crisp.js)`);
    const profile = path.join(ROOT, 'profiles', `crisp-${Date.now()}-${this.port}`);
    fs.mkdirSync(profile, { recursive: true });
    const filterDir = path.join(REPO, 'third_party', 'filters');
    const filters = this.filters && fs.existsSync(filterDir) ? fs.readdirSync(filterDir).filter(f => f.endsWith('.txt')).flatMap(f => ['--filters', path.join(filterDir, f)]) : [];
    const env = { ...process.env, CRISP_AUTOMATION_PORT: String(this.port) };
    for (const k of Object.keys(env)) if (k.startsWith('CRISP_') && k !== 'CRISP_AUTOMATION_PORT') delete env[k];
    Object.assign(env, this.env);
    this.proc = spawn(CRISP_EXE, ['--profile', profile, ...filters, ...(process.env.TRIAL_CRISP_ARGS || '').split(' ').filter(Boolean)], { env, stdio: this.stdio });
    this.rootPid = this.proc.pid;
    const deadline = Date.now() + 60000;
    let state = '';
    while (Date.now() < deadline) {
      try { state = await this.request('PING', '', 5000); if (state === 'ready') return; } catch { this.close(); }
      await sleep(500);
    }
    throw new Error(`crisp did not get ready (last answer: ${state || 'none'})`);
  }

  close() {
    if (this.sock) { this.sock.destroy(); this.sock = null; }
  }

  connect() {
    if (this.sock) return Promise.resolve();
    return new Promise((resolve, reject) => {
      const s = net.connect(this.port, '127.0.0.1');
      s.once('connect', () => { this.sock = s; this.buf = Buffer.alloc(0); s.on('data', d => { this.buf = Buffer.concat([this.buf, d]); if (this.waiter) this.waiter(); }); s.on('close', () => { if (this.sock === s) this.sock = null; }); resolve(); });
      s.once('error', reject);
    });
  }

  // One request at a time: `<CMD> <len>\n<payload>`, answer `OK|ERR <len>\n<text>` (lengths in bytes).
  async request(cmd, payload, timeoutMs = 50000) {
    while (this.busy) await sleep(10);
    this.busy = true;
    try {
      await this.connect();
      const body = Buffer.from(payload, 'utf8');
      this.sock.write(Buffer.concat([Buffer.from(`${cmd} ${body.length}\n`), body]));
      const deadline = Date.now() + timeoutMs;
      for (;;) {
        const nl = this.buf.indexOf(10);
        if (nl > -1) {
          const [status, len] = this.buf.subarray(0, nl).toString().split(' ');
          const n = Number(len);
          if (this.buf.length >= nl + 1 + n) {
            const text = this.buf.subarray(nl + 1, nl + 1 + n).toString('utf8');
            this.buf = this.buf.subarray(nl + 1 + n);
            if (status !== 'OK') throw new Error(`crisp ${cmd}: ${text}`);
            return text;
          }
        }
        if (!this.sock) throw new Error(`crisp ${cmd}: connection closed`);
        if (Date.now() > deadline) { this.close(); throw new Error(`crisp ${cmd}: no answer in ${timeoutMs} ms`); }
        await new Promise(r => { this.waiter = r; setTimeout(r, 200); });
        this.waiter = null;
      }
    } finally { this.busy = false; }
  }

  async newTab() { return 0; }

  async closeTab() { await this.request('LOAD', 'about:blank').catch(() => {}); await sleep(300); }

  // Waits like Playwright's goto with waitUntil 'domcontentloaded'.
  async goto(i, url, timeoutMs) {
    await this.request('LOAD', url);
    const deadline = Date.now() + timeoutMs;
    let last = '';
    while (Date.now() < deadline) {
      await sleep(250);
      try {
        const [href, state] = JSON.parse(await this.request('EVAL', 'JSON.stringify([location.href, document.readyState])', 10000));
        last = `${href} ${state}`;
        if (!href.startsWith('about:') && state !== 'loading') return;
      } catch (e) { last = String(e.message || e); }
    }
    throw new Error(`Timeout ${timeoutMs}ms exceeded (last: ${last.slice(0, 120)})`);
  }

  async eval(i, fnSource) {
    return JSON.parse(await this.request('EVAL', `JSON.stringify((function(){${fnSource}})())`));
  }

  async click(i, selector) {
    const ok = await this.eval(i, `const el = document.querySelector(${JSON.stringify(selector)}); if (!el) return false; el.click(); return true;`);
    if (!ok) throw new Error(`no element ${selector}`);
  }

  async healthy() {
    try { await this.request('PING', '', 10000); return true; } catch { return false; }
  }

  // PrintWindow of the browser window (window only, never the screen).
  async screenshot(i, file) {
    const ps = `
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class CS { [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; } [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f); [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[CS]::SetProcessDPIAware() | Out-Null
$h = (Get-Process -Id ${this.rootPid}).MainWindowHandle
$r = New-Object CS+R; [CS]::GetWindowRect($h, [ref]$r) | Out-Null
$b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
$g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [CS]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
$b.Save($env:CRISP_SHOT_FILE); $b.Dispose()`;
    const r = spawnSync('powershell', ['-NoProfile', '-Command', ps], { env: { ...process.env, CRISP_SHOT_FILE: file }, encoding: 'utf8', timeout: 30000 });
    if (r.status !== 0 || !fs.existsSync(file)) throw new Error(`screenshot failed: ${(r.stderr || '').slice(0, 150)}`);
  }

  async stop() {
    this.close();
    try { spawnSync('taskkill', ['/PID', String(this.proc.pid), '/T', '/F'], { stdio: 'ignore' }); } catch {}
    await sleep(500);
  }
}

module.exports = { CrispDriver, CRISP_EXE };
