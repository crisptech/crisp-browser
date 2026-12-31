// Times things the recording for the compiler leaves out (train\rare.html), for the engine next to TRIAL_CRISP_EXE.
//   node rare-speed.js <port> <file for the result>     (run it through quiet.ps1: rare-speed.ps1)
const fs = require('fs'), path = require('path'), { spawn } = require('child_process');
const { makeDriver } = require('./drivers');
const [port, out] = process.argv.slice(2);
(async () => {
  const d = makeDriver('crisp', { port: +port, filters: false }); let server;
  await d.start();
  try {
    server = spawn(process.execPath, [path.join(__dirname, 'serve.js'), path.join(__dirname, 'train')]);
    const web = await new Promise(r => server.stdout.once('data', b => r(String(b).trim())));
    const i = await d.newTab(); await d.goto(i, `http://127.0.0.1:${web}/rare.html`, 60000);
    const end = Date.now() + 120000; let r;
    while (!r && Date.now() < end) { await new Promise(s => setTimeout(s, 1000)); r = await d.eval(i, 'return window.results').catch(() => 0); }
    fs.writeFileSync(out, JSON.stringify(r || {}, null, 1)); console.log(r ? 'done' : 'NO RESULT');
  } finally { await d.stop(); server?.kill(); }
  process.exit(0);
})().catch(e => { console.error(e); process.exit(1); });
