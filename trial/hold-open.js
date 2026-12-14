// Opens an engine on one page and keeps it open so outside tools can inspect it.
// node hold-open.js <brave|webkit|servo> <url> <pidFile> [seconds]
// Writes the browser's root PID to pidFile once the page has loaded, then waits.
const fs = require('fs');
const { makeDriver } = require('./drivers');

(async () => {
  const [engine, url, pidFile, secs = '90'] = process.argv.slice(2);
  const d = makeDriver(engine, { port: 7666 });
  await d.start();
  const t = await d.newTab();
  await d.goto(t, url, 30000).catch(() => {});
  await new Promise(r => setTimeout(r, 5000));
  fs.writeFileSync(pidFile, String(d.rootPid));
  await new Promise(r => setTimeout(r, Number(secs) * 1000));
  await d.stop();
})().catch(e => { console.error(e); process.exit(1); });
