#!/usr/bin/env node
// Measures the threaded wasm solver against the single-thread solver on the
// default web pattern (T-shirt, 60 steps, 45 mm spacing, 1 substep, 4
// iterations) in headless Chromium with COOP/COEP headers.
// Usage: node web/scripts/measure-threads.mjs [--json-out PATH]

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createStaticServer } from "./serve-web.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..");
const outIndex = process.argv.indexOf("--json-out");
const OUT = outIndex >= 0 ? process.argv[outIndex + 1] : "";

const { chromium } = await import("playwright");
const server = createStaticServer(root, { coopCoep: true });
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const port = server.address().port;
const browser = await chromium.launch({ args: ["--no-sandbox", "--disable-dev-shm-usage", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const single = [];
const threaded = [];
let meta = null;
for (let pass = 0; pass < 2; pass += 1) {
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${port}/scripts/threads-probe.html`);
  await page.waitForFunction(() => window.__probe && window.__probe.solve, null, { timeout: 120000 });
  const probe = await page.evaluate(() => window.__probe);
  meta = { hardwareConcurrency: probe.hardwareConcurrency, info: probe.solve.info, singleMemoryBytes: probe.solve.singleMemoryBytes, threadedMemoryBytes: probe.solve.threadedMemoryBytes, hash: probe.solve.singleHash, threadedHash: probe.solve.threadedHash, hashesEqual: probe.solve.hashesEqual, vertices: probe.solve.vertices, particles: probe.solve.particles, steps: probe.solve.steps, params: probe.solve.params, detected: probe.detected };
  for (const run of probe.solve.singleRuns) single.push(run.wall);
  for (const run of probe.solve.threadedRuns) threaded.push(run.wall);
  await page.close();
}
await browser.close();
await new Promise((resolve) => server.close(resolve));
const median = (xs) => { const a = xs.slice().sort((x, y) => x - y); return a[Math.floor(a.length / 2)]; };
const mean = (xs) => xs.reduce((a, b) => a + b, 0) / xs.length;
const result = {
  measuredAt: new Date().toISOString(),
  environment: { browser: "headless Chromium (Playwright)", hardwareConcurrency: meta.hardwareConcurrency, coopCoepHeaders: true },
  pattern: meta.params,
  steps: meta.steps, particles: meta.particles, vertices: meta.vertices,
  workerThreads: meta.info.workers, totalThreads: meta.info.threads,
  workerStacksBytes: meta.info.stackBytes,
  sharedMemoryBytes: meta.info.sharedMemoryBytes,
  singleWasmMemoryBytes: meta.singleMemoryBytes,
  threadedSharedMemoryBytes: meta.threadedMemoryBytes,
  workerStacksBytes: meta.info.stackBytes,
  wasmSideMemoryBytes: meta.info.stackBytes + meta.info.sharedMemoryBytes,
  singleRunsMs: single, threadedRunsMs: threaded,
  singleMedianMs: median(single), threadedMedianMs: median(threaded),
  singleMeanMs: mean(single), threadedMeanMs: mean(threaded),
  speedupMedian: median(single) / median(threaded),
  vertexHashSingle: meta.hash, vertexHashThreaded: meta.threadedHash, hashesEqual: meta.hashesEqual,
};
console.log(JSON.stringify(result, null, 2));
if (OUT) fs.writeFileSync(OUT, JSON.stringify(result, null, 2) + "\n");
