// Driver for engines Playwright can control: Brave (as a Chromium build) and WebKit.
// launchServer gives us the real browser process so RAM and sandbox can be measured,
// and it always uses a fresh temporary profile, so no real profile is ever opened.
const path = require('path');
const ROOT = path.resolve(__dirname, '..');
process.env.PLAYWRIGHT_BROWSERS_PATH = path.join(ROOT, 'engines', 'pw');
const pw = require('playwright');

const BRAVE_EXE = 'C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe';

class PlaywrightDriver {
  constructor(engine) {
    this.engine = engine;
    this.pages = [];
  }

  async start() {
    const type = this.engine === 'webkit' ? pw.webkit : pw.chromium;
    const opts = { headless: false };
    if (this.engine === 'brave') {
      opts.executablePath = BRAVE_EXE;
      opts.chromiumSandbox = true; // Playwright disables the Chromium sandbox by default; real Brave runs with it on
    }
    this.server = await type.launchServer(opts);
    this.rootPid = this.server.process().pid;
    this.browser = await type.connect(this.server.wsEndpoint());
    this.context = await this.browser.newContext({ viewport: { width: 1280, height: 800 } });
  }

  async newTab() {
    const page = await this.context.newPage();
    this.pages.push(page);
    return this.pages.length - 1;
  }

  async closeTab(i) {
    const page = this.pages[i];
    if (page && !page.isClosed()) await page.close();
    this.pages[i] = null;
  }

  async goto(i, url, timeoutMs) {
    await this.pages[i].goto(url, { waitUntil: 'domcontentloaded', timeout: timeoutMs });
  }

  // fnSource is the text of a function body that returns a JSON-able value.
  async eval(i, fnSource) {
    return this.pages[i].evaluate(new Function(fnSource));
  }

  async healthy() {
    return this.browser.isConnected();
  }

  async click(i, selector) {
    await this.pages[i].click(selector, { timeout: 5000 });
  }

  async screenshot(i, file) {
    await this.pages[i].screenshot({ path: file, timeout: 15000 });
  }

  async stop() {
    try { await this.browser.close(); } catch {}
    try { await this.server.close(); } catch {}
  }
}

module.exports = { PlaywrightDriver, BRAVE_EXE };
