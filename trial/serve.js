'use strict';
// Serves one folder on 127.0.0.1 for the shell test scripts, so test pages show an
// http://127.0.0.1 address instead of a file path in the user's folder.
// Usage: node serve.js <folder> [log file]   Prints the port on the first line; ends when stdin
// closes. With a log file, every requested path is appended to it, one per line.
// /to/<port>/<path> sends the browser to another port (another site); ?open lets pages of other sites read the file.
const http = require('http');
const fs = require('fs');
const path = require('path');

const dir = path.resolve(process.argv[2] || '.');
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.txt': 'text/plain', '.mp4': 'video/mp4', '.webm': 'video/webm' };

const log = process.argv[3];
const server = http.createServer((req, res) => {
  if (log) fs.appendFileSync(log, req.url + '\n');
  const to = /^\/to\/(\d+)\/(.*)$/.exec(req.url);
  if (to) { res.writeHead(302, { Location: `http://127.0.0.1:${to[1]}/${to[2]}`, 'Access-Control-Allow-Origin': '*' }); res.end(); return; }
  const name = decodeURIComponent(new URL(req.url, 'http://x').pathname).replace(/^\/+/, '') || 'index.html';
  const file = path.resolve(dir, name);
  if (!file.startsWith(dir + path.sep) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
    res.writeHead(404); res.end('not found'); return;
  }
  const open = req.url.includes('?open') ? { 'Access-Control-Allow-Origin': '*' } : {};
  res.writeHead(200, { 'Content-Type': types[path.extname(file)] || 'application/octet-stream', ...open });
  fs.createReadStream(file).pipe(res);
});
// Browsers refuse some ports up to 10080 (6667, for example), and Windows may hand those out.
const listen = () => server.listen(0, '127.0.0.1', () => {
  const { port } = server.address();
  if (port > 10080) console.log(port); else server.close(listen);
});
listen();
process.stdin.on('end', () => process.exit(0));
process.stdin.on('error', () => process.exit(0));
process.stdin.resume();
