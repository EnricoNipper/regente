#!/usr/bin/env node
// Ponte de desenvolvimento: serve a pasta ui/ num navegador comum e liga a página ao
// daemon (socket Unix) por SSE (/events) e POST (/send). Só escuta em 127.0.0.1.
// Uso: node tools/devbridge.mjs [porta]   (respeita REGENTE_HOME / REGENTE_SOCKET)
import http from 'node:http';
import net from 'node:net';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const uiDir = path.resolve(here, '..', 'ui');
const port = Number(process.argv[2] || 7788);

function socketPath() {
  if (process.env.REGENTE_SOCKET) return process.env.REGENTE_SOCKET;
  if (process.env.REGENTE_HOME) return path.join(process.env.REGENTE_HOME, 'run', 'regente.sock');
  return path.join(process.env.XDG_RUNTIME_DIR || '/tmp', 'regente', 'regente.sock');
}

const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png' };
const clients = new Set();
let sock = null, buf = '';

function broadcast(obj) {
  const data = `data: ${JSON.stringify(obj)}\n\n`;
  for (const res of clients) res.write(data);
}

function connect() {
  sock = net.createConnection(socketPath());
  sock.setEncoding('utf8');
  sock.on('connect', () => broadcast({ kind: 'daemon', ok: true }));
  sock.on('data', chunk => {
    buf += chunk;
    let i;
    const lines = [];
    while ((i = buf.indexOf('\n')) >= 0) { lines.push(buf.slice(0, i)); buf = buf.slice(i + 1); }
    if (lines.length) broadcast({ kind: 'lines', lines });
  });
  const retry = () => { sock = null; broadcast({ kind: 'daemon', ok: false }); setTimeout(connect, 600); };
  sock.on('error', () => {});
  sock.on('close', retry);
}
connect();

http.createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname === '/wallpaper') {
    // same lookup as the app: GNOME dark wallpaper first, then the light one
    for (const key of ['picture-uri-dark', 'picture-uri']) {
      try {
        const uri = execFileSync('gsettings', ['get', 'org.gnome.desktop.background', key]).toString().trim().replace(/^'|'$/g, '');
        if (!uri.startsWith('file://')) continue;
        const f = decodeURIComponent(uri.slice(7));
        const type = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp' }[path.extname(f).toLowerCase()];
        if (!type) continue;
        const body = fs.readFileSync(f);
        res.writeHead(200, { 'content-type': type });
        return res.end(body);
      } catch {}
    }
    try {
      const m = /Path\("([^"]+)"\)/.exec(fs.readFileSync(path.join(os.homedir(), '.config/cosmic/com.system76.CosmicBackground/v1/all'), 'utf8'));
      const type = m && { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp' }[path.extname(m[1]).toLowerCase()];
      if (type) { const body = fs.readFileSync(m[1]); res.writeHead(200, { 'content-type': type }); return res.end(body); }
    } catch {}
    res.writeHead(404); return res.end('no wallpaper');
  }
  if (url.pathname === '/events') {
    res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache', Connection: 'keep-alive' });
    res.write(`data: ${JSON.stringify({ kind: 'daemon', ok: !!(sock && !sock.connecting) })}\n\n`);
    clients.add(res);
    req.on('close', () => clients.delete(res));
    return;
  }
  if (url.pathname === '/send' && req.method === 'POST') {
    let body = '';
    req.on('data', c => (body += c));
    req.on('end', () => { if (sock) sock.write(body.trim() + '\n'); res.end('ok'); });
    return;
  }
  const rel = url.pathname === '/' ? 'index.html' : url.pathname.slice(1);
  const file = path.resolve(uiDir, rel);
  if (!file.startsWith(uiDir)) { res.writeHead(403).end(); return; }
  fs.readFile(file, (err, data) => {
    if (err) { res.writeHead(404).end('not found'); return; }
    res.writeHead(200, { 'Content-Type': MIME[path.extname(file)] || 'application/octet-stream' });
    res.end(data);
  });
}).listen(port, '127.0.0.1', () => console.log(`devbridge: http://127.0.0.1:${port} → ${socketPath()} (${os.hostname()})`));
