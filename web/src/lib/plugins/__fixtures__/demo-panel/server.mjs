// @ts-nocheck
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const args = process.argv.slice(2);
const portIndex = args.indexOf('--port');
const port = Number(portIndex >= 0 ? args[portIndex + 1] : process.env.WICK_PLUGIN_PORT ?? 0);
const panelJs = readFileSync(new URL('./panel.mjs', import.meta.url), 'utf8');
const panelCss = readFileSync(new URL('./panel.css', import.meta.url), 'utf8');

const server = createServer((req, res) => {
  const path = new URL(req.url ?? '/', 'http://127.0.0.1').pathname;
  if (path === '/health') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end('{"ok":true}');
    return;
  }
  if (path === '/ui/panel.mjs') {
    res.writeHead(200, { 'content-type': 'text/javascript; charset=utf-8' });
    res.end(panelJs);
    return;
  }
  if (path === '/ui/panel.css') {
    res.writeHead(200, { 'content-type': 'text/css; charset=utf-8' });
    res.end(panelCss);
    return;
  }
  res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
  res.end('not found');
});

server.listen(port, '127.0.0.1');
