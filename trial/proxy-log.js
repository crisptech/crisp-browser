'use strict';
// Dependency-free forward proxy that logs which hosts are contacted.
// Usage: node proxy-log.js --port 8899 --out results/traffic.jsonl
// CONNECT is tunnelled without TLS interception; plain HTTP is forwarded.
const http = require('http');
const net = require('net');
const { URL } = require('url');
const fs = require('fs');
const path = require('path');

function arg(name, def) {
  const i = process.argv.indexOf('--' + name);
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : def;
}
const port = parseInt(arg('port', '8899'), 10);
const out = arg('out', 'results/traffic.jsonl');
fs.mkdirSync(path.dirname(path.resolve(out)), { recursive: true });

const hosts = new Set();
let total = 0;
// Bytes received from servers (page weight as seen on the wire, TLS included).
let bytesDown = 0;
const bytesByHost = {};
function addBytes(host, n) { bytesDown += n; bytesByHost[host] = (bytesByHost[host] || 0) + n; }

function record(method, host, p) {
  total++;
  const line = { ts: new Date().toISOString(), method, host, port: p };
  fs.appendFileSync(out, JSON.stringify(line) + '\n');
  if (!hosts.has(host)) {
    hosts.add(host);
    console.log(host);
  }
}

function splitHostPort(s, defPort) {
  // handles [v6]:port and host:port
  let m = /^\[(.+)\](?::(\d+))?$/.exec(s);
  if (m) return { host: m[1], port: m[2] ? parseInt(m[2], 10) : defPort };
  const i = s.lastIndexOf(':');
  if (i > 0 && s.indexOf(':') === i) return { host: s.slice(0, i), port: parseInt(s.slice(i + 1), 10) || defPort };
  return { host: s, port: defPort };
}

const server = http.createServer((req, res) => {
  let u;
  try { u = new URL(req.url); } catch (e) {
    res.writeHead(400); res.end('bad request'); return;
  }
  const p = u.port ? parseInt(u.port, 10) : 80;
  record(req.method, u.hostname, p);
  const headers = Object.assign({}, req.headers);
  delete headers['proxy-connection'];
  const up = http.request({
    host: u.hostname, port: p, method: req.method,
    path: u.pathname + u.search, headers,
  }, (ur) => {
    res.writeHead(ur.statusCode, ur.headers);
    ur.on('data', (c) => addBytes(u.hostname, c.length));
    ur.pipe(res);
  });
  up.on('error', () => { if (!res.headersSent) res.writeHead(502); res.end(); });
  req.pipe(up);
});

server.on('connect', (req, clientSocket, head) => {
  const t = splitHostPort(req.url, 443);
  record('CONNECT', t.host, t.port);
  const upstream = net.connect(t.port, t.host, () => {
    clientSocket.write('HTTP/1.1 200 Connection Established\r\n\r\n');
    if (head && head.length) upstream.write(head);
    upstream.on('data', (c) => addBytes(t.host, c.length));
    upstream.pipe(clientSocket);
    clientSocket.pipe(upstream);
  });
  upstream.on('error', () => { try { clientSocket.end('HTTP/1.1 502 Bad Gateway\r\n\r\n'); } catch (e) {} });
  clientSocket.on('error', () => upstream.destroy());
});

let done = false;
function finish() {
  if (done) return;
  done = true;
  fs.appendFileSync(out, JSON.stringify({ summary: true, uniqueHosts: Array.from(hosts), total, bytesDown, bytesByHost }) + '\n');
  process.exit(0);
}
process.on('SIGINT', finish);
process.on('SIGTERM', finish);
// Windows cannot deliver signals to a background process, so typing "quit" on stdin also ends cleanly.
process.stdin.on('data', (d) => { if (/quit/i.test(String(d))) finish(); });
process.stdin.on('error', () => {});

server.listen(port, '127.0.0.1', () => {
  console.error('proxy-log listening on 127.0.0.1:' + port + ', writing ' + out);
});
