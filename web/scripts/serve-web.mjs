// Tiny static server for web/dist. No dependency.
// Usage: node web/scripts/serve-web.mjs [port]

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const DIST = path.resolve(here, "..", "dist");

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".wasm": "application/wasm",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".ttf": "font/ttf",
  ".ember": "application/json; charset=utf-8",
  ".txt": "text/plain; charset=utf-8",
  ".md": "text/plain; charset=utf-8",
};

// `options.coopCoep` adds Cross-Origin-Opener-Policy and Cross-Origin-Embedder-Policy
// headers so the page is cross-origin isolated and SharedArrayBuffer exists (needed
// only for a threaded wasm solver; GitHub Pages cannot send these headers).
export function createStaticServer(root = DIST, options = {}) {
  const isolation = options.coopCoep
    ? {
        "cross-origin-opener-policy": "same-origin",
        "cross-origin-embedder-policy": "require-corp",
        "cross-origin-resource-policy": "same-origin",
      }
    : {};
  return http.createServer((req, res) => {
    try {
      const url = new URL(req.url, "http://localhost");
      let rel = decodeURIComponent(url.pathname);
      if (rel.endsWith("/")) rel += "index.html";
      const file = path.normalize(path.join(root, rel));
      if (!file.startsWith(root)) { res.writeHead(403); res.end("forbidden"); return; }
      if (!fs.existsSync(file) || !fs.statSync(file).isFile()) {
        // Project-style fallback: a directory without the trailing slash.
        res.writeHead(404, { "content-type": "text/plain", ...isolation });
        res.end("not found: " + rel);
        return;
      }
      const type = MIME[path.extname(file).toLowerCase()] || "application/octet-stream";
      const stat = fs.statSync(file);
      res.writeHead(200, { "content-type": type, "content-length": stat.size, "cache-control": "no-store", ...isolation });
      fs.createReadStream(file).pipe(res);
    } catch (err) {
      res.writeHead(500, { "content-type": "text/plain", ...isolation });
      res.end("server error: " + err.message);
    }
  });
}

export function startServer(port = 0, root = DIST, options = {}) {
  const server = createStaticServer(root, options);
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => resolve({ server, port: server.address().port }));
  });
}

const invoked = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invoked) {
  const args = process.argv.slice(2);
  const coopCoep = args.includes("--coop-coep");
  const port = Number(args.find((arg) => !arg.startsWith("--"))) || 4173;
  if (!fs.existsSync(path.join(DIST, "index.html"))) {
    console.error("web/dist is missing. Run: node web/scripts/build-web.mjs");
    process.exit(1);
  }
  startServer(port, DIST, { coopCoep }).then(({ server }) => {
    console.log(`Muslin Web: http://127.0.0.1:${server.address().port}/ (serving ${DIST}${coopCoep ? ", COOP/COEP headers on" : ""})`);
  });
}
