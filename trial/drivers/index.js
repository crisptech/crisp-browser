const { PlaywrightDriver } = require('./playwright');
const { ServoDriver } = require('./servo');

function makeDriver(engine, opts = {}) {
  if (engine === 'brave' || engine === 'webkit') return new PlaywrightDriver(engine);
  if (engine === 'servo') return new ServoDriver(opts);
  throw new Error(`unknown engine: ${engine} (use brave, webkit or servo)`);
}

module.exports = { makeDriver };
