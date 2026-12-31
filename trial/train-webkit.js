// Drives the recording engine through the work that the compiler should tune for (see train-webkit.ps1).
//   node train-webkit.js <folder for the recordings> <speedometer | page | sites-1 | sites-2 | sites-3>
// At the end a file named "write" asks every process of this browser to save what it counted.
const fs = require('fs'), path = require('path'), { spawn, execFileSync } = require('child_process');
const { makeDriver } = require('./drivers');
const [folder, part] = process.argv.slice(2);
const sleep = ms => new Promise(r => setTimeout(r, ms));
// Public pages without a sign-in, a robot check or Google. The rest of the site list stays for measuring.
const SITES = ['https://en.wikipedia.org/wiki/Web_browser', 'https://www.bbc.com/news', 'https://www.npr.org/', 'https://www.theguardian.com/international',
  'https://developer.mozilla.org/en-US/docs/Web/HTML', 'https://docs.python.org/3/', 'https://duckduckgo.com/', 'https://news.ycombinator.com/',
  'https://meta.discourse.org/', 'https://github.com/crisptech/crisp-browser', 'https://codepen.io/pen/', 'https://www.openstreetmap.org/',
  'https://excalidraw.com/', 'https://www.figma.com/', 'https://www.notion.so/'];

(async () => {
  process.env.PGO_TRAINING_FOLDER = folder;
  // Compiling the block lists once per new profile would outweigh the benchmark's own work.
  const d = makeDriver('crisp', { port: 7480 + ['speedometer', 'page', 'sites-1', 'sites-2', 'sites-3'].indexOf(part), filters: part !== 'speedometer' });
  let server;
  await d.start();
  try {
    const i = await d.newTab();
    if (part === 'speedometer') {
      await d.goto(i, 'https://browserbench.org/Speedometer3.1/?iterationCount=10&startAutomatically', 90000);
      const end = Date.now() + 400000; let score;
      while (!score && Date.now() < end) { await sleep(3000); score = await d.eval(i, `return /valid/.test(document.getElementById('summary')?.className) && document.getElementById('result-number').textContent`).catch(() => null); }
      console.log(part, 'score while recording', score);
    } else if (part === 'page') {
      const site = path.join(__dirname, 'tmp', 'train-site');
      fs.mkdirSync(path.join(site, 'media'), { recursive: true });
      fs.copyFileSync(path.join(__dirname, 'train', 'index.html'), path.join(site, 'index.html'));
      for (const f of ['colors.mp4', 'colors.webm', 'moving-1080p.mp4']) fs.copyFileSync(path.join(__dirname, 'media', f), path.join(site, 'media', f));
      server = spawn(process.execPath, [path.join(__dirname, 'serve.js'), site]);
      const port = await new Promise(r => server.stdout.once('data', b => r(String(b).trim())));
      for (let round = 0; round < 2; round++) {
        await d.goto(i, `http://127.0.0.1:${port}/?round${round}`, 60000);
        const end = Date.now() + 180000; let s;
        while (Date.now() < end) { await sleep(1000); s = await d.eval(i, 'return { title: document.title, failed: window.failed }').catch(() => ({})); if (s.title === 'trained') break; }
        console.log(part, 'round', round, JSON.stringify(s));
      }
    } else {
      const lane = +part.slice(-1) - 1;
      for (const url of SITES.filter((_, k) => k % 3 === lane)) {
        try {
          await d.goto(i, url, 45000); await sleep(6000);
          for (let y = 0; y < 12; y++) { await d.eval(i, 'scrollBy(0, 400); return 1'); await sleep(250); }
          console.log(part, 'ok', url);
        } catch (e) { console.log(part, 'FAILED', url, String(e.message).slice(0, 100)); }
      }
    }
    // Ask, then wait until every process that started has saved both of its DLLs or is gone.
    fs.writeFileSync(path.join(folder, 'write'), '');
    const family = execFileSync('powershell', ['-NoProfile', '-Command', `Get-CimInstance Win32_Process -Filter 'ParentProcessId=${d.rootPid}' | % ProcessId`], { encoding: 'utf8' }).split(/\s+/).filter(Boolean);
    const want = [String(d.rootPid), ...family]; const end = Date.now() + 90000; let missing = want;
    while (missing.length && Date.now() < end) { await sleep(500); missing = want.filter(p => !['jsc', 'webkit'].every(n => fs.existsSync(path.join(folder, `${p}-${n}.done`)))); }
    console.log(part, 'recordings', fs.readdirSync(folder).filter(f => f.endsWith('.done')).length, 'of processes still open', want.length, 'missing', missing.join(' ') || 'none');
  } finally { await d.stop(); server?.kill(); }
  process.exit(0);
})().catch(e => { console.error(part, e); process.exit(1); });
