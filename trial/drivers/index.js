const { ServoDriver } = require('./servo');
const { CrispDriver } = require('./crisp');
const { BraveDriver } = require('./brave');

function makeDriver(engine, opts = {}) {
  if (engine === 'brave') return new BraveDriver(opts);
  // Loaded only when needed: the others run without Playwright.
  if (engine === 'webkit') return new (require('./playwright').PlaywrightDriver)(engine);
  if (engine === 'servo') return new ServoDriver(opts);
  if (engine === 'crisp') return new CrispDriver(opts);
  throw new Error(`unknown engine: ${engine} (use brave, webkit, servo or crisp)`);
}

module.exports = { makeDriver };
