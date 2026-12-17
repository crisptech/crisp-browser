const { PlaywrightDriver } = require('./playwright');
const { ServoDriver } = require('./servo');
const { CrispDriver } = require('./crisp');

function makeDriver(engine, opts = {}) {
  if (engine === 'brave' || engine === 'webkit') return new PlaywrightDriver(engine);
  if (engine === 'servo') return new ServoDriver(opts);
  if (engine === 'crisp') return new CrispDriver(opts);
  throw new Error(`unknown engine: ${engine} (use brave, webkit, servo or crisp)`);
}

module.exports = { makeDriver };
