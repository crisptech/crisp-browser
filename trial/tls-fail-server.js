// Servers on 127.0.0.1 whose secure connection fails, each in its own way. Prints one line of JSON: {name: port}.
// Usage: node tls-fail-server.js. Ends when its standard input closes.
const net = require('net');

const alert = (code) => Buffer.from([0x15, 3, 3, 0, 2, 2, code]);
const kinds = {
  // The site hangs up or is cut off.
  'reset': (s) => s.once('data', () => s.resetAndDestroy()),
  'closed': (s) => s.once('data', () => s.end()),
  'closed at once': (s) => s.end(),
  'cut off in its answer': (s) => s.once('data', () => s.end(Buffer.from([0x16, 3, 3, 0, 80, 2, 0, 0, 76, 3, 3]))),
  // The site answers, but cannot or will not make a connection that Crisp accepts.
  'refuses the version': (s) => s.once('data', () => s.end(alert(70))),
  'no cipher in common': (s) => s.once('data', () => s.end(alert(40))),
  'offers TLS 1.0': (s) => s.once('data', () => s.end(Buffer.concat([Buffer.from([0x16, 3, 1, 0, 42, 2, 0, 0, 38, 3, 1]), Buffer.alloc(32, 7), Buffer.from([0, 0, 0x2f, 0])]))),
  'answers without encryption': (s) => s.once('data', () => s.end('HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n')),
};

const ports = {};
const names = Object.keys(kinds);
const start = (i) => {
  if (i === names.length) return console.log(JSON.stringify(ports));
  const server = net.createServer((s) => { s.on('error', () => {}); kinds[names[i]](s); });
  server.listen(0, '127.0.0.1', () => {
    const { port } = server.address();
    // Browsers refuse some low ports, and this PC hands them out (see serve.js).
    if (port <= 10080) { server.close(); return start(i); }
    ports[names[i]] = port; start(i + 1);
  });
};
start(0);
process.stdin.on('end', () => process.exit()).resume();
