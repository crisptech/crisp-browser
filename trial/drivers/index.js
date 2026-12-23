const { ServoDriver } = require('./servo');
const { CrispDriver } = require('./crisp');

function makeDriver(engine, opts = {}) {
  // Loaded only when needed: Crisp and Servo run without Playwright.
  if (engine === 'brave' || engine === 'webkit') return new (require('./playwright').PlaywrightDriver)(engine);
  if (engine === 'servo') return new ServoDriver(opts);
  if (engine === 'crisp') return new CrispDriver(opts);
  throw new Error(`unknown engine: ${engine} (use brave, webkit, servo or crisp)`);
}

module.exports = { makeDriver };
