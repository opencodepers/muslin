#!/usr/bin/env node
// Real-browser check and measurements for short share links and link history.
//
// Serves web/dist, starts the real `muslin-share-server` binary on a local port, drives
// headless Chromium through the real Share panel (build a v5 run link, configure the base
// URL, create a short link, reopen it from localStorage history and from the pasted-link box,
// refuse an over-cap payload) and prints the measured numbers as JSON.
//
// Prerequisites: `cargo build -p muslin-share-server`, `node web/scripts/build-web.mjs`,
// `cd web && npm ci && npx playwright install chromium`.
// Run: node web/scripts/check-share-links.mjs [--json-out PATH]

import { chromium } from "playwright";
import { startServer } from "./serve-web.mjs";
import { spawn } from "node:child_process";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..", "..");
const SERVER_BIN = process.env.MUSLIN_SHARE_SERVER_BIN || path.join(root, "target", "debug", "muslin-share-server");
const jsonOutIndex = process.argv.indexOf("--json-out");
const JSON_OUT = jsonOutIndex >= 0 ? process.argv[jsonOutIndex + 1] : "";

const results = [];
const numbers = {};
let failed = 0;
function ok(name, pass, detail = "") {
  const good = Boolean(pass);
  if (!good) failed++;
  results.push({ name, ok: good, detail: String(detail) });
  console.log(`${good ? "ok  " : "FAIL"} ${name}${detail ? "  [" + detail + "]" : ""}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function freePort() {
  return new Promise((resolve, reject) => {
    const srv = net.createServer();
    srv.once("error", reject);
    srv.listen(0, "127.0.0.1", () => {
      const port = srv.address().port;
      srv.close(() => resolve(port));
    });
  });
}

async function startShareServer(port, dataDir, extraArgs = []) {
  if (!fs.existsSync(SERVER_BIN)) throw new Error(`missing share server binary ${SERVER_BIN} (run cargo build -p muslin-share-server)`);
  const child = spawn(SERVER_BIN, ["--bind", `127.0.0.1:${port}`, "--base-url", `http://127.0.0.1:${port}`, "--data-dir", dataDir, ...extraArgs], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  let out = "";
  let err = "";
  child.stdout.on("data", (d) => { out += d.toString(); });
  child.stderr.on("data", (d) => { err += d.toString(); });
  const started = Date.now();
  while (Date.now() - started < 10000) {
    if (/listening on/.test(out)) return { child, line: out.trim().split("\n")[0] };
    if (child.exitCode !== null) throw new Error(`share server exited ${child.exitCode}: ${err}`);
    await sleep(40);
  }
  child.kill();
  throw new Error(`share server did not start: ${err}`);
}

function median(values) {
  const sorted = values.slice().sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

async function waitStatus(page, fn, timeout = 30000) {
  await page.waitForFunction(fn, null, { timeout });
  return page.evaluate(() => window.__muslin.status());
}

async function boot(browser, url, errors) {
  const context = await browser.newContext({
    acceptDownloads: true,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    permissions: ["clipboard-read", "clipboard-write"],
  });
  const page = await context.newPage();
  page.setDefaultTimeout(120000);
  page.on("console", (m) => { if (m.type() === "error") errors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
  page.on("pageerror", (e) => errors.push("pageerror: " + String(e.message).slice(0, 200)));
  await page.goto(url, { waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  return { context, page };
}

const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "muslin-share-check-"));
let browser;
let shareChild;
let staticServer;
try {
  const { server: webServer, port: webPort } = await startServer(0);
  staticServer = webServer;
  const base = `http://127.0.0.1:${webPort}/`;
  const sharePort = await freePort();
  const shareBase = `http://127.0.0.1:${sharePort}`;
  const dataDir = path.join(tmpDir, "share-data");
  const started = await startShareServer(sharePort, dataDir);
  shareChild = started.child;
  numbers.shareServerStart = started.line;

  browser = await chromium.launch({
    args: ["--no-sandbox", "--disable-dev-shm-usage", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });
  const errors = [];
  const { context, page } = await boot(browser, base, errors);

  // Build a real v5 run link on the default T-shirt pattern with rig animation on.
  await page.locator('.tm-rail-btn[data-panel="pattern"]').click();
  await page.waitForTimeout(150);
  await page.selectOption("#sim-template", "tshirt");
  await waitStatus(page, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
  if (!(await page.locator("#sim-avatar").isChecked())) await page.locator("#sim-avatar").check();
  if (!(await page.locator("#sim-rig").isChecked())) await page.locator("#sim-rig").check();
  await page.click("#btn-run-panel");
  await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.simPath === "worker" && s.result && s.rig && document.getElementById("busy-msg").hidden; });
  await page.locator('.tm-rail-btn[data-panel="share"]').click();
  await waitStatus(page, () => {
    const s = window.__muslin.status();
    return Boolean(s.shareV5Run) && s.shareV5Run.version === 5 && document.getElementById("share-v5-run-link") && document.getElementById("share-v5-run-link").value.startsWith("http");
  });
  const longRunLink = await page.inputValue("#share-v5-run-link");
  numbers.longRunLinkChars = longRunLink.length;
  numbers.longRunLinkPayloadBytes = (await waitStatus(page, () => Boolean(window.__muslin.status().shareV5Run))).shareV5Run.payloadBytes;

  // Fallback with no base URL configured: long link stays, nothing is sent.
  await page.fill("#share-base-input", "");
  await page.click("#btn-share-short-create");
  await page.waitForFunction(() => /No short-link server base URL configured/.test(document.getElementById("share-short-state").textContent || ""), null, { timeout: 10000 });
  const fallbackState = await page.locator("#share-short-state").textContent();
  const fallback = await page.evaluate(() => ({
    shareShort: window.__muslin.status().shareShort,
    shareBase: window.__muslin.status().shareBase,
    boxValue: document.getElementById("share-short-box").value,
    copyDisabled: document.getElementById("btn-share-short-copy").disabled,
    longLink: document.getElementById("share-v5-run-link").value,
    history: window.__muslin.status().shareHistory,
  }));
  ok("web fallback: with no base URL configured the long link stays, no short link is made and nothing is stored",
    fallback.shareShort === null && fallback.shareBase === "" && fallback.boxValue === "" && fallback.copyDisabled === true && fallback.longLink === longRunLink && fallback.history === 0 && /long link is used/.test(fallbackState || ""),
    `state "${(fallbackState || "").replace(/\s+/g, " ").slice(0, 120)}", history ${fallback.history}`);

  // Configure the base URL in the panel and create the short link through the real button.
  await page.fill("#share-base-input", shareBase);
  await page.click("#btn-share-base-save");
  await page.waitForFunction((b) => (document.getElementById("share-base-state").textContent || "").includes(b), shareBase, { timeout: 10000 });
  await page.click("#btn-share-short-create");
  const shortStatus = await waitStatus(page, () => Boolean(window.__muslin.status().shareShort) && window.__muslin.status().shareShort.url.startsWith("http"));
  const shortUrl = shortStatus.shareShort.url;
  const shortBox = await page.inputValue("#share-short-box");
  const shortStateText = ((await page.locator("#share-short-state").textContent()) || "").replace(/\s+/g, " ");
  const historyAfterCreate = await page.evaluate(() => JSON.parse(window.localStorage.getItem("muslin.shareHistory.v1") || "[]"));
  numbers.shortUrl = shortUrl;
  numbers.shortUrlChars = shortUrl.length;
  numbers.shortPayloadChars = shortStatus.shareShort.payloadChars;
  numbers.historyLocalStorageBytes = (await page.evaluate(() => (window.localStorage.getItem("muslin.shareHistory.v1") || "").length));
  numbers.longHistoryEntryChars = longRunLink.length;
  numbers.shortHistoryEntryChars = shortUrl.length;
  ok("web short link: Create short link stores the real v5 run link on the local server and shows the short URL",
    shortStatus.shareShort.id.length === 13 && shortUrl === `${shareBase}/${shortStatus.shareShort.id}` && shortUrl.length < 60 && shortUrl.length < longRunLink.length && shortBox === shortUrl && /Short link created/.test(shortStateText),
    `short ${shortUrl} (${shortUrl.length} chars) for the ${longRunLink.length}-char v5 run link; id ${shortStatus.shareShort.id}`);
  ok("web history: the made short link is stored in localStorage and listed with a Reopen button",
    historyAfterCreate.length === 1 && historyAfterCreate[0].short === true && historyAfterCreate[0].url === shortUrl && historyAfterCreate[0].id === shortStatus.shareShort.id && (await page.locator("#share-history-list .tm-history-reopen").count()) === 1,
    `entries ${historyAfterCreate.length}, entry chars ${JSON.stringify(historyAfterCreate[0]).length}, list bytes ${numbers.historyLocalStorageBytes}`);

  // Also copy the long link so the history holds one long entry too.
  await page.locator("#btn-share-v5-run-copy").scrollIntoViewIfNeeded();
  await page.click("#btn-share-v5-run-copy");
  await waitStatus(page, () => window.__muslin.status().notCarriedAtCopy !== null && window.__muslin.status().shareHistory >= 2, 20000);
  const historyBoth = await page.evaluate(() => JSON.parse(window.localStorage.getItem("muslin.shareHistory.v1") || "[]"));
  ok("web history: copying the long link adds a long entry (newest first) next to the short one",
    historyBoth.length === 2 && historyBoth[0].short === false && historyBoth[0].url === longRunLink && historyBoth[1].short === true && historyBoth[1].url === shortUrl,
    `entries ${historyBoth.length}: ${historyBoth.map((e) => `${e.short ? "short" : "long"} ${e.chars} chars`).join(", ")}`);

  // Round-trip timings from the page module against the running server (50 runs each).
  const timings = await page.evaluate(async ({ base, payload }) => {
    const mod = await import("./src/share-links.js");
    const first = await mod.createShortShare(base, payload);
    if (!first.ok) return { error: first.error || "create failed" };
    const id = first.id;
    const post = [];
    for (let i = 0; i < 50; i++) {
      const t0 = performance.now();
      const r = await mod.createShortShare(base, payload);
      post.push(performance.now() - t0);
      if (!r.ok) return { error: `post ${i}: ${r.error}` };
    }
    const get = [];
    for (let i = 0; i < 50; i++) {
      const t0 = performance.now();
      const r = await mod.fetchShortPayload(base, id);
      get.push(performance.now() - t0);
      if (!r.ok || r.payload !== payload) return { error: `get ${i}: ${r.error || "payload mismatch"}` };
    }
    const median = (a) => a.slice().sort((x, y) => x - y)[Math.floor(a.length / 2)];
    return {
      id,
      post: { medianMs: median(post), minMs: Math.min(...post), maxMs: Math.max(...post), runs: post.length },
      get: { medianMs: median(get), minMs: Math.min(...get), maxMs: Math.max(...get), runs: get.length },
    };
  }, { base: shareBase, payload: longRunLink });
  numbers.webRoundTrip = timings;
  ok("web round trip: POST create and GET fetch against the local server return the exact payload every run",
    !timings.error && typeof timings.post.medianMs === "number" && typeof timings.get.medianMs === "number",
    timings.error ? String(timings.error) : `POST median ${timings.post.medianMs.toFixed(3)} ms (min ${timings.post.minMs.toFixed(3)}, max ${timings.post.maxMs.toFixed(3)}, 50 runs), GET median ${timings.get.medianMs.toFixed(3)} ms (min ${timings.get.minMs.toFixed(3)}, max ${timings.get.maxMs.toFixed(3)}, 50 runs)`);

  // Over-cap refusal: long-link builder, short-link module and server.
  const overCap = await page.evaluate(async ({ base }) => {
    const sh = await import("./src/share.js");
    const sl = await import("./src/share-links.js");
    const pattern = JSON.parse(window.__muslin.patternJsonText());
    const one = { step: 0, simulatedTimeS: 0, positions: new Array(60).fill(0.01) };
    const frames = [];
    for (let i = 0; i < 120; i++) frames.push({ ...one, step: i, simulatedTimeS: i / 12, positions: new Array(60).fill(0.01 * (i + 1)) });
    const hugeRig = { schema_version: 1, joints: [{ name: "root", parent: null, rest_position_m: [0, 0, 0], local_translation_m: [0, 0, 0] }], skin_joints: [0], vertex_joints: [], vertex_weights: [], source_frame_count: 1, clips: Array.from({ length: 8 }, (_, c) => ({ name: "clip" + c, times_s: Array.from({ length: 300 }, (_, i) => i / 30), tracks: [{ joint: 0, rotations: Array.from({ length: 300 }, (_, i) => [Math.sin(i * 1.2345 + c) * 0.3, Math.cos(i * 0.9876 + c) * 0.3, Math.sin(i * 0.5551 + c) * 0.3, Math.cos(i * 1.1111 + c) * 0.9]) }] })) };
    const out = await sh.buildShareLink(location.href.split("#")[0], "", [], { v5: true, fullPattern: pattern, timeline: frames, rig: hugeRig, view: { view: "2d", panel: "share", theme: "light" } });
    let refused = "";
    try { await sh.decodeShareLink(out.link); } catch (e) { refused = String(e.message || e); }
    const moduleRefusal = await sl.createShortShare(base, out.link);
    const overModule = await sl.createShortShare(base, "x".repeat(64001));
    const res = await fetch(`${base}/api/share`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ payload: "x".repeat(64001) }) });
    const body = await res.text();
    return { length: out.length, cap: out.cap, overBy: out.overBy, refused, moduleRefused: moduleRefusal.ok === false ? moduleRefusal.error : "", moduleOverCapError: overModule.ok === false ? overModule.error : "", serverStatus: res.status, serverBody: body };
  }, { base: shareBase });
  numbers.overCap = overCap;
  ok("over-cap refusal: a payload over the 64,000-character cap is still refused by the long-link builder, the short-link module and the server",
    overCap.cap === 64000 && overCap.length > 64000 && overCap.overBy === overCap.length - 64000 && /above the 64,000-character cap/.test(overCap.refused) && /character cap/.test(overCap.moduleOverCapError) && overCap.serverStatus === 413 && /64000-character cap/.test(overCap.serverBody),
    `over-cap link ${overCap.length} chars (${overCap.overBy} over), decode error "${overCap.refused.slice(0, 80)}", module error "${overCap.moduleOverCapError.slice(0, 80)}", server HTTP ${overCap.serverStatus} "${overCap.serverBody.slice(0, 110)}"`);
  await context.close();

  // Reopen from history (short entry) in a fresh page with the same localStorage.
  const reopenErrors = [];
  const { context: ctx2, page: p2 } = await boot(browser, base, reopenErrors);
  // Share the history entries: storage is per browser context, so set the same entries.
  await p2.evaluate((entries) => window.localStorage.setItem("muslin.shareHistory.v1", JSON.stringify(entries)), historyBoth);
  await p2.locator('.tm-rail-btn[data-panel="share"]').click();
  await p2.waitForFunction(() => document.querySelectorAll("#share-history-list .tm-history-reopen").length >= 2, null, { timeout: 15000 });
  const rowsBefore = await p2.evaluate(() => Array.from(document.querySelectorAll("#share-history-list .tm-history-text")).map((el) => el.textContent));
  // The second row is the short entry (newest first: long link copied last).
  await p2.click("#share-history-list .tm-history-row:nth-child(2) .tm-history-reopen");
  const reopened = await waitStatus(p2, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.shareLast && s.shareLast.ok === true && /Opened shared/.test(s.message || "");
  });
  const openMsg = ((await p2.locator("#share-history-state").textContent()) || "").replace(/\s+/g, " ");
  ok("web history reopen: Reopen on the short entry fetches the payload from the server and restores the run link",
    /Opened shared v5 link/.test(reopened.message || "") && reopened.hasResult && /Reopened short run/.test(openMsg) && rowsBefore[1].startsWith("short run"),
    `rows ${rowsBefore.length}: "${rowsBefore[1].slice(0, 70)}"; state "${openMsg.slice(0, 110)}"`);
  // Reopen the long entry too: it opens straight from the stored long link, no server needed.
  await p2.click("#share-history-list .tm-history-row:nth-child(1) .tm-history-reopen");
  const reopenedLong = await waitStatus(p2, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.shareLast && s.shareLast.ok === true && /Reopened long/.test((document.getElementById("share-history-state") || {}).textContent || "");
  });
  ok("web history reopen: Reopen on the long entry opens the stored long link without any server",
    reopenedLong.hasResult && (await p2.evaluate(() => window.__muslin.status().pattern.pieceIds.length)) === 4,
    `state "${(((await p2.locator("#share-history-state").textContent()) || "").replace(/\s+/g, " ")).slice(0, 110)}"`);
  await p2.screenshot({ path: path.join(root, "docs", "measurements", "v3.1.0-item3-web-short-links-1440.png") }).catch(() => {});

  // Reopen the short URL pasted into the Open a pasted link box in another fresh page.
  const pasteErrors = [];
  const { context: ctx3, page: p3 } = await boot(browser, base, pasteErrors);
  await p3.locator('.tm-rail-btn[data-panel="share"]').click();
  await p3.fill("#share-open-input", shortUrl);
  await p3.click("#btn-share-open");
  const pasted = await waitStatus(p3, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.shareLast && s.shareLast.ok === true && /Opened shared/.test(s.message || "");
  });
  const pastedMsg = ((await p3.locator("#share-open-msg").textContent()) || "").replace(/\s+/g, " ");
  ok("web short link open: pasting the short URL into Open a pasted link fetches GET /<id> and opens the same v5 run link",
    /Opened shared v5 link/.test(pasted.message || "") && pasted.pattern && pasted.pattern.pieceIds.length === 4,
    `short ${shortUrl} opened with ${pasted.pattern.pieceIds.length} pieces; message "${(pasted.message || "").slice(0, 100)}"; panel note "${pastedMsg.slice(0, 70)}"`);
  // A short URL whose server cannot be reached gives a named error and keeps the page working.
  await p3.fill("#share-open-input", "http://127.0.0.1:1/abcd1234efghi");
  await p3.click("#btn-share-open");
  await p3.waitForFunction(() => /Not opened: short link not opened/.test((document.getElementById("share-open-msg") || {}).textContent || ""), null, { timeout: 15000 });
  const unreachableMsg = ((await p3.locator("#share-open-msg").textContent()) || "").replace(/\s+/g, " ");
  ok("web short link failure: an unreachable short-link server gives a named error and the page keeps working",
    /short link not opened/.test(unreachableMsg) && (await p3.evaluate(() => window.__muslin.status().ready === true)),
    `"${unreachableMsg.slice(0, 130)}"`);
  await ctx3.close();
  await ctx2.close();

  // Server hardening (expiry, rate limit, over-cap 413) against two fresh
  // instances of the real binary, driven directly with HTTP from Node.
  const expiryPort = await freePort();
  const expiryDir = path.join(tmpDir, "share-expiry");
  const expiryServer = await startShareServer(expiryPort, expiryDir, ["--ttl-seconds", "1"]);
  const ratePort = await freePort();
  const rateDir = path.join(tmpDir, "share-rate");
  const rateServer = await startShareServer(ratePort, rateDir, ["--rate-limit", "4", "--rate-window-seconds", "60"]);
  numbers.hardeningServers = { expiry: expiryServer.line, rate: rateServer.line };
  try {
    const expiryBase = `http://127.0.0.1:${expiryPort}`;
    const expPayload = "http://example.test/#run=v5z.round6-expiry";
    const expCreate = await fetch(`${expiryBase}/api/share`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ payload: expPayload }) });
    const expCreated = await expCreate.json();
    const expUrl = `${expiryBase}/${expCreated.id}`;
    const before = await fetch(expUrl);
    await sleep(1300);
    const expired = await fetch(expUrl);
    const expiredBody = await expired.text();
    const expiredJson = await fetch(`${expiryBase}/api/share/${expCreated.id}`);
    const expiredJsonBody = await expiredJson.text();
    const recreate = await fetch(`${expiryBase}/api/share`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ payload: expPayload }) });
    const recreated = await recreate.json();
    numbers.expiry = { id: expCreated.id, ttlSeconds: 1, beforeStatus: before.status, expiredStatus: expired.status, expiredBody, expiredJsonStatus: expiredJson.status, expiredJsonBody, recreateStatus: recreate.status };
    ok("server expiry: a short link older than the TTL is refused with 410 (text and JSON) and can be created again",
      before.status === 200 && expired.status === 410 && /has expired/.test(expiredBody) && expiredJson.status === 410 && recreate.status === 201 && recreated.id === expCreated.id,
      `before ${before.status}, after 1.3 s ${expired.status} "${expiredBody}", JSON ${expiredJson.status}, recreate ${recreate.status} id ${recreated.id}`);
    const overPayload = "a".repeat(64001);
    const overRes = await fetch(`${expiryBase}/api/share`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ payload: overPayload }) });
    const overBody = await overRes.text();
    numbers.overCapServer = { chars: overPayload.length, status: overRes.status, body: overBody };
    ok("server over-cap: a 64,001-character payload is refused with 413 and the length named",
      overRes.status === 413 && /64001 characters/.test(overBody) && /64000-character cap/.test(overBody),
      `HTTP ${overRes.status} "${overBody.slice(0, 110)}"`);
    const rateBase = `http://127.0.0.1:${ratePort}`;
    const statuses = [];
    let retryAfter = "";
    let rateBody = "";
    for (let i = 0; i < 6; i += 1) {
      const res = await fetch(`${rateBase}/health`);
      statuses.push(res.status);
      if (res.status === 429) { retryAfter = res.headers.get("retry-after") || ""; rateBody = await res.text(); }
      else await res.text();
    }
    numbers.rateLimit = { limitPerWindow: 4, windowSeconds: 60, statuses, retryAfter, body: rateBody };
    ok("server rate limit: requests above the per-address limit are refused with 429 and Retry-After",
      statuses.join(",") === "200,200,200,200,429,429" && /rate limit exceeded/.test(rateBody) && Number(retryAfter) >= 1,
      `statuses ${statuses.join(",")}, retry-after ${retryAfter}, body "${rateBody.slice(0, 100)}"`);
  } finally {
    try { expiryServer.child.kill(); } catch (e) {}
    try { rateServer.child.kill(); } catch (e) {}
  }

  // The 413 response and the unreachable-port connection are deliberate test cases; Chromium logs
  // every failed request to the console, so filter those two expected lines only.
  const expectedConsole = /status of 413|ERR_UNSAFE_PORT|Failed to fetch/;
  const unexpected = (list) => list.filter((line) => !expectedConsole.test(line));
  numbers.pageErrors = { first: errors, reopen: reopenErrors, paste: pasteErrors };
  numbers.unexpectedPageErrors = {
    first: unexpected(errors),
    reopen: unexpected(reopenErrors),
    paste: unexpected(pasteErrors),
  };
  ok("web short links: no unexpected console or page errors in the three browser sessions",
    unexpected(errors).length === 0 && unexpected(reopenErrors).length === 0 && unexpected(pasteErrors).length === 0,
    `unexpected ${unexpected(errors).length + unexpected(reopenErrors).length + unexpected(pasteErrors).length} of ${errors.length + reopenErrors.length + pasteErrors.length} logged lines (expected 413 / unreachable-port lines filtered)`);

  const report = {
    generatedAt: new Date().toISOString(),
    passed: results.length - failed,
    failed,
    total: results.length,
    numbers,
    results,
  };
  if (JSON_OUT) fs.writeFileSync(JSON_OUT, JSON.stringify(report, null, 2) + "\n");
  console.log(`\nSHORT_LINK_NUMBERS ${JSON.stringify(numbers)}`);
  console.log(`\n${results.length - failed}/${results.length} checks passed${failed ? ", " + failed + " FAILED" : ""}`);
  process.exitCode = failed ? 1 : 0;
} finally {
  try { if (browser) await browser.close(); } catch (e) {}
  try { if (shareChild) shareChild.kill(); } catch (e) {}
  try { if (staticServer) staticServer.close(); } catch (e) {}
  fs.rmSync(tmpDir, { recursive: true, force: true });
}
