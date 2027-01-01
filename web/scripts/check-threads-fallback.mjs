// Real-browser check of the solver thread-mode detection and the hosted-style
// fallback (WebAssembly solver wasm is single-threaded).
//
// Serves the worktree `web/` folder with web/scripts/serve-web.mjs twice:
//   1. without COOP/COEP headers (the hosted GitHub Pages situation):
//      SharedArrayBuffer is absent, crossOriginIsolated is false, the page
//      reports single-thread and names the reason.
//   2. with COOP/COEP headers (serve-web.mjs --coop-coep / opt-in here):
//      SharedArrayBuffer exists and crossOriginIsolated is true, but no
//      threaded wasm solver is shipped, so the page still reports
//      single-thread and names that reason, and the planned worker pool for
//      a future threaded build is reported from hardwareConcurrency.
// Usage: node web/scripts/check-threads-fallback.mjs

import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createStaticServer } from "./serve-web.mjs";
import { detectSolverThreads, planWorkerPool, THREADS_MAX_WORKERS } from "../src/threads.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const WEB_ROOT = path.resolve(here, "..");
let failures = 0;
function check(name, ok, detail) {
  if (!ok) failures += 1;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? `  [${detail}]` : ""}`);
}
function listen(options) {
  const server = createStaticServer(WEB_ROOT, options);
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => resolve({ server, port: server.address().port }));
  });
}
function get(port, urlPath, method = "GET") {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port, path: urlPath, method }, (res) => {
      const chunks = [];
      res.on("data", (c) => chunks.push(c));
      res.on("end", () => resolve({ status: res.statusCode, headers: res.headers, body: Buffer.concat(chunks).toString() }));
    });
    req.on("error", reject);
    req.end();
  });
}

// Pure detection logic (Node has no browser globals for these):
{
  const noSab = detectSolverThreads({ navigator: { hardwareConcurrency: 8 } });
  check("node: no SharedArrayBuffer -> single-thread", noSab.mode === "single-thread" && noSab.threads === 1 && noSab.sharedArrayBuffer === false, noSab.reason);
  const isolatedOnly = detectSolverThreads({ navigator: { hardwareConcurrency: 8 }, SharedArrayBuffer: function () {}, crossOriginIsolated: true });
  check("node: isolated but no threaded wasm -> single-thread", isolatedOnly.mode === "single-thread" && isolatedOnly.reason.includes("no threaded wasm"), isolatedOnly.reason);
  const multi = detectSolverThreads({ navigator: { hardwareConcurrency: 8 }, SharedArrayBuffer: function () {}, crossOriginIsolated: true }, { threadedWasm: true });
  check("node: isolated + threaded wasm -> multi-thread pool from hardwareConcurrency", multi.mode === "multi-thread" && multi.workers === 7 && multi.threads === 8, `workers ${multi.workers} threads ${multi.threads}`);
  const two = detectSolverThreads({ navigator: { hardwareConcurrency: 2 }, SharedArrayBuffer: function () {}, crossOriginIsolated: true }, { threadedWasm: true });
  check("node: 2 cores -> 1 worker + main = 2 threads", two.workers === 1 && two.threads === 2, `workers ${two.workers}`);
  const one = detectSolverThreads({ navigator: { hardwareConcurrency: 1 }, SharedArrayBuffer: function () {}, crossOriginIsolated: true }, { threadedWasm: true });
  check("node: 1 core -> single-thread", one.mode === "single-thread" && one.reason.includes("hardwareConcurrency below 2"), one.reason);
  check("node: pool plan 1,2,4,8,16 -> 1,1,3,7,7", [1, 2, 4, 8, 16].map(planWorkerPool).join(",") === "1,1,3,7,7" && THREADS_MAX_WORKERS === 7, [1, 2, 4, 8, 16].map(planWorkerPool).join(","));
}

// Browser part: headers and page detection.
let browser;
try {
  const { chromium } = await import("playwright");
  browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  for (const [label, options, expectIsolated] of [["hosted-style (no COOP/COEP)", {}, false], ["COOP/COEP headers on", { coopCoep: true }, true]]) {
    const { server, port } = await listen(options);
    const headers = await get(port, "/scripts/threads-probe.html");
    const isolatedHeader = (headers.headers["cross-origin-opener-policy"] || "") === "same-origin";
    check(`${label}: COOP header ${expectIsolated ? "present" : "absent"}`, isolatedHeader === expectIsolated, `cross-origin-opener-policy='${headers.headers["cross-origin-opener-policy"] || ""}'`);
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${port}/scripts/threads-probe.html`);
    await page.waitForFunction(() => window.__probe !== undefined, null, { timeout: 15000 });
    const probe = await page.evaluate(() => window.__probe);
    const d = probe.detected;
    check(`${label}: crossOriginIsolated=${expectIsolated}`, d.crossOriginIsolated === expectIsolated, String(d.crossOriginIsolated));
    check(`${label}: SharedArrayBuffer ${expectIsolated ? "exists" : "absent"}`, d.sharedArrayBuffer === expectIsolated, String(d.sharedArrayBuffer));
    check(`${label}: solver reports single-thread fallback`, d.mode === "single-thread" && d.threads === 1 && d.workers === 0, d.reason);
    const wantWorkers = expectIsolated ? Math.max(1, Math.min(7, probe.hardwareConcurrency - 1)) : 0;
    const wantMode = expectIsolated && probe.hardwareConcurrency >= 2 ? "multi-thread" : "single-thread";
    check(`${label}: threaded case mode=${wantMode} workers=${wantWorkers} (hardwareConcurrency ${probe.hardwareConcurrency})`, probe.threadedCase.mode === wantMode && probe.threadedCase.workers === wantWorkers, JSON.stringify(probe.threadedCase));
    console.log(`     ${label}: mode=${d.mode} threads=${d.threads} reason="${d.reason}"`);
    await page.close();
    await new Promise((r) => server.close(r));
  }
} catch (err) {
  failures += 1;
  console.log(`FAIL browser part: ${String(err && err.message || err).slice(0, 300)}`);
} finally {
  if (browser) await browser.close();
}
console.log(failures ? `${failures} check(s) failed` : "all thread-fallback checks passed");
process.exit(failures ? 1 : 0);
