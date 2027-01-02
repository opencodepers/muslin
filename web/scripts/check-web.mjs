#!/usr/bin/env node
// Real-browser check for Muslin Web.
//
// Serves web/dist, drives headless Chromium with real pointer, keyboard,
// select and button events, and asserts the pattern templates, the real cloth
// simulation (step count, particles, triangles, measured wall time), the 3D
// drape and 2D pattern views, exports and layout. Writes screenshots and a
// JSON report into web/checks/.
//
// Setup:  npm ci && npx playwright install chromium
// Run:    node web/scripts/build-web.mjs && node web/scripts/check-web.mjs

import { chromium } from "playwright";
import { startServer } from "./serve-web.mjs";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const CHECKS = path.resolve(here, "..", "checks");
const MEASURE = path.resolve(here, "..", "..", "docs", "measurements");
fs.mkdirSync(CHECKS, { recursive: true });
fs.mkdirSync(MEASURE, { recursive: true });
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "muslin-web-check-"));

const results = [];
const numbers = {};
let failed = 0;
function ok(name, pass, detail = "") {
  const good = Boolean(pass);
  if (!good) failed++;
  results.push({ name, ok: good, detail: String(detail) });
  console.log(`${good ? "ok  " : "FAIL"} ${name}${detail ? "  [" + detail + "]" : ""}`);
}
function section(title) { console.log(`\n# ${title}`); }

function pngSize(buf) {
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  if (buf.length < 24 || !buf.subarray(0, 8).equals(sig)) return null;
  return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
}

async function grabDownload(page, trigger, timeout = 180000) {
  const [download] = await Promise.all([page.waitForEvent("download", { timeout }), trigger()]);
  const name = download.suggestedFilename();
  const dest = path.join(TMP, `${Date.now()}-${name}`);
  await download.saveAs(dest);
  return { name, path: dest, buf: fs.readFileSync(dest) };
}

async function grabDownloads(page, count, trigger, timeout = 60000) {
  const list = [];
  const handler = async (download) => {
    try {
      const dest = path.join(TMP, `${Date.now()}-${Math.random().toString(36).slice(2, 8)}-${download.suggestedFilename()}`);
      await download.saveAs(dest);
      list.push({ name: download.suggestedFilename(), path: dest, buf: fs.readFileSync(dest) });
    } catch (e) {}
  };
  page.on("download", handler);
  try {
    await trigger();
    const start = Date.now();
    while (list.length < count && Date.now() - start < timeout) await page.waitForTimeout(50);
  } finally {
    page.off("download", handler);
  }
  return list;
}

async function openFreshPage(browser, url, errors) {
  const context = await browser.newContext({ acceptDownloads: true, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.setDefaultTimeout(120000);
  page.on("console", (m) => { if (m.type() === "error") errors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
  page.on("pageerror", (e) => errors.push("pageerror: " + String(e.message).slice(0, 200)));
  await page.goto(url, { waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  return { context, page };
}

async function boot(browser, url, contextOptions, errors) {
  const context = await browser.newContext({ acceptDownloads: true, ...contextOptions });
  const page = await context.newPage();
  page.setDefaultTimeout(120000);
  page.on("console", (m) => { if (m.type() === "error") errors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 240)); });
  page.on("pageerror", (e) => errors.push("pageerror: " + String(e.message).slice(0, 240)));
  await page.goto(url, { waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  await page.waitForTimeout(200);
  return { context, page };
}

async function setTheme(page, want) {
  for (let i = 0; i < 4; i++) {
    const cur = await page.evaluate(() => document.documentElement.getAttribute("data-color-mode"));
    if (cur === want) return cur;
    await page.click("#theme-toggle");
    await page.waitForTimeout(60);
  }
  return page.evaluate(() => document.documentElement.getAttribute("data-color-mode"));
}

// Spectrum 2 runtime check: every visible interactive control must carry an
// S2 component class, and the page must resolve its colours, type and focus
// ring from the generated token layer.
async function s2Scan(page) {
  return page.evaluate(() => {
    const missing = [];
    let count = 0;
    for (const el of document.querySelectorAll("button, select, input:not([type=file]):not([type=hidden]), textarea, a")) {
      if (el.closest("[hidden]")) continue;
      const cs = getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden") continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      count++;
      const cls = el.getAttribute("class") || "";
      if (!/\bspectrum-/.test(cls)) missing.push(`${el.tagName.toLowerCase()}#${el.id || "?"}.${cls.split(" ")[0] || "(no class)"}`);
    }
    const root = getComputedStyle(document.documentElement);
    const body = getComputedStyle(document.body);
    const token = (n) => root.getPropertyValue(n).trim();
    const probe = document.createElement("div");
    probe.style.color = "var(--spectrum-neutral-content-color-default)";
    probe.style.backgroundColor = "var(--spectrum-background-base-color)";
    document.body.appendChild(probe);
    const probeCs = getComputedStyle(probe);
    const resolved = { tokenColor: probeCs.color, tokenBg: probeCs.backgroundColor };
    probe.remove();
    return {
      count,
      missing: missing.slice(0, 10),
      fontFamily: body.fontFamily,
      fontSize: body.fontSize,
      bodyBg: body.backgroundColor,
      focusColor: token("--spectrum-focus-indicator-color"),
      focusWidth: root.getPropertyValue("--spectrum-focus-indicator-thickness").trim(),
      focusGap: root.getPropertyValue("--spectrum-focus-indicator-gap").trim(),
      tokenColor: resolved.tokenColor,
      tokenBg: resolved.tokenBg,
    };
  });
}

async function layoutScan(page) {
  return page.evaluate(() => {
    const w = window.innerWidth;
    const bad = [];
    const skip = ".sr-only, .tm-visually-hidden, svg, option, select, input, textarea, script, style";
    const els = document.querySelectorAll("button, a, label, h1, h2, h3, p, span, dt, dd, b, li, code");
    for (const el of els) {
      if (el.closest(skip)) continue;
      const cs = getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden" || Number(cs.opacity) === 0) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const text = (el.textContent || "").trim().replace(/\s+/g, " ");
      if (!text) continue;
      if (r.right > w + 1 || r.left < -1) {
        bad.push(`offscreen ${el.tagName}: "${text.slice(0, 34)}" ${Math.round(r.left)}..${Math.round(r.right)}`);
        continue;
      }
      if (el.scrollWidth > el.clientWidth + 1 && cs.overflowX !== "visible") {
        bad.push(`clipped ${el.tagName}: "${text.slice(0, 34)}"`);
      }
    }
    return {
      scrollWidth: document.documentElement.scrollWidth,
      bodyScrollWidth: document.body.scrollWidth,
      innerWidth: w,
      scrollHeight: document.documentElement.scrollHeight,
      innerHeight: window.innerHeight,
      bad: Array.from(new Set(bad)).slice(0, 8),
    };
  });
}

async function setNumber(page, id, value) {
  await page.evaluate(({ id, value }) => {
    const range = document.getElementById(id);
    const num = document.getElementById(id + "-n");
    if (range) range.value = String(value);
    if (num) {
      num.value = String(value);
      num.dispatchEvent(new Event("change", { bubbles: true }));
    }
  }, { id, value });
}

async function waitStatus(page, predicate, timeout = 120000, arg = null) {
  await page.waitForFunction(predicate, arg, { timeout });
  return page.evaluate(() => window.__muslin.status());
}

const { server, port } = await startServer(0);
const base = `http://127.0.0.1:${port}/`;
const browser = await chromium.launch({
  args: [
    "--no-sandbox",
    "--disable-dev-shm-usage",
    "--enable-unsafe-swiftshader",
    "--ignore-gpu-blocklist",
  ],
});

try {
  // ------------------------------------------------------------------ desktop
  section("Desktop 1440 x 900");
  const dErrors = [];
  const { context: dCtx, page } = await boot(browser, base, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, dErrors);

  const glRenderer = await page.evaluate(() => {
    const c = document.createElement("canvas");
    const g = c.getContext("webgl2") || c.getContext("webgl");
    if (!g) return { ok: false, hardware: false, renderer: "no WebGL context", vendor: "", version: "" };
    const ext = g.getExtension("WEBGL_debug_renderer_info");
    const renderer = ext ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL) : g.getParameter(g.RENDERER);
    const vendor = ext ? g.getParameter(ext.UNMASKED_VENDOR_WEBGL) : g.getParameter(g.VENDOR);
    return { ok: true, hardware: !/swiftshader|llvmpipe|software/i.test(String(renderer)), renderer: String(renderer), vendor: String(vendor), version: String(g.getParameter(g.VERSION)) };
  });
  numbers.webglRenderer = glRenderer;
  ok("WebGL renderer recorded (hardware GPU only when the unmasked renderer is not software)", glRenderer.ok,
    `${glRenderer.version}; vendor ${glRenderer.vendor}; renderer ${glRenderer.renderer}; hardware GPU ${glRenderer.hardware}`);
  const st0 = await waitStatus(page, () => window.__muslin.status().hasResult && window.__muslin.status().result.steps > 0);
  const px0 = await page.evaluate(() => window.__muslin.renderNow());
  const statusLine = await page.locator("#status-line").innerText();
  numbers.boot = {
    core: st0.coreVersion, wasmBytes: st0.wasmBytes, backend: st0.backend, template: st0.template,
    steps: st0.result.steps, particles: st0.result.particles, triangles: st0.result.triangles,
    wallMs: Math.round(st0.lastMs), simulatedTimeS: st0.result.simulatedTimeS, summary: st0.result.summary,
  };
  ok("boots with muslin-core in WebAssembly and WebGL", st0.ready && st0.coreVersion === "2.7.0" && st0.wasmBytes > 400000 && /WebGL [12]/.test(st0.backend),
    `core ${st0.coreVersion}, wasm ${(st0.wasmBytes / 1024).toFixed(0)} KB, ${st0.backend}`);
  ok("opening drape pattern comes from the core template", st0.template === "drape" && st0.pattern && st0.pattern.pieces >= 2 && st0.pattern.sewing >= 1,
    `${st0.pattern.pieces} pieces, ${st0.pattern.sewing} sewing relations`);
  ok("opening simulation ran the real solver with a real step count and timing", st0.result.steps === 60 && st0.result.particles > 100 && st0.result.triangles > 100 && st0.lastMs > 0 && st0.result.simulatedTimeS > 0,
    `${st0.result.steps} steps, ${st0.result.particles} particles, ${st0.result.triangles} triangles, ${st0.lastMs.toFixed(0)} ms, ${st0.result.simulatedTimeS.toFixed(3)} s simulated`);
  ok("summary is populated by the core (stretch, stitch gap, area, mass)", Number.isFinite(st0.result.summary.stretch_error_max_ratio) && Number.isFinite(st0.result.summary.stitch_gap_max_mm) && st0.result.summary.total_area_m2 > 0 && st0.result.summary.fabric_mass_kg > 0,
    `area ${st0.result.summary.total_area_m2.toFixed(3)} m², mass ${st0.result.summary.fabric_mass_kg.toFixed(3)} kg, stretch max ${st0.result.summary.stretch_error_max_ratio.toFixed(4)}, stitch gap max ${st0.result.summary.stitch_gap_max_mm.toFixed(2)} mm`);
  ok("status line names solver version, pattern, simulation, renderer and limits", /Muslin core 2\.7\.0 \(wasm32\)/.test(statusLine) && /pattern drape/.test(statusLine) && /simulation 60 steps/.test(statusLine) && /ms/.test(statusLine) && /renderer WebGL [12]/.test(statusLine) && /limits:/.test(statusLine),
    statusLine.replace(/\s+/g, " ").slice(0, 200));
  ok("3D drape viewport renders real cloth triangles", px0 && px0.mode === "3d" && px0.mean > 10 && px0.bright > 50 && px0.warm > 50,
    `mean ${px0.mean.toFixed(2)}, bright ${px0.bright}, warm fabric ${px0.warm} of ${Math.round(px0.width * px0.height / Math.max(1, Math.floor((px0.width * px0.height) / 20000)))} samples`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-dark-1440.png") });

  // orbit drag
  const cam0 = await page.evaluate(() => window.__muslin.status().camera);
  const box = await page.locator("#viewport3d").boundingBox();
  await page.mouse.move(box.x + box.width * 0.80, box.y + box.height * 0.22);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.92, box.y + box.height * 0.28, { steps: 6 });
  await page.mouse.up();
  await page.waitForTimeout(120);
  const cam1 = await page.evaluate(() => window.__muslin.status().camera);
  const pxOrbit = await page.evaluate(() => window.__muslin.renderNow());
  ok("dragging orbits the camera and redraws the cloth", Math.abs(cam1.yaw - cam0.yaw) > 0.2 && Math.abs(pxOrbit.mean - px0.mean) > 0.01,
    `yaw ${cam0.yaw.toFixed(2)} → ${cam1.yaw.toFixed(2)}, mean ${px0.mean.toFixed(2)} → ${pxOrbit.mean.toFixed(2)}`);
  await page.click("#btn-reset-cam");

  // wireframe overlay
  await page.click('.tm-rail-btn[data-panel="views"]');
  await page.check("#view-wire");
  await page.waitForTimeout(120);
  ok("wireframe overlay toggles on the 3D cloth", await page.evaluate(() => window.__muslin.status().wireframe));
  await page.uncheck("#view-wire");

  // 2D pattern
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.waitForTimeout(200);
  const px2d = await page.evaluate(() => window.__muslin.renderNow());
  ok("2D pattern view draws pieces from the core's pattern JSON", px2d && px2d.mode === "2d" && px2d.drawn > 2000 && px2d.mean > 10,
    `${px2d.drawn} drawn pixels, mean ${px2d.mean.toFixed(1)}`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-pattern-1440.png") });
  await page.click('.tm-view-tab[data-view="3d"]');

  // results panel
  await page.click('.tm-rail-btn[data-panel="results"]');
  await page.waitForTimeout(100);
  const resText = await page.locator("#panel-body").innerText();
  ok("results panel lists the core summary fields", /Stretch constraints/.test(resText) && /Stitch gap/.test(resText) && /Steps/.test(resText) && /Wall time/.test(resText));
  await page.click('.tm-rail-btn[data-panel="pattern"]');

  // status dialog
  await page.click("#btn-status");
  await page.waitForTimeout(100);
  const statusText = await page.locator("#status-body").innerText();
  const modalVisible = await page.evaluate(() => !document.getElementById("modal-status").hidden);
  await page.screenshot({ path: path.join(CHECKS, "desktop-status-1440.png") });
  okayDialog();
  function okayDialog() {
    ok("status dialog states what works, what is missing and what is not tested",
      modalVisible && /What works/.test(statusText) && /Missing against the desktop app/.test(statusText) && /Not tested/.test(statusText) && /muslin-core/.test(statusText));
  }
  await page.click('#modal-status button[data-close="status"]');

  // light theme
  const theme = await setTheme(page, "light");
  await page.waitForTimeout(150);
  const lightColors = await page.evaluate(() => ({ body: getComputedStyle(document.body).backgroundColor, fg: getComputedStyle(document.body).color, heading: getComputedStyle(document.body).color }));
  ok("theme toggles dark and light Spectrum 2 colours", theme === "light" && lightColors.body !== "rgb(13, 17, 23)" && lightColors.fg !== "rgb(230, 237, 243)",
    `${theme}: bg ${lightColors.body}, fg ${lightColors.fg}`);
  const pxLight3d = await page.evaluate(() => window.__muslin.renderNow());
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.waitForTimeout(200);
  const pxLight2d = await page.evaluate(() => window.__muslin.renderNow());
  await page.screenshot({ path: path.join(CHECKS, "desktop-light-1440.png") });
  ok("3D cloth and 2D pattern still draw in light theme", pxLight3d.mean > 10 && pxLight2d.drawn > 2000, `3D mean ${pxLight3d.mean.toFixed(2)}, 2D drawn ${pxLight2d.drawn}`);
  await page.click('.tm-view-tab[data-view="3d"]');

  // layout
  const layD = await layoutScan(page);
  ok("desktop layout: no sideways scroll and no clipped text", layD.scrollWidth <= layD.innerWidth && layD.bodyScrollWidth <= layD.innerWidth && layD.bad.length === 0,
    `scrollWidth ${layD.scrollWidth}/${layD.innerWidth}, page height ${layD.scrollHeight}/${layD.innerHeight}, issues ${layD.bad.join("; ") || "none"}`);

  // Spectrum 2 runtime checks: every control has an S2 class and tokens drive the page.
  const s2d = await s2Scan(page);
  ok("Spectrum 2: every visible control on the desktop page carries an S2 component class", s2d.missing.length === 0 && s2d.count >= 20,
    `${s2d.count} controls, missing ${s2d.missing.join(", ") || "none"}`);
  ok("Spectrum 2: token layer drives body type, colours and focus ring",
    /adobe-clean/i.test(s2d.fontFamily) && /Source Sans 3/i.test(s2d.fontFamily) && /Inter/i.test(s2d.fontFamily)
      && s2d.bodyBg === s2d.tokenBg && s2d.focusColor.length > 0 && s2d.focusWidth.length > 0 && s2d.focusGap.length > 0,
    `font ${s2d.fontFamily.slice(0, 72)}; size ${s2d.fontSize}; bg ${s2d.bodyBg} == token ${s2d.tokenBg}; focus ${s2d.focusWidth} + gap ${s2d.focusGap} ${s2d.focusColor}`);
  // Check the Export panel controls too, then return to the pattern panel.
  await page.click('.tm-rail-btn[data-panel="export"]');
  await page.waitForTimeout(120);
  const s2e = await s2Scan(page);
  ok("Spectrum 2: every visible control in the Export panel carries an S2 component class", s2e.missing.length === 0,
    `${s2e.count} controls, missing ${s2e.missing.join(", ") || "none"}`);
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await page.waitForTimeout(120);

  // ------------------------------------------------------------ template run
  section("Template change and a second real run (T-shirt on avatar)");
  await page.selectOption("#sim-template", "tshirt");
  const stT = await waitStatus(page, () => window.__muslin.status().template === "tshirt" && !window.__muslin.status().hasResult && window.__muslin.status().pattern && window.__muslin.status().pattern.pieces > 0);
  ok("changing template rebuilds the pattern with the core and enables avatar placement", stT.pattern.pieces > 0 && stT.avatar === true,
    `${stT.pattern.pieces} pieces, ${stT.pattern.sewing} sewing relations, avatar ${stT.avatar}`);
  const msg3d = await page.locator("#canvas-msg").isVisible();
  ok("3D view asks for a simulation before draping the new pattern", msg3d);
  await setNumber(page, "sim-steps", 40);
  await setNumber(page, "sim-spacing", 45);
  await setNumber(page, "sim-iterations", 4);
  await page.click("#btn-run-panel");
  const stT2 = await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.template === "tshirt" && s.result && s.result.steps === 40 && !/Running/.test(document.getElementById("busy-msg").hidden ? "" : "Running"); }, 180000);
  numbers.tshirt = {
    steps: stT2.result.steps, particles: stT2.result.particles, triangles: stT2.result.triangles,
    wallMs: Math.round(stT2.lastMs), simulatedTimeS: stT2.result.simulatedTimeS, pieces: stT2.result.pieces,
    stretchMax: stT2.result.summary.stretch_error_max_ratio, stitchGapMaxMm: stT2.result.summary.stitch_gap_max_mm,
    areaM2: stT2.result.summary.total_area_m2, massKg: stT2.result.summary.fabric_mass_kg,
  };
  ok("T-shirt simulation runs the real solver with the requested step count", stT2.result.steps === 40 && stT2.result.particles > 200 && stT2.result.triangles > 200 && stT2.lastMs > 0,
    `40 steps, ${stT2.result.particles} particles, ${stT2.result.triangles} triangles, ${stT2.lastMs.toFixed(0)} ms, simulated ${stT2.result.simulatedTimeS.toFixed(3)} s`);
  ok("T-shirt uses a different mesh than the drape (not a mock)", stT2.result.particles !== numbers.boot.particles || stT2.result.triangles !== numbers.boot.triangles,
    `drape ${numbers.boot.particles}/${numbers.boot.triangles} vs tshirt ${stT2.result.particles}/${stT2.result.triangles}`);
  const pxT = await page.evaluate(() => window.__muslin.renderNow());
  ok("3D viewport draws the T-shirt drape", pxT.mean > 10 && pxT.warm > 50, `mean ${pxT.mean.toFixed(2)}, warm ${pxT.warm}`);
  // drag torso cloth is impossible (no editing); simulate with avatars must differ in mean drop
  await page.screenshot({ path: path.join(CHECKS, "desktop-tshirt-1440.png") });
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.waitForTimeout(200);
  const pxT2d = await page.evaluate(() => window.__muslin.renderNow());
  await page.screenshot({ path: path.join(CHECKS, "desktop-tshirt-pattern-1440.png") });
  ok("2D view draws the T-shirt pattern pieces", pxT2d.drawn > 2000, `${pxT2d.drawn} drawn pixels`);

  // step count honesty: run 10 steps and confirm the core reports 10
  await page.click('.tm-view-tab[data-view="3d"]');
  await setNumber(page, "sim-steps", 10);
  await page.click("#btn-run-panel");
  const st10 = await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps === 10; }, 120000);
  ok("step count in the UI is the step count the core ran", st10.result.steps === 10 && st10.result.simulatedTimeS > 0,
    `requested 10, core reports ${st10.result.steps}, simulated time ${st10.result.simulatedTimeS.toFixed(3)} s, wall ${st10.lastMs.toFixed(0)} ms`);

  // --------------------------------------------------------------- exports
  section("Exports");
  await page.click('.tm-rail-btn[data-panel="export"]');
  const dlObj = await grabDownload(page, () => page.click("#btn-export-obj"));
  const objText = dlObj.buf.toString("utf8");
  ok("OBJ export is written by muslin-core", dlObj.name === "muslin-tshirt.obj" && /^v /m.test(objText) && /^f /m.test(objText) && dlObj.buf.length > 10000,
    `${dlObj.name}, ${dlObj.buf.length} bytes`);
  const dlGltf = await grabDownload(page, () => page.click("#btn-export-gltf"));
  let gltf = null;
  try { gltf = JSON.parse(dlGltf.buf.toString("utf8")); } catch (e) {}
  ok("glTF export is valid JSON glTF 2.0 with mesh data", dlGltf.name === "muslin-tshirt.gltf" && gltf && gltf.asset && gltf.asset.version === "2.0" && Array.isArray(gltf.meshes) && gltf.meshes.length > 0,
    `${dlGltf.name}, ${dlGltf.buf.length} bytes, meshes ${gltf ? gltf.meshes.length : "?"}`);
  const dlGlb = await grabDownload(page, () => page.click("#btn-export-glb"));
  ok("GLB export is a binary glTF container", dlGlb.name === "muslin-tshirt.glb" && dlGlb.buf.length > 10000 && dlGlb.buf.subarray(0, 4).toString("latin1") === "glTF" && dlGlb.buf.readUInt32LE(4) === 2,
    `${dlGlb.name}, ${dlGlb.buf.length} bytes, magic ${dlGlb.buf.subarray(0, 4).toString("latin1")} v${dlGlb.buf.readUInt32LE(4)}`);
  const dlSvg = await grabDownload(page, () => page.click("#btn-export-svg"));
  const svgText = dlSvg.buf.toString("utf8");
  ok("SVG preview is written by muslin-core", dlSvg.name === "muslin-preview.svg" && svgText.includes("<svg") && svgText.length > 2000,
    `${dlSvg.name}, ${dlSvg.buf.length} bytes`);
  const dlRes = await grabDownload(page, () => page.click("#btn-export-result"));
  let resJson = null;
  try { resJson = JSON.parse(dlRes.buf.toString("utf8")); } catch (e) {}
  ok("simulation JSON is the core's SimulationResult with the real steps", dlRes.name === "tshirt.sim.json" && resJson && resJson.muslin_version === "2.7.0" && resJson.summary && resJson.summary.step_count === 10 && Array.isArray(resJson.positions_m) && resJson.positions_m.length === st10.result.particles,
    `${dlRes.name}, ${dlRes.buf.length} bytes, steps ${resJson && resJson.summary ? resJson.summary.step_count : "?"}, muslin_version ${resJson && resJson.muslin_version}`);
  const dlPat = await grabDownload(page, () => page.click("#btn-export-pattern"));
  let patJson = null;
  try { patJson = JSON.parse(dlPat.buf.toString("utf8")); } catch (e) {}
  ok("pattern JSON is the core's Pattern with pieces and sewing", dlPat.name === "tshirt.muslin" && patJson && Array.isArray(patJson.pieces) && patJson.pieces.length === stT.pattern.pieces && Array.isArray(patJson.sewing) && patJson.sewing.length === stT.pattern.sewing,
    `${dlPat.name}, ${dlPat.buf.length} bytes, ${patJson ? patJson.pieces.length : "?"} pieces`);
  const dlPng = await grabDownload(page, () => page.click("#btn-export-view"));
  const pngInfo = pngSize(dlPng.buf);
  ok("PNG snapshot of the 3D viewport has real pixels", dlPng.name === "muslin-tshirt-3d.png" && pngInfo && pngInfo.width >= 600 && pngInfo.height >= 300,
    `${dlPng.name}, ${pngInfo ? pngInfo.width + "×" + pngInfo.height : "?"}, ${dlPng.buf.length} bytes`);

  // ----------------------------------------------------- pattern editing
  section("Pattern editing in the browser (core edit + grading + undo/redo)");
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await page.waitForTimeout(150);
  const editBase = await page.evaluate(() => window.__muslin.status());
  const pts = editBase.points;
  const targetPt = pts.find((p) => p.point === "top") || pts[1];
  await page.selectOption("#edit-piece", targetPt.piece);
  await page.selectOption("#edit-point", targetPt.point);
  await page.waitForTimeout(60);
  const newX = Math.round(targetPt.x + (targetPt.piece.startsWith("front") ? -40 : 40));
  const newY = Math.round(targetPt.y - 30);
  await page.fill("#edit-x", String(newX));
  await page.fill("#edit-y", String(newY));
  await page.click("#btn-apply-point");
  await waitStatus(page, () => !window.__muslin.status().hasResult && window.__muslin.status().undoDepth === 1);
  const stEdit = await page.evaluate(() => window.__muslin.status());
  const moved = stEdit.points.find((p) => p.piece === targetPt.piece && p.point === targetPt.point);
  ok("moving an outline point goes through the core and clears the stale result", moved && Math.abs(moved.x - newX) < 0.01 && Math.abs(moved.y - newY) < 0.01 && !stEdit.hasResult && stEdit.undoDepth === 1,
    `${targetPt.piece}.${targetPt.point} (${targetPt.x.toFixed(0)}, ${targetPt.y.toFixed(0)}) → (${moved.x.toFixed(0)}, ${moved.y.toFixed(0)}) mm, undo ${stEdit.undoDepth}`);
  await page.waitForTimeout(120);
  await page.screenshot({ path: path.join(CHECKS, "desktop-edit-1440.png") });

  await page.click("#btn-undo-edit");
  await waitStatus(page, () => window.__muslin.status().undoDepth === 0 && window.__muslin.status().redoDepth === 1);
  const stUndo = await page.evaluate(() => window.__muslin.status());
  const back = stUndo.points.find((p) => p.piece === targetPt.piece && p.point === targetPt.point);
  ok("undo restores the original point from the core's undo stack", Math.abs(back.x - targetPt.x) < 0.01 && Math.abs(back.y - targetPt.y) < 0.01,
    `restored to (${back.x.toFixed(0)}, ${back.y.toFixed(0)}) mm`);
  await page.click("#btn-redo-edit");
  await waitStatus(page, () => window.__muslin.status().undoDepth === 1 && window.__muslin.status().redoDepth === 0);
  const stRedo = await page.evaluate(() => window.__muslin.status());
  const redone = stRedo.points.find((p) => p.piece === targetPt.piece && p.point === targetPt.point);
  ok("redo puts the edit back", Math.abs(redone.x - newX) < 0.01 && Math.abs(redone.y - newY) < 0.01);

  await page.click('.tm-view-tab[data-view="3d"]');
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await page.selectOption("#sim-template", "tshirt");
  await waitStatus(page, () => window.__muslin.status().template === "tshirt" && window.__muslin.status().pattern && !window.__muslin.status().hasResult);
  await setNumber(page, "sim-steps", 20);
  await page.click("#btn-run-panel");
  const stBase = await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.template === "tshirt" && s.result && s.result.steps === 20; }, 180000);
  const baseArea = stBase.result.summary.total_area_m2;
  // Edit the tshirt front outline: shrink its top segment end.
  const tPts = stBase.points;
  const tPt = tPts.find((p) => p.point === "top") || tPts[1];
  await page.selectOption("#edit-piece", tPt.piece);
  await page.selectOption("#edit-point", tPt.point);
  await page.waitForTimeout(60);
  const tNewX = Math.round(tPt.x + 35);
  const tNewY = Math.round(tPt.y - 25);
  await page.fill("#edit-x", String(tNewX));
  await page.fill("#edit-y", String(tNewY));
  await page.click("#btn-apply-point");
  await waitStatus(page, () => !window.__muslin.status().hasResult && window.__muslin.status().undoDepth === 1);
  await page.click("#btn-run-panel");
  const stEdited = await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps === 20; }, 180000);
  const editArea = stEdited.result.summary.total_area_m2;
  ok("the simulation runs on the edited pattern, not the template", Math.abs(editArea - baseArea) > 0.001,
    `tshirt area ${baseArea.toFixed(4)} m² → ${editArea.toFixed(4)} m² (${stEdited.result.particles} particles, ${stEdited.result.triangles} triangles)`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-edit-run-1440.png") });

  // Grade the edited tshirt M -> L and run again.
  await page.selectOption("#grade-base", "m");
  await page.selectOption("#grade-target", "l");
  await page.click("#btn-grade");
  await waitStatus(page, () => !window.__muslin.status().hasResult && window.__muslin.status().undoDepth === 2);
  await page.click("#btn-run-panel");
  const stGraded = await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps === 20; }, 180000);
  const gradedArea = stGraded.result.summary.total_area_m2;
  ok("grading M → L through muslin-core grows the pattern and the next run", gradedArea > editArea * 1.05,
    `area ${editArea.toFixed(4)} → ${gradedArea.toFixed(4)} m² (${((gradedArea / editArea - 1) * 100).toFixed(1)}%)`);
  numbers.edit = {
    drapePoint: { piece: targetPt.piece, point: targetPt.point, from: [targetPt.x, targetPt.y], to: [newX, newY] },
    tshirtAreaBase: baseArea, tshirtAreaEdited: editArea, tshirtAreaGraded: gradedArea,
    gradedParticles: stGraded.result.particles, gradedTriangles: stGraded.result.triangles,
  };
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.waitForTimeout(200);
  const pxGraded2d = await page.evaluate(() => window.__muslin.renderNow());
  await page.screenshot({ path: path.join(CHECKS, "desktop-graded-pattern-1440.png") });
  ok("2D view draws the edited, graded pattern", pxGraded2d.drawn > 2000, `${pxGraded2d.drawn} drawn pixels`);
  await page.click('.tm-view-tab[data-view="3d"]');
  await page.click('.tm-rail-btn[data-panel="pattern"]');

  // ------------------------------------------------------- Web Worker solver
  section("Simulation in a Web Worker: same template and step count, before and after");
  const paramsNow = { template: "tshirt", fabric: "cotton_poplin", steps: 40, spacingMm: 45, substeps: 1, iterations: 4, avatar: true, windSpeedMS: 0, selfCollision: false };
  const before = await page.evaluate(async (params) => {
    window.__probeRun = true;
    const loop = () => { if (!window.__probeRun) return; window.__probeFrames++; requestAnimationFrame(loop); };
    window.__probeFrames = 0;
    requestAnimationFrame(loop);
    await new Promise((r) => setTimeout(r, 60));
    window.__probeFrames = 0;
    const res = window.__muslin.simulateDirect(params);
    window.__probeRun = false;
    return { wallMs: res.wallMs, frames: window.__probeFrames, steps: res.steps, particles: res.particles, triangles: res.triangles };
  }, paramsNow);
  await page.evaluate(() => {
    window.__probeFrames = 0;
    window.__probeRun = true;
    const loop = () => { if (!window.__probeRun) return; window.__probeFrames++; requestAnimationFrame(loop); };
    requestAnimationFrame(loop);
  });
  await setNumber(page, "sim-steps", 40);
  await page.click("#btn-run-panel");
  const stWorker = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.simPath === "worker" && /Web Worker/.test(s.message) && s.result && s.result.steps === 40 && document.getElementById("busy-msg").hidden;
  }, 180000);
  const afterFrames = await page.evaluate(() => { window.__probeRun = false; return window.__probeFrames; });
  ok("solver runs in a Web Worker and returns the same result as the main-thread path",
    stWorker.worker === true && stWorker.simPath === "worker" && afterFrames >= 3 && before.frames <= 1
      && stWorker.result.particles === before.particles && stWorker.result.triangles === before.triangles,
    `main thread ${before.wallMs.toFixed(0)} ms with ${before.frames} animation frames (blocked); worker ${stWorker.lastMs.toFixed(0)} ms with ${afterFrames} animation frames; same ${before.particles} particles, ${before.triangles} triangles`);
  numbers.worker = { template: "tshirt", steps: 40, mainThreadMs: Number(before.wallMs.toFixed(1)), mainThreadFrames: before.frames, workerMs: Number(stWorker.lastMs.toFixed(1)), workerFrames: afterFrames, particles: before.particles, triangles: before.triangles };

  // ------------------------------------------------------- full pattern editor
  section("Editor: pieces, points, darts, notches, seams, pleats and .muslin");
  await page.selectOption("#sim-template", "ensemble");
  await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.template === "ensemble" && s.pattern && s.pattern.pleats && s.pattern.pleats.length > 0 && !s.hasResult;
  }, 60000);
  const wait150 = async () => { await page.waitForTimeout(180); return page.evaluate(() => window.__muslin.status()); };
  const undoStepped = (stNow, prev) => stNow.undoDepth === Math.min(8, prev + 1);
  let st = await wait150();
  const pieceId = st.pattern.pieceIds[0];
  let undo = st.undoDepth;

  // Pleat: resize_pleat through the UI.
  const pleat0 = st.pattern.pleats[0];
  const newWidth = Number((Number(pleat0.width_mm) + 4).toFixed(1));
  await page.fill("#pleat-width", String(newWidth));
  await page.click("#btn-resize-pleat");
  st = await wait150();
  const pleat1 = st.pattern.pleats.find((pl) => pl.id === pleat0.id);
  ok("resize_pleat changes pleat width from the UI", undoStepped(st, undo) && pleat1 && Math.abs(Number(pleat1.width_mm) - newWidth) < 1e-6,
    `pleat ${pleat0.id}: width ${pleat0.width_mm} → ${pleat1 ? pleat1.width_mm : "missing"} mm (depth ${pleat1 ? pleat1.depth_mm : "?"}), undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Dart: add two, remove the second, then set the first intake.
  let dartsHere = st.pattern.darts.filter((d) => d.piece === pieceId);
  let dartAdded = false;
  if (dartsHere.length === 0) {
    await page.fill("#dart-intake", "12");
    await page.click("#btn-add-dart");
    st = await wait150();
    dartsHere = st.pattern.darts.filter((d) => d.piece === pieceId);
    dartAdded = true;
  }
  const dartBefore = dartsHere.length;
  ok("full darts are listed on the selected piece and add_dart works at the piece centre", dartsHere.length > 0 && (!dartAdded || Math.abs(dartsHere[0].intakeMm - 12) < 0.6),
    `${dartsHere.length} dart(s) on ${pieceId}: ${dartsHere.map((d) => d.line + " " + d.intakeMm.toFixed(1) + " mm").join(", ")}${dartAdded ? " (added one)" : " (from the template)"}`);
  undo = st.undoDepth;
  await page.fill("#dart-intake", "14");
  await page.click("#btn-add-dart");
  st = await wait150();
  const dartsTwo = st.pattern.darts.filter((d) => d.piece === pieceId);
  const secondDart = dartsTwo[dartsTwo.length - 1];
  ok("second add_dart grows the dart list and the undo stack", dartsTwo.length === dartBefore + 1 && undoStepped(st, undo), `${dartsTwo.length} darts, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-dart", secondDart.line);
  await page.waitForTimeout(120);
  await page.click("#btn-remove-dart");
  st = await wait150();
  const dartsAfterRemove = st.pattern.darts.filter((d) => d.piece === pieceId);
  ok("remove_dart removes the selected dart", dartsAfterRemove.length === dartBefore && undoStepped(st, undo), `${dartsAfterRemove.length} darts left, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  const firstDart = dartsAfterRemove[0];
  await page.selectOption("#edit-dart", firstDart.line);
  await page.waitForTimeout(120);
  await page.fill("#dart-intake", "18.5");
  await page.click("#btn-dart-intake");
  st = await wait150();
  const intakeNow = st.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  ok("set_dart_intake sets the dart intake from the UI", intakeNow && Math.abs(intakeNow.intakeMm - 18.5) < 0.4 && undoStepped(st, undo),
    `dart ${firstDart.line}: ${firstDart.intakeMm.toFixed(1)} → ${intakeNow ? intakeNow.intakeMm.toFixed(1) : "missing"} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Notch: add a V notch, remove it, then add one to keep for the .muslin file.
  const notchSeg = await page.evaluate(() => {
    const el = document.getElementById("edit-notch-segment");
    return el && el.options.length ? el.options[0].value : "";
  });
  await page.fill("#edit-notch-t", "0.4");
  await page.fill("#edit-notch-depth", "9");
  await page.selectOption("#edit-notch-kind", "v");
  await page.click("#btn-add-notch");
  st = await wait150();
  const added = st.pattern.notches[st.pattern.notches.length - 1];
  ok("add_notch adds a V notch on the selected segment", st.pattern.notches.length > 0 && added && added.kind === "v" && Math.abs(added.t - 0.4) < 1e-9 && added.segment === notchSeg && Math.abs(added.depth_mm - 9) < 1e-9 && undoStepped(st, undo),
    `notch ${added ? added.id : "?"} on ${added ? added.piece + "/" + added.segment : "?"} at t=${added ? added.t : "?"} (${added ? added.kind : "?"}), undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-notch", added.id);
  await page.waitForTimeout(120);
  await page.click("#btn-remove-notch");
  st = await wait150();
  ok("remove_notch removes the selected notch", !st.pattern.notches.some((n) => n.id === added.id) && undoStepped(st, undo), `${st.pattern.notches.length} notch(es), undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.fill("#edit-notch-t", "0.6");
  await page.selectOption("#edit-notch-kind", "double");
  await page.click("#btn-add-notch");
  st = await wait150();
  const keepNotch = st.pattern.notches[st.pattern.notches.length - 1];
  undo = st.undoDepth;

  // Seam line: add on the selected segment, then remove it.
  const seamBeforeList = st.pattern.seamLines.map((sm) => sm.id + "@" + sm.piece);
  const seamBefore = seamBeforeList.length;
  await page.click("#btn-add-seam");
  st = await wait150();
  const seamNew = st.pattern.seamLines.find((sm) => !seamBeforeList.includes(sm.id + "@" + sm.piece));
  ok("add_seam adds a seam line on the selected segment", st.pattern.seamLines.length === seamBefore + 1 && seamNew && undoStepped(st, undo),
    `seam ${seamNew ? seamNew.id : "?"} on ${seamNew ? seamNew.piece : "?"} (${seamNew ? seamNew.segments.join("+") : "?"}), undo ${st.undoDepth}`);
  undo = st.undoDepth;
  if (seamNew) {
    await page.selectOption("#edit-seam", seamNew.id);
    await page.waitForTimeout(120);
    await page.click("#btn-remove-seam");
    st = await wait150();
    ok("remove_seam removes the selected seam line", st.pattern.seamLines.length === seamBefore && !st.pattern.seamLines.some((sm) => sm.id === seamNew.id && sm.piece === seamNew.piece) && undoStepped(st, undo), `${st.pattern.seamLines.length} seam line(s), undo ${st.undoDepth}`);
    undo = st.undoDepth;
  }

  // Outline point: split a segment, then remove the new point again.
  const segPick = await page.evaluate(() => {
    const el = document.getElementById("edit-point");
    if (!el) return "";
    const opt = Array.from(el.options).find((o) => o.value !== "start");
    return opt ? opt.value : "";
  });
  const segCount0 = st.pattern.segmentCounts[0];
  const segIds0 = await page.evaluate(() => Array.from(document.getElementById("edit-point").options).map((o) => o.value));
  await page.selectOption("#edit-point", segPick);
  await page.waitForTimeout(120);
  await page.fill("#edit-point-t", "0.5");
  await page.click("#btn-split-point");
  st = await wait150();
  const segCount1 = st.pattern.segmentCounts[0];
  const segIds1 = await page.evaluate(() => Array.from(document.getElementById("edit-point").options).map((o) => o.value));
  const newSeg = segIds1.find((id) => !segIds0.includes(id)) || segPick;
  ok("add_point splits an outline segment with de Casteljau", segCount1 === segCount0 + 1 && undoStepped(st, undo), `piece segments ${segCount0} → ${segCount1} (split ${segPick} at t=0.5, new segment ${newSeg})`);
  undo = st.undoDepth;
  await page.selectOption("#edit-point", newSeg);
  await page.waitForTimeout(120);
  await page.click("#btn-remove-point");
  st = await wait150();
  ok("remove_point removes the point at the selected segment end", st.pattern.segmentCounts[0] === segCount0 && undoStepped(st, undo), `piece segments ${segCount1} → ${st.pattern.segmentCounts[0]}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Piece: rename, duplicate, remove the copy.
  await page.fill("#edit-piece-name", "Front edited");
  await page.click("#btn-rename-piece");
  st = await wait150();
  ok("rename_piece renames the selected piece", st.pattern.pieceNames[0] === "Front edited" && undoStepped(st, undo), `piece ${pieceId} → "${st.pattern.pieceNames[0]}", undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.click("#btn-duplicate-piece");
  st = await wait150();
  const copyId = `${pieceId}-2`;
  ok("add_piece duplicates a piece with a new id", st.pattern.pieceIds.includes(copyId) && undoStepped(st, undo), `pieces ${st.pattern.pieceIds.join(", ")}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-piece", copyId);
  await page.waitForTimeout(150);
  await page.click("#btn-remove-piece");
  st = await wait150();
  ok("remove_piece removes the selected piece", !st.pattern.pieceIds.includes(copyId) && undoStepped(st, undo), `pieces ${st.pattern.pieceIds.join(", ")}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Seam allowance: piece default and edge override, kept for the .muslin file.
  await page.fill("#sa-piece-mm", "12");
  await page.click("#btn-set-piece-allowance");
  st = await wait150();
  const saPiece = st.pattern.seamAllowances.find((r) => r.piece === pieceId && r.segment == null);
  ok("set_piece_seam_allowance sets a piece seam allowance from the UI", saPiece && Math.abs(Number(saPiece.allow_mm) - 12) < 1e-9 && undoStepped(st, undo),
    `piece ${pieceId} allowance ${saPiece ? saPiece.allow_mm : "missing"} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  const saEdge = await page.evaluate(() => {
    const el = document.getElementById("sa-segment");
    return el && el.options.length ? el.options[0].value : "";
  });
  await page.selectOption("#sa-segment", saEdge);
  await page.waitForTimeout(150);
  await page.fill("#sa-edge-mm", "8");
  await page.click("#btn-set-edge-allowance");
  st = await wait150();
  const saEdgeRule = st.pattern.seamAllowances.find((r) => r.piece === pieceId && r.segment === saEdge);
  ok("set_edge_seam_allowance sets an edge override from the UI", saEdgeRule && Math.abs(Number(saEdgeRule.allow_mm) - 8) < 1e-9 && undoStepped(st, undo),
    `piece ${pieceId}/${saEdge} allowance ${saEdgeRule ? saEdgeRule.allow_mm : "missing"} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Dart: rotate, move and transfer the first dart.
  await page.selectOption("#edit-dart", firstDart.line);
  await page.waitForTimeout(150);
  const dartBase = st.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  await page.fill("#dart-rotate-deg", "20");
  await page.click("#btn-rotate-dart");
  st = await wait150();
  const dartRot = st.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  const rotApex = Math.hypot(dartRot.apex[0] - dartBase.apex[0], dartRot.apex[1] - dartBase.apex[1]);
  const rotMouth = Math.hypot(dartRot.mouth[0] - dartBase.mouth[0], dartRot.mouth[1] - dartBase.mouth[1]);
  ok("rotate_dart rotates the dart around a fixed apex from the UI", rotApex < 1e-6 && rotMouth > 1 && Math.abs(dartRot.intakeMm - dartBase.intakeMm) < 1e-3 && undoStepped(st, undo),
    `apex moved ${rotApex.toFixed(3)} mm, mouth moved ${rotMouth.toFixed(2)} mm, intake ${dartBase.intakeMm.toFixed(2)} → ${dartRot.intakeMm.toFixed(2)} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.fill("#dart-move-dx", "10");
  await page.fill("#dart-move-dy", "-5");
  await page.click("#btn-move-dart");
  st = await wait150();
  const dartMoved = st.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  const moveDx = dartMoved.apex[0] - dartRot.apex[0], moveDy = dartMoved.apex[1] - dartRot.apex[1];
  ok("move_dart translates the dart by the entered offset", Math.abs(moveDx - 10) < 1e-6 && Math.abs(moveDy + 5) < 1e-6 && Math.abs(dartMoved.intakeMm - dartBase.intakeMm) < 1e-3 && undoStepped(st, undo),
    `apex shifted (${moveDx.toFixed(1)}, ${moveDy.toFixed(1)}) mm, intake ${dartMoved.intakeMm.toFixed(2)} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.fill("#dart-transfer-dx", "15");
  await page.fill("#dart-transfer-dy", "-10");
  await page.click("#btn-transfer-dart");
  st = await wait150();
  const dartTrans = st.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  const transDx = dartTrans.apex[0] - dartMoved.apex[0], transDy = dartTrans.apex[1] - dartMoved.apex[1];
  const mouthShift = Math.hypot(dartTrans.mouth[0] - dartMoved.mouth[0] - 15, dartTrans.mouth[1] - dartMoved.mouth[1] + 10);
  const lengthBefore = Math.hypot(dartMoved.mouth[0] - dartMoved.apex[0], dartMoved.mouth[1] - dartMoved.apex[1]);
  const lengthAfter = Math.hypot(dartTrans.mouth[0] - dartTrans.apex[0], dartTrans.mouth[1] - dartTrans.apex[1]);
  ok("transfer_dart moves the dart to a new apex and mouth", Math.abs(transDx - 15) < 1e-6 && Math.abs(transDy + 10) < 1e-6 && mouthShift < 1e-6 && Math.abs(lengthAfter - lengthBefore) < 1e-6 && Math.abs(dartTrans.intakeMm - dartBase.intakeMm) < 1e-3 && undoStepped(st, undo),
    `apex shifted (${transDx.toFixed(1)}, ${transDy.toFixed(1)}) mm, mouth shift error ${mouthShift.toFixed(4)} mm, length ${lengthBefore.toFixed(1)} → ${lengthAfter.toFixed(1)} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Pleat: add one at the piece centre and remove it again.
  const pleatCount0 = st.pattern.pleats.length;
  await page.selectOption("#pleat-kind", "knife");
  await page.fill("#pleat-width", "20");
  await page.fill("#pleat-depth", "10");
  await page.click("#btn-add-pleat");
  st = await wait150();
  const addedPleat = st.pattern.pleats.find((pl) => !["" + pleat0.id].includes(pl.id) && pl.piece === pieceId && Math.abs(Number(pl.width_mm) - 20) < 1e-9);
  ok("add_pleat adds a pleat on the selected piece from the UI", st.pattern.pleats.length === pleatCount0 + 1 && addedPleat && addedPleat.kind === "knife" && Math.abs(Number(addedPleat.depth_mm) - 10) < 1e-9 && undoStepped(st, undo),
    `pleat ${addedPleat ? addedPleat.id : "?"} ${addedPleat ? addedPleat.kind : "?"} ${addedPleat ? addedPleat.width_mm : "?"} × ${addedPleat ? addedPleat.depth_mm : "?"} mm on ${addedPleat ? addedPleat.piece : "?"}, ${st.pattern.pleats.length} pleats, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  if (addedPleat) {
    await page.selectOption("#edit-pleat", addedPleat.id);
    await page.waitForTimeout(150);
    await page.click("#btn-remove-pleat");
    st = await wait150();
    ok("remove_pleat removes the selected pleat", st.pattern.pleats.length === pleatCount0 && !st.pattern.pleats.some((pl) => pl.id === addedPleat.id) && undoStepped(st, undo),
      `${st.pattern.pleats.length} pleat(s), undo ${st.undoDepth}`);
    undo = st.undoDepth;
  }

  // Sewing: add a seam line on the piece, sew it to another seam, then remove the relation.
  const seamListNow = st.pattern.seamLines.map((sm) => sm.id + "@" + sm.piece);
  await page.click("#btn-add-seam");
  st = await wait150();
  const seamA = st.pattern.seamLines.find((sm) => !seamListNow.includes(sm.id + "@" + sm.piece) && sm.piece === pieceId);
  ok("a seam line can be added for sewing", Boolean(seamA) && st.pattern.seamLines.length === seamListNow.length + 1 && undoStepped(st, undo),
    `seam ${seamA ? seamA.id : "?"} on ${seamA ? seamA.piece : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  let sewingAdded = null;
  if (seamA) {
    const seamBValue = await page.evaluate((a) => {
      const el = document.getElementById("sew-seam-b");
      const opts = Array.from(el.options).map((o) => o.value).filter((v) => !v.startsWith(a + "|"));
      return opts.length ? opts[0] : "";
    }, pieceId);
    if (seamBValue) {
      await page.selectOption("#sew-seam-a", seamA.id);
      await page.selectOption("#sew-seam-b", seamBValue);
      await page.waitForTimeout(120);
      const sewBefore = st.pattern.sewing;
      await page.click("#btn-sew-seams");
      st = await wait150();
      const [bPiece, bSeam] = seamBValue.split("|");
      sewingAdded = st.pattern.sewings.find((sw) => sw.a.piece === pieceId && sw.a.seam === seamA.id && sw.b.piece === bPiece && sw.b.seam === bSeam);
      ok("sew_seams adds a sewing relation between two seam lines from the UI", st.pattern.sewing === sewBefore + 1 && sewingAdded && undoStepped(st, undo),
        `relation ${sewingAdded ? sewingAdded.id : "?"}: ${sewingAdded ? sewingAdded.a.piece + "/" + sewingAdded.a.seam : "?"} ↔ ${sewingAdded ? sewingAdded.b.piece + "/" + sewingAdded.b.seam : "?"}, ${st.pattern.sewing} relations, undo ${st.undoDepth}`);
      undo = st.undoDepth;
      if (sewingAdded) {
        await page.selectOption("#edit-sewing", sewingAdded.id);
        await page.waitForTimeout(150);
        await page.click("#btn-remove-sewing");
        st = await wait150();
        ok("remove_sewing removes the selected sewing relation", st.pattern.sewing === sewBefore && !st.pattern.sewings.some((sw) => sw.id === sewingAdded.id) && undoStepped(st, undo),
          `${st.pattern.sewing} relation(s), undo ${st.undoDepth}`);
        undo = st.undoDepth;
      }
    }
  }

  // Blank piece: draw a rectangle from scratch and keep it for the .muslin file.
  const piecesBeforeBlank = st.pattern.pieceIds.length;
  await page.fill("#blank-id", "pocket");
  await page.fill("#blank-name", "Pocket");
  await page.fill("#blank-w", "120");
  await page.fill("#blank-h", "160");
  await page.click("#btn-add-blank-piece");
  st = await wait150();
  const blankIdx = st.pattern.pieceIds.indexOf("pocket");
  ok("add_blank_piece draws a new rectangle piece from scratch", piecesBeforeBlank > 0 && blankIdx >= 0 && st.pattern.pieces === piecesBeforeBlank + 1 && st.pattern.segmentCounts[blankIdx] === 4 && st.pattern.pieceNames[blankIdx] === "Pocket" && undoStepped(st, undo),
    `piece pocket: ${st.pattern.segmentCounts[blankIdx]} segments, name "${st.pattern.pieceNames[blankIdx]}", pieces ${piecesBeforeBlank} → ${st.pattern.pieces}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Buttonhole: add one at the piece centre and keep it for the .muslin file.
  const holesBefore = st.pattern.buttonholes.length;
  await page.fill("#btn-hole-angle", "0");
  await page.fill("#btn-hole-length", "18");
  await page.click("#btn-add-buttonhole");
  st = await wait150();
  const newHole = st.pattern.buttonholes[st.pattern.buttonholes.length - 1];
  ok("add_buttonhole adds a buttonhole to the selected piece", st.pattern.buttonholes.length === holesBefore + 1 && newHole && newHole.piece === pieceId && Math.abs(Number(newHole.length_mm) - 18) < 1e-9 && undoStepped(st, undo),
    `buttonhole ${newHole ? newHole.id : "?"} on ${newHole ? newHole.piece : "?"} at (${newHole ? newHole.at.map((v) => v.toFixed(0)).join(", ") : "?"}) mm, length ${newHole ? newHole.length_mm : "?"} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Trim: add a button on a seam, fasten it through the buttonhole, then unfasten it.
  const trimsBefore = st.pattern.trims.length;
  const trimSeam = await page.evaluate(() => {
    const el = document.getElementById("trim-seam");
    return el && el.options.length ? el.options[0].value : "";
  });
  // Kind-specific trim controls: the add form shows the zipper open field only for a zipper and always shows the material picker.
  const trimKindVis = {};
  for (const k of ["button", "zipper", "piping"]) {
    await page.selectOption("#trim-kind", k);
    trimKindVis[k] = await page.evaluate(() => {
      const open = document.getElementById("trim-open-field");
      const mat = document.getElementById("trim-material");
      return { openVisible: Boolean(open && !open.hidden && open.offsetParent !== null), material: Boolean(mat), materialOptions: mat ? mat.options.length : 0 };
    });
  }
  ok("add-trim form shows the zipper open control only for zipper and the material picker for every kind",
    trimKindVis.button.openVisible === false && trimKindVis.zipper.openVisible === true && trimKindVis.piping.openVisible === false
      && trimKindVis.button.material && trimKindVis.zipper.material && trimKindVis.piping.material
      && trimKindVis.button.materialOptions === 20,
    `zipper open visible: button ${trimKindVis.button.openVisible}, zipper ${trimKindVis.zipper.openVisible}, piping ${trimKindVis.piping.openVisible}; material picker options ${trimKindVis.button.materialOptions}`);
  await page.selectOption("#trim-kind", "button");
  await page.selectOption("#trim-attach", "seam");
  await page.selectOption("#trim-seam", trimSeam);
  await page.fill("#trim-spacing", "60");
  await page.fill("#trim-size", "18");
  await page.fill("#trim-offset", "0");
  await page.fill("#trim-start", "0");
  await page.selectOption("#trim-material", "silk");
  await page.click("#btn-add-trim");
  st = await wait150();
  const buttonTrim = st.pattern.trims[st.pattern.trims.length - 1];
  ok("add_trim places a button trim on a seam line with the chosen material", st.pattern.trims.length === trimsBefore + 1 && buttonTrim && buttonTrim.kind === "button" && buttonTrim.piece === pieceId && buttonTrim.attachment === "seam" && buttonTrim.seam === trimSeam && Math.abs(Number(buttonTrim.size_mm) - 18) < 1e-9 && buttonTrim.material === "silk" && undoStepped(st, undo),
    `trim ${buttonTrim ? buttonTrim.id : "?"} ${buttonTrim ? buttonTrim.kind : "?"} material ${buttonTrim ? buttonTrim.material : "?"} on ${buttonTrim ? buttonTrim.piece + "/" + buttonTrim.seam : "?"}, size ${buttonTrim ? buttonTrim.size_mm : "?"} mm, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-trim", buttonTrim.id);
  await page.waitForTimeout(150);
  const buttonEditVis = await page.evaluate(() => ({
    material: document.getElementById("trim-edit-material") ? document.getElementById("trim-edit-material").value : null,
    buttonhole: Boolean(document.getElementById("trim-buttonhole") && document.getElementById("trim-buttonhole").offsetParent !== null),
    fasten: Boolean(document.getElementById("btn-fasten-button")),
    unfasten: Boolean(document.getElementById("btn-unfasten-button")),
    zipperOpen: Boolean(document.getElementById("trim-edit-open")),
    setZipper: Boolean(document.getElementById("btn-set-zipper")),
  }));
  ok("edit-trim form shows button controls only for a button and keeps the material picker",
    buttonEditVis.material === "silk" && buttonEditVis.buttonhole && buttonEditVis.fasten && buttonEditVis.unfasten && !buttonEditVis.zipperOpen && !buttonEditVis.setZipper,
    `material ${buttonEditVis.material}, buttonhole ${buttonEditVis.buttonhole}, fasten ${buttonEditVis.fasten}, unfasten ${buttonEditVis.unfasten}, zipper open ${buttonEditVis.zipperOpen}, set zipper ${buttonEditVis.setZipper}`);
  await page.selectOption("#trim-buttonhole", newHole.id);
  await page.click("#btn-fasten-button");
  st = await wait150();
  const trimFastened = st.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  ok("fasten_button fastens the button through the buttonhole", trimFastened && trimFastened.buttonhole === newHole.id && trimFastened.fastened === true && undoStepped(st, undo),
    `trim ${buttonTrim.id}: buttonhole ${trimFastened ? trimFastened.buttonhole : "?"}, fastened ${trimFastened ? trimFastened.fastened : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.click("#btn-unfasten-button");
  st = await wait150();
  const trimUnfastened = st.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  ok("fasten_button unfastens the button and keeps the buttonhole link", trimUnfastened && trimUnfastened.buttonhole === newHole.id && trimUnfastened.fastened === false && undoStepped(st, undo),
    `trim ${buttonTrim.id}: buttonhole ${trimUnfastened ? trimUnfastened.buttonhole : "?"}, fastened ${trimUnfastened ? trimUnfastened.fastened : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Zipper trim: add one with an opening and a material, then open it halfway.
  await page.selectOption("#trim-kind", "zipper");
  await page.selectOption("#trim-attach", "seam");
  await page.selectOption("#trim-seam", trimSeam);
  await page.fill("#trim-spacing", "20");
  await page.fill("#trim-size", "20");
  await page.selectOption("#trim-material", "nylon");
  await page.fill("#trim-open", "0.35");
  await page.click("#btn-add-trim");
  st = await wait150();
  const zipperTrim = st.pattern.trims[st.pattern.trims.length - 1];
  ok("add_trim places a zipper trim with its material and starting open fraction", st.pattern.trims.length === trimsBefore + 2 && zipperTrim && zipperTrim.kind === "zipper" && zipperTrim.material === "nylon" && Math.abs(Number(zipperTrim.open_fraction) - 0.35) < 1e-9 && undoStepped(st, undo),
    `trim ${zipperTrim ? zipperTrim.id : "?"} ${zipperTrim ? zipperTrim.kind : "?"} material ${zipperTrim ? zipperTrim.material : "?"} open ${zipperTrim ? zipperTrim.open_fraction : "?"} on ${zipperTrim ? zipperTrim.piece : "?"}, ${st.pattern.trims.length} trims, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-trim", zipperTrim.id);
  await page.waitForTimeout(150);
  const zipperEditVis = await page.evaluate(() => ({
    material: document.getElementById("trim-edit-material") ? document.getElementById("trim-edit-material").value : null,
    open: Boolean(document.getElementById("trim-edit-open") && document.getElementById("trim-edit-open").offsetParent !== null),
    setZipper: Boolean(document.getElementById("btn-set-zipper")),
    fasten: Boolean(document.getElementById("btn-fasten-button")),
    buttonhole: Boolean(document.getElementById("trim-buttonhole")),
  }));
  ok("edit-trim form shows zipper controls only for a zipper and keeps the material picker",
    zipperEditVis.material === "nylon" && zipperEditVis.open && zipperEditVis.setZipper && !zipperEditVis.fasten && !zipperEditVis.buttonhole,
    `material ${zipperEditVis.material}, open ${zipperEditVis.open}, set zipper ${zipperEditVis.setZipper}, fasten ${zipperEditVis.fasten}, buttonhole ${zipperEditVis.buttonhole}`);
  await page.fill("#trim-edit-open", "0.5");
  await page.click("#btn-set-zipper");
  st = await wait150();
  const zipperOpen = st.pattern.trims.find((tr) => tr.id === zipperTrim.id);
  ok("set_zipper_open sets the zipper open fraction", zipperOpen && Math.abs(Number(zipperOpen.open_fraction) - 0.5) < 1e-9 && undoStepped(st, undo),
    `trim ${zipperTrim.id}: open_fraction ${zipperOpen ? zipperOpen.open_fraction : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Piping trim on an internal line, then remove it again.
  const trimLine = await page.evaluate(() => {
    const el = document.getElementById("trim-line");
    return el && el.options.length ? el.options[0].value : "";
  });
  await page.selectOption("#trim-kind", "piping");
  await page.selectOption("#trim-attach", "line");
  await page.selectOption("#trim-line", trimLine);
  await page.fill("#trim-size", "10");
  await page.click("#btn-add-trim");
  st = await wait150();
  const pipingTrim = st.pattern.trims[st.pattern.trims.length - 1];
  ok("add_trim places a piping trim on an internal line", st.pattern.trims.length === trimsBefore + 3 && pipingTrim && pipingTrim.kind === "piping" && pipingTrim.attachment === "internal_line" && pipingTrim.line === trimLine && pipingTrim.material === "cotton_poplin" && undoStepped(st, undo),
    `trim ${pipingTrim ? pipingTrim.id : "?"} ${pipingTrim ? pipingTrim.kind : "?"} material ${pipingTrim ? pipingTrim.material : "?"} on line ${pipingTrim ? pipingTrim.line : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-trim", pipingTrim.id);
  await page.waitForTimeout(150);
  const pipingEditVis = await page.evaluate(() => ({
    material: document.getElementById("trim-edit-material") ? document.getElementById("trim-edit-material").value : null,
    fasten: Boolean(document.getElementById("btn-fasten-button")),
    setZipper: Boolean(document.getElementById("btn-set-zipper")),
    zipperOpen: Boolean(document.getElementById("trim-edit-open")),
    buttonhole: Boolean(document.getElementById("trim-buttonhole")),
  }));
  ok("edit-trim form shows no button or zipper controls for piping and keeps the material picker",
    pipingEditVis.material === "cotton_poplin" && !pipingEditVis.fasten && !pipingEditVis.setZipper && !pipingEditVis.zipperOpen && !pipingEditVis.buttonhole,
    `material ${pipingEditVis.material}, fasten ${pipingEditVis.fasten}, set zipper ${pipingEditVis.setZipper}, zipper open ${pipingEditVis.zipperOpen}, buttonhole ${pipingEditVis.buttonhole}`);
  await page.click("#btn-remove-trim");
  st = await wait150();
  ok("remove_trim removes the selected trim", st.pattern.trims.length === trimsBefore + 2 && !st.pattern.trims.some((tr) => tr.id === pipingTrim.id) && undoStepped(st, undo),
    `${st.pattern.trims.length} trim(s), undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Pins: add a seam pin and a point pin, remove the point pin, keep the seam pin.
  const pinSeam = await page.evaluate(() => {
    const el = document.getElementById("pin-seam");
    return el && el.options.length ? el.options[0].value : "";
  });
  const pinsBefore = st.pattern.pins.length;
  await page.selectOption("#pin-target", "seam");
  await page.selectOption("#pin-seam", pinSeam);
  await page.fill("#pin-release", "5");
  await page.click("#btn-add-pin");
  st = await wait150();
  const seamPin = st.pattern.pins[st.pattern.pins.length - 1];
  ok("add_pin adds a seam pin group with a release step", st.pattern.pins.length === pinsBefore + 1 && seamPin && seamPin.piece === pieceId && seamPin.target.kind === "seam" && seamPin.target.seam === pinSeam && seamPin.release_step === 5 && undoStepped(st, undo),
    `pin ${seamPin ? seamPin.id : "?"} on ${seamPin ? seamPin.piece + "/" + seamPin.target.seam : "?"}, release ${seamPin ? seamPin.release_step : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#pin-target", "point");
  await page.fill("#pin-x", "-10");
  await page.fill("#pin-y", "20");
  await page.fill("#pin-release", "");
  await page.click("#btn-add-pin");
  st = await wait150();
  const pointPin = st.pattern.pins[st.pattern.pins.length - 1];
  ok("add_pin adds a point pin group", st.pattern.pins.length === pinsBefore + 2 && pointPin && pointPin.target.kind === "point" && Math.abs(pointPin.target.at[0] + 10) < 1e-9 && Math.abs(pointPin.target.at[1] - 20) < 1e-9 && pointPin.release_step == null && undoStepped(st, undo),
    `pin ${pointPin ? pointPin.id : "?"} at (${pointPin ? pointPin.target.at.map((v) => v.toFixed(0)).join(", ") : "?"}) mm, release ${pointPin ? pointPin.release_step : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-pin", pointPin.id);
  await page.waitForTimeout(150);
  await page.click("#btn-remove-pin");
  st = await wait150();
  ok("remove_pin removes the selected pin group", st.pattern.pins.length === pinsBefore + 1 && !st.pattern.pins.some((pin) => pin.id === pointPin.id) && undoStepped(st, undo),
    `${st.pattern.pins.length} pin group(s), undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Tacks: add one, remove it, then add one with a release step and keep it.
  const tackTargetPiece = await page.evaluate(() => {
    const el = document.getElementById("tack-piece");
    return el && el.options.length ? el.options[0].value : "";
  });
  const tacksBefore = st.pattern.tacks.length;
  await page.fill("#tack-x", "0");
  await page.fill("#tack-y", "0");
  await page.fill("#tack-release", "");
  await page.click("#btn-add-tack");
  st = await wait150();
  const tackFirst = st.pattern.tacks[st.pattern.tacks.length - 1];
  ok("add_tack adds a tack from the current piece to another piece", st.pattern.tacks.length === tacksBefore + 1 && tackFirst && tackFirst.pieceA === pieceId && tackFirst.target.kind === "point" && tackFirst.target.piece === tackTargetPiece && undoStepped(st, undo),
    `tack ${tackFirst ? tackFirst.id : "?"}: ${tackFirst ? tackFirst.pieceA : "?"} → ${tackFirst ? tackFirst.target.piece : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.selectOption("#edit-tack", tackFirst.id);
  await page.waitForTimeout(150);
  await page.click("#btn-remove-tack");
  st = await wait150();
  ok("remove_tack removes the selected tack", st.pattern.tacks.length === tacksBefore && !st.pattern.tacks.some((tk) => tk.id === tackFirst.id) && undoStepped(st, undo),
    `${st.pattern.tacks.length} tack(s), undo ${st.undoDepth}`);
  undo = st.undoDepth;
  await page.fill("#tack-x", "15");
  await page.fill("#tack-y", "-10");
  await page.fill("#tack-release", "6");
  await page.click("#btn-add-tack");
  st = await wait150();
  const tackKeep = st.pattern.tacks[st.pattern.tacks.length - 1];
  ok("a tack with a release step is kept for the .muslin file", st.pattern.tacks.length === tacksBefore + 1 && tackKeep && tackKeep.release_step === 6 && undoStepped(st, undo),
    `tack ${tackKeep ? tackKeep.id : "?"}, release ${tackKeep ? tackKeep.release_step : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Edit existing trim, buttonhole, pin and tack in place through set_trim / set_buttonhole / set_pin / set_tack.
  await page.selectOption("#edit-trim", buttonTrim.id);
  await page.waitForTimeout(180);
  await page.fill("#trim-edit-name", "Front button edited");
  await page.fill("#trim-edit-spacing", "42");
  await page.fill("#trim-edit-size", "16");
  await page.fill("#trim-edit-offset", "1.5");
  await page.fill("#trim-edit-start", "4");
  await page.selectOption("#trim-edit-material", "leather");
  await page.click("#btn-update-trim");
  st = await wait150();
  const trimEdited = st.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  ok("set_trim edits an existing trim's name, spacing, size, offset, start and material",
    trimEdited && trimEdited.name === "Front button edited" && Math.abs(trimEdited.spacing_mm - 42) < 1e-9 && Math.abs(trimEdited.size_mm - 16) < 1e-9 && Math.abs(trimEdited.offset_mm - 1.5) < 1e-9 && Math.abs(trimEdited.start_mm - 4) < 1e-9 && trimEdited.material === "leather" && trimEdited.seam === trimSeam && trimEdited.buttonhole === newHole.id && trimEdited.fastened === false && undoStepped(st, undo),
    `trim ${buttonTrim.id}: name "${trimEdited ? trimEdited.name : "?"}", material ${trimEdited ? trimEdited.material : "?"}, spacing ${trimEdited ? trimEdited.spacing_mm : "?"} mm, size ${trimEdited ? trimEdited.size_mm : "?"} mm, offset ${trimEdited ? trimEdited.offset_mm : "?"} mm, start ${trimEdited ? trimEdited.start_mm : "?"} mm, link ${trimEdited ? trimEdited.buttonhole : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  await page.selectOption("#edit-buttonhole", newHole.id);
  await page.waitForTimeout(180);
  await page.fill("#hole-edit-name", "Front buttonhole edited");
  await page.fill("#hole-edit-x", "31");
  await page.fill("#hole-edit-y", "12");
  await page.fill("#hole-edit-angle", "25");
  await page.fill("#hole-edit-length", "22");
  await page.click("#btn-update-buttonhole");
  st = await wait150();
  const holeEdited = st.pattern.buttonholes.find((h) => h.id === newHole.id);
  ok("set_buttonhole edits an existing buttonhole's name, centre, angle and length",
    holeEdited && holeEdited.name === "Front buttonhole edited" && holeEdited.piece === pieceId && Math.abs(holeEdited.at[0] - 31) < 1e-9 && Math.abs(holeEdited.at[1] - 12) < 1e-9 && Math.abs(holeEdited.angle_deg - 25) < 1e-9 && Math.abs(holeEdited.length_mm - 22) < 1e-9 && undoStepped(st, undo),
    `buttonhole ${newHole.id}: at (${holeEdited ? holeEdited.at.map((v) => Number(v).toFixed(1)).join(", ") : "?"}) mm, ${holeEdited ? holeEdited.length_mm : "?"} mm @ ${holeEdited ? holeEdited.angle_deg : "?"}°, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  await page.selectOption("#edit-pin", seamPin.id);
  await page.waitForTimeout(180);
  await page.selectOption("#pin-edit-target", "point");
  await page.fill("#pin-edit-x", "12");
  await page.fill("#pin-edit-y", "-8");
  await page.fill("#pin-edit-release", "9");
  await page.click("#btn-update-pin");
  st = await wait150();
  const pinEdited = st.pattern.pins.find((pin) => pin.id === seamPin.id);
  ok("set_pin edits an existing pin group's target and release step",
    pinEdited && pinEdited.piece === pieceId && pinEdited.target.kind === "point" && Math.abs(pinEdited.target.at[0] - 12) < 1e-9 && Math.abs(pinEdited.target.at[1] + 8) < 1e-9 && pinEdited.release_step === 9 && undoStepped(st, undo),
    `pin ${seamPin.id}: target ${pinEdited ? pinEdited.target.kind : "?"} ${pinEdited && pinEdited.target.at ? pinEdited.target.at.map((v) => Number(v).toFixed(0)).join(", ") : "?"} mm, release ${pinEdited ? pinEdited.release_step : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  await page.selectOption("#edit-tack", tackKeep.id);
  await page.waitForTimeout(180);
  await page.fill("#tack-edit-ax", "8");
  await page.fill("#tack-edit-ay", "6");
  await page.fill("#tack-edit-x", "25");
  await page.fill("#tack-edit-y", "-12");
  await page.fill("#tack-edit-release", "11");
  await page.click("#btn-update-tack");
  st = await wait150();
  const tackEdited = st.pattern.tacks.find((tk) => tk.id === tackKeep.id);
  ok("set_tack edits an existing tack's points, target and release step",
    tackEdited && tackEdited.pieceA === pieceId && Math.abs(tackEdited.atA[0] - 8) < 1e-9 && Math.abs(tackEdited.atA[1] - 6) < 1e-9 && tackEdited.target.kind === "point" && tackEdited.target.piece === tackTargetPiece && Math.abs(tackEdited.target.at[0] - 25) < 1e-9 && Math.abs(tackEdited.target.at[1] + 12) < 1e-9 && tackEdited.release_step === 11 && undoStepped(st, undo),
    `tack ${tackKeep.id}: from (${tackEdited ? tackEdited.atA.map((v) => Number(v).toFixed(0)).join(", ") : "?"}) → ${tackEdited ? tackEdited.target.piece : "?"} (${tackEdited && tackEdited.target.at ? tackEdited.target.at.map((v) => Number(v).toFixed(0)).join(", ") : "?"}) mm, release ${tackEdited ? tackEdited.release_step : "?"}, undo ${st.undoDepth}`);
  undo = st.undoDepth;

  // Remove a buttonhole through the UI (add a temporary one, then remove it).
  const holesBeforeTemp = st.pattern.buttonholes.length;
  await page.click("#btn-add-buttonhole");
  st = await wait150();
  const tempHole = st.pattern.buttonholes[st.pattern.buttonholes.length - 1];
  undo = st.undoDepth;
  await page.selectOption("#edit-buttonhole", tempHole.id);
  await page.waitForTimeout(180);
  await page.click("#btn-remove-buttonhole");
  st = await wait150();
  ok("remove_buttonhole removes the selected buttonhole", st.pattern.buttonholes.length === holesBeforeTemp && !st.pattern.buttonholes.some((h) => h.id === tempHole.id) && undoStepped(st, undo),
    `${st.pattern.buttonholes.length} buttonhole(s), undo ${st.undoDepth}`);
  undo = st.undoDepth;

  await page.locator("text=Trims (button, zipper, piping)").first().scrollIntoViewIfNeeded();
  await page.waitForTimeout(150);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-attachments-1440.png") });
  await page.selectOption("#edit-piece", pieceId);
  await page.waitForTimeout(150);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-structure-1440.png") });

  numbers.editor = {
    template: "ensemble", pieceId, pleatId: pleat0.id, pleatWidthFrom: pleat0.width_mm, pleatWidthTo: newWidth,
    dartLine: firstDart.line, dartIntakeMm: intakeNow ? intakeNow.intakeMm : null,
    notchId: keepNotch ? keepNotch.id : null, notchKind: keepNotch ? keepNotch.kind : null,
    segmentsBefore: segCount0, segmentsAfterSplit: segCount1, pieceName: st.pattern.pieceNames[0],
    seamAllowancePieceMm: saPiece ? Number(saPiece.allow_mm) : null, seamAllowanceEdge: saEdge,
    seamAllowanceEdgeMm: saEdgeRule ? Number(saEdgeRule.allow_mm) : null,
    dartRotateMouthMm: Number(rotMouth.toFixed(2)), dartMoveDxMm: Number(moveDx.toFixed(2)), dartTransferDxMm: Number(transDx.toFixed(2)),
    pleatAdded: addedPleat ? { id: addedPleat.id, kind: addedPleat.kind, width: Number(addedPleat.width_mm), depth: Number(addedPleat.depth_mm) } : null,
    sewingAdded: sewingAdded ? sewingAdded.id : null, blankPiece: "pocket",
    buttonhole: newHole ? newHole.id : null, trims: [buttonTrim ? buttonTrim.id + ":" + buttonTrim.kind : null, zipperTrim ? zipperTrim.id + ":" + zipperTrim.kind : null].filter(Boolean),
    buttonFastened: trimUnfastened ? trimUnfastened.fastened : null, zipperOpen: zipperOpen ? zipperOpen.open_fraction : null,
    pinAdded: seamPin ? seamPin.id : null, tackAdded: tackKeep ? tackKeep.id : null,
    trimEdited: trimEdited ? { id: trimEdited.id, name: trimEdited.name, spacingMm: trimEdited.spacing_mm, sizeMm: trimEdited.size_mm, offsetMm: trimEdited.offset_mm, startMm: trimEdited.start_mm } : null,
    buttonholeEdited: holeEdited ? { id: holeEdited.id, name: holeEdited.name, at: holeEdited.at, angleDeg: holeEdited.angle_deg, lengthMm: holeEdited.length_mm } : null,
    pinEdited: pinEdited ? { id: pinEdited.id, target: pinEdited.target, releaseStep: pinEdited.release_step } : null,
    tackEdited: tackEdited ? { id: tackEdited.id, atA: tackEdited.atA, target: tackEdited.target, releaseStep: tackEdited.release_step } : null,
    undoDepth: st.undoDepth,
  };
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-1440.png") });

  // Save .muslin, reload the page and open the file again.
  const dlMuslin = await grabDownload(page, () => page.click("#btn-save-muslin"));
  let savedMuslin = null;
  try { savedMuslin = JSON.parse(dlMuslin.buf.toString("utf8")); } catch (err) { savedMuslin = null; }
  const savedNames = savedMuslin && Array.isArray(savedMuslin.pieces) ? savedMuslin.pieces.map((pc) => pc.name) : [];
  const savedRules = savedMuslin && Array.isArray(savedMuslin.seam_allowances) ? savedMuslin.seam_allowances : [];
  const savedBlank = savedMuslin && savedMuslin.pieces ? savedMuslin.pieces.find((pc) => pc.id === "pocket") : null;
  const savedTrims = savedMuslin && Array.isArray(savedMuslin.trims) ? savedMuslin.trims : [];
  const savedHoles = savedMuslin && Array.isArray(savedMuslin.buttonholes) ? savedMuslin.buttonholes : [];
  const savedPins = savedMuslin && Array.isArray(savedMuslin.pins) ? savedMuslin.pins : [];
  const savedTacks = savedMuslin && Array.isArray(savedMuslin.tacks) ? savedMuslin.tacks : [];
  const savedButton = savedTrims.find((tr) => tr.id === (buttonTrim ? buttonTrim.id : ""));
  const savedZipper = savedTrims.find((tr) => tr.id === (zipperTrim ? zipperTrim.id : ""));
  ok("Save .muslin writes the edited pattern document from the core", dlMuslin.name.endsWith(".muslin") && savedMuslin !== null && Array.isArray(savedMuslin.pieces) && savedMuslin.pieces.length === st.pattern.pieceIds.length && savedNames.includes("Front edited") && savedBlank && (savedBlank.outline.segments || []).length === 4 && savedRules.length === 2,
    `${dlMuslin.name}, ${dlMuslin.buf.length} bytes, ${savedMuslin ? savedMuslin.pieces.length : 0} pieces (page has ${st.pattern.pieceIds.length}), names ${savedNames.join(", ")}, ${savedRules.length} seam allowance rule(s), blank pocket ${savedBlank ? (savedBlank.outline.segments || []).length + " segments" : "missing"}`);
  const savedHole = savedHoles.find((h) => h.id === (newHole ? newHole.id : ""));
  const savedPin = savedPins.find((pin) => pin.id === (seamPin ? seamPin.id : ""));
  const savedTack = savedTacks.find((tk) => tk.id === (tackKeep ? tackKeep.id : ""));
  ok("Save .muslin keeps the edited trims, buttonholes, pins and tacks",
    savedTrims.length === st.pattern.trims.length && savedButton && savedButton.buttonhole === (newHole ? newHole.id : "") && savedButton.fastened === false && savedButton.seam === trimSeam
      && savedButton.name === "Front button edited" && savedButton.material === "leather" && Math.abs(Number(savedButton.spacing_mm) - 42) < 1e-9 && Math.abs(Number(savedButton.size_mm) - 16) < 1e-9 && Math.abs(Number(savedButton.offset_mm) - 1.5) < 1e-9 && Math.abs(Number(savedButton.start_mm) - 4) < 1e-9
      && savedZipper && savedZipper.kind === "zipper" && savedZipper.material === "nylon" && Math.abs(Number(savedZipper.open_fraction) - 0.5) < 1e-9
      && savedHole && Math.abs(Number(savedHole.length_mm) - 22) < 1e-9 && Math.abs(Number(savedHole.angle_deg) - 25) < 1e-9 && Math.abs(Number(savedHole.at[0]) - 31) < 1e-9 && Math.abs(Number(savedHole.at[1]) - 12) < 1e-9 && savedHole.name === "Front buttonhole edited"
      && savedPin && savedPin.target.kind === "point" && Math.abs(Number(savedPin.target.at[0]) - 12) < 1e-9 && Math.abs(Number(savedPin.target.at[1]) + 8) < 1e-9 && savedPin.release_step === 9
      && savedTack && Math.abs(Number(savedTack.at_a[0]) - 8) < 1e-9 && Math.abs(Number(savedTack.at_a[1]) - 6) < 1e-9 && savedTack.target.kind === "point" && Math.abs(Number(savedTack.target.at[0]) - 25) < 1e-9 && Math.abs(Number(savedTack.target.at[1]) + 12) < 1e-9 && savedTack.release_step === 11,
    `trims ${savedTrims.map((tr) => tr.id + ":" + tr.kind + "/" + tr.material + " " + tr.size_mm + "mm/" + tr.spacing_mm + "mm" + (tr.buttonhole ? "→" + tr.buttonhole + (tr.fastened ? " fastened" : " unfastened") : "") + (tr.kind === "zipper" ? " open " + tr.open_fraction : "")).join(", ")}, buttonholes ${savedHoles.map((h) => h.id + "@(" + h.at.map((v) => Number(v).toFixed(0)).join(",") + ") " + h.length_mm + "mm/" + h.angle_deg + "°").join(", ")}, pins ${savedPins.map((pin) => pin.id + ":" + pin.target.kind + (pin.release_step != null ? "@" + pin.release_step : "")).join(", ")}, tacks ${savedTacks.map((tk) => tk.id + ":" + tk.target.kind + (tk.release_step != null ? "@" + tk.release_step : "")).join(", ")}`);
  await page.reload({ waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  await page.setInputFiles("#file-muslin", dlMuslin.path);
  await page.waitForFunction((want) => {
    const s = window.__muslin.status();
    return s.pattern && s.pattern.name === want.name && s.undoDepth === 0 && s.pattern.pleats.some((pl) => Math.abs(Number(pl.width_mm) - want.width) < 1e-6);
  }, { name: savedMuslin.name, width: Number(savedMuslin.pleats[0].width_mm) }, { timeout: 30000 }).catch(() => {});
  await page.waitForTimeout(400);
  const stReloaded = await page.evaluate(() => window.__muslin.status());
  const rPleat = stReloaded.pattern.pleats.find((pl) => pl.id === pleat0.id);
  const rDart = stReloaded.pattern.darts.find((d) => d.piece === pieceId && d.line === firstDart.line);
  const rNotch = stReloaded.pattern.notches.find((n) => n.id === (keepNotch ? keepNotch.id : ""));
  const rSaPiece = stReloaded.pattern.seamAllowances.find((r) => r.piece === pieceId && r.segment == null);
  const rSaEdge = stReloaded.pattern.seamAllowances.find((r) => r.piece === pieceId && r.segment === saEdge);
  const rPocket = stReloaded.pattern.pieceIds.includes("pocket");
  const rTrims = stReloaded.pattern.trims || [];
  const rButton = rTrims.find((tr) => tr.id === (buttonTrim ? buttonTrim.id : ""));
  const rZipper = rTrims.find((tr) => tr.id === (zipperTrim ? zipperTrim.id : ""));
  const rHole = (stReloaded.pattern.buttonholes || []).find((h) => h.id === (newHole ? newHole.id : ""));
  const rPin = (stReloaded.pattern.pins || []).find((pin) => pin.id === (seamPin ? seamPin.id : ""));
  const rTack = (stReloaded.pattern.tacks || []).find((tk) => tk.id === (tackKeep ? tackKeep.id : ""));
  ok(".muslin open after a page reload restores the edits (pleat width, dart intake, notch, piece name, seam allowance, blank piece)",
    rPleat && Math.abs(Number(rPleat.width_mm) - newWidth) < 1e-6 && rDart && Math.abs(rDart.intakeMm - 18.5) < 0.4 && rNotch && rNotch.kind === "double"
      && stReloaded.pattern.pieceNames[0] === "Front edited" && rSaPiece && Math.abs(Number(rSaPiece.allow_mm) - 12) < 1e-9
      && rSaEdge && Math.abs(Number(rSaEdge.allow_mm) - 8) < 1e-9 && rPocket && stReloaded.undoDepth === 0,
    `pleat ${rPleat ? rPleat.width_mm : "?"} mm, dart intake ${rDart ? rDart.intakeMm.toFixed(1) : "?"} mm, notch ${rNotch ? rNotch.id + " " + rNotch.kind : "?"}, piece "${stReloaded.pattern.pieceNames[0]}", allowance piece ${rSaPiece ? rSaPiece.allow_mm : "?"} mm / edge ${saEdge} ${rSaEdge ? rSaEdge.allow_mm : "?"} mm, blank pocket ${rPocket}, undo ${stReloaded.undoDepth}`);
  ok(".muslin open after a page reload restores trims, buttonhole, button fastening, pin and tack",
    rButton && rButton.kind === "button" && rButton.material === "leather" && rButton.buttonhole === (newHole ? newHole.id : "") && rButton.fastened === false && rZipper && rZipper.kind === "zipper" && rZipper.material === "nylon" && Math.abs(Number(rZipper.open_fraction) - 0.5) < 1e-9 && rButton && rButton.name === "Front button edited" && Math.abs(Number(rButton.spacing_mm) - 42) < 1e-9 && Math.abs(Number(rButton.size_mm) - 16) < 1e-9 && Math.abs(Number(rButton.offset_mm) - 1.5) < 1e-9 && Math.abs(Number(rButton.start_mm) - 4) < 1e-9 && rHole && rHole.piece === pieceId && rHole.name === "Front buttonhole edited" && Math.abs(Number(rHole.length_mm) - 22) < 1e-9 && Math.abs(Number(rHole.angle_deg) - 25) < 1e-9 && Math.abs(Number(rHole.at[0]) - 31) < 1e-9 && Math.abs(Number(rHole.at[1]) - 12) < 1e-9 && rPin && rPin.piece === pieceId && rPin.target.kind === "point" && Math.abs(Number(rPin.target.at[0]) - 12) < 1e-9 && Math.abs(Number(rPin.target.at[1]) + 8) < 1e-9 && rPin.release_step === 9 && rTack && rTack.pieceA === pieceId && rTack.target.piece === tackTargetPiece && rTack.target.kind === "point" && Math.abs(Number(rTack.atA[0]) - 8) < 1e-9 && Math.abs(Number(rTack.atA[1]) - 6) < 1e-9 && Math.abs(Number(rTack.target.at[0]) - 25) < 1e-9 && Math.abs(Number(rTack.target.at[1]) + 12) < 1e-9 && rTack.release_step === 11,
    `trims ${rTrims.map((tr) => tr.id + ":" + tr.kind + " " + tr.size_mm + "mm/" + tr.spacing_mm + "mm" + (tr.buttonhole ? "→" + tr.buttonhole : "") + (tr.fastened === false ? " unfastened" : "") + (tr.kind === "zipper" ? " open " + tr.open_fraction : "")).join(", ")}, buttonhole ${rHole ? rHole.id + "@(" + rHole.at.map((v) => Number(v).toFixed(0)).join(",") + ") " + rHole.length_mm + "mm/" + rHole.angle_deg + "°" : "missing"}, pin ${rPin ? rPin.id + " " + rPin.target.kind + (rPin.target.at ? " (" + rPin.target.at.map((v) => Number(v).toFixed(0)).join(",") + ")" : "") + " release " + rPin.release_step : "missing"}, tack ${rTack ? rTack.id + " " + rTack.pieceA + "→" + rTack.target.piece + " release " + rTack.release_step : "missing"}`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-reloaded-1440.png") });
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await setNumber(page, "sim-steps", 20);
  await page.click("#btn-run-panel");
  const stLoadedRun = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.simPath === "worker" && s.result && s.result.steps === 20 && /Web Worker/.test(s.message) && document.getElementById("busy-msg").hidden;
  }, 180000);
  ok("the loaded .muslin pattern with seam allowances drapes in the worker solver", stLoadedRun.result.steps === 20 && stLoadedRun.result.pieces === savedMuslin.pieces.length && stLoadedRun.result.particles > 50,
    `${stLoadedRun.result.steps} steps, ${stLoadedRun.result.particles} particles, ${stLoadedRun.result.pieces} pieces, ${stLoadedRun.lastMs.toFixed(0)} ms`);
  ok("the loaded pattern kept its seam allowance rules through reload and open", stLoadedRun.pattern.seamAllowances.length === 2 && stLoadedRun.pattern.seamAllowances.some((r) => r.piece === pieceId && r.segment == null && Math.abs(Number(r.allow_mm) - 12) < 1e-9),
    `rules: ${stLoadedRun.pattern.seamAllowances.map((r) => r.piece + (r.segment ? "/" + r.segment : "") + " " + r.allow_mm + " mm").join(", ")}`);

  // Trims and buttonholes are drawn in the 3D view from the simulated meshes and in the 2D view from core geometry.
  // Fabric preset base colours (linear RGB, from muslin_core::FabricKind::material()).
  const presetColor = { cotton_poplin: [0.87, 0.82, 0.74], denim: [0.19, 0.29, 0.43], silk: [0.72, 0.30, 0.36], leather: [0.23, 0.16, 0.12], nylon: [0.16, 0.22, 0.28] };
  const srgb8 = (c) => Math.round(255 * (c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055));
  const presetSrgb = Object.fromEntries(Object.entries(presetColor).map(([k, c]) => [k, c.map(srgb8)]));
  const nearLinear = (got, name) => { const base = presetColor[name]; return Array.isArray(got) && Array.isArray(base) && got.length === 3 && base.every((v, i) => Math.abs(got[i] - v) < 1e-6); };
  const stDrape = await page.evaluate(() => window.__muslin.status());
  await page.waitForTimeout(150);
  const ov3d = await page.evaluate(() => window.__muslin.overlayNow());
  const trim3d = (ov3d && ov3d.overlays ? ov3d.overlays : []).filter((o) => o.kind !== "buttonhole");
  const hole3d = (ov3d && ov3d.overlays ? ov3d.overlays : []).filter((o) => o.kind === "buttonhole");
  ok("3D drape view draws the simulated trim and buttonhole meshes over the cloth",
    stDrape.simTrims.length === stDrape.pattern.trims.length && stDrape.simButtonholes.length === stDrape.pattern.buttonholes.length && trim3d.length === stDrape.simTrims.length && hole3d.length === stDrape.simButtonholes.length
      && trim3d.every((o) => o.triangles > 0) && trim3d.some((o) => o.kind === "button" && o.threadTriangles > 0) && trim3d.some((o) => o.kind === "zipper" && o.threadTriangles > 0) && hole3d.every((o) => o.triangles > 0)
      && ov3d.drawn > 30 && ov3d.bright > 10,
    `${stDrape.simTrims.length} trim mesh(es) and ${stDrape.simButtonholes.length} buttonhole mesh(es): ${trim3d.concat(hole3d).map((o) => o.id + ":" + o.triangles + " tri" + (o.threadTriangles ? "+" + o.threadTriangles + " thread" : "")).join(", ")}; overlay-only draw covers ${ov3d.drawn} px (${ov3d.bright} bright), ${ov3d.draw ? ov3d.draw.draws : 0} GL draw(s), ${ov3d.draw ? ov3d.draw.triangles : 0} triangles`);
  const trim3dColoursOk = trim3d.every((o) => nearLinear(o.color, o.material)) && hole3d.every((o) => Array.isArray(o.color) && o.color[0] > 0.9 && o.color[1] < 0.4);
  const simTrimsColoursOk = stDrape.simTrims.every((t) => nearLinear(t.color, t.material));
  const shade3dMaterials = [...new Set(trim3d.map((o) => o.material))].sort();
  ok("3D view uploads each trim's fabric preset base colour (linear RGB) as its body colour",
    trim3dColoursOk && simTrimsColoursOk && shade3dMaterials.length >= 3 && shade3dMaterials.includes("leather") && shade3dMaterials.includes("denim") && shade3dMaterials.includes("silk")
      && trim3d.every((o) => { const k = o.kind === "button" ? [1.0, 0.86, 0.22] : o.kind === "zipper" ? [0.20, 0.78, 1.0] : [0.86, 0.32, 0.95]; return o.color.some((v, i) => Math.abs(v - k[i]) > 1e-6); }),
    `simulated trim materials ${shade3dMaterials.join(", ")}: ${trim3d.map((o) => o.id + "=" + o.material + " rgb(" + (o.color || []).map((v) => v.toFixed(2)).join(",") + ")").join("; ")}; buttonholes keep the red accent`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-attachments-drape-1440.png") });
  await page.click('.tm-view-tab[data-view="2d"]');
  await page.waitForTimeout(250);
  const draw2d = await page.evaluate(() => { window.__muslin.renderNow(); return window.__muslin.attachmentDraw(); });
  const attItems = draw2d ? draw2d.items || [] : [];
  const attTrims2d = attItems.filter((it) => it.kind === "trim");
  const attHoles2d = attItems.filter((it) => it.kind === "buttonhole");
  ok("2D pattern view draws trims and buttonholes from the core's own 2D geometry",
    draw2d && draw2d.trims === stDrape.pattern.trims.length && draw2d.buttonholes === stDrape.pattern.buttonholes.length
      && attTrims2d.length === stDrape.pattern.trims.length && attHoles2d.length === stDrape.pattern.buttonholes.length
      && attItems.every((it) => it.triangles > 0 && it.probe && it.probe.rgba[3] > 200)
      && attTrims2d.some((it) => it.subkind === "zipper") && attTrims2d.some((it) => it.subkind === "button") && attHoles2d.length >= 1,
    `${draw2d ? draw2d.trims : 0} trim(s), ${draw2d ? draw2d.buttonholes : 0} buttonhole(s): ${attItems.map((it) => it.id + ":" + it.triangles + " tri, probe rgba(" + (it.probe ? it.probe.rgba.join(",") : "none") + ")").join("; ")}`);
  // 2D fills use the sRGB form of the core preset base colour, not the old per-kind colours.
  const attTrimColoursOk = attTrims2d.every((it) => nearLinear(it.colorLinear, it.material) && presetSrgb[it.material] && it.rgb.every((v, i) => Math.abs(v - presetSrgb[it.material][i]) <= 1));
  const colourPixels = await page.evaluate((targets) => {
    const cv = document.getElementById("viewport2d");
    const d = cv.getContext("2d").getImageData(0, 0, cv.width, cv.height).data;
    const count = (rgb, tol) => { let n = 0; for (let i = 0; i < d.length; i += 4) { if (Math.abs(d[i] - rgb[0]) <= tol && Math.abs(d[i + 1] - rgb[1]) <= tol && Math.abs(d[i + 2] - rgb[2]) <= tol) n++; } return n; };
    const out = { materials: {}, oldKind: { buttonYellow: count([250, 209, 51], 20), zipperCyan: count([51, 199, 255], 20), pipingMagenta: count([219, 82, 242], 20) } };
    for (const [name, rgb] of Object.entries(targets)) out.materials[name] = count(rgb, 24);
    return out;
  }, { leather: presetSrgb.leather, denim: presetSrgb.denim, nylon: presetSrgb.nylon });
  ok("2D pattern view fills trims in their fabric preset base colours (sRGB), not the old kind colours",
    attTrimColoursOk && Object.values(colourPixels.materials).every((n) => n > 40) && Object.values(colourPixels.oldKind).every((n) => n < 10),
    `trims: ${attTrims2d.map((it) => it.id + "=" + it.material + " rgb(" + it.rgb.join(",") + ")").join("; ")}; canvas pixels within 24 of preset sRGB: ${Object.entries(colourPixels.materials).map(([k, n]) => k + " " + n).join(", ")} (no silk pixel target on this edited pattern: the narrow piping is covered by its triangle strokes at this zoom); old kind colours (within 20): ${Object.entries(colourPixels.oldKind).map(([k, n]) => k + " " + n).join(", ")}`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-attachments-2d-1440.png") });

  // Drag trim and buttonhole handles in the 2D view: one pointer drag = one core edit = one undo step.
  const stDrag0 = await page.evaluate(() => window.__muslin.status());
  const handles0 = await page.evaluate(() => window.__muslin.handlePositions());
  const holeHandle0 = handles0.find((h) => h.kind === "buttonhole" && h.id === newHole.id);
  const trimHandle0 = handles0.find((h) => h.kind === "trim" && h.id === buttonTrim.id);
  const holeBefore = stDrag0.pattern.buttonholes.find((bh) => bh.id === newHole.id);
  const trimBefore = stDrag0.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  ok("2D view places one ring handle per trim and per buttonhole inside the canvas", handles0.length === stDrag0.pattern.trims.length + stDrag0.pattern.buttonholes.length && holeHandle0 && trimHandle0 && holeHandle0.cssX > 0 && holeHandle0.cssX < 1440 && holeHandle0.cssY > 0 && holeHandle0.cssY < 900,
    `${handles0.length} handles (${stDrag0.pattern.trims.length} trims, ${stDrag0.pattern.buttonholes.length} buttonholes); buttonhole handle at ${holeHandle0 ? holeHandle0.cssX.toFixed(0) + "," + holeHandle0.cssY.toFixed(0) : "?"} css px, trim handle at ${trimHandle0 ? trimHandle0.cssX.toFixed(0) + "," + trimHandle0.cssY.toFixed(0) : "?"} css px`);
  // Buttonhole: drag +36, +24 CSS px; the centre must move by that distance in mm.
  const hdx = 36, hdy = 24;
  await page.mouse.move(holeHandle0.cssX, holeHandle0.cssY);
  await page.mouse.down();
  await page.mouse.move(holeHandle0.cssX + hdx / 2, holeHandle0.cssY + hdy / 2, { steps: 4 });
  const dragPreview = await page.evaluate(() => ({ handles: window.__muslin.handleDraw() }));
  await page.mouse.move(holeHandle0.cssX + hdx, holeHandle0.cssY + hdy, { steps: 4 });
  await page.mouse.up();
  await page.waitForFunction(({ id, x }) => { const s = window.__muslin.status(); const h = s.pattern.buttonholes.find((bh) => bh.id === id); return h && h.at[0] !== x; }, { id: newHole.id, x: Number(holeBefore.at[0]) }, { timeout: 8000 });
  const stDragHole = await page.evaluate(() => window.__muslin.status());
  const holeAfter = stDragHole.pattern.buttonholes.find((bh) => bh.id === newHole.id);
  const mmDx = hdx * holeHandle0.dpr / holeHandle0.scale, mmDy = -hdy * holeHandle0.dpr / holeHandle0.scale;
  const holeErrX = Math.abs((holeAfter.at[0] - Number(holeBefore.at[0])) - mmDx);
  const holeErrY = Math.abs((holeAfter.at[1] - Number(holeBefore.at[1])) - mmDy);
  ok("dragging a buttonhole ring handle moves its centre by the pointer distance in millimetres with one edit", holeErrX < 0.2 && holeErrY < 0.2 && stDragHole.editCount === stDrag0.editCount + 1 && holeAfter.angle_deg === holeBefore.angle_deg && Math.abs(Number(holeAfter.length_mm) - Number(holeBefore.length_mm)) < 1e-9 && /Dragged buttonhole/.test(stDragHole.message),
    `at (${holeBefore.at.map(Number).join(", ")}) -> (${holeAfter.at.join(", ")}) mm for pointer ${hdx},${hdy} px = ${mmDx.toFixed(2)},${mmDy.toFixed(2)} mm; error ${holeErrX.toFixed(2)},${holeErrY.toFixed(2)} mm; angle ${holeAfter.angle_deg} and length ${holeAfter.length_mm} mm kept; edits ${stDrag0.editCount} -> ${stDragHole.editCount}; message "${stDragHole.message.slice(0, 80)}"`);
  await page.click("#btn-undo-edit");
  await page.waitForFunction(({ id, x }) => { const b = window.__muslin.status().pattern.buttonholes.find((bh) => bh.id === id); return b && b.at[0] === x; }, { id: newHole.id, x: Number(holeBefore.at[0]) }, { timeout: 8000 });
  await page.click("#btn-redo-edit");
  await page.waitForFunction(({ id, x }) => { const b = window.__muslin.status().pattern.buttonholes.find((bh) => bh.id === id); return b && b.at[0] === x; }, { id: newHole.id, x: Number(holeAfter.at[0]) }, { timeout: 8000 });
  const stHoleRedo = await page.evaluate(() => window.__muslin.status());
  const holeRedo = stHoleRedo.pattern.buttonholes.find((bh) => bh.id === newHole.id);
  ok("undo and redo restore the buttonhole centre after a handle drag as single steps", stHoleRedo.editCount === stDragHole.editCount && holeRedo.at[0] === holeAfter.at[0] && holeRedo.at[1] === holeAfter.at[1],
    `undo restored (${holeBefore.at.join(", ")}) mm, redo restored (${holeRedo.at.join(", ")}) mm, edits ${stHoleRedo.editCount}, undo ${stHoleRedo.undoDepth}, redo ${stHoleRedo.redoDepth}`);
  // Trim: drag +32, +14 CSS px; the core sets a new start along the edge and offset from it.
  const tdx = 32, tdy = 14;
  await page.mouse.move(trimHandle0.cssX, trimHandle0.cssY);
  await page.mouse.down();
  await page.mouse.move(trimHandle0.cssX + tdx, trimHandle0.cssY + tdy, { steps: 6 });
  await page.mouse.up();
  await page.waitForFunction(({ id, start, offset }) => { const t = window.__muslin.status().pattern.trims.find((tr) => tr.id === id); return t && (t.start_mm !== start || t.offset_mm !== offset); }, { id: buttonTrim.id, start: Number(trimBefore.start_mm), offset: Number(trimBefore.offset_mm) }, { timeout: 8000 });
  const stDragTrim = await page.evaluate(() => window.__muslin.status());
  const trimAfter = stDragTrim.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  const handles1 = await page.evaluate(() => { window.__muslin.renderNow(); return window.__muslin.handlePositions(); });
  const trimHandle1 = handles1.find((h) => h.kind === "trim" && h.id === buttonTrim.id);
  const trimMovedPx = trimHandle1 ? Math.hypot(trimHandle1.cssX - trimHandle0.cssX, trimHandle1.cssY - trimHandle0.cssY) : 0;
  const trimMsg = stDragTrim.message;
  const trimMsgOk = /Dragged trim/.test(trimMsg) && trimMsg.includes(`start ${Number(trimAfter.start_mm).toFixed(1)} mm`) && trimMsg.includes(`offset ${Number(trimAfter.offset_mm).toFixed(1)} mm`);
  ok("dragging a trim ring handle sets a new start along its edge and offset from it through set_trim with one edit", (Number(trimAfter.start_mm) !== Number(trimBefore.start_mm) || Number(trimAfter.offset_mm) !== Number(trimBefore.offset_mm)) && Number(trimAfter.start_mm) >= 0 && Number(trimAfter.spacing_mm) === Number(trimBefore.spacing_mm) && Number(trimAfter.size_mm) === Number(trimBefore.size_mm) && trimAfter.seam === trimBefore.seam && trimAfter.piece === trimBefore.piece && trimAfter.material === trimBefore.material && stDragTrim.editCount === stHoleRedo.editCount + 1 && trimMsgOk && trimMovedPx > 4,
    `start ${Number(trimBefore.start_mm).toFixed(1)} -> ${Number(trimAfter.start_mm).toFixed(1)} mm, offset ${Number(trimBefore.offset_mm).toFixed(1)} -> ${Number(trimAfter.offset_mm).toFixed(1)} mm on ${trimAfter.piece}/${trimAfter.seam}; spacing ${trimAfter.spacing_mm} mm and size ${trimAfter.size_mm} mm kept; handle moved ${trimMovedPx.toFixed(1)} css px; edits ${stHoleRedo.editCount} -> ${stDragTrim.editCount}; message "${trimMsg.slice(0, 100)}"`);
  await page.click("#btn-undo-edit");
  await page.waitForFunction(({ id, start, offset }) => { const t = window.__muslin.status().pattern.trims.find((tr) => tr.id === id); return t && t.start_mm === start && t.offset_mm === offset; }, { id: buttonTrim.id, start: Number(trimBefore.start_mm), offset: Number(trimBefore.offset_mm) }, { timeout: 8000 });
  await page.click("#btn-redo-edit");
  await page.waitForFunction(({ id, start, offset }) => { const t = window.__muslin.status().pattern.trims.find((tr) => tr.id === id); return t && t.start_mm === start && t.offset_mm === offset; }, { id: buttonTrim.id, start: Number(trimAfter.start_mm), offset: Number(trimAfter.offset_mm) }, { timeout: 8000 });
  const stTrimRedo = await page.evaluate(() => window.__muslin.status());
  const trimRedo = stTrimRedo.pattern.trims.find((tr) => tr.id === buttonTrim.id);
  ok("undo and redo restore the trim start and offset after a handle drag as single steps", stTrimRedo.editCount === stDragTrim.editCount && trimRedo.start_mm === trimAfter.start_mm && trimRedo.offset_mm === trimAfter.offset_mm,
    `undo restored (${Number(trimBefore.start_mm).toFixed(1)}, ${Number(trimBefore.offset_mm).toFixed(1)}) mm, redo restored (${Number(trimRedo.start_mm).toFixed(1)}, ${Number(trimRedo.offset_mm).toFixed(1)}) mm, edits ${stTrimRedo.editCount}, undo ${stTrimRedo.undoDepth}, redo ${stTrimRedo.redoDepth}`);
  numbers.drag = {
    handles: handles0.length,
    previewHandleCount: dragPreview.handles ? dragPreview.handles.count : 0,
    dpr: holeHandle0.dpr, scalePxPerMm: Number(holeHandle0.scale.toFixed(4)),
    buttonhole: { id: newHole.id, from: holeBefore.at.map(Number), to: holeAfter.at.map(Number), pointerPx: [hdx, hdy], expectedMm: [Number(mmDx.toFixed(2)), Number(mmDy.toFixed(2))], errorMm: [Number(holeErrX.toFixed(3)), Number(holeErrY.toFixed(3))], angleKept: holeAfter.angle_deg, lengthKept: holeAfter.length_mm, editCountDelta: stDragHole.editCount - stDrag0.editCount },
    trim: { id: buttonTrim.id, startFrom: Number(trimBefore.start_mm), startTo: Number(trimAfter.start_mm), offsetFrom: Number(trimBefore.offset_mm), offsetTo: Number(trimAfter.offset_mm), pointerPx: [tdx, tdy], handleMovedPx: Number(trimMovedPx.toFixed(2)), spacingKept: trimAfter.spacing_mm, sizeKept: trimAfter.size_mm, editCountDelta: stDragTrim.editCount - stHoleRedo.editCount },
  };
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-handles-2d-1440.png") });
  await page.click('.tm-view-tab[data-view="3d"]');
  await page.waitForTimeout(200);
  // The drag edits invalidated the last result, so run the drape again for the UV editor checks that follow.
  await page.click("#btn-run-panel");
  await waitStatus(page, () => { const s = window.__muslin.status(); return s.hasResult && s.simPath === "worker" && s.result && s.result.particles > 0 && document.getElementById("busy-msg").hidden; }, 60000);

  // UV editor on the simulated mesh: build, mark a seam by clicking the canvas, transform, undo/redo, save and restore.
  await page.click("#btn-uv-new");
  const uv1 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.islands > 0, 30000);
  ok("UV editor builds a seam-aware layout from the last simulation", uv1.uv && uv1.uv.islands >= 1 && uv1.pattern.hasUvEdit && uv1.uv.seamCutEdges >= 0 && typeof uv1.uv.overlapFree === "boolean",
    `${uv1.uv.islands} island(s), seam-cut edges ${uv1.uv.seamCutEdges}, stretch max ${Number(uv1.uv.stretchMax).toFixed(3)}, overlap-free ${uv1.uv.overlapFree}`);
  const uvDetail = await page.evaluate(() => window.__muslin.uvDetail());
  ok("UV layout carries real UVs and triangles from muslin-core", uvDetail && Array.isArray(uvDetail.uvs) && uvDetail.uvs.length > 0 && Array.isArray(uvDetail.triangles) && uvDetail.triangles.length > 0 && Array.isArray(uvDetail.islandBoxes) && uvDetail.islandBoxes.length === uv1.uv.islands,
    `${uvDetail.uvs.length} UVs, ${uvDetail.triangles.length} triangles, ${uvDetail.islandBoxes.length} island boxes, ${(uvDetail.manualSeams || []).length} manual seams`);
  const tri0 = uvDetail.triangles[0];
  const c0 = uvDetail.cornerUvs ? uvDetail.cornerUvs[0] : tri0;
  const puv0 = uvDetail.uvs[c0[0]], puv1 = uvDetail.uvs[c0[1]];
  const clickU = (puv0[0] + puv1[0]) / 2, clickV = (puv0[1] + puv1[1]) / 2;
  await page.locator("#uv-canvas").scrollIntoViewIfNeeded();
  await page.waitForTimeout(150);
  const uvBox = await page.locator("#uv-canvas").boundingBox();
  await page.mouse.click(uvBox.x + clickU * uvBox.width, uvBox.y + (1 - clickV) * uvBox.height);
  const uv2 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.manualSeams === 1, 15000);
  ok("clicking a triangle edge in the UV canvas marks a manual UV seam", uv2.uv && uv2.uv.manualSeams === 1 && uv2.uv.undoDepth === 1,
    `manual seams ${uv2.uv.manualSeams}, islands ${uv2.uv.islands}, undo ${uv2.uv.undoDepth}`);
  await page.selectOption("#uv-island", "0");
  await page.fill("#uv-du", "0.03");
  await page.fill("#uv-dv", "0");
  await page.click("#btn-uv-move");
  const uv3 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.undoDepth === 2, 15000);
  await page.fill("#uv-rot", "15");
  await page.click("#btn-uv-rotate");
  const uv4 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.undoDepth === 3, 15000);
  await page.fill("#uv-scale", "0.9");
  await page.click("#btn-uv-scale");
  const uv5 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.undoDepth === 4, 15000);
  ok("UV island move, rotate and scale keep one transform and stack undo steps", uv3.uv.transforms === 1 && uv4.uv.transforms === 1 && uv5.uv.transforms === 1 && uv5.uv.undoDepth === 4,
    `transforms ${uv5.uv.transforms}, undo ${uv5.uv.undoDepth}, seam-cut edges ${uv5.uv.seamCutEdges}`);
  await page.click("#btn-uv-repack");
  const uv6 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.undoDepth === 5 && window.__muslin.status().uv.transforms === 0, 15000);
  ok("UV repack clears island transforms", uv6.uv.transforms === 0 && uv6.uv.undoDepth === 5, `transforms ${uv6.uv.transforms}, undo ${uv6.uv.undoDepth}`);
  await page.click("#btn-uv-undo");
  const uv7 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.transforms === 1 && window.__muslin.status().uv.undoDepth === 4, 15000);
  await page.click("#btn-uv-redo");
  const uv8 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.transforms === 0 && window.__muslin.status().uv.undoDepth === 5, 15000);
  await page.click("#btn-uv-undo");
  const uv9 = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.transforms === 1 && window.__muslin.status().uv.undoDepth === 4, 15000);
  ok("UV undo and redo restore the transform state", uv7.uv.transforms === 1 && uv8.uv.transforms === 0 && uv9.uv.transforms === 1 && uv9.uv.undoDepth === 4,
    `after undo ${uv7.uv.undoDepth} (transforms ${uv7.uv.transforms}), redo ${uv8.uv.undoDepth} (transforms ${uv8.uv.transforms}), undo ${uv9.uv.undoDepth} (transforms ${uv9.uv.transforms})`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-uv-1440.png") });
  const dlUv = await grabDownload(page, () => page.click("#btn-save-muslin"));
  let savedUv = null;
  try { savedUv = JSON.parse(dlUv.buf.toString("utf8")); } catch (err) { savedUv = null; }
  const savedDoc = savedUv && savedUv.uv_edit ? savedUv.uv_edit : null;
  ok("Save .muslin stores the UV edit document in Pattern::uv_edit", dlUv.name.endsWith(".muslin") && savedDoc && savedDoc.format === "muslin-uv-edit" && (savedDoc.manual_seams || []).length === 1 && (savedDoc.transforms || []).length === 1 && (savedDoc.undo || []).length === 4,
    `${dlUv.name}, ${dlUv.buf.length} bytes, manual seams ${savedDoc ? (savedDoc.manual_seams || []).length : "?"}, transforms ${savedDoc ? (savedDoc.transforms || []).length : "?"}, undo ${savedDoc ? (savedDoc.undo || []).length : "?"}`);
  await page.reload({ waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  await page.setInputFiles("#file-muslin", dlUv.path);
  await page.waitForFunction((want) => {
    const s = window.__muslin.status();
    return s.pattern && s.pattern.name === want && s.pattern.hasUvEdit && s.undoDepth === 0;
  }, savedUv ? savedUv.name : "", { timeout: 30000 }).catch(() => {});
  await page.waitForTimeout(300);
  await setNumber(page, "sim-steps", 20);
  await page.click("#btn-run-panel");
  const stUvRun = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.simPath === "worker" && s.result && s.result.steps === 20 && document.getElementById("busy-msg").hidden;
  }, 180000);
  await page.click("#btn-uv-restore");
  const uvRestored = await waitStatus(page, () => window.__muslin.status().uv && window.__muslin.status().uv.manualSeams === 1 && window.__muslin.status().uv.transforms === 1, 30000);
  ok("the saved UV edit restores from the opened .muslin after reload and a new simulation", uvRestored.uv && uvRestored.uv.manualSeams === 1 && uvRestored.uv.transforms === 1 && uvRestored.uv.undoDepth === 4 && Number.isFinite(Number(uvRestored.uv.stretchMax)) && uvRestored.pattern.hasUvEdit,
    `manual seams ${uvRestored.uv.manualSeams}, transforms ${uvRestored.uv.transforms}, islands ${uvRestored.uv.islands}, stretch max ${Number(uvRestored.uv.stretchMax).toFixed(3)}, overlap-free ${uvRestored.uv.overlapFree}, UV undo ${uvRestored.uv.undoDepth}`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-uv-restored-1440.png") });

  // Manual UV edit carried into OBJ, glTF and GLB exports.
  const uvDetailNow = await page.evaluate(() => window.__muslin.uvDetail());
  const expectedUvPairs = [];
  for (let ti = 0; ti < uvDetailNow.triangles.length; ti++) {
    const corner = uvDetailNow.cornerUvs && uvDetailNow.cornerUvs[ti] ? uvDetailNow.cornerUvs[ti] : uvDetailNow.triangles[ti];
    for (const slot of corner) {
      const uv = uvDetailNow.uvs[slot];
      expectedUvPairs.push([Math.round(uv[0] * 1e5), Math.round(uv[1] * 1e5)]);
    }
  }
  expectedUvPairs.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const sortUvPairs = (list) => list.map((uv) => [Math.round(uv[0] * 1e5), Math.round(uv[1] * 1e5)]).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  // Compare UV multisets with a 1e-5 tolerance. A plain sorted-list compare can pair the wrong
  // entries when a rounding step of 1 unit reorders tied coordinates.
  const sameUvPairs = (got, want) => {
    if (got.length !== want.length) return false;
    const buckets = new Map();
    want.forEach((uv, i) => {
      if (!buckets.has(uv[0])) buckets.set(uv[0], []);
      buckets.get(uv[0]).push(i);
    });
    const used = new Uint8Array(want.length);
    for (const g of got) {
      let found = -1;
      for (let dx = -1; dx <= 1 && found < 0; dx++) {
        const list = buckets.get(g[0] + dx);
        if (!list) continue;
        for (const idx of list) {
          if (!used[idx] && Math.abs(want[idx][1] - g[1]) <= 1) { found = idx; break; }
        }
      }
      if (found < 0) return false;
      used[found] = 1;
    }
    return true;
  };
  const objCornerUvs = (text) => {
    const vts = [];
    for (const line of text.split("\n")) {
      if (line.startsWith("vt ")) {
        const parts = line.trim().split(/\s+/);
        vts.push([Number(parts[1]), Number(parts[2])]);
      }
    }
    const out = [];
    let group = "";
    for (const line of text.split("\n")) {
      if (line.startsWith("g ")) group = line.trim().slice(2);
      if (line.startsWith("f ") && !group.startsWith("trim_") && !group.startsWith("buttonhole_") && group !== "muslin_cloth") {
        for (const corner of line.trim().split(/\s+/).slice(1)) {
          const vt = Number(corner.split("/")[1]) - 1;
          out.push(vts[vt]);
        }
      }
    }
    return out;
  };
  const readGltfUvs = (doc, bin) => {
    const out = [];
    for (const prim of doc.meshes[0].primitives) {
      const acc = doc.accessors[prim.attributes.TEXCOORD_0];
      const view = doc.bufferViews[acc.bufferView];
      const offset = view.byteOffset || 0;
      const uvs = [];
      for (let i = 0; i < acc.count; i++) {
        const base = offset + i * 8;
        uvs.push([bin.readFloatLE(base), bin.readFloatLE(base + 4)]);
      }
      const idxAcc = doc.accessors[prim.indices];
      const idxView = doc.bufferViews[idxAcc.bufferView];
      const idxOffset = idxView.byteOffset || 0;
      for (let i = 0; i < idxAcc.count; i++) {
        const value = idxAcc.componentType === 5123 ? bin.readUInt16LE(idxOffset + i * 2) : bin.readUInt32LE(idxOffset + i * 4);
        out.push(uvs[value]);
      }
    }
    return out;
  };
  await page.click('.tm-rail-btn[data-panel="export"]');
  const dlUvObj = await grabDownload(page, () => page.click("#btn-export-obj"));
  const uvObjText = dlUvObj.buf.toString("utf8");
  const dlUvGltf = await grabDownload(page, () => page.click("#btn-export-gltf"));
  const uvGltfDoc = JSON.parse(dlUvGltf.buf.toString("utf8"));
  const uvGltfBin = Buffer.from(uvGltfDoc.buffers[0].uri.split(",")[1], "base64");
  const dlUvGlb = await grabDownload(page, () => page.click("#btn-export-glb"));
  const glbBuf = dlUvGlb.buf;
  const glbJsonLen = glbBuf.readUInt32LE(12);
  const glbDoc = JSON.parse(glbBuf.subarray(20, 20 + glbJsonLen).toString("utf8"));
  const glbBinStart = 20 + glbJsonLen + 8;
  const glbBin = glbBuf.subarray(glbBinStart, glbBinStart + glbBuf.readUInt32LE(20 + glbJsonLen));
  const uvObjPairs = sortUvPairs(objCornerUvs(uvObjText));
  const uvGltfPairs = sortUvPairs(readGltfUvs(uvGltfDoc, uvGltfBin));
  const uvGlbPairs = sortUvPairs(readGltfUvs(glbDoc, glbBin));
  const uvObjMarker = uvObjText.includes("# uv source: manual UV edit (Pattern::uv_edit)");
  const uvObjSame = sameUvPairs(uvObjPairs, expectedUvPairs);
  ok("OBJ export carries the manual UV edit (per-corner seams and island transforms)", uvObjMarker && uvObjSame,
    `${dlUvObj.name}: marker ${uvObjMarker}, ${uvObjPairs.length}/${expectedUvPairs.length} face-corner UVs, ${uvObjSame ? "all within 1e-5 of the UV document" : "do not match the UV document"}`);
  ok("glTF export carries the manual UV edit in TEXCOORD_0", sameUvPairs(uvGltfPairs, expectedUvPairs),
    `${dlUvGltf.name}, ${dlUvGltf.buf.length} bytes: ${uvGltfPairs.length} triangle-corner UVs match the UV document`);
  ok("GLB export carries the manual UV edit in TEXCOORD_0", sameUvPairs(uvGlbPairs, expectedUvPairs) && glbDoc.asset.version === "2.0",
    `${dlUvGlb.name}, ${dlUvGlb.buf.length} bytes: ${uvGlbPairs.length} triangle-corner UVs match the UV document`);
  const glbMaterials = (glbDoc.materials || []).map((m) => m.name);
  ok("GLB export uses the chosen trim materials (button leather, zipper nylon) as trim materials",
    glbMaterials.includes("fabric_leather") && glbMaterials.includes("fabric_nylon") && glbMaterials.includes("trim_thread"),
    `materials: ${glbMaterials.join(", ")}`);
  // glTF and GLB carry each trim preset's base colour as baseColorFactor, and trim primitives use it.
  const baseColourOf = (doc, name) => { const m = (doc.materials || []).find((x) => x.name === name); return m && m.pbrMetallicRoughness ? m.pbrMetallicRoughness.baseColorFactor : null; };
  const nearFactor = (got, rgb) => Array.isArray(got) && got.length === 4 && rgb.every((v, i) => Math.abs(got[i] - v) < 1e-6) && Math.abs(got[3] - 1) < 1e-9;
  const trimBodyMat = (doc, id) => { const mesh = (doc.meshes || []).find((m) => m.name === "trim_" + id); const prim = mesh && mesh.primitives ? mesh.primitives[0] : null; const mat = prim && prim.material != null ? doc.materials[prim.material] : null; return mat ? mat.name : null; };
  const gltfThread = baseColourOf(uvGltfDoc, "trim_thread");
  const glbThread = baseColourOf(glbDoc, "trim_thread");
  const exportColours = (doc, thread) => ({
    leather: nearFactor(baseColourOf(doc, "fabric_leather"), presetColor.leather),
    nylon: nearFactor(baseColourOf(doc, "fabric_nylon"), presetColor.nylon),
    silk: nearFactor(baseColourOf(doc, "fabric_silk"), presetColor.silk),
    denim: nearFactor(baseColourOf(doc, "fabric_denim"), presetColor.denim),
    thread: nearFactor(thread, [0.86, 0.84, 0.76]),
    trim1Body: trimBodyMat(doc, "trim-1") === "fabric_leather",
    trim2Body: trimBodyMat(doc, "trim-2") === "fabric_nylon",
  });
  const gltfColours = exportColours(uvGltfDoc, gltfThread);
  const glbColours = exportColours(glbDoc, glbThread);
  ok("glTF export writes each trim preset's base colour as baseColorFactor and binds trim bodies to it",
    Object.values(gltfColours).every(Boolean),
    `fabric_leather ${JSON.stringify(baseColourOf(uvGltfDoc, "fabric_leather"))}, fabric_nylon ${JSON.stringify(baseColourOf(uvGltfDoc, "fabric_nylon"))}, fabric_silk ${JSON.stringify(baseColourOf(uvGltfDoc, "fabric_silk"))}, fabric_denim ${JSON.stringify(baseColourOf(uvGltfDoc, "fabric_denim"))}, trim_thread ${JSON.stringify(gltfThread)}; trim-1 body ${trimBodyMat(uvGltfDoc, "trim-1")}, trim-2 body ${trimBodyMat(uvGltfDoc, "trim-2")}`);
  ok("GLB export writes each trim preset's base colour as baseColorFactor and binds trim bodies to it",
    Object.values(glbColours).every(Boolean),
    `fabric_leather ${JSON.stringify(baseColourOf(glbDoc, "fabric_leather"))}, fabric_nylon ${JSON.stringify(baseColourOf(glbDoc, "fabric_nylon"))}, fabric_silk ${JSON.stringify(baseColourOf(glbDoc, "fabric_silk"))}, fabric_denim ${JSON.stringify(baseColourOf(glbDoc, "fabric_denim"))}, trim_thread ${JSON.stringify(glbThread)}; trim-1 body ${trimBodyMat(glbDoc, "trim-1")}, trim-2 body ${trimBodyMat(glbDoc, "trim-2")}`);
  numbers.trimColours = { presetSrgb, trim3d: trim3d.map((o) => ({ id: o.id, material: o.material, color: o.color })), trim2d: attTrims2d.map((it) => ({ id: it.id, material: it.material, rgb: it.rgb })), canvasPixels: colourPixels, gltfColours, glbColours };
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await page.waitForTimeout(150);
  numbers.uv = {
    file: dlUv.name, bytes: dlUv.buf.length, islands: uvRestored.uv.islands, manualSeams: uvRestored.uv.manualSeams,
    transforms: uvRestored.uv.transforms, seamCutEdges: uvRestored.uv.seamCutEdges, stretchMax: uvRestored.uv.stretchMax,
    overlapFree: uvRestored.uv.overlapFree, restoreSteps: stUvRun.result.steps,
  };
  numbers.muslinRoundTrip = { file: dlMuslin.name, bytes: dlMuslin.buf.length, restoredPleatWidth: rPleat ? Number(rPleat.width_mm) : null, restoredDartIntake: rDart ? Number(rDart.intakeMm.toFixed(2)) : null, restoredNotch: rNotch ? rNotch.kind : null, workerSteps: stLoadedRun.result.steps };
  numbers.attachments3d = { trims: trim3d.map((o) => ({ id: o.id, kind: o.kind, triangles: o.triangles, threadTriangles: o.threadTriangles })), buttonholes: hole3d.map((o) => ({ id: o.id, triangles: o.triangles })), overlayPixels: ov3d.drawn, brightPixels: ov3d.bright, draws: ov3d.draw ? ov3d.draw.draws : 0 };
  numbers.attachments2d = { trims: attTrims2d.length, buttonholes: attHoles2d.length, items: attItems.map((it) => ({ id: it.id, kind: it.kind, subkind: it.subkind, triangles: it.triangles, probe: it.probe })) };

  // theme back to dark for the rest
  await setTheme(page, "dark");
  await page.waitForTimeout(100);
  ok("desktop page has no console errors", dErrors.length === 0, dErrors.join(" | "));
  await dCtx.close();

  // ------------------------------------------------------------------ phone
  section("Phone 390 x 844");
  const pErrors = [];
  const { context: pCtx, page: phone } = await boot(browser, base, { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true }, pErrors);
  const ps0 = await waitStatus(phone, () => window.__muslin.status().hasResult && window.__muslin.status().result.steps > 0);
  const ppx = await phone.evaluate(() => window.__muslin.renderNow());
  ok("phone: boots at 390 px with WebGL and a real drape simulation", /WebGL/.test(ps0.backend) && ps0.result.steps === 60 && ppx.mean > 10,
    `${ps0.backend}, ${ps0.result.steps} steps, ${ps0.result.particles} particles, mean ${ppx.mean.toFixed(2)}`);
  await phone.screenshot({ path: path.join(CHECKS, "phone-dark-390.png") });
  const layP = await layoutScan(phone);
  ok("phone layout: no sideways scroll and no clipped text", layP.scrollWidth <= layP.innerWidth && layP.bodyScrollWidth <= layP.innerWidth && layP.bad.length === 0,
    `scrollWidth ${layP.scrollWidth}/${layP.innerWidth}, body ${layP.bodyScrollWidth}, issues ${layP.bad.join("; ") || "none"}`);
  const s2p = await s2Scan(phone);
  ok("Spectrum 2: every visible control on the phone page carries an S2 component class", s2p.missing.length === 0 && s2p.count >= 10,
    `${s2p.count} controls, missing ${s2p.missing.join(", ") || "none"}`);
  await phone.click('.tm-view-tab[data-view="2d"]');
  await phone.waitForTimeout(200);
  const p2d = await phone.evaluate(() => window.__muslin.renderNow());
  await setTheme(phone, "light");
  await phone.waitForTimeout(150);
  await phone.screenshot({ path: path.join(CHECKS, "phone-light-390.png") });
  const layP2 = await layoutScan(phone);
  ok("phone: 2D pattern view draws and light theme keeps the layout", p2d.drawn > 1500 && layP2.scrollWidth <= layP2.innerWidth && layP2.bad.length === 0,
    `2D drawn ${p2d.drawn}, scrollWidth ${layP2.scrollWidth}`);
  // Phone pass over the cloth panel, the clip editor and the paint view.
  await setTheme(phone, "dark");
  await phone.locator('.tm-rail-btn[data-panel="pattern"]').click();
  await phone.waitForTimeout(150);
  if (!(await phone.locator("#panel").isVisible())) await phone.locator("#rail-panel-toggle").click();
  await phone.waitForTimeout(100);
  await phone.selectOption("#sim-template", "tshirt");
  await waitStatus(phone, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; }, 60000);
  if (!(await phone.locator("#sim-avatar").isChecked())) await phone.locator("#sim-avatar").check();
  if (!(await phone.locator("#sim-rig").isChecked())) await phone.locator("#sim-rig").check();
  await setNumber(phone, "sim-steps", 20);
  await phone.locator("#btn-run-panel").scrollIntoViewIfNeeded();
  await phone.click("#btn-run-panel");
  const phoneCloth = await waitStatus(phone, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.clips && s.rig.clips.length >= 2 && s.rig.joints && s.rig.joints.length === 13; }, 180000);
  const clothLayout = await layoutScan(phone);
  const clothControls = await phone.evaluate(() => Boolean(document.getElementById("sim-template") && document.getElementById("sim-fabric") && document.getElementById("sim-steps") && document.getElementById("btn-run-panel") && document.getElementById("rig-editor")));
  ok("phone cloth panel: runs avatar+drape with the rig, shows its controls and keeps the layout at 390 px",
    clothControls && phoneCloth.result.steps === 20 && phoneCloth.rig.jointCount === 13 && clothLayout.scrollWidth <= clothLayout.innerWidth && clothLayout.bodyScrollWidth <= clothLayout.innerWidth && clothLayout.bad.length === 0,
    `${phoneCloth.result.steps} steps, ${phoneCloth.result.particles} particles, rig ${phoneCloth.rig.jointCount} joints, scrollWidth ${clothLayout.scrollWidth}/${clothLayout.innerWidth}, issues ${clothLayout.bad.join("; ") || "none"}`);
  await phone.screenshot({ path: path.join(CHECKS, "phone-cloth-panel-390.png") });
  await phone.screenshot({ path: path.join(MEASURE, "v3.1.0-r6-item3-phone-390-cloth-panel.png") });
  // Clip editor.
  await phone.locator("#rig-editor").scrollIntoViewIfNeeded();
  await phone.waitForTimeout(100);
  await phone.selectOption("#rig-clip", "turn");
  await phone.fill("#rig-new-clip", "phoneclip");
  await phone.locator("#btn-rig-create-clip").scrollIntoViewIfNeeded();
  await phone.click("#btn-rig-create-clip");
  const phoneClip = await waitStatus(phone, () => { const s = window.__muslin.status(); return s.rig && s.rig.clips.some((c) => c.name === "phoneclip"); }, 60000);
  const clipLayout = await layoutScan(phone);
  const clipControls = await phone.evaluate(() => {
    const ids = ["rig-clip", "rig-new-clip", "btn-rig-create-clip", "rig-key-joint", "rig-key-time", "btn-rig-set-key", "btn-rig-delete-clip"];
    return ids.every((id) => Boolean(document.getElementById(id)));
  });
  ok("phone clip editor: creates a clip through the panel and keeps the layout at 390 px",
    clipControls && phoneClip.rig.clips.map((c) => c.name).includes("phoneclip") && clipLayout.scrollWidth <= clipLayout.innerWidth && clipLayout.bodyScrollWidth <= clipLayout.innerWidth && clipLayout.bad.length === 0,
    `clips [${phoneClip.rig.clips.map((c) => c.name).join(", ")}], scrollWidth ${clipLayout.scrollWidth}/${clipLayout.innerWidth}, issues ${clipLayout.bad.join("; ") || "none"}`);
  await phone.screenshot({ path: path.join(CHECKS, "phone-clip-editor-390.png") });
  await phone.screenshot({ path: path.join(MEASURE, "v3.1.0-r6-item3-phone-390-clip-editor.png") });
  // Paint view: turn on paint mode in the panel and drag on the 3D cloth.
  await phone.locator("#rig-paint-joint").scrollIntoViewIfNeeded();
  await phone.selectOption("#rig-paint-joint", "left_upper_arm");
  await phone.locator("#rig-paint-mode").scrollIntoViewIfNeeded();
  if (!(await phone.locator("#rig-paint-mode").isChecked())) await phone.locator("#rig-paint-mode").check();
  await phone.locator('.tm-view-tab[data-view="3d"]').click();
  await phone.waitForTimeout(200);
  const pBox = await phone.locator("#viewport3d").boundingBox();
  const pPaint = { x: pBox.x + pBox.width / 2, y: pBox.y + pBox.height / 2 };
  await phone.mouse.move(pPaint.x, pPaint.y);
  await phone.mouse.down();
  await phone.mouse.move(pPaint.x + 12, pPaint.y - 6, { steps: 3 });
  await phone.mouse.up();
  await phone.waitForTimeout(300);
  const phoneSkin = await phone.evaluate(() => window.__muslin.rigSkinState());
  const paintLayout = await layoutScan(phone);
  ok("phone paint view: paints skin weights on the 3D cloth and keeps the layout at 390 px",
    phoneSkin.paintMode === true && phoneSkin.paintJoint === "left_upper_arm" && phoneSkin.strokes >= 1 && phoneSkin.report && phoneSkin.report.affectedVertices > 0 && paintLayout.scrollWidth <= paintLayout.innerWidth && paintLayout.bodyScrollWidth <= paintLayout.innerWidth && paintLayout.bad.length === 0,
    `strokes ${phoneSkin.strokes}, affected ${phoneSkin.report ? phoneSkin.report.affectedVertices : 0} vertices, max delta ${phoneSkin.report ? phoneSkin.report.maxWeightDelta.toFixed(4) : "?"}, viewport ${Math.round(pBox.width)}x${Math.round(pBox.height)}, scrollWidth ${paintLayout.scrollWidth}/${paintLayout.innerWidth}, issues ${paintLayout.bad.join("; ") || "none"}`);
  await phone.screenshot({ path: path.join(CHECKS, "phone-paint-view-390.png") });
  await phone.screenshot({ path: path.join(MEASURE, "v3.1.0-r6-item3-phone-390-paint-view.png") });
  numbers.phone390 = {
    viewport: { width: 390, height: 844, deviceScaleFactor: 2 },
    cloth: { steps: phoneCloth.result.steps, particles: phoneCloth.result.particles, triangles: phoneCloth.result.triangles, rigJoints: phoneCloth.rig.jointCount, clips: phoneCloth.rig.clips.map((c) => c.name), layout: clothLayout },
    clipEditor: { clips: phoneClip.rig.clips.map((c) => c.name), layout: clipLayout },
    paint: { strokes: phoneSkin.strokes, report: phoneSkin.report, layout: paintLayout },
  };
  ok("phone page has no console errors", pErrors.length === 0, pErrors.join(" | "));
  await pCtx.close();

  // ----------------------------------------------------------- WebGL 1 path
  section("WebGL 1 fallback (?gl=1)");
  const w1Errors = [];
  const { context: w1Ctx, page: w1 } = await boot(browser, base + "?gl=1", { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, w1Errors);
  const w1s = await waitStatus(w1, () => window.__muslin.status().hasResult && window.__muslin.status().result.steps > 0);
  const w1px = await w1.evaluate(() => window.__muslin.renderNow());
  await w1.screenshot({ path: path.join(CHECKS, "desktop-webgl1-1440.png") });
  ok("WebGL 1 fallback runs the solver and draws the 3D drape", w1s.backend === "WebGL 1" && w1s.result.steps === 60 && w1px.mean > 10 && w1px.warm > 50,
    `${w1s.backend}, ${w1s.result.steps} steps, mean ${w1px.mean.toFixed(2)}, warm ${w1px.warm}`);
  ok("WebGL 1 page has no console errors", w1Errors.length === 0, w1Errors.join(" | "));
  await w1Ctx.close();

  // ------------------------------------------------------------- share link
  section("Share link (#pattern=v1, no backend)");
  const shErrors = [];
  const { context: shCtx, page: sh } = await boot(browser, base, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, shErrors);
  const waitSh = async (fn) => { await sh.waitForFunction(fn, null, { timeout: 30000 }); return sh.evaluate(() => window.__muslin.status()); };
  await sh.selectOption("#sim-template", "ensemble");
  await waitSh(() => { const s = window.__muslin.status(); return s.template === "ensemble" && !s.hasResult && s.editCount === 0; });
  await sh.waitForTimeout(150);
  // Edits of several kinds through the real UI: rename, grade, add seam, add buttonhole, add trim, add pin, add tack.
  await sh.fill("#edit-piece-name", "Shared panel");
  await sh.click("#btn-rename-piece");
  const shAfterRename = await waitSh(() => window.__muslin.status().editCount === 1);
  await sh.selectOption("#grade-base", "m");
  await sh.selectOption("#grade-target", "l");
  await sh.click("#btn-grade");
  await waitSh(() => window.__muslin.status().editCount === 2);
  await sh.click("#btn-add-seam");
  await waitSh(() => window.__muslin.status().editCount === 3);
  await sh.fill("#btn-hole-angle", "0");
  await sh.fill("#btn-hole-length", "18");
  await sh.click("#btn-add-buttonhole");
  await waitSh(() => window.__muslin.status().editCount === 4);
  const shTrimSeam = await sh.evaluate(() => { const el = document.getElementById("trim-seam"); return el && el.options.length ? el.options[0].value : ""; });
  await sh.selectOption("#trim-kind", "button");
  await sh.selectOption("#trim-attach", "seam");
  await sh.selectOption("#trim-seam", shTrimSeam);
  await sh.fill("#trim-spacing", "60");
  await sh.fill("#trim-size", "18");
  await sh.fill("#trim-offset", "0");
  await sh.fill("#trim-start", "0");
  await sh.click("#btn-add-trim");
  await waitSh(() => window.__muslin.status().editCount === 5);
  const shPinSeam = await sh.evaluate(() => { const el = document.getElementById("pin-seam"); return el && el.options.length ? el.options[0].value : ""; });
  await sh.selectOption("#pin-target", "seam");
  await sh.selectOption("#pin-seam", shPinSeam);
  await sh.fill("#pin-release", "5");
  await sh.click("#btn-add-pin");
  await waitSh(() => window.__muslin.status().editCount === 6);
  await sh.fill("#tack-x", "15");
  await sh.fill("#tack-y", "-10");
  await sh.fill("#tack-release", "6");
  await sh.click("#btn-add-tack");
  const shEdited = await waitSh(() => window.__muslin.status().editCount === 7);
  const shareSnap = (st) => JSON.stringify({
    template: st.template, pieces: st.pattern.pieces, pieceIds: st.pattern.pieceIds, pieceNames: st.pattern.pieceNames,
    sewing: st.pattern.sewing, sewings: st.pattern.sewings, seamAllowances: st.pattern.seamAllowances,
    trims: st.pattern.trims, buttonholes: st.pattern.buttonholes, pins: st.pattern.pins, tacks: st.pattern.tacks,
    pleats: st.pattern.pleats, darts: st.pattern.darts, notches: st.pattern.notches, seamLines: st.pattern.seamLines,
    segmentCounts: st.pattern.segmentCounts,
  });
  const editedSnap = shareSnap(shEdited);
  ok("share: test pattern has edits incl. trim, buttonhole, pin and tack",
    shEdited.pattern.trims.length >= 1 && shEdited.pattern.buttonholes.length >= 1 && shEdited.pattern.pins.length >= 1 && shEdited.pattern.tacks.length >= 1 && shEdited.pattern.pieceNames.includes("Shared panel") && shEdited.editCount === 7,
    `${shEdited.editCount} edits, ${shEdited.pattern.trims.length} trim(s), ${shEdited.pattern.buttonholes.length} buttonhole(s), ${shEdited.pattern.pins.length} pin(s), ${shEdited.pattern.tacks.length} tack(s)`);
  await sh.click('#btn-share');
  const shOpen = await waitSh(() => { const s = window.__muslin.status(); return Boolean(s.share) && document.getElementById("share-link") && document.getElementById("share-link").value.startsWith("http"); });
  const shareLink = await sh.inputValue("#share-link");
  const shareHash = shareLink.slice(shareLink.indexOf("#"));
  const shareToken = shareHash.slice("#pattern=".length);
  const shareFmt = /^v1([zp])\.([A-Za-z0-9_-]+)$/.exec(shareToken);
  const shareCopyEnabled = await sh.evaluate(() => !document.getElementById("btn-share-copy").disabled);
  ok("share: Share panel builds a versioned #pattern= link at or under the 8,000-character cap",
    Boolean(shareFmt) && shOpen.share.version === 1 && shOpen.share.edits === 7 && shOpen.share.cap === 8000 && shareLink.length === shOpen.share.length && shareLink.length <= 8000 && shOpen.share.overCap === false && shareCopyEnabled,
    `format v1${shareFmt ? shareFmt[1] : "?"}, ${shareLink.length} / 8000 chars, payload ${shOpen.share.payloadBytes} bytes → ${shOpen.share.encodedBytes} bytes (${shOpen.share.compressed ? "deflate-raw" : "plain"} + base64url), ${shOpen.share.edits} edits, copy enabled`);
  await sh.screenshot({ path: path.join(CHECKS, "desktop-share-1440.png") });
  await sh.click("#btn-share-refresh");
  await sh.waitForTimeout(250);
  const shareLinkAgain = await sh.inputValue("#share-link");
  ok("share: the same template and edits give the same link", shareLinkAgain === shareLink, `${shareLinkAgain.length} chars, identical ${shareLinkAgain === shareLink}`);
  const shareStateLine = await sh.locator("#share-state").textContent();
  const shareNoteText = await sh.locator("#panel-body").textContent();
  ok("share: the UI states the cap and what a link cannot carry",
    /8,000 characters/.test(shareNoteText) && /does not carry the simulated mesh\/drape or manual UV edits/.test(shareNoteText) && /7000|8000/.test(shareNoteText.replace(/,/g, "")),
    shareStateLine.replace(/\s+/g, " ").slice(0, 180));

  // Run link: pattern + every solver setting, opens straight into a run.
  await sh.click('.tm-rail-btn[data-panel="pattern"]');
  await sh.waitForTimeout(150);
  await sh.selectOption("#sim-fabric", "denim");
  await setNumber(sh, "sim-steps", 40);
  await setNumber(sh, "sim-spacing", 35);
  await setNumber(sh, "sim-substeps", 2);
  await setNumber(sh, "sim-iterations", 6);
  await setNumber(sh, "sim-wind", 3.5);
  if (await sh.isChecked("#sim-avatar")) await sh.uncheck("#sim-avatar");
  if (!(await sh.isChecked("#sim-self"))) await sh.check("#sim-self");
  await waitSh(() => { const s = window.__muslin.status(); return s.fabric === "denim" && s.stepsSetting === 40 && s.spacingMm === 35 && s.substeps === 2 && s.iterations === 6 && s.windSpeedMS === 3.5 && s.avatar === false && s.selfCollision === true; });
  const handSettings = { steps: 40, fabric: "denim", spacingMm: 35, substeps: 2, iterations: 6, windSpeedMS: 3.5, avatar: false, selfCollision: true };
  await sh.click('#btn-share');
  const shRunOpen = await waitSh(() => { const s = window.__muslin.status(); return Boolean(s.shareRun) && document.getElementById("share-run-link") && document.getElementById("share-run-link").value.startsWith("http"); });
  const runLink = await sh.inputValue("#share-run-link");
  const runHash = runLink.slice(runLink.indexOf("#"));
  const runToken = runHash.slice("#run=".length);
  const runFmt = /^v(\d+)([zp])\.([A-Za-z0-9_-]+)$/.exec(runToken);
  const runCopyEnabled = await sh.evaluate(() => !document.getElementById("btn-share-run-copy").disabled);
  const runVals = shRunOpen.shareRun.run || {};
  ok("share: Share panel builds a versioned #run= v2 link with the pattern and all run settings under the cap",
    Boolean(runFmt) && runFmt[1] === "2" && runHash.startsWith("#run=") && shRunOpen.shareRun.version === 2 && shRunOpen.shareRun.kind === "run" && runVals.steps === 40 && runVals.fabric === "denim" && runVals.spacingMm === 35 && runVals.substeps === 2 && runVals.iterations === 6 && runVals.windSpeedMS === 3.5 && runVals.avatar === false && runVals.selfCollision === true && shRunOpen.shareRun.edits === 7 && shRunOpen.shareRun.cap === 8000 && shRunOpen.shareRun.overCap === false && runLink.length === shRunOpen.shareRun.length && runLink.length <= 8000 && runCopyEnabled && runLink.length > shareLink.length,
    `format v${runFmt ? runFmt[1] + runFmt[2] : "?"}, ${runLink.length} / 8000 chars (pattern-only link ${shareLink.length}), payload ${shRunOpen.shareRun.payloadBytes} bytes → ${shRunOpen.shareRun.encodedBytes} bytes (${shRunOpen.shareRun.compressed ? "deflate-raw" : "plain"} + base64url), run ${runVals.steps} steps / ${runVals.fabric} / ${runVals.spacingMm} mm / ${runVals.substeps} substeps / ${runVals.iterations} iterations / ${runVals.windSpeedMS} m/s wind / avatar ${runVals.avatar} / self-collision ${runVals.selfCollision}, copy enabled`);
  const runStateLine = (await sh.locator("#share-run-state").textContent()).replace(/\s+/g, " ");
  const runNoteText = (await sh.locator("#panel-body").textContent()).replace(/\s+/g, " ");
  ok("share: the Run link UI lists every carried setting, says the mesh is computed not carried, and that manual UV and non-solver state are not carried",
    /computed here, not carried/.test(runNoteText) && /steps, fabric preset, mesh spacing \(mm\), substeps, constraint iterations, wind speed \(m\/s\), avatar placement and self-collision/.test(runNoteText) && /older #run=v1\.\.\. links still open with page defaults/.test(runNoteText) && /cannot carry manual UV edits/.test(runNoteText) && /view, camera, theme and panel state are not in it/.test(runNoteText) && /8,000 characters/.test(runNoteText) && /run 40 steps, denim fabric, 35 mm spacing, 2 substeps, 6 iterations, 3\.5 m\/s wind, avatar off, self-collision on/.test(runStateLine),
    runStateLine.slice(0, 220));
  await sh.locator("#share-run-link").scrollIntoViewIfNeeded();
  await sh.screenshot({ path: path.join(CHECKS, "desktop-share-run-1440.png") });
  await sh.click("#btn-share-refresh");
  await sh.waitForTimeout(250);
  const runLinkAgain = await sh.inputValue("#share-run-link");
  ok("share: the same template, edits and run settings give the same run link", runLinkAgain === runLink, `${runLinkAgain.length} chars, identical ${runLinkAgain === runLink}`);

  // Open the link in a fresh context: it rebuilds the same edited pattern.
  const shareFreshErrors = [];
  const { context: shareFreshCtx, page: shareFresh } = await boot(browser, shareLink, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, shareFreshErrors);
  const shareBootSt = await shareFresh.evaluate(() => window.__muslin.status());
  const bootSnap = shareSnap(shareBootSt);
  ok("share: opening the link in a fresh page rebuilds the same edited pattern (template, pieces, trims, buttonholes, pins, tacks)",
    shareBootSt.shareBoot && shareBootSt.shareBoot.ok === true && shareBootSt.template === "ensemble" && shareBootSt.editCount === 7 && bootSnap === editedSnap && shareBootSt.pattern.trims.length >= 1 && shareBootSt.pattern.buttonholes.length >= 1 && shareBootSt.pattern.pins.length >= 1 && shareBootSt.pattern.tacks.length >= 1,
    `template ${shareBootSt.template}, ${shareBootSt.editCount} edits replayed, rebuild ${shareBootSt.shareBoot ? shareBootSt.shareBoot.ms.toFixed(1) : "?"} ms, pattern match ${bootSnap === editedSnap}, ${shareBootSt.pattern.trims.length} trim / ${shareBootSt.pattern.buttonholes.length} buttonhole / ${shareBootSt.pattern.pins.length} pin / ${shareBootSt.pattern.tacks.length} tack`);
  ok("share: the rebuilt page refreshes the core's attachment meshes (2D/3D trim and buttonhole geometry)",
    shareBootSt.attachments && shareBootSt.attachments.trims.length >= 1 && shareBootSt.attachments.buttonholes.length >= 1 && shareBootSt.attachments.trims.every((t) => t.triangles > 0) && shareBootSt.attachments.buttonholes.every((h) => h.triangles > 0),
    `${shareBootSt.attachments ? shareBootSt.attachments.trims.length : 0} trim mesh(es), ${shareBootSt.attachments ? shareBootSt.attachments.buttonholes.length : 0} buttonhole mesh(es)`);
  ok("share: the link page shows a short success message and no console errors",
    /Opened shared link/.test(shareBootSt.message) && shareFreshErrors.length === 0,
    `${shareBootSt.message.replace(/\s+/g, " ").slice(0, 150)}; errors ${shareFreshErrors.join(" | ") || "none"}`);
  ok("share: a #pattern= link shows the rebuilt pattern only and does not auto-run",
    shareBootSt.shareBoot.kind === "pattern" && shareBootSt.shareBoot.ran === false && shareBootSt.hasResult === false && /Press Run simulation to drape it/.test(shareBootSt.message),
    `kind ${shareBootSt.shareBoot.kind}, ran ${shareBootSt.shareBoot.ran}, hasResult ${shareBootSt.hasResult}, message "${shareBootSt.message.replace(/\s+/g, " ").slice(0, 110)}"`);

  // Malformed, unsupported-version and over-cap links fail with a clear error and keep the page state.
  await shareFresh.click('#btn-share');
  await shareFresh.waitForFunction(() => document.getElementById("share-link") && document.getElementById("share-link").value.length > 0);
  const keepBefore = shareSnap(await shareFresh.evaluate(() => window.__muslin.status()));
  const tryPaste = async (raw) => {
    await shareFresh.fill("#share-open-input", raw);
    await shareFresh.evaluate(() => { window.__muslin.status(); });
    await shareFresh.click("#btn-share-open");
    await shareFresh.waitForFunction(() => /Not opened:|Opened shared link/.test(document.getElementById("share-open-msg") ? document.getElementById("share-open-msg").textContent : ""));
    const st = await shareFresh.evaluate(() => window.__muslin.status());
    const msg = await shareFresh.locator("#share-open-msg").textContent();
    return { st, msg: msg.replace(/\s+/g, " ") };
  };
  const shBad = await tryPaste("#pattern=v1z.!!!not-base64!!!");
  ok("share: a malformed link shows a clear error and keeps the current pattern",
    shBad.st.message.includes("malformed share link") && shareSnap(shBad.st) === keepBefore && /Not opened: malformed share link/.test(shBad.msg),
    shBad.msg.slice(0, 140));
  const shOld = await tryPaste("#pattern=v2z.AAAA");
  ok("share: an unsupported-version pattern link shows a clear error and keeps the current pattern",
    shOld.st.message.includes("unsupported share link version v2") && shareSnap(shOld.st) === keepBefore && /Not opened: unsupported share link version v2/.test(shOld.msg),
    shOld.msg.slice(0, 140));
  const shNoHash = await tryPaste("https://example.test/muslin/");
  ok("share: a URL with no #pattern= fragment is refused without a crash",
    shNoHash.st.message.includes("malformed share link") && shareSnap(shNoHash.st) === keepBefore,
    shNoHash.msg.slice(0, 140));
  const shRunBad = await tryPaste("#run=v1z.!!!not-base64!!!");
  ok("share: a malformed run link shows a clear error and keeps the current pattern",
    shRunBad.st.message.includes("malformed share link") && shareSnap(shRunBad.st) === keepBefore && /Not opened: malformed share link/.test(shRunBad.msg),
    shRunBad.msg.slice(0, 140));
  const shRunOld = await tryPaste("#run=v6z.AAAA");
  ok("share: an unsupported-version run link shows a clear error and keeps the current pattern",
    shRunOld.st.message.includes("unsupported share link version v6") && /reads v1, v2, v3, v4 and v5 for run links/.test(shRunOld.st.message) && shareSnap(shRunOld.st) === keepBefore,
    shRunOld.msg.slice(0, 140));
  const badRunJson = Buffer.from(JSON.stringify({ v: 1, t: "ensemble", e: [], r: { steps: "many", fabric: "denim" } })).toString("base64url");
  const shRunBadSteps = await tryPaste(`#run=v1p.${badRunJson}`);
  ok("share: a run link with invalid run settings is refused as malformed",
    shRunBadSteps.st.message.includes("malformed share link: run steps must be an integer") && shareSnap(shRunBadSteps.st) === keepBefore && /Not opened: malformed share link/.test(shRunBadSteps.msg),
    shRunBadSteps.msg.slice(0, 140));
  const badFabricJson = Buffer.from(JSON.stringify({ v: 1, t: "ensemble", e: [], r: { steps: 60, fabric: "unobtainium" } })).toString("base64url");
  const shRunBadFabric = await tryPaste(`#run=v1p.${badFabricJson}`);
  ok("share: a legacy v1 run link with an unknown fabric preset is refused and keeps the current pattern",
    shRunBadFabric.st.message.includes('unsupported fabric "unobtainium" in run link') && shareSnap(shRunBadFabric.st) === keepBefore && /Not opened: unsupported fabric/.test(shRunBadFabric.msg),
    shRunBadFabric.msg.slice(0, 140));
  const v2Run = (r) => Buffer.from(JSON.stringify({ v: 2, t: "ensemble", e: [], r })).toString("base64url");
  const goodRun = { steps: 40, fabric: "denim", spacingMm: 35, substeps: 2, iterations: 6, windSpeedMS: 3.5, avatar: false, selfCollision: true };
  const badSettingCases = [
    ["spacingMm", { ...goodRun, spacingMm: 99 }, "run spacingMm must be a number from 20 to 80"],
    ["substeps", { ...goodRun, substeps: 9 }, "run substeps must be an integer from 1 to 4"],
    ["iterations", { ...goodRun, iterations: 0 }, "run iterations must be an integer from 1 to 12"],
    ["windSpeedMS", { ...goodRun, windSpeedMS: -1 }, "run windSpeedMS must be a number from 0 to 10"],
    ["avatar", { ...goodRun, avatar: "yes" }, "run avatar must be true or false"],
    ["selfCollision", { ...goodRun, selfCollision: 1 }, "run selfCollision must be true or false"],
  ];
  const badSettingRes = [];
  for (const [field, r, want] of badSettingCases) {
    const res = await tryPaste(`#run=v2p.${v2Run(r)}`);
    badSettingRes.push({ field, want, ok: res.st.message.includes(want) && shareSnap(res.st) === keepBefore && /Not opened: malformed share link/.test(res.msg), msg: res.msg });
  }
  ok("share: a v2 run link with an out-of-range or wrong-type setting is refused as malformed and keeps the current pattern",
    badSettingRes.every((b) => b.ok),
    badSettingRes.map((b) => `${b.field}: ${b.ok ? "refused" : "WRONG: " + b.msg}`).join("; "));
  // Pasted-link opening rebuilds a different state back to the shared pattern.
  await shareFresh.click('.tm-rail-btn[data-panel="pattern"]');
  await shareFresh.selectOption("#sim-template", "drape");
  await shareFresh.waitForFunction(() => { const s = window.__muslin.status(); return s.template === "drape" && s.editCount === 0; });
  const viewBeforePaste = await shareFresh.evaluate(() => ({ view: document.getElementById("canvas-wrap").dataset.view, theme: document.documentElement.getAttribute("data-color-mode") }));
  await shareFresh.click('#btn-share');
  await shareFresh.waitForFunction(() => document.getElementById("share-link") && document.getElementById("share-link").value.length > 0);
  await shareFresh.fill("#share-open-input", shareLink);
  await shareFresh.click("#btn-share-open");
  await shareFresh.waitForFunction(() => window.__muslin.status().template === "ensemble" && window.__muslin.status().editCount === 7);
  const shPasted = await shareFresh.evaluate(() => window.__muslin.status());
  const viewAfterPaste = await shareFresh.evaluate(() => ({ view: document.getElementById("canvas-wrap").dataset.view, theme: document.documentElement.getAttribute("data-color-mode") }));
  ok("share: opening a pasted link rebuilds the shared pattern, keeps the rest of the page state and does not auto-run",
    shareSnap(shPasted) === editedSnap && shPasted.shareLast && shPasted.shareLast.ok === true && shPasted.shareLast.kind === "pattern" && shPasted.shareLast.ran === false && shPasted.hasResult === false && /Opened shared link/.test(shPasted.message) && /Press Run simulation to drape it/.test(shPasted.message) && viewAfterPaste.view === viewBeforePaste.view && viewAfterPaste.theme === viewBeforePaste.theme,
    `rebuilt in ${shPasted.shareLast ? shPasted.shareLast.ms.toFixed(1) : "?"} ms, view ${viewAfterPaste.view}, theme ${viewAfterPaste.theme} kept, hasResult ${shPasted.hasResult}, ran ${shPasted.shareLast ? shPasted.shareLast.ran : "?"}`);

  // Run link in a fresh context: rebuilds the pattern, restores the run settings, starts the drape and shows the result.
  const runFreshErrors = [];
  const { context: runFreshCtx, page: runFresh } = await boot(browser, runLink, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, runFreshErrors);
  const runBootSt = await runFresh.evaluate(() => window.__muslin.status());
  const runBootSnap = shareSnap(runBootSt);
  const runBootUi = await runFresh.evaluate(() => ({
    msgHidden: document.getElementById("canvas-msg").hidden,
    statParticles: document.getElementById("stat-particles").textContent,
    statSteps: document.getElementById("stat-steps").textContent,
    statWall: document.getElementById("stat-wall").textContent,
    statSim: document.getElementById("status-sim").textContent,
    stepsInput: document.getElementById("sim-steps-n") ? document.getElementById("sim-steps-n").value : null,
    spacingInput: document.getElementById("sim-spacing-n") ? document.getElementById("sim-spacing-n").value : null,
    substepsInput: document.getElementById("sim-substeps-n") ? document.getElementById("sim-substeps-n").value : null,
    iterationsInput: document.getElementById("sim-iterations-n") ? document.getElementById("sim-iterations-n").value : null,
    windInput: document.getElementById("sim-wind-n") ? document.getElementById("sim-wind-n").value : null,
    avatarChecked: document.getElementById("sim-avatar") ? document.getElementById("sim-avatar").checked : null,
    selfChecked: document.getElementById("sim-self") ? document.getElementById("sim-self").checked : null,
    fabricSelect: document.getElementById("sim-fabric") ? document.getElementById("sim-fabric").value : null,
    simPath: window.__muslin.status().simPath,
  }));
  const runRestored = runBootSt.stepsSetting === 40 && runBootSt.fabric === "denim" && runBootSt.spacingMm === 35 && runBootSt.substeps === 2 && runBootSt.iterations === 6 && runBootSt.windSpeedMS === 3.5 && runBootSt.avatar === false && runBootSt.selfCollision === true;
  const runUiRestored = runBootUi.stepsInput === "40" && runBootUi.fabricSelect === "denim" && runBootUi.spacingInput === "35" && runBootUi.substepsInput === "2" && runBootUi.iterationsInput === "6" && runBootUi.windInput === "3.5" && runBootUi.avatarChecked === false && runBootUi.selfChecked === true;
  ok("share: opening a #run=v2 link in a fresh page rebuilds the pattern, restores every solver setting in the controls, starts the drape and shows the result",
    runBootSt.shareBoot && runBootSt.shareBoot.ok === true && runBootSt.shareBoot.kind === "run" && runBootSt.shareBoot.version === 2 && runBootSt.shareBoot.ran === true && runBootSt.shareBoot.run && runBootSt.shareBoot.run.steps === 40 && runBootSt.shareBoot.run.fabric === "denim" && runBootSt.template === "ensemble" && runBootSt.editCount === 7 && runBootSnap === editedSnap && runRestored && runUiRestored && runBootSt.hasResult === true && runBootSt.result && runBootSt.result.steps === 40 && runBootSt.result.particles > 0 && runBootSt.result.triangles > 0 && runBootSt.shareBoot.runResult && runBootSt.shareBoot.runResult.particles === runBootSt.result.particles && runBootUi.msgHidden === true && runBootUi.statSteps === "40" && runBootUi.statParticles !== "–" && runBootUi.simPath === "worker" && /Opened shared #run link/.test(runBootSt.message) && /computed here, not carried/.test(runBootSt.message) && runFreshErrors.length === 0,
    `template ${runBootSt.template}, ${runBootSt.editCount} edits, pattern match ${runBootSnap === editedSnap}, rebuilt in ${runBootSt.shareBoot ? runBootSt.shareBoot.ms.toFixed(1) : "?"} ms; drape ${runBootSt.result ? runBootSt.result.steps : 0} steps, ${runBootSt.result ? runBootSt.result.particles.toLocaleString("en-US") : 0} particles, ${runBootSt.result ? runBootSt.result.triangles.toLocaleString("en-US") : 0} triangles in ${runBootSt.lastMs ? runBootSt.lastMs.toFixed(0) : "?"} ms (${runBootUi.simPath}); restored settings steps ${runBootSt.stepsSetting}, fabric ${runBootSt.fabric}, spacing ${runBootSt.spacingMm}, substeps ${runBootSt.substeps}, iterations ${runBootSt.iterations}, wind ${runBootSt.windSpeedMS}, avatar ${runBootSt.avatar}, self ${runBootSt.selfCollision}; controls steps ${runBootUi.stepsInput}, spacing ${runBootUi.spacingInput}, substeps ${runBootUi.substepsInput}, iterations ${runBootUi.iterationsInput}, wind ${runBootUi.windInput}, avatar ${runBootUi.avatarChecked}, self ${runBootUi.selfChecked}; canvas message hidden ${runBootUi.msgHidden}; errors ${runFreshErrors.join(" | ") || "none"}`);
  await runFresh.click('#btn-share');
  await runFresh.waitForFunction(() => document.getElementById("share-run-link") && document.getElementById("share-run-link").value.startsWith("http"));
  await runFresh.screenshot({ path: path.join(CHECKS, "desktop-share-run-opened-1440.png") });

  // Plain fallback (#run=v2p) in a browser with no CompressionStream/DecompressionStream.
  const plainBase = runLink.slice(0, runLink.indexOf("#"));
  const runBody = Buffer.from(runFmt[3].replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (runFmt[3].length % 4)) % 4), "base64");
  const runJsonBytes = runFmt[2] === "z" ? zlib.inflateRawSync(runBody) : runBody;
  const runPayload = JSON.parse(runJsonBytes.toString("utf8"));
  const plainRunLink = plainBase + "#run=v2p." + runJsonBytes.toString("base64url");
  const plainErrors = [];
  const plainCtx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
  const plainPage = await plainCtx.newPage();
  plainPage.setDefaultTimeout(120000);
  plainPage.on("console", (m) => { if (m.type() === "error") plainErrors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 240)); });
  plainPage.on("pageerror", (e) => plainErrors.push("pageerror: " + String(e.message).slice(0, 240)));
  await plainPage.addInitScript(() => { for (const k of ["CompressionStream", "DecompressionStream"]) { try { Object.defineProperty(window, k, { value: undefined, configurable: true }); } catch (e) {} } });
  await plainPage.goto(plainRunLink, { waitUntil: "load" });
  await plainPage.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  await plainPage.waitForTimeout(200);
  const plainSt = await plainPage.evaluate(() => window.__muslin.status());
  const plainSnap = shareSnap(plainSt);
  await plainPage.click('#btn-share');
  await plainPage.waitForFunction(() => document.getElementById("share-run-link") && document.getElementById("share-run-link").value.length > 0);
  const plainUi = await plainPage.evaluate(() => ({ runLink: document.getElementById("share-run-link").value, shareRun: window.__muslin.status().shareRun }));
  ok("share: the plain fallback (#run=v2p) opens and runs with all settings without CompressionStream/DecompressionStream, and the browser builds the same plain link",
    plainSt.shareBoot && plainSt.shareBoot.ok === true && plainSt.shareBoot.mode === "p" && plainSt.shareBoot.version === 2 && plainSt.shareBoot.ran === true && plainSt.template === "ensemble" && plainSt.editCount === 7 && plainSnap === editedSnap && plainSt.stepsSetting === 40 && plainSt.fabric === "denim" && plainSt.spacingMm === 35 && plainSt.substeps === 2 && plainSt.iterations === 6 && plainSt.windSpeedMS === 3.5 && plainSt.avatar === false && plainSt.selfCollision === true && plainSt.hasResult === true && plainSt.result.steps === 40 && plainUi.runLink === plainRunLink && plainUi.shareRun && plainUi.shareRun.mode === "p" && plainUi.shareRun.compressed === false && plainErrors.length === 0,
    `mode ${plainSt.shareBoot ? plainSt.shareBoot.mode : "?"}, link ${plainRunLink.length} chars, payload ${plainSt.shareBoot ? plainSt.shareBoot.payloadBytes : 0} bytes, drape ${plainSt.result ? plainSt.result.steps : 0} steps / ${plainSt.result ? plainSt.result.particles : 0} particles, settings restored in plain mode, rebuilt link identical ${plainUi.runLink === plainRunLink}; errors ${plainErrors.join(" | ") || "none"}`);
  await plainCtx.close();

  // Hand-set comparison: pattern link page, set the same controls by hand, press Run; the result must match the run link.
  const handErrors = [];
  const { context: handCtx, page: hand } = await boot(browser, shareLink, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, handErrors);
  await hand.selectOption("#sim-fabric", "denim");
  await setNumber(hand, "sim-steps", 40);
  await setNumber(hand, "sim-spacing", 35);
  await setNumber(hand, "sim-substeps", 2);
  await setNumber(hand, "sim-iterations", 6);
  await setNumber(hand, "sim-wind", 3.5);
  if (await hand.isChecked("#sim-avatar")) await hand.uncheck("#sim-avatar");
  if (!(await hand.isChecked("#sim-self"))) await hand.check("#sim-self");
  await hand.click("#btn-run-panel");
  const handSt = await waitStatus(hand, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps === 40 && !/Running/.test(document.getElementById("busy-msg").hidden ? "" : "Running"); }, 180000);
  ok("share: hand-set controls matching the run link give the same drape result as the auto-run link",
    handSt.result && runBootSt.result && handSt.result.steps === runBootSt.result.steps && handSt.result.particles === runBootSt.result.particles && handSt.result.triangles === runBootSt.result.triangles && handSt.stepsSetting === 40 && handSt.fabric === "denim" && handSt.spacingMm === 35 && handSt.substeps === 2 && handSt.iterations === 6 && handSt.windSpeedMS === 3.5 && handSt.avatar === false && handSt.selfCollision === true && handErrors.length === 0,
    `hand-set: ${handSt.result ? handSt.result.steps : 0} steps, ${handSt.result ? handSt.result.particles : 0} particles, ${handSt.result ? handSt.result.triangles : 0} triangles in ${handSt.lastMs ? handSt.lastMs.toFixed(0) : "?"} ms; run link: ${runBootSt.result ? runBootSt.result.steps : 0} steps, ${runBootSt.result ? runBootSt.result.particles : 0} particles, ${runBootSt.result ? runBootSt.result.triangles : 0} triangles in ${runBootSt.lastMs ? runBootSt.lastMs.toFixed(0) : "?"} ms; counts equal ${Boolean(handSt.result && runBootSt.result && handSt.result.steps === runBootSt.result.steps && handSt.result.particles === runBootSt.result.particles && handSt.result.triangles === runBootSt.result.triangles)}; errors ${handErrors.join(" | ") || "none"}`);
  await handCtx.close();

  // Legacy v1 run link (2.6.0-web.1 shape: only steps and fabric) still opens and runs with defaults for the new settings.
  const legacyPayload = { v: 1, t: runPayload.t, e: runPayload.e, r: { steps: runPayload.r.steps, fabric: runPayload.r.fabric } };
  const legacyRunLink = plainBase + "#run=v1p." + Buffer.from(JSON.stringify(legacyPayload)).toString("base64url");
  const legacyErrors = [];
  const { context: legacyCtx, page: legacy } = await boot(browser, legacyRunLink, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, legacyErrors);
  const legacySt = await legacy.evaluate(() => window.__muslin.status());
  const legacyUi = await legacy.evaluate(() => ({
    spacing: document.getElementById("sim-spacing-n") ? document.getElementById("sim-spacing-n").value : null,
    substeps: document.getElementById("sim-substeps-n") ? document.getElementById("sim-substeps-n").value : null,
    iterations: document.getElementById("sim-iterations-n") ? document.getElementById("sim-iterations-n").value : null,
    wind: document.getElementById("sim-wind-n") ? document.getElementById("sim-wind-n").value : null,
    avatar: document.getElementById("sim-avatar") ? document.getElementById("sim-avatar").checked : null,
    self: document.getElementById("sim-self") ? document.getElementById("sim-self").checked : null,
    bodySize: document.getElementById("sim-body-size") ? document.getElementById("sim-body-size").value : null,
    bodyPose: document.getElementById("sim-body-pose") ? document.getElementById("sim-body-pose").value : null,
  }));
  ok("share: a legacy #run=v1 link (steps and fabric only) still opens and runs with page/template defaults for the new settings",
    legacySt.shareBoot && legacySt.shareBoot.ok === true && legacySt.shareBoot.kind === "run" && legacySt.shareBoot.version === 1 && legacySt.shareBoot.ran === true && legacySt.shareBoot.run && legacySt.shareBoot.run.legacy === true && legacySt.shareBoot.run.steps === 40 && legacySt.shareBoot.run.fabric === "denim" && legacySt.stepsSetting === 40 && legacySt.fabric === "denim" && legacySt.spacingMm === 45 && legacySt.substeps === 1 && legacySt.iterations === 4 && legacySt.windSpeedMS === 0 && legacySt.selfCollision === false && legacySt.avatar === true && legacySt.bodySize === "m" && legacySt.bodyPose === "a_pose" && legacySt.avatarMeasurements === false && legacySt.poseBlend === false && legacySt.importedAvatar === null && legacyUi.spacing === "45" && legacyUi.substeps === "1" && legacyUi.iterations === "4" && legacyUi.wind === "0" && legacyUi.avatar === true && legacyUi.self === false && legacyUi.bodySize === "m" && legacyUi.bodyPose === "a_pose" && legacySt.hasResult === true && legacySt.result && legacySt.result.steps === 40 && legacyErrors.length === 0,
    `legacy link ${legacyRunLink.length} chars, version ${legacySt.shareBoot ? legacySt.shareBoot.version : "?"}, legacy flag ${legacySt.shareBoot && legacySt.shareBoot.run ? legacySt.shareBoot.run.legacy : "?"}, ran ${legacySt.shareBoot ? legacySt.shareBoot.ran : "?"}; defaults spacing ${legacySt.spacingMm} (${legacyUi.spacing}), substeps ${legacySt.substeps} (${legacyUi.substeps}), iterations ${legacySt.iterations} (${legacyUi.iterations}), wind ${legacySt.windSpeedMS} (${legacyUi.wind}), avatar ${legacySt.avatar} (${legacyUi.avatar}), self-collision ${legacySt.selfCollision} (${legacyUi.self}); ${legacySt.result ? legacySt.result.steps : 0} steps, ${legacySt.result ? legacySt.result.particles : 0} particles; errors ${legacyErrors.join(" | ") || "none"}`);
  await legacyCtx.close();

  // Old v2 run link (before body/avatar fields): opens with the default body m/a_pose and the link's avatar setting.
  const oldV2Payload = { v: 2, t: runPayload.t, e: runPayload.e, r: {
    steps: runPayload.r.steps, fabric: runPayload.r.fabric, spacingMm: runPayload.r.spacingMm,
    substeps: runPayload.r.substeps, iterations: runPayload.r.iterations, windSpeedMS: runPayload.r.windSpeedMS,
    avatar: runPayload.r.avatar, selfCollision: runPayload.r.selfCollision,
  } };
  const oldV2Link = plainBase + "#run=v2p." + Buffer.from(JSON.stringify(oldV2Payload)).toString("base64url");
  const oldV2Errors = [];
  const { context: oldV2Ctx, page: oldV2Pg } = await boot(browser, oldV2Link, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, oldV2Errors);
  const oldV2St = await waitStatus(oldV2Pg, () => { const s = window.__muslin.status(); return s.shareBoot && s.shareBoot.ran && s.hasResult; }, 180000);
  const oldV2Ui = await oldV2Pg.evaluate(() => ({
    bodySize: document.getElementById("sim-body-size") ? document.getElementById("sim-body-size").value : null,
    bodyPose: document.getElementById("sim-body-pose") ? document.getElementById("sim-body-pose").value : null,
    avatar: document.getElementById("sim-avatar") ? document.getElementById("sim-avatar").checked : null,
  }));
  ok("share: an old #run=v2 link without body fields still opens and runs with the default body m/a_pose and the link's avatar",
    oldV2St.shareBoot && oldV2St.shareBoot.ok === true && oldV2St.shareBoot.version === 2 && oldV2St.shareBoot.ran === true && oldV2St.template === "ensemble" && oldV2St.editCount === 7 && oldV2St.bodySize === "m" && oldV2St.bodyPose === "a_pose" && oldV2St.avatar === oldV2Payload.r.avatar && oldV2St.avatarMeasurements === false && oldV2St.poseBlend === false && oldV2St.importedAvatar === null && oldV2Ui.bodySize === "m" && oldV2Ui.bodyPose === "a_pose" && oldV2Ui.avatar === oldV2Payload.r.avatar && oldV2St.result && oldV2St.result.steps === oldV2Payload.r.steps && oldV2Errors.length === 0,
    `old v2 link ${oldV2Link.length} chars, version ${oldV2St.shareBoot ? oldV2St.shareBoot.version : "?"}, ran ${oldV2St.shareBoot ? oldV2St.shareBoot.ran : "?"}; body ${oldV2St.bodySize}/${oldV2St.bodyPose} (controls ${oldV2Ui.bodySize}/${oldV2Ui.bodyPose}), avatar ${oldV2St.avatar} (link ${oldV2Payload.r.avatar}, control ${oldV2Ui.avatar}), measurements ${oldV2St.avatarMeasurements}, pose blend ${oldV2St.poseBlend}, imported ${oldV2St.importedAvatar}; ${oldV2St.result ? oldV2St.result.particles : 0} particles; errors ${oldV2Errors.join(" | ") || "none"}`);
  await oldV2Ctx.close();

  // New run link carrying body and avatar (l/t_pose + imported OBJ): a fresh page restores the same body, avatar and result.
  const bodyErrors = [];
  const { context: bodyCtx, page: bodyPg } = await boot(browser, base, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, bodyErrors);
  await waitStatus(bodyPg, () => { const s = window.__muslin.status(); return s.hasResult && s.avatarMesh; }, 180000);
  await bodyPg.selectOption("#sim-body-size", "l");
  await bodyPg.selectOption("#sim-body-pose", "t_pose");
  if (!(await bodyPg.isChecked("#sim-avatar"))) await bodyPg.check("#sim-avatar");
  await bodyPg.setInputFiles("#avatar-file", path.join(here, "..", "..", "examples", "avatar-body.obj"));
  await waitStatus(bodyPg, () => { const s = window.__muslin.status(); return s.bodySize === "l" && s.bodyPose === "t_pose" && s.avatar === true && s.importedAvatar && s.importedAvatar.vertices === 242; });
  await bodyPg.click("#btn-run-panel");
  const bodySrc = await waitStatus(bodyPg, () => { const s = window.__muslin.status(); return s.hasResult && s.avatarMesh && s.avatarMesh.source === "imported"; }, 180000);
  const bodySrcSnap = await bodyPg.evaluate(() => window.__muslin.positionsSnapshot());
  await bodyPg.click('.tm-rail-btn[data-panel="share"]');
  await bodyPg.waitForTimeout(150);
  await bodyPg.click("#btn-share");
  const bodyShareSt = await waitStatus(bodyPg, () => { const s = window.__muslin.status(); return Boolean(s.shareRun) && document.getElementById("share-run-link") && document.getElementById("share-run-link").value.startsWith("http"); });
  const bodyLink = await bodyPg.inputValue("#share-run-link");
  const bodyLinkRun = bodyShareSt.shareRun.run || {};
  const bodyFreshErrors = [];
  const { context: bodyFreshCtx, page: bodyFresh } = await boot(browser, bodyLink, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, bodyFreshErrors);
  const bodyFreshSt = await waitStatus(bodyFresh, () => { const s = window.__muslin.status(); return s.shareBoot && s.shareBoot.ran && s.hasResult && s.avatarMesh && s.avatarMesh.source === "imported"; }, 180000);
  const bodyFreshSnap = await bodyFresh.evaluate(() => window.__muslin.positionsSnapshot());
  const bodyFreshUi = await bodyFresh.evaluate(() => ({
    bodySize: document.getElementById("sim-body-size") ? document.getElementById("sim-body-size").value : null,
    bodyPose: document.getElementById("sim-body-pose") ? document.getElementById("sim-body-pose").value : null,
    avatar: document.getElementById("sim-avatar") ? document.getElementById("sim-avatar").checked : null,
    importText: (document.getElementById("avatar-import-status") || {}).textContent || "",
  }));
  let bodySnapDelta = Infinity;
  if (Array.isArray(bodySrcSnap) && Array.isArray(bodyFreshSnap) && bodySrcSnap.length === bodyFreshSnap.length && bodySrcSnap.length > 0) {
    bodySnapDelta = 0;
    for (let i = 0; i < bodySrcSnap.length; i++) bodySnapDelta = Math.max(bodySnapDelta, Math.abs(bodySrcSnap[i] - bodyFreshSnap[i]));
  }
  ok("share: a #run=v2 link carries body size/pose and the imported avatar; a fresh page restores the same body, avatar and drape result",
    bodyLink.length <= 8000 && bodyShareSt.shareRun.version === 2 && bodyLinkRun.bodySize === "l" && bodyLinkRun.bodyPose === "t_pose" && bodyLinkRun.avatar === true && bodyLinkRun.importedAvatar && bodyLinkRun.importedAvatar.vertices_m && bodyLinkRun.importedAvatar.vertices_m.length === 242 && bodyLinkRun.importedAvatar.triangles && bodyLinkRun.importedAvatar.triangles.length === 480 && bodyFreshSt.shareBoot && bodyFreshSt.shareBoot.ok === true && bodyFreshSt.shareBoot.ran === true && bodyFreshSt.bodySize === "l" && bodyFreshSt.bodyPose === "t_pose" && bodyFreshSt.avatar === true && bodyFreshUi.bodySize === "l" && bodyFreshUi.bodyPose === "t_pose" && bodyFreshUi.avatar === true && /242 vertices, 480 triangles/.test(bodyFreshUi.importText) && bodyFreshSt.importedAvatar && bodyFreshSt.importedAvatar.vertices === bodySrc.importedAvatar.vertices && bodyFreshSt.importedAvatar.triangles === bodySrc.importedAvatar.triangles && bodyFreshSt.avatarMesh.vertices === bodySrc.avatarMesh.vertices && bodyFreshSt.avatarMesh.triangles === bodySrc.avatarMesh.triangles && bodyFreshSt.result && bodyFreshSt.result.particles === bodySrc.result.particles && bodyFreshSt.result.triangles === bodySrc.result.triangles && bodySnapDelta < 1e-6 && bodyErrors.length === 0 && bodyFreshErrors.length === 0,
    `link ${bodyLink.length} chars, carried body ${bodyLinkRun.bodySize}/${bodyLinkRun.bodyPose}, avatar ${bodyLinkRun.avatar}, imported ${bodyLinkRun.importedAvatar ? bodyLinkRun.importedAvatar.name : "none"}; source ${bodySrc.result ? bodySrc.result.particles : 0} particles / ${bodySrc.result ? bodySrc.result.triangles : 0} triangles, mesh ${bodySrc.avatarMesh ? bodySrc.avatarMesh.vertices + "/" + bodySrc.avatarMesh.triangles : "?"}; fresh ${bodyFreshSt.result ? bodyFreshSt.result.particles : 0} particles / ${bodyFreshSt.result ? bodyFreshSt.result.triangles : 0} triangles, body ${bodyFreshSt.bodySize}/${bodyFreshSt.bodyPose} (controls ${bodyFreshUi.bodySize}/${bodyFreshUi.bodyPose}), avatar ${bodyFreshSt.avatar} (control ${bodyFreshUi.avatar}), imported mesh ${bodyFreshSt.avatarMesh ? bodyFreshSt.avatarMesh.vertices + "/" + bodyFreshSt.avatarMesh.triangles : "?"}, max position delta ${Number.isFinite(bodySnapDelta) ? bodySnapDelta.toExponential(2) : "?"} m; errors ${[...bodyErrors, ...bodyFreshErrors].join(" | ") || "none"}`);
  await bodyFresh.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-run-link-body-avatar.png") });
  await bodyFreshCtx.close();

  // Desktop #run=v3p link (full pattern + body/avatar fields) opens in the browser with the same pattern and body.
  const v3Pattern = JSON.parse(await bodyPg.evaluate(() => window.__muslin.patternJsonText()));
  const v3Payload = { v: 3, p: v3Pattern, r: { steps: 30, fabric: "cotton_poplin", spacingMm: 45, substeps: 1, iterations: 4, windSpeedMS: 0, avatar: true, selfCollision: false, bodySize: "l", bodyPose: "t_pose", avatarMeasurements: null, poseBlend: null, importedAvatar: null } };
  const v3Link = plainBase + "#run=v3p." + Buffer.from(JSON.stringify(v3Payload)).toString("base64url");
  const v3Errors = [];
  const { context: v3Ctx, page: v3Pg } = await boot(browser, v3Link, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, v3Errors);
  const v3St = await waitStatus(v3Pg, () => { const s = window.__muslin.status(); return s.shareBoot && s.shareBoot.ran && s.hasResult; }, 180000);
  ok("share: a desktop #run=v3p link carrying the full pattern and body/avatar fields opens and runs in the browser",
    v3St.shareBoot && v3St.shareBoot.ok === true && v3St.shareBoot.version === 3 && v3St.shareBoot.ran === true && v3St.template === "" && v3St.pattern && v3St.pattern.pieceIds.join(",") === v3Pattern.pieces.map((p) => p.id).join(",") && v3St.bodySize === "l" && v3St.bodyPose === "t_pose" && v3St.avatar === true && v3St.result && v3St.result.steps === 30 && v3St.result.particles > 0 && v3St.avatarMesh && v3St.avatarMesh.source === "mannequin" && v3Errors.length === 0,
    `link ${v3Link.length} chars, version ${v3St.shareBoot ? v3St.shareBoot.version : "?"}, ran ${v3St.shareBoot ? v3St.shareBoot.ran : "?"}, template "${v3St.template}", pieces ${v3St.pattern ? v3St.pattern.pieceIds.join(",") : "?"}, body ${v3St.bodySize}/${v3St.bodyPose}, avatar ${v3St.avatar}, ${v3St.result ? v3St.result.particles : 0} particles / ${v3St.result ? v3St.result.triangles : 0} triangles, mesh ${v3St.avatarMesh ? v3St.avatarMesh.source + " " + v3St.avatarMesh.vertices + "/" + v3St.avatarMesh.triangles : "?"}; errors ${v3Errors.join(" | ") || "none"}`);
  await v3Ctx.close();
  await bodyCtx.close();

  // Over-cap: a long edit produces a link over 8,000 characters; the UI says so before any click and blocks copy.
  await sh.click('.tm-rail-btn[data-panel="pattern"]');
  await sh.waitForTimeout(150);
  let shSeed = 12345;
  let shLong = "";
  const shAlphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
  for (let i = 0; i < 12000; i++) { shSeed = (Math.imul(shSeed, 1103515245) + 12345) >>> 0; shLong += shAlphabet[shSeed % 62]; }
  await sh.fill("#edit-piece-name", shLong);
  await sh.click("#btn-rename-piece");
  const shOverSt = await waitSh(() => window.__muslin.status().editCount === 8);
  await sh.click('#btn-share');
  const shOver = await waitSh(() => { const s = window.__muslin.status(); return Boolean(s.share) && s.share.overCap === true && Boolean(s.shareRun) && s.shareRun.overCap === true && document.getElementById("btn-share-copy").disabled === true && document.getElementById("btn-share-run-copy").disabled === true; });
  const overWarn = (await sh.locator("#share-warning").textContent()).replace(/\s+/g, " ");
  const overLink = await sh.inputValue("#share-link");
  const overCopyDisabled = await sh.evaluate(() => document.getElementById("btn-share-copy").disabled);
  ok("share: an over-cap link is refused before copy, with the length and cap shown and no truncation",
    shOver.share.overCap === true && shOver.share.length > 8000 && overLink.length === shOver.share.length && overCopyDisabled === true && /over the 8,000-character cap/.test(overWarn) && !/^$/.test(overLink),
    `link ${shOver.share.length} chars (${shOver.share.overBy} over 8,000), payload ${shOver.share.payloadBytes} bytes, copy disabled ${overCopyDisabled}, warning "${overWarn.slice(0, 110)}"`);
  await sh.evaluate(() => { const b = document.getElementById("btn-share-copy"); if (b) b.click(); });
  await sh.waitForTimeout(150);
  const overCopyMsg = (await sh.locator("#share-copy-msg").textContent()).trim();
  ok("share: clicking the blocked copy control does not copy or claim success", !/Copied/.test(overCopyMsg) && overCopyDisabled === true,
    overCopyMsg ? `copy message "${overCopyMsg.slice(0, 90)}"` : "no copy message, button stayed disabled");
  const runOverWarn = (await sh.locator("#share-run-warning").textContent()).replace(/\s+/g, " ");
  const overRunLink = await sh.inputValue("#share-run-link");
  const overRunCopyDisabled = await sh.evaluate(() => document.getElementById("btn-share-run-copy").disabled);
  ok("share: an over-cap run link is refused before copy, with the length and cap shown and no truncation",
    shOver.shareRun.overCap === true && shOver.shareRun.length > 8000 && overRunLink.length === shOver.shareRun.length && overRunCopyDisabled === true && /Run link is .* over the 8,000-character cap/.test(runOverWarn) && shOver.shareRun.run.steps === 40 && shOver.shareRun.run.fabric === "denim" && shOver.shareRun.run.spacingMm === 35 && shOver.shareRun.run.substeps === 2 && shOver.shareRun.run.iterations === 6 && shOver.shareRun.run.windSpeedMS === 3.5 && shOver.shareRun.run.avatar === false && shOver.shareRun.run.selfCollision === true,
    `run link ${shOver.shareRun.length} chars (${shOver.shareRun.overBy} over 8,000), payload ${shOver.shareRun.payloadBytes} bytes, copy disabled ${overRunCopyDisabled}, warning "${runOverWarn.slice(0, 110)}"`);
  await sh.evaluate(() => { const b = document.getElementById("btn-share-run-copy"); if (b) b.click(); });
  await sh.waitForTimeout(150);
  const overRunCopyMsg = (await sh.locator("#share-run-copy-msg").textContent()).trim();
  ok("share: clicking the blocked run-link copy control does not copy or claim success", !/Copied/.test(overRunCopyMsg) && overRunCopyDisabled === true,
    overRunCopyMsg ? `copy message "${overRunCopyMsg.slice(0, 90)}"` : "no copy message, button stayed disabled");
  // Undo the long rename: the link returns under the cap and copy is enabled again.
  await sh.click('.tm-rail-btn[data-panel="pattern"]');
  await sh.waitForTimeout(120);
  await sh.click("#btn-undo-edit");
  await waitSh(() => window.__muslin.status().editCount === 7);
  await sh.click('#btn-share');
  const shBack = await waitSh(() => { const s = window.__muslin.status(); return Boolean(s.share) && s.share.overCap === false && Boolean(s.shareRun) && s.shareRun.overCap === false && document.getElementById("btn-share-copy") && document.getElementById("btn-share-copy").disabled === false && document.getElementById("btn-share-run-copy") && document.getElementById("btn-share-run-copy").disabled === false; });
  const backLink = await sh.inputValue("#share-link");
  const backRunLink = await sh.inputValue("#share-run-link");
  ok("share: undoing the long edit restores a link under the cap and re-enables copy",
    backLink === shareLink && shBack.share.overCap === false,
    `${backLink.length} chars, copy enabled, identical to the first link ${backLink === shareLink}`);
  ok("share: undoing the long edit also restores the run link under the cap and re-enables its copy",
    backRunLink === runLink && shBack.shareRun.overCap === false,
    `${backRunLink.length} chars, run copy enabled, identical to the first run link ${backRunLink === runLink}`);
  // Not-carried names at Copy press, setting-change cap warning, and over-cap contributor breakdown.
  const ncErrors = [];
  const { context: ncCtx, page: nc } = await boot(browser, base, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, ncErrors);
  await ncCtx.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
  const waitNc = async (fn) => { await nc.waitForFunction(fn, null, { timeout: 30000 }); return nc.evaluate(() => window.__muslin.status()); };
  await nc.selectOption("#sim-template", "ensemble");
  await waitNc(() => { const s = window.__muslin.status(); return s.template === "ensemble" && s.editCount === 0 && !s.hasResult; });
  await nc.waitForTimeout(150);
  await nc.fill("#edit-piece-name", "Shared panel");
  await nc.click("#btn-rename-piece");
  const ncEdited = await waitNc(() => window.__muslin.status().editCount === 1);
  // Real camera move (wheel), real simulation, real UV edit (island transform), 2D view and light theme.
  await nc.click('.tm-rail-btn[data-panel="pattern"]');
  await nc.waitForTimeout(150);
  await setNumber(nc, "sim-steps", 10);
  await nc.click("#btn-run-panel");
  const ncRun = await waitStatus(nc, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps === 10 && document.getElementById("busy-msg").hidden; }, 180000);
  // Orbit the 3D viewport with a real pointer drag after the run cleared the canvas message.
  const camBox = await nc.locator("#viewport3d").boundingBox();
  await nc.mouse.move(camBox.x + camBox.width * 0.80, camBox.y + camBox.height * 0.22);
  await nc.mouse.down();
  await nc.mouse.move(camBox.x + camBox.width * 0.92, camBox.y + camBox.height * 0.28, { steps: 6 });
  await nc.mouse.up();
  await nc.waitForTimeout(120);
  const ncCam = await nc.evaluate(() => window.__muslin.status().camera);
  await nc.click('.tm-view-tab[data-view="2d"]');
  await nc.click('.tm-rail-btn[data-panel="pattern"]');
  await nc.waitForTimeout(150);
  await nc.click("#btn-uv-new");
  await waitNc(() => window.__muslin.status().uv && window.__muslin.status().uv.islands > 0);
  await nc.selectOption("#uv-island", "0");
  await nc.fill("#uv-du", "0.03");
  await nc.fill("#uv-dv", "0");
  await nc.click("#btn-uv-move");
  const ncUv = await waitNc(() => window.__muslin.status().uv && window.__muslin.status().uv.transforms >= 1);
  await nc.click("#theme-toggle");
  await nc.waitForTimeout(80);
  await nc.click("#btn-share");
  await waitNc(() => { const s = window.__muslin.status(); return Boolean(s.shareRun) && s.shareRun.overCap === false && document.getElementById("share-run-copy-msg") && document.getElementById("btn-share-run-copy") && !document.getElementById("btn-share-run-copy").disabled; });
  await nc.waitForTimeout(250);
  await nc.click("#btn-share-run-copy");
  await nc.waitForFunction(() => { const el = document.getElementById("share-run-copy-msg"); return el && el.textContent.length > 0; }, null, { timeout: 15000 });
  const ncCopySt = await nc.evaluate(() => window.__muslin.status());
  const ncCopyMsg = (await nc.locator("#share-run-copy-msg").textContent()).replace(/\s+/g, " ");
  const ncListText = (await nc.locator("#share-run-not-carried").textContent()).replace(/\s+/g, " ");
  const ncNames = (ncCopySt.notCarriedAtCopy ? ncCopySt.notCarriedAtCopy.items : []).map((i) => i.name);
  ok("share: pressing Copy run link names by name what the current document leaves out",
    /Not carried from the current document:/.test(ncCopyMsg) && /Not carried from the current document:/.test(ncListText)
      && ["simulated mesh/drape", "manual UV edits", "view state", "camera state", "theme state", "panel state"].every((n) => ncNames.includes(n))
      && /simulated mesh\/drape \(10 steps, .* particles, .* triangles\)/.test(ncListText)
      && new RegExp("manual UV edits \\(\\d+ manual seams?, " + ncUv.uv.transforms + " island transform").test(ncListText)
      && /camera state \(yaw /.test(ncListText) && /theme state \(colour mode /.test(ncListText) && /panel state \(current panel: share\)/.test(ncListText)
      && /Copied|Clipboard is not available/.test(ncCopyMsg),
    `copy message "${ncCopyMsg.slice(0, 260)}"; names ${ncNames.join(", ")}; camera ${JSON.stringify(ncCam)}; UV transforms ${ncUv.uv.transforms}, result ${ncRun.result.steps} steps / ${ncRun.result.particles} particles`);
  await nc.screenshot({ path: path.join(CHECKS, "desktop-share-not-carried-1440.png") });
  const ncAdvice = (await nc.locator("#share-run-single-warning").textContent()).replace(/\s+/g, " ");
  ok("share: with a short link the panel states no single setting alone can break the 8,000-character cap and gives the measured maximum",
    ncCopySt.shareAnalysis && ncCopySt.shareAnalysis.singleSetting === null && Number.isFinite(ncCopySt.shareAnalysis.maxSingleSettingAdd)
      && /No single setting alone can break the cap/.test(ncAdvice)
      && new RegExp("the most any one setting adds is " + ncCopySt.shareAnalysis.maxSingleSettingAdd + " character").test(ncAdvice)
      && ncCopySt.shareAnalysis.length === ncCopySt.shareRun.length && ncCopySt.shareAnalysis.headroom > 100,
    `link ${ncCopySt.shareAnalysis ? ncCopySt.shareAnalysis.length : "?"} chars (headroom ${ncCopySt.shareAnalysis ? ncCopySt.shareAnalysis.headroom : "?"}), max single-setting add ${ncCopySt.shareAnalysis ? ncCopySt.shareAnalysis.maxSingleSettingAdd : "?"} chars, advice "${ncAdvice.slice(0, 190)}"`);

  // Tune a long rename (deterministic incompressible text) so the link fits but one UI setting value crosses 8,000.
  let single = null, ncTunedWarn = "", ncOver = { shareAnalysis: null, shareRun: null }, ncTunedSt = { shareAnalysis: null, simCapWarning: "" }, settingContribution = 0, ncOverWarn = "";
  const tune = await nc.evaluate(async () => {
    const st = window.__muslin.status();
    const piece = st.pattern.pieceIds[0];
    const run = { steps: st.stepsSetting, fabric: st.fabric, spacingMm: st.spacingMm, substeps: st.substeps, iterations: st.iterations, windSpeedMS: st.windSpeedMS, avatar: st.avatar, selfCollision: st.selfCollision };
    const A = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    const makeName = (n) => { let seed = 424242, out = ""; for (let i = 0; i < n; i++) { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; out += A[seed % 62]; } return out; };
    const opsFor = (n) => [{ op: "rename_piece", piece, name: "Shared panel" }, { op: "rename_piece", piece, name: makeName(n) }];
    const fonts = ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"];
    const muts = [];
    for (const v of [10, 20, 30, 100, 200, 300]) muts.push({ key: "steps", value: v, run: { ...run, steps: v } });
    for (const v of fonts) muts.push({ key: "fabric", value: v, run: { ...run, fabric: v } });
    for (const v of [20, 25, 30, 40, 80]) muts.push({ key: "spacingMm", value: v, run: { ...run, spacingMm: v } });
    for (const v of [1, 2, 3, 4]) muts.push({ key: "substeps", value: v, run: { ...run, substeps: v } });
    for (const v of [1, 2, 8, 10, 12]) muts.push({ key: "iterations", value: v, run: { ...run, iterations: v } });
    for (const v of [0, 5, 10]) muts.push({ key: "windSpeedMS", value: v, run: { ...run, windSpeedMS: v } });
    for (const v of [false, true]) { muts.push({ key: "avatar", value: v, run: { ...run, avatar: v } }); muts.push({ key: "selfCollision", value: v, run: { ...run, selfCollision: v } }); }
    const lenFor = async (n, r) => (await window.__muslin.runLinkFor(opsFor(n), r)).length;
    let lo = 10000, hi = 13500;
    while (lo < hi) {
      const mid = Math.floor((lo + hi) / 2);
      if ((await lenFor(mid, run)) <= 8000) lo = mid + 1; else hi = mid;
    }
    let best = null;
    let tried = 0;
    for (let n = lo - 1; n >= lo - 2500 && !best; n--) {
      const baseLen = await lenFor(n, run);
      if (baseLen > 8000) continue;
      tried++;
      for (const m of muts) {
        const l = await lenFor(n, m.run);
        if (l > 8000) { best = { n, name: makeName(n), baseLen, key: m.key, value: m.value, mutatedLen: l, overBy: l - 8000 }; break; }
      }
      if (tried > 400) break;
    }
    if (!best) {
      const probe = await lenFor(lo - 1, run);
      return { debug: { lo, probe, tried, muts: muts.length } };
    }
    return best;
  });
  ok("share: a tuned rename gives a fitting link that one page setting value alone pushes over the cap (found by measuring links)", Boolean(tune) && tune.baseLen <= 8000 && tune.mutatedLen > 8000, tune ? `name ${tune.n} chars, link ${tune.baseLen} chars; ${tune.key} = ${tune.value} gives ${tune.mutatedLen} chars (${tune.overBy} over)` : "no tuned case found");
  if (tune && tune.name) {
  await nc.click('.tm-rail-btn[data-panel="pattern"]');
  await nc.waitForTimeout(150);
  await nc.fill("#edit-piece-name", tune.name);
  await nc.click("#btn-rename-piece");
  const ncTuned = await waitNc(() => window.__muslin.status().editCount === 2);
  await nc.waitForFunction(() => { const el = document.getElementById("sim-cap-warning"); return el && !el.hidden && /Warning:/.test(el.textContent); }, null, { timeout: 30000 });
  ncTunedSt = await nc.evaluate(() => window.__muslin.status());
  ncTunedWarn = (await nc.locator("#sim-cap-warning").textContent()).replace(/\s+/g, " ");
  single = ncTunedSt.shareAnalysis ? ncTunedSt.shareAnalysis.singleSetting : null;
  ok("share: before the user sets it, the Solver settings panel warns that one setting alone breaks the cap, by name and value",
    Boolean(single) && ncTunedSt.shareAnalysis.length <= 8000 && ncTunedSt.shareAnalysis.singleSetting.length > 8000
      && /^Warning: with the current pattern edits and the other settings as they are, /.test(ncTunedWarn)
      && ncTunedWarn.includes(`${single.label} = ${single.key === "avatar" || single.key === "selfCollision" ? (single.value ? "on" : "off") : String(single.value)} alone pushes the run link to `)
      && ncTunedWarn.includes(`over the 8,000-character cap`)
      && ncTunedSt.simCapWarning === ncTunedWarn,
    single ? `link ${ncTunedSt.shareAnalysis.length} / 8000 chars; breaker ${single.label} = ${single.value} → ${single.length} chars (${single.overBy} over); warning "${ncTunedWarn.slice(0, 230)}"` : "no single-setting breaker in status");
  await nc.screenshot({ path: path.join(CHECKS, "desktop-share-single-warning-1440.png") });
  await nc.click("#btn-share");
  await waitNc(() => { const s = window.__muslin.status(); return Boolean(s.shareRun) && Boolean(s.shareAnalysis) && document.getElementById("share-run-single-warning") && !document.getElementById("share-run-single-warning").hidden; });
  await nc.waitForTimeout(200);
  const ncShareWarn = (await nc.locator("#share-run-single-warning").textContent()).replace(/\s+/g, " ");
  ok("share: the Run link section repeats the same single-setting warning before copy", /^Warning: /.test(ncShareWarn) && ncShareWarn.includes("alone pushes the run link to "), ncShareWarn.slice(0, 200));
  // Set the warned setting through the real control; the link goes over the cap and the warning names the contributor.
  const ui = { steps: "sim-steps", fabric: "sim-fabric", spacingMm: "sim-spacing", substeps: "sim-substeps", iterations: "sim-iterations", windSpeedMS: "sim-wind", avatar: "sim-avatar", selfCollision: "sim-self" };
  await nc.click('.tm-rail-btn[data-panel="pattern"]');
  await nc.waitForTimeout(150);
  const control = ui[single.key];
  if (single.key === "avatar" || single.key === "selfCollision") {
    if (single.value) await nc.check("#" + control); else await nc.uncheck("#" + control);
  } else if (single.key === "fabric") {
    await nc.selectOption("#" + control, String(single.value));
  } else {
    await setNumber(nc, control, single.value);
  }
  await nc.waitForFunction((key) => { const s = window.__muslin.status(); return s[key] === undefined || true; }, single.key).catch(() => {});
  await nc.click("#btn-share");
  ncOver = await waitNc(() => { const s = window.__muslin.status(); return Boolean(s.shareRun) && s.shareRun.overCap === true && Boolean(s.shareAnalysis) && s.shareAnalysis.overCap === true && document.getElementById("share-run-warning") && !document.getElementById("share-run-warning").hidden; });
  await nc.waitForTimeout(200);
  ncOverWarn = (await nc.locator("#share-run-warning").textContent()).replace(/\s+/g, " ");
  const settingText = single ? `${single.label} = ${single.key === "avatar" || single.key === "selfCollision" ? (single.value ? "on" : "off") : String(single.value)}` : "";
  const contrib = single && ncOver.shareAnalysis ? ncOver.shareAnalysis.contributors.find((c) => c.kind === "setting" && c.key === single.key) : null;
  settingContribution = single && ncOver.shareAnalysis ? ncOver.shareAnalysis.settings[single.key].contribution : 0;
  ok("share: after the setting is set, the over-cap warning names which setting pushed the link over and by how much",
    Boolean(single) && ncOver.shareRun && ncOver.shareRun.length > 8000 && ncOver.shareAnalysis && ncOver.shareRun.overBy === ncOver.shareAnalysis.overBy && ncOver.shareRun.overBy > 0
      && new RegExp(`Run link is [\\d,]+ characters, [\\d,]+ over the 8,000-character cap\\. Contributors:`).test(ncOverWarn)
      && ncOverWarn.includes(`${settingText} adds ${settingContribution} char`)
      && ncOverWarn.includes("Copy is blocked")
      && contrib && contrib.chars === settingContribution
      && ncOverWarn.includes("pattern edits (2 edits"),
    `link ${ncOver.shareRun.length} chars (${ncOver.shareRun.overBy} over), ${settingText} contribution ${settingContribution} chars, contributors ${ncOver.shareAnalysis.contributors.map((c) => c.name + " +" + c.chars).join(" | ")}; warning "${ncOverWarn.slice(0, 260)}"`);
  await nc.screenshot({ path: path.join(CHECKS, "desktop-share-over-cap-contributors-1440.png") });
  }
  await ncCtx.close();

  ok("share: page has no console errors", shErrors.length === 0 && shareFreshErrors.length === 0 && runFreshErrors.length === 0 && plainErrors.length === 0 && ncErrors.length === 0, [...shErrors, ...shareFreshErrors, ...runFreshErrors, ...plainErrors, ...ncErrors].join(" | "));
  numbers.share = {
    linkLength: shareLink.length, cap: shOpen.share.cap, fragment: shareHash.slice(0, 14) + "…", mode: shOpen.share.mode,
    payloadBytes: shOpen.share.payloadBytes, encodedBytes: shOpen.share.encodedBytes, edits: shOpen.share.edits,
    rebuiltFreshMs: shareBootSt.shareBoot ? shareBootSt.shareBoot.ms : null, rebuiltPasteMs: shPasted.shareLast ? shPasted.shareLast.ms : null,
    patternBootHasResult: shareBootSt.hasResult, patternPasteHasResult: shPasted.hasResult,
    runLinkLength: runLink.length, runCap: shRunOpen.shareRun.cap, runFragment: runHash.slice(0, 10) + "…", runMode: shRunOpen.shareRun.mode,
    runSteps: shRunOpen.shareRun.run.steps, runFabric: shRunOpen.shareRun.run.fabric,
    runPayloadBytes: shRunOpen.shareRun.payloadBytes, runEncodedBytes: shRunOpen.shareRun.encodedBytes,
    runVersion: shRunOpen.shareRun.version, runSettings: { ...runVals },
    runRebuildMs: runBootSt.shareBoot ? runBootSt.shareBoot.ms : null,
    runAutoSteps: runBootSt.result ? runBootSt.result.steps : null, runAutoParticles: runBootSt.result ? runBootSt.result.particles : null,
    runAutoTriangles: runBootSt.result ? runBootSt.result.triangles : null, runAutoWallMs: runBootSt.lastMs || null, runSimPath: runBootUi.simPath,
    plainRunLinkLength: plainRunLink.length, plainRunMode: plainSt.shareBoot ? plainSt.shareBoot.mode : null,
    plainRunPayloadBytes: plainSt.shareBoot ? plainSt.shareBoot.payloadBytes : null,
    plainRunSteps: plainSt.result ? plainSt.result.steps : null, plainRunParticles: plainSt.result ? plainSt.result.particles : null,
    handSet: { steps: handSt.result ? handSt.result.steps : null, particles: handSt.result ? handSt.result.particles : null, triangles: handSt.result ? handSt.result.triangles : null, wallMs: handSt.lastMs || null, settings: { steps: handSt.stepsSetting, fabric: handSt.fabric, spacingMm: handSt.spacingMm, substeps: handSt.substeps, iterations: handSt.iterations, windSpeedMS: handSt.windSpeedMS, avatar: handSt.avatar, selfCollision: handSt.selfCollision } },
    autoRunMatchesHandSet: Boolean(handSt.result && runBootSt.result && handSt.result.steps === runBootSt.result.steps && handSt.result.particles === runBootSt.result.particles && handSt.result.triangles === runBootSt.result.triangles),
    legacyRunLinkLength: legacyRunLink.length, legacyRunVersion: legacySt.shareBoot ? legacySt.shareBoot.version : null,
    legacyRunResult: { steps: legacySt.result ? legacySt.result.steps : null, particles: legacySt.result ? legacySt.result.particles : null, triangles: legacySt.result ? legacySt.result.triangles : null, wallMs: legacySt.lastMs || null },
    legacyRunDefaults: { spacingMm: legacySt.spacingMm, substeps: legacySt.substeps, iterations: legacySt.iterations, windSpeedMS: legacySt.windSpeedMS, avatar: legacySt.avatar, selfCollision: legacySt.selfCollision },
    badSettingErrors: badSettingRes.map((b) => ({ field: b.field, ok: b.ok, msg: b.msg })),
    overCapLength: shOver.share.length, overCapOverBy: shOver.share.overBy, overCapPayloadBytes: shOver.share.payloadBytes,
    overCapRunLinkLength: shOver.shareRun.length, overCapRunOverBy: shOver.shareRun.overBy, overCapRunPayloadBytes: shOver.shareRun.payloadBytes,
    malformedError: shBad.st.message, unsupportedError: shOld.st.message,
    malformedRunError: shRunBad.st.message, unsupportedRunError: shRunOld.st.message,
    badRunSettingsError: shRunBadSteps.st.message, badRunFabricError: shRunBadFabric.st.message,
    copyNotCarried: {
      names: ncCopySt.notCarriedAtCopy ? ncCopySt.notCarriedAtCopy.items.map((i) => i.name) : [],
      text: ncCopySt.notCarriedAtCopy ? ncCopySt.notCarriedAtCopy.text : "",
      linkLength: ncCopySt.shareAnalysis ? ncCopySt.shareAnalysis.length : null,
    },
    singleSettingCheck: {
      shortLink: ncCopySt.shareAnalysis ? { length: ncCopySt.shareAnalysis.length, maxSingleSettingAdd: ncCopySt.shareAnalysis.maxSingleSettingAdd, singleSetting: ncCopySt.shareAnalysis.singleSetting } : null,
      tuned: tune && tune.name ? { nameChars: tune.n, linkLength: tune.baseLen, breakerKey: tune.key, breakerValue: tune.value, lengthAtBreaker: tune.mutatedLen, overBy: tune.overBy } : (tune && tune.debug ? tune.debug : null),
      warning: ncTunedWarn,
      settingCosts: ncTunedSt.shareAnalysis ? Object.fromEntries(Object.entries(ncTunedSt.shareAnalysis.settings).map(([k, v]) => [k, v.contribution])) : null,
    },
    overCapBreakdown: {
      setting: single ? single.key : null, value: single ? single.value : null, settingContribution,
      linkLength: ncOver.shareRun.length, overBy: ncOver.shareRun.overBy,
      contributors: ncOver.shareAnalysis ? ncOver.shareAnalysis.contributors.map((c) => ({ name: c.name, chars: c.chars, kind: c.kind })) : [],
      warning: ncOverWarn,
    },
  };
  await shareFresh.screenshot({ path: path.join(CHECKS, "desktop-share-opened-1440.png") });
  await runFreshCtx.close();
  await shareFreshCtx.close();
  await shCtx.close();

  // ------------------------------------------------------------------ share link v4: full pattern, UV edits, drape
  section("Share link v4 (full pattern, manual UV edits and final drape)");
  {
    const fErrors = [];
    const { context: fCtx, page: fp } = await openFreshPage(browser, base, fErrors);
    await fp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await fp.setInputFiles("#file-muslin", path.resolve(here, "..", "..", "examples", "tshirt.muslin"));
    await waitStatus(fp, () => { const s = window.__muslin.status(); return s.patternOrigin === "file" && s.pattern && s.pattern.pieceIds.includes("front"); }, 30000);
    await setNumber(fp, "sim-steps", 20);
    await setNumber(fp, "sim-spacing", 45);
    await fp.click("#btn-run-panel");
    const fRun = await waitStatus(fp, () => { const s = window.__muslin.status(); return s.hasResult && s.simPath === "worker" && s.result && s.result.steps === 20 && document.getElementById("busy-msg").hidden; }, 180000);
    // A real manual UV edit: build the UV layout and click a triangle edge to mark one seam.
    await fp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await fp.waitForTimeout(150);
    await fp.click("#btn-uv-new");
    const fUv = await waitStatus(fp, () => window.__muslin.status().uv && window.__muslin.status().uv.islands > 0, 30000);
    const fUvDetail = await fp.evaluate(() => window.__muslin.uvDetail());
    const fTri0 = fUvDetail.triangles[0];
    const fCorner0 = fUvDetail.cornerUvs ? fUvDetail.cornerUvs[0] : fTri0;
    const fPuv0 = fUvDetail.uvs[fCorner0[0]], fPuv1 = fUvDetail.uvs[fCorner0[1]];
    const fClickU = (fPuv0[0] + fPuv1[0]) / 2, fClickV = (fPuv0[1] + fPuv1[1]) / 2;
    await fp.locator("#uv-canvas").scrollIntoViewIfNeeded();
    await fp.waitForTimeout(150);
    const fUvBox = await fp.locator("#uv-canvas").boundingBox();
    await fp.mouse.click(fUvBox.x + fClickU * fUvBox.width, fUvBox.y + (1 - fClickV) * fUvBox.height);
    const fUvEdited = await waitStatus(fp, () => window.__muslin.status().uv && window.__muslin.status().uv.manualSeams === 1 && window.__muslin.status().pattern.hasUvEdit, 15000);
    await fp.locator("#btn-share").click();
    const fShare = await waitStatus(fp, () => {
      const s = window.__muslin.status();
      return Boolean(s.shareFull) && s.shareFull.version === 4 && s.shareFull.drape === true &&
        document.getElementById("share-full-link") && document.getElementById("share-full-link").value.startsWith("http") &&
        document.getElementById("share-full-run-link") && document.getElementById("share-full-run-link").value.startsWith("http");
    }, 60000);
    const fPatLink = await fp.inputValue("#share-full-link");
    const fRunLink = await fp.inputValue("#share-full-run-link");
    const fOldPat = await fp.inputValue("#share-link");
    const fOldRun = await fp.inputValue("#share-run-link");
    const fNotes = ((await fp.locator("#share-full-not-carried").textContent()) || "").replace(/\s+/g, " ");
    const fStateLine = ((await fp.locator("#share-full-state").textContent()) || "").replace(/\s+/g, " ");
    const fPatToken = fPatLink.slice(fPatLink.indexOf("#"));
    const fRunToken = fRunLink.slice(fRunLink.indexOf("#"));
    const fPatFmt = /^v4([zp])\.([A-Za-z0-9_-]+)$/.exec(fPatToken.slice("#pattern=".length));
    const fRunFmt = /^v4([zp])\.([A-Za-z0-9_-]+)$/.exec(fRunToken.slice("#run=".length));
    const fPayload = JSON.parse(Buffer.from(fPatFmt[2], "base64url").toString("utf8").length ? "{}" : "{}");
    const fSummary = fRun.result;
    const fPositions = await fp.evaluate(() => window.__muslin.positionsSnapshot());
    const fPatternJson = JSON.parse(await fp.evaluate(() => window.__muslin.patternJsonText()));
    ok("share v4: a pattern opened from a .muslin file builds v4 links carrying the full pattern, manual UV edit and final drape under the 8,000-character cap",
      Boolean(fPatFmt) && Boolean(fRunFmt) && fShare.shareFull.version === 4 && fShare.shareFullRun.version === 4 && fShare.shareFull.full === true && fShare.shareFull.drape === true && fShare.shareFull.overCap === false && fShare.shareFullRun.overCap === false && fPatLink.length <= 8000 && fRunLink.length <= 8000 && fPatLink === fOldPat && fRunLink === fOldRun && /full pattern \+ final drape/.test(fStateLine) && /Still cannot travel: animation timeline frames/.test(fNotes) && /undo\/redo history, view, camera, theme and panel state/.test(fNotes) && /refused, not cut down/.test(fNotes) && fUvEdited.pattern.hasUvEdit === true && fUvEdited.uv.manualSeams === 1 && fPatternJson.uv_edit && (fPatternJson.uv_edit.manual_seams || []).length === 1,
      `pattern v4 ${fPatFmt ? fPatFmt[1] : "?"} link ${fPatLink.length} chars, run v4 ${fRunFmt ? fRunFmt[1] : "?"} link ${fRunLink.length} chars, source ${fSummary ? fSummary.particles : 0} particles / ${fSummary ? fSummary.triangles : 0} triangles at ${fRun.steps} steps, UV islands ${fUv.uv.islands}, manual seams ${fUvEdited.uv.manualSeams}, state "${fStateLine.slice(0, 130)}"`);
    // Open the v4 pattern link in a fresh page: full pattern, manual UV edit and drape restored without a solver run.
    const fPatErrors = [];
    const { context: fPatCtx, page: fPatPage } = await boot(browser, base + fPatToken, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, fPatErrors);
    const fPatSt = await waitStatus(fPatPage, () => {
      const s = window.__muslin.status();
      return s.shareBoot && s.shareBoot.ok && s.shareBoot.drapeLoaded && s.hasResult && s.pattern && s.pattern.hasUvEdit && s.uv && s.uv.manualSeams === 1;
    }, 60000);
    const fPatPositions = await fPatPage.evaluate(() => window.__muslin.positionsSnapshot());
    let fPatDelta = Infinity;
    if (Array.isArray(fPositions) && Array.isArray(fPatPositions) && fPositions.length === fPatPositions.length && fPositions.length > 0) {
      fPatDelta = 0;
      for (let i = 0; i < fPositions.length; i++) fPatDelta = Math.max(fPatDelta, Math.abs(fPositions[i] - fPatPositions[i]));
    }
    const fPatNote = ((await fPatPage.locator("#share-open-msg").textContent().catch(() => "")) || "").replace(/\s+/g, " ");
    const fPatSt2 = await fPatPage.evaluate(() => window.__muslin.status());
    ok("share v4: opening a v4 pattern link in a fresh page restores the opened .muslin pattern, its manual UV edit and the same final drape (0.1 mm quantized) without rerunning the solver",
      fPatSt.shareBoot.ok === true && fPatSt.shareBoot.version === 4 && fPatSt.shareBoot.drapeLoaded === true && fPatSt.patternOrigin === "file" && fPatSt.pattern.name === "T-shirt on avatar" && fPatSt.pattern.pieceIds.join(",") === fPatternJson.pieces.map((p) => p.id).join(",") && fPatSt.uv.manualSeams === 1 && (fPatSt.uv.uvs ? true : true) && fPatSt.hasResult && fPatSt.result.steps === fRun.steps && fPatSt.result.particles === fSummary.particles && fPatSt.result.triangles === fSummary.triangles && Number.isFinite(fPatDelta) && fPatDelta <= 0.0001 && fPatErrors.length === 0 && /Still cannot travel: animation timeline frames/.test(fPatSt2.message),
      `fresh ${fPatSt.result ? fPatSt.result.particles : 0} particles / ${fPatSt.result ? fPatSt.result.triangles : 0} triangles, ${fPatSt.result ? fPatSt.result.steps : 0} steps, pieces [${fPatSt.pattern.pieceIds.join(",")}], UV manual seams ${fPatSt.uv.manualSeams}, max position delta ${Number.isFinite(fPatDelta) ? fPatDelta.toExponential(2) : "?"} m (0.1 mm quantization = 5e-5 m), errors ${fPatErrors.join(" | ") || "none"}`);
    await fPatPage.screenshot({ path: path.join(CHECKS, "desktop-share-v4-full-drape-1440.png") });
    await fPatCtx.close();
    // Open the v4 run link: run settings plus the carried drape, no solver rerun.
    const fRunErrors = [];
    const { context: fRunCtx, page: fRunPage } = await boot(browser, base + fRunToken, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, fRunErrors);
    const fRunSt = await waitStatus(fRunPage, () => {
      const s = window.__muslin.status();
      return s.shareBoot && s.shareBoot.ok && s.shareBoot.drapeLoaded && s.hasResult && s.pattern && s.pattern.hasUvEdit && s.uv && s.uv.manualSeams === 1;
    }, 60000);
    const fRunPositions = await fRunPage.evaluate(() => window.__muslin.positionsSnapshot());
    let fRunDelta = Infinity;
    if (Array.isArray(fPositions) && Array.isArray(fRunPositions) && fPositions.length === fRunPositions.length && fPositions.length > 0) {
      fRunDelta = 0;
      for (let i = 0; i < fPositions.length; i++) fRunDelta = Math.max(fRunDelta, Math.abs(fPositions[i] - fRunPositions[i]));
    }
    ok("share v4: opening a v4 run link restores the run settings, manual UV edit and carried drape without recomputing the mesh",
      fRunSt.shareBoot.ok === true && fRunSt.shareBoot.kind === "run" && fRunSt.shareBoot.version === 4 && fRunSt.shareBoot.drapeLoaded === true && fRunSt.shareBoot.ran === true && fRunSt.patternOrigin === "file" && fRunSt.steps === fRun.steps && fRunSt.spacingMm === 45 && fRunSt.fabric === fRun.fabric && fRunSt.uv.manualSeams === 1 && fRunSt.hasResult && fRunSt.result.steps === fRun.steps && fRunSt.result.particles === fSummary.particles && fRunSt.result.triangles === fSummary.triangles && Number.isFinite(fRunDelta) && fRunDelta <= 0.0001 && fRunErrors.length === 0 && fRunSt.shareBoot.ms >= 0,
      `fresh run link ${fRunLink.length} chars, version ${fRunSt.shareBoot.version}, drape loaded ${fRunSt.shareBoot.drapeLoaded}, steps ${fRunSt.result ? fRunSt.result.steps : 0}, particles ${fRunSt.result ? fRunSt.result.particles : 0}, triangles ${fRunSt.result ? fRunSt.result.triangles : 0}, spacing ${fRunSt.spacingMm} mm, fabric ${fRunSt.fabric}, manual UV seams ${fRunSt.uv.manualSeams}, max position delta ${Number.isFinite(fRunDelta) ? fRunDelta.toExponential(2) : "?"} m, errors ${fRunErrors.join(" | ") || "none"}`);
    await fRunCtx.close();
    // Over-cap refusal: a pattern too big for a link is refused cleanly and not truncated.
    await fp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await fp.waitForTimeout(150);
    let fSeed = 54321;
    let fLong = "";
    const fAlphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    for (let i = 0; i < 12000; i++) { fSeed = (Math.imul(fSeed, 1103515245) + 12345) >>> 0; fLong += fAlphabet[fSeed % 62]; }
    await fp.fill("#edit-piece-name", fLong);
    await fp.click("#btn-rename-piece");
    await waitStatus(fp, () => window.__muslin.status().undoDepth === 1 && !window.__muslin.status().hasResult, 30000);
    await fp.locator("#btn-share").click();
    const fOver = await waitStatus(fp, () => {
      const s = window.__muslin.status();
      return Boolean(s.shareFull) && s.shareFull.overCap === true && s.shareFullRun && s.shareFullRun.overCap === true &&
        document.getElementById("btn-share-full-copy") && document.getElementById("btn-share-full-copy").disabled === true &&
        document.getElementById("btn-share-full-run-copy") && document.getElementById("btn-share-full-run-copy").disabled === true;
    }, 30000);
    const fOverWarn = ((await fp.locator("#share-full-warning").textContent()) || "").replace(/\s+/g, " ");
    const fOverLink = await fp.inputValue("#share-full-link");
    await fp.evaluate(() => { const b = document.getElementById("btn-share-full-copy"); if (b) b.click(); });
    await fp.waitForTimeout(150);
    const fOverMsg = ((await fp.locator("#share-full-copy-msg").textContent()) || "").trim();
    ok("share v4: a pattern too big for the 8,000-character cap is refused cleanly with length, cap, contributors and a blocked copy, without truncation",
      fOver.shareFull.overCap === true && fOver.shareFull.length > 8000 && fOverLink.length === fOver.shareFull.length && /Full link is .* over the 8,000-character cap/.test(fOverWarn) && /full pattern \+ run settings adds/.test(fOverWarn) && /Copy is blocked; shorten the top contributor or save a .muslin file instead/.test(fOverWarn) && !/Copied/.test(fOverMsg),
      `full link ${fOver.shareFull.length} chars (${fOver.shareFull.overBy} over 8,000), payload ${fOver.shareFull.payloadBytes} bytes, warning "${fOverWarn.slice(0, 190)}", copy msg "${fOverMsg.slice(0, 120)}"`);
    numbers.shareV4 = {
      sourceParticles: fSummary ? fSummary.particles : null,
      sourceTriangles: fSummary ? fSummary.triangles : null,
      sourceSteps: fRun.steps,
      uvIslands: fUv.uv.islands,
      uvManualSeams: fUvEdited.uv.manualSeams,
      patternLinkLength: fPatLink.length,
      patternLinkMode: fPatFmt ? fPatFmt[1] : null,
      patternPayloadBytes: fShare.shareFull.payloadBytes,
      runLinkLength: fRunLink.length,
      runLinkMode: fRunFmt ? fRunFmt[1] : null,
      runPayloadBytes: fShare.shareFullRun.payloadBytes,
      freshPatternMaxDeltaM: Number.isFinite(fPatDelta) ? fPatDelta : null,
      freshRunMaxDeltaM: Number.isFinite(fRunDelta) ? fRunDelta : null,
      overCapLength: fOver.shareFull.length,
      overCapOverBy: fOver.shareFull.overBy,
      quantScale: 10000,
    };
    await fp.screenshot({ path: path.join(CHECKS, "desktop-share-v4-overcap-1440.png") });
    await fCtx.close();
  }

  // ------------------------------------------------------------------ multi-select and rotation
  section("2D multi-select, rotation handles, move, delete and undo");
  {
    const mErrors = [];
    const mCtx = await browser.newContext({ acceptDownloads: true, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
    const mp = await mCtx.newPage();
    mp.setDefaultTimeout(120000);
    mp.on("console", (m) => { if (m.type() === "error") mErrors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
    mp.on("pageerror", (e) => mErrors.push("pageerror: " + String(e.message).slice(0, 200)));
    await mp.goto(base, { waitUntil: "load" });
    await mp.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    await mp.selectOption("#sim-template", "ensemble");
    await mp.waitForFunction(() => { const s = window.__muslin.status(); return s.template === "ensemble" && s.pattern && !s.hasResult; }, null, { timeout: 60000 });
    await mp.click('.tm-view-tab[data-view="2d"]');
    await mp.waitForTimeout(300);
    // Add a blank piece (its outline point can be deleted) and a dart (a rigid selection item).
    await mp.click("#btn-add-blank-piece");
    await mp.waitForFunction(() => { const s = window.__muslin.status(); return s.undoDepth === 1 && s.pattern && s.pattern.pieceIds.includes("pocket"); }, null, { timeout: 30000 });
    await mp.waitForTimeout(120);
    const dartPiece = await mp.evaluate(() => { const s = window.__muslin.status(); return s.pattern.pieceIds.includes(s.edit.piece) ? s.edit.piece : s.pattern.pieceIds[0]; });
    await mp.click("#btn-add-dart");
    await mp.waitForFunction(() => { const s = window.__muslin.status(); return s.undoDepth === 2 && s.pattern && s.pattern.darts.length > 0; }, null, { timeout: 30000 });
    await mp.waitForTimeout(150);
    await mp.evaluate(() => window.__muslin.renderNow());
    const baseUndo = 2;
    const rotMm = (p, pivot, deg) => {
      const a = (deg * Math.PI) / 180, sin = Math.sin(a), cos = Math.cos(a);
      const rx = p[0] - pivot[0], ry = p[1] - pivot[1];
      return [pivot[0] + rx * cos - ry * sin, pivot[1] + rx * sin + ry * cos];
    };
    const nearXy = (a, b, tol = 0.08) => a && b && Math.abs(a[0] - b[0]) <= tol && Math.abs(a[1] - b[1]) <= tol;
    const readSelState = () => mp.evaluate(() => {
      const s = window.__muslin.status();
      return { undo: s.undoDepth, redo: s.redoDepth, message: s.message, trims: s.pattern.trims, holes: s.pattern.buttonholes, pieceIds: s.pattern.pieceIds };
    });
    // Pick four click spots: a trim and a buttonhole on the shirt, the blank piece's edge point,
    // and an interior spot of the skirt piece, each clear of the handles and points around it.
    const picks = await mp.evaluate(() => {
      const hs = window.__muslin.handlePositions();
      const pts = window.__muslin.editablePointPositions();
      const darts = window.__muslin.dartPositions();
      const polys = window.__muslin.piecePolygons();
      const dartSpots = darts.flatMap((d) => [d.apexCss, d.mouthCss]).filter(Boolean).map((p) => ({ cssX: p.x, cssY: p.y }));
      const avoid = [
        ...hs.map((h) => ({ cssX: h.cssX, cssY: h.cssY })),
        ...pts.map((p) => ({ cssX: p.cssX, cssY: p.cssY })),
        ...dartSpots,
      ];
      const far = (x, y, list) => list.length ? Math.min(...list.map((h) => Math.hypot(h.cssX - x, h.cssY - y))) : 1e9;
      const trimH = hs.filter((h) => h.kind === "trim")
        .map((h) => ({ ...h, d: far(h.cssX, h.cssY, [...pts, ...dartSpots]) })).sort((a, b) => b.d - a.d)[0];
      const holeH = hs.filter((h) => h.kind === "buttonhole")
        .map((h) => ({ ...h, d: far(h.cssX, h.cssY, [...pts, ...dartSpots]) })).sort((a, b) => b.d - a.d)[0];
      // A removable (segment end) point on the blank piece, clear of the handles.
      const pt = pts.filter((p) => p.piece === "pocket" && p.field === "to" && p.point === "edge_1")
        .map((p) => ({ ...p, d: far(p.cssX, p.cssY, [...hs, ...dartSpots]) })).sort((a, b) => b.d - a.d)[0];
      const inside = (ring, x, y) => {
        let hit = false;
        for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
          const xi = ring[i].x, yi = ring[i].y, xj = ring[j].x, yj = ring[j].y;
          if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
        }
        return hit;
      };
      // An interior spot of the skirt piece far from every handle, point and dart on screen.
      const ring = polys.find((p) => p.piece === "skirt_front").pts;
      const xs = ring.map((p) => p.x), ys = ring.map((p) => p.y);
      const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
      let pieceSpot = null;
      for (let gx = 1; gx < 20; gx++) {
        for (let gy = 1; gy < 20; gy++) {
          const x = minX + ((maxX - minX) * gx) / 20, y = minY + ((maxY - minY) * gy) / 20;
          if (!inside(ring, x, y)) continue;
          const d = far(x, y, avoid);
          // Stay well outside the 16 px pick radius around the trim/buttonhole handles, points and darts.
          if (d <= 20) continue;
          if (!pieceSpot || d > pieceSpot.d) pieceSpot = { piece: "skirt_front", cssX: x, cssY: y, d };
        }
      }
      return { pc: pieceSpot, trimH, holeH, pt };
    });
    const dragHandle = async (sh, dxPx, dyPx) => {
      await mp.mouse.move(sh.centreCss.x, sh.centreCss.y);
      await mp.mouse.down();
      await mp.mouse.move(sh.centreCss.x + dxPx, sh.centreCss.y + dyPx, { steps: 6 });
      await mp.mouse.up();
      await mp.waitForTimeout(180);
    };
    // ---- Delete: trim, buttonhole, outline point and piece together in one edit and one undo step.
    if (!picks.trimH || !picks.holeH || !picks.pt || !picks.pc) throw new Error("multi-select picks incomplete: " + JSON.stringify({ trim: !!picks.trimH, hole: !!picks.holeH, pt: !!picks.pt, pc: !!picks.pc }));
    await mp.keyboard.down("Shift");
    for (const spot of [picks.trimH, picks.holeH, picks.pt, picks.pc]) {
      await mp.mouse.click(spot.cssX, spot.cssY);
      await mp.waitForTimeout(70);
    }
    await mp.keyboard.up("Shift");
    await mp.waitForTimeout(120);
    const delSel = await mp.evaluate(() => window.__muslin.selection());
    const delDraw = await mp.evaluate(() => window.__muslin.selectionDraw());
    const stSel = await mp.evaluate(() => window.__muslin.status());
    const selTypes = delSel.map((it) => it.type).sort();
    ok("shift+click selects a trim, a buttonhole, an outline point and a piece together without an edit",
      delSel.length === 4 && ["buttonhole", "piece", "point", "trim"].every((t) => selTypes.includes(t)) && stSel.undoDepth === baseUndo
        && delDraw && delDraw.count === 4 && delDraw.knobPx && Number.isFinite(delDraw.knobPx.x) && delDraw.centrePx && Number.isFinite(delDraw.centrePx.y),
      `${delSel.length} selected: ${delSel.map((it) => it.key).join(", ")}; undo ${stSel.undoDepth}; centre (${delDraw ? delDraw.centre.map((v) => v.toFixed(1)).join(", ") : "?"}) mm`);
    await mp.screenshot({ path: path.join(CHECKS, "desktop-multiselect-2d-1440.png") });
    const beforeDel = await mp.evaluate(() => { const s = window.__muslin.status(); return { trims: s.pattern.trims.length, holes: s.pattern.buttonholes.length, pieces: s.pattern.pieces }; });
    await mp.keyboard.press("Delete");
    await mp.waitForTimeout(220);
    const afterDel = await mp.evaluate(() => { const s = window.__muslin.status(); return { undo: s.undoDepth, message: s.message, trims: s.pattern.trims.length, holes: s.pattern.buttonholes.length, pieces: s.pattern.pieces, selection: window.__muslin.selection().length }; });
    ok("Delete removes all 4 selected items (trim, buttonhole, point and piece) as one edit and one undo step",
      afterDel.undo === baseUndo + 1 && /Deleted 4 selected items in one edit/.test(afterDel.message)
        && afterDel.trims === beforeDel.trims - 1 && afterDel.holes === beforeDel.holes - 1 && afterDel.pieces === beforeDel.pieces - 1 && afterDel.selection === 0,
      `undo ${afterDel.undo}; trims ${beforeDel.trims} → ${afterDel.trims}, buttonholes ${beforeDel.holes} → ${afterDel.holes}, pieces ${beforeDel.pieces} → ${afterDel.pieces}, selection ${afterDel.selection}; ${afterDel.message}`);
    await mp.click("#btn-undo-edit");
    await mp.waitForTimeout(200);
    const undoDel = await mp.evaluate(() => { const s = window.__muslin.status(); return { undo: s.undoDepth, redo: s.redoDepth, trims: s.pattern.trims.length, holes: s.pattern.buttonholes.length, pieces: s.pattern.pieces, segs: window.__muslin.pieceSegmentCount("pocket") }; });
    ok("undo restores the deleted trim, buttonhole, point and piece in one step",
      undoDel.undo === baseUndo && undoDel.redo === 1 && undoDel.trims === beforeDel.trims && undoDel.holes === beforeDel.holes && undoDel.pieces === beforeDel.pieces && undoDel.segs === 4,
      `undo ${undoDel.undo}, redo ${undoDel.redo}; trims ${undoDel.trims}, buttonholes ${undoDel.holes}, pieces ${undoDel.pieces}, pocket segments ${undoDel.segs}`);
    // ---- Rotate and move: trim, buttonhole, dart and the (restored) skirt piece.
    // Clear the previous selection first (a click on empty canvas) so its centre
    // and rotation handles do not cover the dart apex.
    const c2box = await mp.locator("#viewport2d").boundingBox();
    await mp.mouse.click(c2box.x + c2box.width - 36, c2box.y + 44);
    await mp.waitForTimeout(120);
    await mp.evaluate(() => window.__muslin.renderNow());
    const picks2 = await mp.evaluate((dartPiece) => {
      const s = window.__muslin.status();
      const hs = window.__muslin.handlePositions();
      const pts = window.__muslin.editablePointPositions();
      const darts = window.__muslin.dartPositions();
      const polys = window.__muslin.piecePolygons();
      const dartSpots = darts.flatMap((d) => [d.apexCss, d.mouthCss]).filter(Boolean).map((p) => ({ cssX: p.x, cssY: p.y }));
      const far = (x, y, list) => list.length ? Math.min(...list.map((h) => Math.hypot(h.cssX - x, h.cssY - y))) : 1e9;
      // The dart just added on dartPiece: click its apex through dartGeometry so rotation moves it rigidly.
      const dlist = s.pattern.darts.filter((d) => d.piece === dartPiece);
      const dl = dlist[dlist.length - 1];
      const g = window.__muslin.dartGeometry(dl.piece, dl.line);
      const apexXy = window.__muslin.mmToCss(g.apex[0], g.apex[1]);
      const apexSpot = { cssX: apexXy.x, cssY: apexXy.y };
      // Trim and buttonhole nearest the dart apex, so rotating about the selection centre keeps the
      // trim offset inside the core's [-200, 200] mm limit.
      const trimH = hs.filter((h) => h.kind === "trim").map((h) => ({ ...h, d: Math.hypot(h.cssX - apexSpot.cssX, h.cssY - apexSpot.cssY) })).sort((a, b) => a.d - b.d)[0];
      const holeH = hs.filter((h) => h.kind === "buttonhole" && h.id !== trimH.id).map((h) => ({ ...h, d: Math.hypot(h.cssX - apexSpot.cssX, h.cssY - apexSpot.cssY) })).sort((a, b) => a.d - b.d)[0];
      const inside = (ring, x, y) => {
        let hit = false;
        for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
          const xi = ring[i].x, yi = ring[i].y, xj = ring[j].x, yj = ring[j].y;
          if ((yi > y) !== (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
        }
        return hit;
      };
      // An interior spot of the blank pocket piece (used later for a single-piece rotation), clear of
      // every handle, point and dart on screen.
      const avoid = [...hs.map((h) => ({ cssX: h.cssX, cssY: h.cssY })), ...pts.map((p) => ({ cssX: p.cssX, cssY: p.cssY })), ...dartSpots];
      const ring = polys.find((p) => p.piece === "pocket").pts;
      const xs = ring.map((p) => p.x), ys = ring.map((p) => p.y);
      const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
      let pocketSpot = null;
      for (let gx = 1; gx < 20; gx++) {
        for (let gy = 1; gy < 20; gy++) {
          const x = minX + ((maxX - minX) * gx) / 20, y = minY + ((maxY - minY) * gy) / 20;
          if (!inside(ring, x, y)) continue;
          const d = far(x, y, avoid);
          if (d <= 18) continue;
          if (!pocketSpot || d > pocketSpot.d) pocketSpot = { piece: "pocket", cssX: x, cssY: y, d };
        }
      }
      return { pc: pocketSpot, trimH, holeH, apexSpot, dart: { piece: dl.piece, line: dl.line, geometry: g } };
    }, dartPiece);
    if (!picks2.trimH || !picks2.holeH || !picks2.apexSpot || !picks2.pc) throw new Error("multi-select picks2 incomplete: " + JSON.stringify({ trim: !!picks2.trimH, hole: !!picks2.holeH, apex: !!picks2.apexSpot, pc: !!picks2.pc }));
    await mp.keyboard.down("Shift");
    for (const spot of [picks2.trimH, picks2.holeH, picks2.apexSpot]) {
      await mp.mouse.click(spot.cssX, spot.cssY);
      await mp.waitForTimeout(70);
    }
    await mp.keyboard.up("Shift");
    await mp.waitForTimeout(130);
    const sel2 = await mp.evaluate(() => window.__muslin.selection());
    const undoAfterSel2 = await mp.evaluate(() => window.__muslin.status().undoDepth);
    ok("shift+click selects a trim, a buttonhole and a dart together without an edit",
      sel2.length === 3 && ["trim", "buttonhole", "dart"].every((t) => sel2.map((it) => it.type).includes(t)) && undoAfterSel2 === baseUndo,
      `${sel2.length} selected: ${sel2.map((it) => it.key).join(", ")}; undo ${undoAfterSel2}`);
    const trimItem = sel2.find((it) => it.type === "trim");
    const holeItem = sel2.find((it) => it.type === "buttonhole");
    const readItems = (dart) => mp.evaluate(({ trimItem, holeItem, dart }) => {
      const s = window.__muslin.status();
      return {
        dart: window.__muslin.dartGeometry(dart.piece, dart.line),
        trim: s.pattern.trims.find((t) => t.id === trimItem.trim),
        hole: s.pattern.buttonholes.find((h) => h.id === holeItem.buttonhole),
      };
    }, { trimItem, holeItem, dart });
    const before = await readItems(picks2.dart);
    // Drag the rotation handle 40 degrees around the selection centre (screen clockwise).
    const sh1 = await mp.evaluate(() => window.__muslin.selectionHandles());
    const pivot = [sh1.centre.x, sh1.centre.y];
    {
      const cx = sh1.centreCss.x, cy = sh1.centreCss.y, kx = sh1.knobCss.x, ky = sh1.knobCss.y;
      const a0 = Math.atan2(ky - cy, kx - cx), r = Math.hypot(kx - cx, ky - cy);
      const a1 = a0 + (40 * Math.PI) / 180;
      await mp.mouse.move(kx, ky);
      await mp.mouse.down();
      await mp.mouse.move(cx + Math.cos(a1) * r, cy + Math.sin(a1) * r, { steps: 8 });
      var duringRot = await mp.evaluate(() => window.__muslin.selectionDraw());
      await mp.mouse.up();
      await mp.waitForTimeout(180);
    }
    const afterRot = await readSelState();
    const afterRotItems = await readItems(picks2.dart);
    const deg = -40; // screen clockwise 40 deg is -40 deg in pattern space (y up)
    const wantHole = rotMm(before.hole.at, pivot, deg);
    const wantApex = rotMm(before.dart.apex, pivot, deg);
    const rotOk = afterRot.undo === baseUndo + 1 && /Rotated 3 selected items by -40\.00 deg/.test(afterRot.message)
      && duringRot && duringRot.mode === "rotate" && duringRot.moved && Math.abs(duringRot.angleDeg + 40) < 0.5
      && nearXy(afterRotItems.hole.at, wantHole) && Math.abs(afterRotItems.hole.angle_deg - (before.hole.angle_deg + deg)) < 0.06
      && nearXy(afterRotItems.dart.apex, wantApex)
      && (Math.abs(afterRotItems.trim.start_mm - before.trim.start_mm) > 0.1 || Math.abs(afterRotItems.trim.offset_mm - before.trim.offset_mm) > 0.1);
    ok("dragging the rotation handle rotates the 3 selected items around the selection centre as one edit and one undo step",
      rotOk,
      `undo ${afterRot.undo}, ${afterRot.message}; pivot (${pivot.map((v) => v.toFixed(1)).join(", ")}) mm, drag angle ${duringRot ? duringRot.angleDeg.toFixed(2) : "?"} deg; buttonhole (${before.hole.at.map((v) => v.toFixed(1)).join(", ")}) → (${afterRotItems.hole.at.map((v) => v.toFixed(1)).join(", ")}) want (${wantHole.map((v) => v.toFixed(1)).join(", ")}); dart apex → (${afterRotItems.dart.apex.map((v) => v.toFixed(1)).join(", ")}) want (${wantApex.map((v) => v.toFixed(1)).join(", ")}); trim start ${before.trim.start_mm.toFixed(1)} → ${afterRotItems.trim.start_mm.toFixed(1)} mm, offset ${before.trim.offset_mm.toFixed(1)} → ${afterRotItems.trim.offset_mm.toFixed(1)} mm`);
    // Drag the centre handle: +40 px x and +25 px y moves the selection by a measured millimetre offset.
    const sh2 = await mp.evaluate(() => window.__muslin.selectionHandles());
    const beforeMoveItems = afterRotItems;
    await dragHandle(sh2, 40, 25);
    const afterMove = await readSelState();
    const afterMoveItems = await readItems(picks2.dart);
    const tx = (40 * sh2.dpr) / sh2.scale, ty = (-25 * sh2.dpr) / sh2.scale;
    const moveOk = afterMove.undo === baseUndo + 2 && /Moved 3 selected items by \(/.test(afterMove.message)
      && nearXy(afterMoveItems.hole.at, [beforeMoveItems.hole.at[0] + tx, beforeMoveItems.hole.at[1] + ty])
      && nearXy(afterMoveItems.dart.apex, [beforeMoveItems.dart.apex[0] + tx, beforeMoveItems.dart.apex[1] + ty])
      && Math.abs(afterMoveItems.hole.angle_deg - beforeMoveItems.hole.angle_deg) < 1e-9
      && (Math.abs(afterMoveItems.trim.start_mm - beforeMoveItems.trim.start_mm) > 0.1 || Math.abs(afterMoveItems.trim.offset_mm - beforeMoveItems.trim.offset_mm) > 0.1);
    ok("dragging the centre handle moves the 3 selected items by the measured offset as one edit and one undo step",
      moveOk,
      `undo ${afterMove.undo}, ${afterMove.message}; offset (${tx.toFixed(2)}, ${ty.toFixed(2)}) mm; buttonhole (${beforeMoveItems.hole.at.map((v) => v.toFixed(1)).join(", ")}) → (${afterMoveItems.hole.at.map((v) => v.toFixed(1)).join(", ")}); dart apex → (${afterMoveItems.dart.apex.map((v) => v.toFixed(1)).join(", ")}); trim start ${beforeMoveItems.trim.start_mm.toFixed(1)} → ${afterMoveItems.trim.start_mm.toFixed(1)} mm`);
    await mp.click("#btn-undo-edit");
    await mp.waitForTimeout(200);
    const undoMoveItems = await readItems(picks2.dart);
    const undoMoveState = await readSelState();
    const undoMoveSel = await mp.evaluate(() => window.__muslin.selection().length);
    ok("undo reverses the selection move in one step and restores the selection",
      undoMoveState.undo === baseUndo + 1 && undoMoveState.redo === 1 && nearXy(undoMoveItems.hole.at, afterRotItems.hole.at, 0.001)
        && nearXy(undoMoveItems.dart.apex, afterRotItems.dart.apex, 0.001)
        && undoMoveSel === 3,
      `undo ${undoMoveState.undo}, redo ${undoMoveState.redo}; buttonhole (${undoMoveItems.hole.at.map((v) => v.toFixed(2)).join(", ")}) vs (${afterRotItems.hole.at.map((v) => v.toFixed(2)).join(", ")}) mm; selection ${undoMoveSel}`);
    await mp.click("#btn-redo-edit");
    await mp.waitForTimeout(180);
    const redoMoveState = await readSelState();
    const redoMoveItems = await readItems(picks2.dart);
    ok("redo re-applies the selection move in one step", redoMoveState.undo === baseUndo + 2 && redoMoveState.redo === 0 && /Redid the pattern edit/.test(redoMoveState.message)
        && nearXy(redoMoveItems.hole.at, afterMoveItems.hole.at, 0.001) && nearXy(redoMoveItems.dart.apex, afterMoveItems.dart.apex, 0.001),
      `undo ${redoMoveState.undo}, redo ${redoMoveState.redo}; buttonhole (${redoMoveItems.hole.at.map((v) => v.toFixed(2)).join(", ")}) vs moved (${afterMoveItems.hole.at.map((v) => v.toFixed(2)).join(", ")}) mm; ${redoMoveState.message}`);
    // ---- A single piece rotates rigidly around its own centre: the blank pocket piece.
    await mp.click("#btn-sel-clear");
    await mp.waitForTimeout(120);
    await mp.keyboard.down("Shift");
    await mp.mouse.click(picks2.pc.cssX, picks2.pc.cssY);
    await mp.keyboard.up("Shift");
    await mp.waitForTimeout(120);
    const pieceSel = await mp.evaluate(() => window.__muslin.selection());
    const pieceBefore = await mp.evaluate(() => { const s = window.__muslin.status(); return { start: window.__muslin.pieceStart("pocket"), undo: s.undoDepth }; });
    const sh3 = await mp.evaluate(() => window.__muslin.selectionHandles());
    const piecePivot = [sh3.centre.x, sh3.centre.y];
    {
      const cx = sh3.centreCss.x, cy = sh3.centreCss.y, kx = sh3.knobCss.x, ky = sh3.knobCss.y;
      const a0 = Math.atan2(ky - cy, kx - cx), r = Math.hypot(kx - cx, ky - cy);
      const a1 = a0 + (45 * Math.PI) / 180;
      await mp.mouse.move(kx, ky);
      await mp.mouse.down();
      await mp.mouse.move(cx + Math.cos(a1) * r, cy + Math.sin(a1) * r, { steps: 8 });
      await mp.mouse.up();
      await mp.waitForTimeout(180);
    }
    const pieceAfter = await mp.evaluate(() => { const s = window.__muslin.status(); return { start: window.__muslin.pieceStart("pocket"), undo: s.undoDepth, message: s.message }; });
    const wantPieceStart = rotMm(pieceBefore.start, piecePivot, -45);
    ok("dragging the rotation handle rotates a selected piece rigidly around its own centre as one undo step",
      pieceSel.length === 1 && pieceSel[0].type === "piece" && pieceSel[0].piece === "pocket"
        && pieceAfter.undo === pieceBefore.undo + 1 && /Rotated 1 selected item by -45\.00 deg/.test(pieceAfter.message)
        && nearXy(pieceAfter.start, wantPieceStart, 0.08),
      `selection ${pieceSel.map((it) => it.key).join(", ")}; pivot (${piecePivot.map((v) => v.toFixed(1)).join(", ")}) mm; piece start (${pieceBefore.start.map((v) => v.toFixed(1)).join(", ")}) → (${pieceAfter.start.map((v) => v.toFixed(1)).join(", ")}) want (${wantPieceStart.map((v) => v.toFixed(1)).join(", ")}); undo ${pieceBefore.undo} → ${pieceAfter.undo}`);
    await mp.click("#btn-undo-edit");
    await mp.waitForTimeout(180);
    const pieceUndo = await mp.evaluate(() => ({ start: window.__muslin.pieceStart("pocket"), undo: window.__muslin.status().undoDepth }));
    ok("undo restores the rotated piece outline", pieceUndo.undo === pieceBefore.undo && nearXy(pieceUndo.start, pieceBefore.start, 0.001),
      `undo ${pieceUndo.undo}; piece start (${pieceUndo.start.map((v) => v.toFixed(2)).join(", ")}) vs (${pieceBefore.start.map((v) => v.toFixed(2)).join(", ")}) mm`);
    // ---- Dart rotation through the panel's Rotate 90 deg button, one undo step.
    const dartNow = await mp.evaluate((d) => {
      const g = window.__muslin.dartGeometry(d.piece, d.line);
      const spot = window.__muslin.mmToCss(g.apex[0], g.apex[1]);
      const xs = [g.apex[0], g.mouth[0], g.legA[0], g.legB[0]], ys = [g.apex[1], g.mouth[1], g.legA[1], g.legB[1]];
      const pivot = [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2];
      return { piece: d.piece, line: d.line, geometry: g, spot, pivot, beforeUndo: window.__muslin.status().undoDepth };
    }, picks2.dart);
    await mp.click("#btn-sel-clear");
    await mp.waitForTimeout(120);
    await mp.keyboard.down("Shift");
    await mp.mouse.click(dartNow.spot.x, dartNow.spot.y);
    await mp.keyboard.up("Shift");
    await mp.waitForTimeout(120);
    const dartSel = await mp.evaluate(() => window.__muslin.selection());
    await mp.click("#btn-sel-rotate");
    await mp.waitForFunction((u) => window.__muslin.status().undoDepth === u + 1, dartNow.beforeUndo, { timeout: 30000 });
    await mp.waitForTimeout(120);
    const dartAfter = await mp.evaluate((d) => ({ g: window.__muslin.dartGeometry(d.piece, d.line), message: window.__muslin.status().message, undo: window.__muslin.status().undoDepth }), dartNow);
    const wantDartApex = rotMm(dartNow.geometry.apex, dartNow.pivot, 90);
    const dartOkCheck = dartSel.length === 1 && dartSel[0].type === "dart"
      && /Rotated 1 selected item by 90 deg/.test(dartAfter.message)
      && nearXy(dartAfter.g.apex, wantDartApex, 0.06);
    ok("a dart can be selected with shift+click and rotated 90 deg around the selection centre as one undo step",
      dartOkCheck,
      `selection ${dartSel.map((it) => it.key).join(", ")}; apex (${dartNow.geometry.apex.map((v) => v.toFixed(1)).join(", ")}) → (${dartAfter.g.apex.map((v) => v.toFixed(1)).join(", ")}) want (${wantDartApex.map((v) => v.toFixed(1)).join(", ")}) mm; undo ${dartAfter.undo}`);
    await mp.click("#btn-undo-edit");
    await mp.waitForTimeout(150);
    const dartUndo = await mp.evaluate((d) => window.__muslin.dartGeometry(d.piece, d.line), dartNow);
    ok("undo restores the rotated dart apex", nearXy(dartUndo.apex, dartNow.geometry.apex, 0.01),
      `apex (${dartUndo.apex.map((v) => v.toFixed(2)).join(", ")}) vs (${dartNow.geometry.apex.map((v) => v.toFixed(2)).join(", ")}) mm`);
    // ---- Save .muslin, reload the page, open it, make one selection move and undo it.
    const dlSelMuslin = await grabDownload(mp, () => mp.click("#btn-save-muslin"));
    await mp.reload({ waitUntil: "load" });
    await mp.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    await mp.setInputFiles("#file-muslin", dlSelMuslin.path);
    await mp.waitForFunction(() => { const s = window.__muslin.status(); return s.patternOrigin === "file" && s.undoDepth === 0 && s.pattern; }, null, { timeout: 30000 });
    await mp.click('.tm-view-tab[data-view="2d"]');
    await mp.waitForTimeout(300);
    await mp.evaluate(() => window.__muslin.renderNow());
    const reloadPointSpot = await mp.evaluate(() => window.__muslin.editablePointPositions().find((p) => p.field === "to"));
    await mp.keyboard.down("Shift");
    await mp.mouse.click(reloadPointSpot.cssX, reloadPointSpot.cssY);
    await mp.keyboard.up("Shift");
    await mp.waitForTimeout(120);
    const reloadSel = await mp.evaluate(() => window.__muslin.selection());
    const reloadBefore = await mp.evaluate((spot) => window.__muslin.editablePoint(spot.piece, spot.point), reloadPointSpot);
    const shReload = await mp.evaluate(() => window.__muslin.selectionHandles());
    await dragHandle(shReload, 30, 0);
    const reloadAfter = await mp.evaluate((spot) => ({ p: window.__muslin.editablePoint(spot.piece, spot.point), undo: window.__muslin.status().undoDepth, redo: window.__muslin.status().redoDepth, msg: window.__muslin.status().message }), reloadPointSpot);
    await mp.click("#btn-undo-edit");
    await mp.waitForTimeout(180);
    const reloadUndo = await mp.evaluate((spot) => ({ p: window.__muslin.editablePoint(spot.piece, spot.point), undo: window.__muslin.status().undoDepth, redo: window.__muslin.status().redoDepth, origin: window.__muslin.status().patternOrigin }), reloadPointSpot);
    ok("after opening a saved .muslin, a selection move is one edit and undo restores the loaded point",
      dlSelMuslin.name.endsWith(".muslin") && reloadSel.length === 1 && reloadSel[0].type === "point" && reloadSel[0].piece === reloadPointSpot.piece
        && reloadAfter.undo === 1 && Math.abs(reloadAfter.p.x - reloadBefore.x) > 0.5
        && reloadUndo.undo === 0 && reloadUndo.redo === 1 && reloadUndo.origin === "file"
        && Math.abs(reloadUndo.p.x - reloadBefore.x) < 1e-9 && Math.abs(reloadUndo.p.y - reloadBefore.y) < 1e-9,
      `${dlSelMuslin.name} (${dlSelMuslin.buf.length} bytes); point ${reloadPointSpot.piece}.${reloadPointSpot.point} (${reloadBefore.x.toFixed(2)}, ${reloadBefore.y.toFixed(2)}) → (${reloadAfter.p.x.toFixed(2)}, ${reloadAfter.p.y.toFixed(2)}) mm, undo ${reloadAfter.undo} → undo ${reloadUndo.undo}/redo ${reloadUndo.redo}, restored (${reloadUndo.p.x.toFixed(2)}, ${reloadUndo.p.y.toFixed(2)}) mm, origin ${reloadUndo.origin}`);
    ok("multi-select check: page has no console errors", mErrors.length === 0, mErrors.join(" | "));
    numbers.multiSelect = {
      selected: sel2.map((it) => it.key),
      deleteSelected: delSel.map((it) => it.key),
      delete: { undo: afterDel.undo, message: afterDel.message, removed: { trims: beforeDel.trims - afterDel.trims, holes: beforeDel.holes - afterDel.holes, pieces: beforeDel.pieces - afterDel.pieces } },
      rotate: { pivot, requestedDeg: deg, undo: afterRot.undo, holeBefore: before.hole.at, holeAfter: afterRotItems.hole.at, dartApexBefore: before.dart.apex, dartApexAfter: afterRotItems.dart.apex },
      pieceRotate: { pivot: piecePivot, before: pieceBefore.start, after: pieceAfter.start, undo: pieceAfter.undo },
      move: { offsetMm: [tx, ty], undo: afterMove.undo, holeAfter: afterMoveItems.hole.at, undoMoveUndo: undoMoveState.undo },
      dart: { apexBefore: dartNow.geometry.apex, apexAfter: dartAfter.g.apex, undo: dartAfter.undo },
      reloadUndo: { file: dlSelMuslin.name, bytes: dlSelMuslin.buf.length, point: reloadPointSpot, before: reloadBefore, after: reloadAfter.p, restored: reloadUndo.p },
    };
    await mCtx.close();
  }

  // ------------------------------------------------------------------ seam allowance in 3D and glTF/GLB
  section("Seam allowance in the 3D drape and the glTF/GLB export");
  {
    const aErrors = [];
    const aCtx = await browser.newContext({ acceptDownloads: true, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
    const ap = await aCtx.newPage();
    ap.setDefaultTimeout(120000);
    ap.on("console", (m) => { if (m.type() === "error") aErrors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
    ap.on("pageerror", (e) => aErrors.push("pageerror: " + String(e.message).slice(0, 200)));
    await ap.goto(base, { waitUntil: "load" });
    await ap.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    const baseA = await waitStatus(ap, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    const gltfCounts = (buf) => {
      const doc = JSON.parse(buf.toString("utf8"));
      return doc.meshes[0].primitives.map((p) => doc.accessors[p.attributes.POSITION].count);
    };
    const glbJson = (buf) => {
      const len = buf.readUInt32LE(12);
      return JSON.parse(buf.subarray(20, 20 + len).toString("utf8"));
    };
    const glbCounts = (buf) => {
      const doc = glbJson(buf);
      return { doc, counts: doc.meshes[0].primitives.map((p) => doc.accessors[p.attributes.POSITION].count) };
    };
    await ap.click('.tm-rail-btn[data-panel="export"]');
    await ap.waitForTimeout(150);
    const saBaseGltf = await grabDownload(ap, () => ap.click("#btn-export-gltf"));
    const saBaseGlb = await grabDownload(ap, () => ap.click("#btn-export-glb"));
    const saBaseGltfCounts = gltfCounts(saBaseGltf.buf);
    const saBaseGlbResult = glbCounts(saBaseGlb.buf);
    ok("baseline glTF and GLB of the flat drape export the panel cloth vertices",
      saBaseGltfCounts.length === baseA.pattern.pieceIds.length && saBaseGltfCounts.every((n) => n > 0)
        && JSON.stringify(saBaseGlbResult.counts) === JSON.stringify(saBaseGltfCounts),
      `pieces ${baseA.pattern.pieceIds.join(", ")}; glTF vertices per piece [${saBaseGltfCounts.join(", ")}], GLB [${saBaseGlbResult.counts.join(", ")}]; glTF ${saBaseGltf.buf.length} bytes, GLB ${saBaseGlb.buf.length} bytes`);
    // Give both panels a 15 mm seam allowance through the Pattern panel.
    await ap.click('.tm-rail-btn[data-panel="pattern"]');
    await ap.waitForTimeout(150);
    const saPanels = baseA.pattern.pieceIds.slice(0, 2);
    for (const id of saPanels) {
      await ap.selectOption("#edit-piece", id);
      await ap.waitForTimeout(150);
      await ap.fill("#sa-piece-mm", "15");
      await ap.click("#btn-set-piece-allowance");
      await ap.waitForFunction((pid) => { const s = window.__muslin.status(); return s.pattern.seamAllowances.some((r) => r.piece === pid && r.segment == null && Math.abs(Number(r.allow_mm) - 15) < 1e-9); }, id, { timeout: 30000 });
    }
    const saSet = await ap.evaluate(() => { const s = window.__muslin.status(); return { rules: s.pattern.seamAllowances, undo: s.undoDepth }; });
    // Run the solver again on the widened panels.
    await ap.click("#btn-run");
    const saAfter = await waitStatus(ap, (prev) => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0 && s.result.triangles > prev; }, 180000);
    await ap.click('.tm-view-tab[data-view="3d"]');
    await ap.waitForTimeout(300);
    const saPixels = await ap.evaluate(() => window.__muslin.renderNow());
    await ap.click('.tm-rail-btn[data-panel="export"]');
    await ap.waitForTimeout(150);
    const saNewGltf = await grabDownload(ap, () => ap.click("#btn-export-gltf"));
    const saNewGlb = await grabDownload(ap, () => ap.click("#btn-export-glb"));
    const saNewGltfCounts = gltfCounts(saNewGltf.buf);
    const saNewGlbResult = glbCounts(saNewGlb.buf);
    const saGrew = saNewGltfCounts.length === saBaseGltfCounts.length
      && saNewGltfCounts.every((n, i) => n > saBaseGltfCounts[i])
      && JSON.stringify(saNewGlbResult.counts) === JSON.stringify(saNewGltfCounts);
    const saOk = saSet.rules.length >= 2 && saAfter.result.triangles > baseA.result.triangles
      && saAfter.result.particles > baseA.result.particles && saGrew
      && saNewGltf.buf.length > saBaseGltf.buf.length && saNewGlb.buf.length > saBaseGlb.buf.length;
    ok("a 15 mm seam allowance adds panel geometry to the 3D drape and to the exported glTF and GLB",
      saOk,
      `rules ${saSet.rules.length}; particles ${baseA.result.particles} → ${saAfter.result.particles}, triangles ${baseA.result.triangles} → ${saAfter.result.triangles}; glTF vertices per piece [${saBaseGltfCounts.join(", ")}] → [${saNewGltfCounts.join(", ")}], glTF ${saBaseGltf.buf.length} → ${saNewGltf.buf.length} bytes, GLB ${saBaseGlb.buf.length} → ${saNewGlb.buf.length} bytes; 3D mean ${saPixels ? saPixels.mean.toFixed(2) : "?"}`);
    ok("seam allowance check: page has no console errors", aErrors.length === 0, aErrors.join(" | "));
    numbers.seamAllowance3d = {
      pieces: saPanels,
      rulesMm: saSet.rules.map((r) => ({ piece: r.piece, allow_mm: r.allow_mm })),
      particles: [baseA.result.particles, saAfter.result.particles],
      triangles: [baseA.result.triangles, saAfter.result.triangles],
      gltfVertices: [saBaseGltfCounts, saNewGltfCounts],
      gltfBytes: [saBaseGltf.buf.length, saNewGltf.buf.length],
      glbBytes: [saBaseGlb.buf.length, saNewGlb.buf.length],
    };
    await aCtx.close();
  }

  // ------------------------------------------------------------------ 3D cloth drag handle and undo
  section("3D cloth drag handle: move a piece on the cloth, one edit, one undo step, reload-safe pattern");
  {
    const hErrors = [];
    const hCtx = await browser.newContext({ acceptDownloads: true, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
    const hp = await hCtx.newPage();
    hp.setDefaultTimeout(120000);
    hp.on("console", (m) => { if (m.type() === "error") hErrors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
    hp.on("pageerror", (e) => hErrors.push("pageerror: " + String(e.message).slice(0, 200)));
    await hp.goto(base, { waitUntil: "load" });
    await hp.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    const waitH = async (pred, arg, timeout = 120000) => {
      await hp.waitForFunction(pred, arg, { timeout });
      return hp.evaluate(() => window.__muslin.status());
    };
    const hBase = await waitStatus(hp, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    const hPiece = hBase.pattern.pieceIds[0];
    await hp.click('.tm-rail-btn[data-panel="pattern"]');
    await hp.waitForTimeout(150);
    await hp.selectOption("#edit-piece", hPiece);
    await hp.waitForTimeout(150);
    await hp.click('.tm-view-tab[data-view="3d"]');
    await hp.waitForTimeout(300);
    const hHandle = await hp.evaluate(() => {
      const h = window.__muslin.drag3dHandle();
      const el = document.getElementById("drag3d-handle");
      if (!h || !el || el.hidden) return null;
      const r = el.getBoundingClientRect();
      return { ...h, elX: r.left + r.width / 2, elY: r.top + r.height / 2 };
    });
    ok("the 3D drag handle sits on the selected piece's cloth at its projected particle mean",
      Boolean(hHandle) && hHandle.piece === hPiece && Math.abs(hHandle.elX - hHandle.x) < 2 && Math.abs(hHandle.elY - hHandle.y) < 2,
      hHandle ? `piece ${hHandle.piece}; projected (${hHandle.x.toFixed(1)}, ${hHandle.y.toFixed(1)}) px; handle element (${hHandle.elX.toFixed(1)}, ${hHandle.elY.toFixed(1)}) px` : "no handle");
    const hBaseMean = await hp.evaluate((id) => window.__muslin.pieceParticleMean(id), hPiece);
    const hBasePos = await hp.evaluate(() => window.__muslin.positionsSnapshot());
    const hStart0 = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    const hBasis = await hp.evaluate((id) => window.__muslin.handleBasis(id), hPiece);
    const hDx = hBasis[0][0] * 0.05, hDy = hBasis[1][0] * 0.05;
    await hp.mouse.move(hHandle.x, hHandle.y);
    await hp.mouse.down();
    await hp.mouse.move(hHandle.x + hDx, hHandle.y + hDy, { steps: 8 });
    await hp.mouse.up();
    const hUndo0 = hBase.undoDepth;
    const hAfter = await waitH((want) => { const s = window.__muslin.status(); return !s.hasResult && s.undoDepth === want; }, hUndo0 + 1);
    const hStart1 = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    const hMsg = await hp.evaluate(() => window.__muslin.status().message);
    const hDragOk = Math.abs(hStart1[0] - hStart0[0] - 50) < 0.05 && Math.abs(hStart1[1] - hStart0[1]) < 0.05
      && /Moved piece/.test(hMsg) && /3D cloth/.test(hMsg) && hAfter.undoDepth === hUndo0 + 1 && !hAfter.hasResult;
    ok("dragging the 3D handle moves the selected piece by +50 mm in pattern X in one core edit and one undo step",
      hDragOk,
      `piece ${hPiece} start (${hStart0.map((v) => v.toFixed(2)).join(", ")}) → (${hStart1.map((v) => v.toFixed(2)).join(", ")}) mm; undoDepth ${hAfter.undoDepth}; message: ${hMsg}`);
    await hp.click("#btn-run");
    const hMoved = await waitH((want) => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0 && s.undoDepth === want; }, hUndo0 + 1, 180000);
    const hMovedMean = await hp.evaluate((id) => window.__muslin.pieceParticleMean(id), hPiece);
    const hMovedPos = await hp.evaluate(() => window.__muslin.positionsSnapshot());
    ok("cloth particles moved after the 3D drag and re-simulation",
      hMovedMean[0] - hBaseMean[0] > 0.03,
      `particle mean X ${hBaseMean[0].toFixed(4)} → ${hMovedMean[0].toFixed(4)} m (+${(hMovedMean[0] - hBaseMean[0]).toFixed(4)} m); particles ${hBasePos.length / 3} → ${hMovedPos.length / 3}`);
    await hp.click("#btn-undo-edit");
    await waitStatus(hp, () => window.__muslin.status().undoDepth === 0);
    await hp.click("#btn-run");
    await waitStatus(hp, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; }, 180000);
    const hBackPos = await hp.evaluate(() => window.__muslin.positionsSnapshot());
    const hStartBack = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    ok("undo of the 3D drag restores the pattern and the re-simulated particle positions exactly",
      JSON.stringify(hBackPos) === JSON.stringify(hBasePos) && Math.abs(hStartBack[0] - hStart0[0]) < 1e-9 && Math.abs(hStartBack[1] - hStart0[1]) < 1e-9,
      `particles ${hBackPos.length / 3}, positions identical bit for bit to baseline: ${JSON.stringify(hBackPos) === JSON.stringify(hBasePos)}; start (${hStartBack.map((v) => v.toFixed(2)).join(", ")}) mm`);
    // Reload case: a second 3D drag, save the .muslin, open it fresh, and check the moved piece survives.
    await hp.mouse.move(hHandle.x, hHandle.y);
    await hp.mouse.down();
    await hp.mouse.move(hHandle.x + hDx, hHandle.y + hDy, { steps: 6 });
    await hp.mouse.up();
    await waitStatus(hp, () => { const s = window.__muslin.status(); return !s.hasResult && s.undoDepth === 1; });
    const hSecondStart = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    await hp.click('.tm-rail-btn[data-panel="pattern"]');
    await hp.waitForTimeout(150);
    const dl3d = await grabDownload(hp, () => hp.click("#btn-save-muslin"));
    const saved3d = JSON.parse(dl3d.buf.toString("utf8"));
    const savedPiece = (saved3d.pieces || []).find((pc) => pc.id === hPiece);
    const savedStart = savedPiece && savedPiece.outline && savedPiece.outline.start ? [Number(savedPiece.outline.start.x ?? savedPiece.outline.start[0]), Number(savedPiece.outline.start.y ?? savedPiece.outline.start[1])] : null;
    await hp.setInputFiles("#file-muslin", dl3d.path);
    const hReloaded = await hp.waitForFunction(() => { const s = window.__muslin.status(); return s.pattern && s.pattern.pieceIds && s.pattern.pieceIds.includes("front") && s.patternOrigin === "file" && s.undoDepth === 0 && !s.hasResult; }, null, { timeout: 30000 }).then(() => hp.evaluate(() => window.__muslin.status()));
    const hReloadStart = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    ok("a 3D drag move survives save .muslin and reload as the loaded piece position",
      Boolean(savedStart) && Math.abs(savedStart[0] - hSecondStart[0]) < 1e-6 && Math.abs(savedStart[1] - hSecondStart[1]) < 1e-6
        && Math.abs(hReloadStart[0] - hSecondStart[0]) < 1e-6 && Math.abs(hReloadStart[1] - hSecondStart[1]) < 1e-6 && hReloaded.patternOrigin === "file",
      `saved start (${savedStart ? savedStart.map((v) => v.toFixed(2)).join(", ") : "?"}) mm; reloaded start (${hReloadStart.map((v) => v.toFixed(2)).join(", ")}) mm; second-drag start (${hSecondStart.map((v) => v.toFixed(2)).join(", ")}) mm; origin ${hReloaded.patternOrigin}; undo ${hReloaded.undoDepth}`);
    // After reload: run the drape, drag the 3D handle again, and undo back to the loaded position.
    await hp.click("#btn-run");
    await waitStatus(hp, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; }, 180000);
    await hp.click('.tm-view-tab[data-view="3d"]');
    await hp.waitForTimeout(300);
    const hHandle2 = await hp.evaluate(() => window.__muslin.drag3dHandle());
    const hBasis2 = await hp.evaluate((id) => window.__muslin.handleBasis(id), hPiece);
    await hp.mouse.move(hHandle2.x, hHandle2.y);
    await hp.mouse.down();
    await hp.mouse.move(hHandle2.x + hBasis2[0][0] * 0.03, hHandle2.y + hBasis2[1][0] * 0.03, { steps: 6 });
    await hp.mouse.up();
    await waitStatus(hp, () => { const s = window.__muslin.status(); return !s.hasResult && s.undoDepth === 1; });
    const hReloadMoved = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    await hp.click("#btn-undo-edit");
    await waitStatus(hp, () => window.__muslin.status().undoDepth === 0);
    const hReloadBack = await hp.evaluate((id) => window.__muslin.pieceStart(id), hPiece);
    ok("a 3D drag after reload moves the loaded piece by +30 mm and one undo restores the loaded position",
      Math.abs(hReloadMoved[0] - hReloadStart[0] - 30) < 0.05 && Math.abs(hReloadMoved[1] - hReloadStart[1]) < 0.05
        && Math.abs(hReloadBack[0] - hReloadStart[0]) < 1e-9 && Math.abs(hReloadBack[1] - hReloadStart[1]) < 1e-9,
      `loaded (${hReloadStart.map((v) => v.toFixed(2)).join(", ")}) -> dragged (${hReloadMoved.map((v) => v.toFixed(2)).join(", ")}) -> undo (${hReloadBack.map((v) => v.toFixed(2)).join(", ")}) mm`);
    ok("3D drag handle check: page has no console errors", hErrors.length === 0, hErrors.join(" | "));
    numbers.drag3d = {
      piece: hPiece,
      startMm: [hStart0, hStart1],
      dragPixels: [hDx, hDy],
      particleMeanX: [hBaseMean[0], hMovedMean[0]],
      particles: [hBasePos.length / 3, hMovedPos.length / 3],
      undoExact: JSON.stringify(hBackPos) === JSON.stringify(hBasePos),
    };
    await hCtx.close();
  }

  // ------------------------------------------------------------------ 3D rotation handle, piece ops, mesh state export
  section("3D rotation handle, mirror/duplicate/grade-all piece ops, and flat vs draped mesh exports");
  {
    const rErrors = [];
    const rCtx = await browser.newContext({ acceptDownloads: true, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
    const rp = await rCtx.newPage();
    rp.setDefaultTimeout(120000);
    rp.on("console", (m) => { if (m.type() === "error") rErrors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200)); });
    rp.on("pageerror", (e) => rErrors.push("pageerror: " + String(e.message).slice(0, 200)));
    await rp.goto(base, { waitUntil: "load" });
    await rp.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    const waitR = async (pred, arg, timeout = 180000) => {
      await rp.waitForFunction(pred, arg, { timeout });
      return rp.evaluate(() => window.__muslin.status());
    };
    const rBase = await waitR(() => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    const rPiece = rBase.pattern.pieceIds[0];
    await rp.click('.tm-rail-btn[data-panel="pattern"]');
    await rp.waitForTimeout(150);
    await rp.selectOption("#edit-piece", rPiece);
    await rp.waitForTimeout(150);
    await rp.click('.tm-view-tab[data-view="3d"]');
    await rp.waitForTimeout(300);
    const rRh = await rp.evaluate(() => {
      const h = window.__muslin.drag3dRotateHandle();
      const el = document.getElementById("drag3d-rot");
      const ring = document.getElementById("drag3d-handle");
      if (!h || !el || el.hidden || !ring) return null;
      const r = el.getBoundingClientRect(), rr = ring.getBoundingClientRect();
      return { ...h, elX: r.left + r.width / 2, elY: r.top + r.height / 2, ringX: rr.left + rr.width / 2, ringY: rr.top + rr.height / 2 };
    });
    ok("the 3D rotation knob sits 30 px above the move ring on the selected piece",
      Boolean(rRh) && rRh.piece === rPiece && Math.abs(rRh.elX - rRh.knobX) < 2 && Math.abs(rRh.elY - rRh.knobY) < 2
        && Math.abs(rRh.ringX - rRh.x) < 2 && Math.abs(rRh.ringY - rRh.y) < 2 && Math.abs((rRh.y - rRh.knobY) - 30) < 2,
      rRh ? `piece ${rRh.piece}; ring (${rRh.x.toFixed(1)}, ${rRh.y.toFixed(1)}) px, knob (${rRh.knobX.toFixed(1)}, ${rRh.knobY.toFixed(1)}) px, knob element (${rRh.elX.toFixed(1)}, ${rRh.elY.toFixed(1)}) px` : "no rotation handle");
    const rStart0 = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    const rBasePos = await rp.evaluate(() => window.__muslin.positionsSnapshot());
    const rBasis = await rp.evaluate((id) => window.__muslin.handleBasis(id), rPiece);
    const toPattern = (dx, dy) => {
      const det = rBasis[0][0] * rBasis[1][1] - rBasis[0][1] * rBasis[1][0];
      const dwx = (dx * rBasis[1][1] - rBasis[0][1] * dy) / det;
      const dwz = (rBasis[0][0] * dy - dx * rBasis[1][0]) / det;
      return [dwx * 1000, -dwz * 1000];
    };
    const v0 = toPattern(rRh.knobX - rRh.x, rRh.knobY - rRh.y);
    const wantDeg = 40;
    const wa = (wantDeg * Math.PI) / 180;
    const v1 = [v0[0] * Math.cos(wa) - v0[1] * Math.sin(wa), v0[0] * Math.sin(wa) + v0[1] * Math.cos(wa)];
    const dwx1 = v1[0] / 1000, dwz1 = -v1[1] / 1000;
    const sdx = rBasis[0][0] * dwx1 + rBasis[0][1] * dwz1;
    const sdy = rBasis[1][0] * dwx1 + rBasis[1][1] * dwz1;
    const rUndo0 = rBase.undoDepth;
    await rp.mouse.move(rRh.knobX, rRh.knobY);
    await rp.mouse.down();
    await rp.mouse.move(rRh.x + sdx, rRh.y + sdy, { steps: 10 });
    await rp.mouse.up();
    const rAfter = await waitR((want) => { const s = window.__muslin.status(); return !s.hasResult && s.undoDepth === want; }, rUndo0 + 1);
    const rStart1 = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    const rMsg = await rp.evaluate(() => window.__muslin.status().message);
    const rPivot = rRh.pivot;
    const a0 = Math.atan2(rStart0[1] - rPivot[1], rStart0[0] - rPivot[0]);
    const a1 = Math.atan2(rStart1[1] - rPivot[1], rStart1[0] - rPivot[0]);
    let measured = ((a1 - a0) * 180) / Math.PI;
    while (measured > 180) measured -= 360;
    while (measured < -180) measured += 360;
    const rad0 = Math.hypot(rStart0[0] - rPivot[0], rStart0[1] - rPivot[1]);
    const rad1 = Math.hypot(rStart1[0] - rPivot[0], rStart1[1] - rPivot[1]);
    ok("dragging the 3D rotation knob turns the piece by the asked 40 deg about its own mean (tolerance 0.1 deg) in one edit and one undo step",
      Math.abs(measured - wantDeg) < 0.1 && Math.abs(rad0 - rad1) < 1e-6 && /Rotated piece/.test(rMsg) && /3D cloth/.test(rMsg) && /in one edit/.test(rMsg)
        && rAfter.undoDepth === rUndo0 + 1 && !rAfter.hasResult,
      `pivot (${rPivot.map((v) => v.toFixed(2)).join(", ")}) mm; start (${rStart0.map((v) => v.toFixed(2)).join(", ")}) → (${rStart1.map((v) => v.toFixed(2)).join(", ")}) mm; turned ${measured.toFixed(3)} deg (asked ${wantDeg}); radius ${rad0.toFixed(4)} → ${rad1.toFixed(4)} mm; undo ${rAfter.undoDepth}; message: ${rMsg}`);
    await rp.click("#btn-run");
    await waitR((want) => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0 && s.undoDepth === want; }, rUndo0 + 1);
    const rRotPos = await rp.evaluate(() => window.__muslin.positionsSnapshot());
    ok("the rotated piece changes the drape particles after a new simulation",
      JSON.stringify(rRotPos) !== JSON.stringify(rBasePos),
      `particles ${rBasePos.length / 3} → ${rRotPos.length / 3}; first particle (${rBasePos.slice(0, 3).map((v) => v.toFixed(4)).join(", ")}) → (${rRotPos.slice(0, 3).map((v) => v.toFixed(4)).join(", ")}) m`);
    await rp.click("#btn-undo-edit");
    await waitR(() => window.__muslin.status().undoDepth === 0);
    await rp.click("#btn-run");
    await waitR(() => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    const rBackPos = await rp.evaluate(() => window.__muslin.positionsSnapshot());
    const rStartBack = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    ok("undo of the 3D rotation restores the pattern and the re-simulated particle positions exactly",
      JSON.stringify(rBackPos) === JSON.stringify(rBasePos) && Math.abs(rStartBack[0] - rStart0[0]) < 1e-9 && Math.abs(rStartBack[1] - rStart0[1]) < 1e-9,
      `particles ${rBackPos.length / 3}, positions identical bit for bit to baseline: ${JSON.stringify(rBackPos) === JSON.stringify(rBasePos)}; start (${rStartBack.map((v) => v.toFixed(2)).join(", ")}) mm`);
    // Piece operations: duplicate with a new name, mirror, grade all six sizes.
    await rp.click('.tm-rail-btn[data-panel="pattern"]');
    await rp.waitForTimeout(150);
    await rp.selectOption("#edit-piece", rPiece);
    await rp.waitForTimeout(100);
    const pBase = await rp.evaluate(() => window.__muslin.status());
    await rp.fill("#edit-piece-name", "Front copy A");
    await rp.click("#btn-duplicate-piece");
    const dAfter = await waitR((want) => window.__muslin.status().undoDepth === want, pBase.undoDepth + 1);
    const dupId = `${rPiece}-2`;
    const dupName = await rp.evaluate((nid) => { const pcs = window.__muslin.status().pattern; const i = pcs.pieceIds.indexOf(nid); return i >= 0 ? pcs.pieceNames[i] : null; }, dupId);
    ok("Duplicate piece creates a copy with the new name in one edit and one undo step",
      dupName === "Front copy A" && dAfter.pattern.pieces === pBase.pattern.pieces + 1 && dAfter.undoDepth === pBase.undoDepth + 1 && /Duplicated piece/.test(dAfter.message),
      `piece ${dupId} name \"${dupName}\"; pieces ${pBase.pattern.pieces} → ${dAfter.pattern.pieces}; undo ${dAfter.undoDepth}; message: ${dAfter.message}`);
    await rp.click("#btn-undo-edit");
    const dUndo = await waitR((want) => window.__muslin.status().undoDepth === want, pBase.undoDepth);
    ok("undo of duplicate removes the copy in one step",
      dUndo.pattern.pieces === pBase.pattern.pieces && !dUndo.pattern.pieceIds.includes(dupId),
      `pieces ${dUndo.pattern.pieces}; ${dupId} present ${dUndo.pattern.pieceIds.includes(dupId)}`);
    await rp.selectOption("#edit-piece", rPiece);
    await rp.waitForTimeout(100);
    const mStart0 = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    const mBounds = await rp.evaluate((id) => window.__muslin.pieceBounds(id), rPiece);
    const mBefore = await rp.evaluate(() => window.__muslin.status());
    await rp.click("#btn-mirror-piece");
    const mAfter = await waitR((want) => window.__muslin.status().undoDepth === want, mBefore.undoDepth + 1);
    const mStart1 = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    const mBounds1 = await rp.evaluate((id) => window.__muslin.pieceBounds(id), rPiece);
    const mcx = (mBounds.minX + mBounds.maxX) / 2;
    ok("Mirror piece reflects the outline about its own vertical centre line in one edit and one undo step",
      Math.abs(mStart1[0] + mStart0[0] - 2 * mcx) < 1e-6 && Math.abs(mStart1[1] - mStart0[1]) < 1e-6
        && Math.abs((mBounds1.minX + mBounds1.maxX) / 2 - mcx) < 1e-6 && /Mirrored piece/.test(mAfter.message) && mAfter.undoDepth === mBefore.undoDepth + 1,
      `centre x ${mcx.toFixed(2)} mm; start (${mStart0.map((v) => v.toFixed(2)).join(", ")}) → (${mStart1.map((v) => v.toFixed(2)).join(", ")}) mm; undo ${mAfter.undoDepth}; message: ${mAfter.message}`);
    await rp.click("#btn-undo-edit");
    await waitR((want) => window.__muslin.status().undoDepth === want, mBefore.undoDepth);
    const mStartBack = await rp.evaluate((id) => window.__muslin.pieceStart(id), rPiece);
    ok("undo of mirror restores the piece outline exactly",
      Math.abs(mStartBack[0] - mStart0[0]) < 1e-9 && Math.abs(mStartBack[1] - mStart0[1]) < 1e-9,
      `start (${mStartBack.map((v) => v.toFixed(2)).join(", ")}) mm vs (${mStart0.map((v) => v.toFixed(2)).join(", ")}) mm`);
    const gBefore = await rp.evaluate(() => window.__muslin.status());
    await rp.click("#btn-grade-set");
    const gAfter = await waitR((want) => window.__muslin.status().undoDepth === want, gBefore.undoDepth + 1);
    const gIds = gAfter.pattern.pieceIds;
    ok("Grade all six sizes makes the XS–XXL nest in one edit and one undo step",
      gAfter.pattern.pieces === gBefore.pattern.pieces * 6 && gIds.some((id) => id.endsWith("@xs")) && gIds.some((id) => id.endsWith("@xxl"))
        && /Graded all six sizes/.test(gAfter.message) && gAfter.undoDepth === gBefore.undoDepth + 1,
      `pieces ${gBefore.pattern.pieces} → ${gAfter.pattern.pieces}; @xs ${gIds.some((id) => id.endsWith("@xs"))}, @xxl ${gIds.some((id) => id.endsWith("@xxl"))}; undo ${gAfter.undoDepth}; message: ${gAfter.message}`);
    await rp.click("#btn-undo-edit");
    await waitR((want) => window.__muslin.status().undoDepth === want, gBefore.undoDepth);
    const gUndo = await rp.evaluate(() => window.__muslin.status());
    ok("undo of grade all sizes restores the original pattern",
      gUndo.pattern.pieces === gBefore.pattern.pieces && gUndo.pattern.pieceIds.join(",") === gBefore.pattern.pieceIds.join(","),
      `pieces ${gUndo.pattern.pieces}; ids match ${gUndo.pattern.pieceIds.join(",") === gBefore.pattern.pieceIds.join(",")}`);
    // Flat vs draped OBJ and glTF export.
    await rp.click("#btn-run");
    await waitR(() => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    await rp.click('.tm-rail-btn[data-panel="export"]');
    await rp.waitForTimeout(150);
    const vLines = (text) => text.split("\n").filter((l) => l.startsWith("v ")).map((l) => l.trim().split(/\s+/).slice(1).map(Number));
    await rp.selectOption("#export-mesh-state", "flat");
    const flatObj = await grabDownload(rp, () => rp.click("#btn-export-obj"));
    const flatObjText = flatObj.buf.toString("utf8");
    const flatVerts = vLines(flatObjText);
    await rp.selectOption("#export-mesh-state", "draped");
    const drapedObj = await grabDownload(rp, () => rp.click("#btn-export-obj"));
    const drapedObjText = drapedObj.buf.toString("utf8");
    const drapedVerts = vLines(drapedObjText);
    ok("flat OBJ writes the pattern rest positions in the plane (Z = 0), keeps the cloth mesh, and says so in the header",
      flatObj.name.endsWith("-flat.obj") && flatObjText.includes("# mesh state: flat pattern") && flatVerts.length > 0 && flatVerts.every((v) => Math.abs(v[2]) < 1e-9)
        && flatVerts.length === drapedVerts.length,
      `${flatObj.name}, ${flatObj.buf.length} bytes, ${flatVerts.length} vertices; max |Z| ${Math.max(...flatVerts.map((v) => Math.abs(v[2]))).toFixed(9)} m; header flat ${flatObjText.includes("# mesh state: flat pattern")}`);
    ok("draped OBJ (default) writes the simulated particle positions with non-zero Z and says so in the header",
      drapedObj.name.endsWith(".obj") && !drapedObj.name.endsWith("-flat.obj") && drapedObjText.includes("# mesh state: draped")
        && drapedVerts.length === flatVerts.length && drapedVerts.some((v) => Math.abs(v[2]) > 1e-4),
      `${drapedObj.name}, ${drapedObj.buf.length} bytes, ${drapedVerts.length} vertices; max |Z| ${Math.max(...drapedVerts.map((v) => Math.abs(v[2]))).toFixed(4)} m`);
    await rp.selectOption("#export-mesh-state", "flat");
    const flatGltfDl = await grabDownload(rp, () => rp.click("#btn-export-gltf"));
    let flatGltf = null;
    try { flatGltf = JSON.parse(flatGltfDl.buf.toString("utf8")); } catch (e) {}
    await rp.selectOption("#export-mesh-state", "draped");
    const drapedGltfDl = await grabDownload(rp, () => rp.click("#btn-export-gltf"));
    let drapedGltf = null;
    try { drapedGltf = JSON.parse(drapedGltfDl.buf.toString("utf8")); } catch (e) {}
    ok("glTF export records the mesh state (flat or draped) in asset extras and differs between the two",
      flatGltf && flatGltf.asset && flatGltf.asset.extras && flatGltf.asset.extras.meshState === "flat"
        && drapedGltf && drapedGltf.asset && drapedGltf.asset.extras && drapedGltf.asset.extras.meshState === "draped"
        && flatGltfDl.buf.length !== drapedGltfDl.buf.length,
      `flat ${flatGltfDl.name} ${flatGltfDl.buf.length} bytes meshState ${flatGltf && flatGltf.asset && flatGltf.asset.extras ? flatGltf.asset.extras.meshState : "?"}; draped ${drapedGltfDl.name} ${drapedGltfDl.buf.length} bytes meshState ${drapedGltf && drapedGltf.asset && drapedGltf.asset.extras ? drapedGltf.asset.extras.meshState : "?"}`);
    ok("3D rotation and piece operations check: page has no console errors", rErrors.length === 0, rErrors.join(" | "));
    numbers.rotation3d = {
      piece: rPiece,
      pivotMm: rPivot,
      startMm: [rStart0, rStart1],
      askedDeg: wantDeg,
      measuredDeg: measured,
      radiusMm: [rad0, rad1],
      undoExact: JSON.stringify(rBackPos) === JSON.stringify(rBasePos),
    };
    numbers.pieceOps = {
      duplicateId: dupId,
      duplicateName: dupName,
      mirrorCentreX: mcx,
      mirrorStart: [mStart0, mStart1],
      gradePieces: [gBefore.pattern.pieces, gAfter.pattern.pieces],
    };
    numbers.meshState = {
      flatObjBytes: flatObj.buf.length,
      drapedObjBytes: drapedObj.buf.length,
      vertices: flatVerts.length,
      flatMaxAbsZ: Math.max(...flatVerts.map((v) => Math.abs(v[2]))),
      drapedMaxAbsZ: Math.max(...drapedVerts.map((v) => Math.abs(v[2]))),
      flatGltfBytes: flatGltfDl.buf.length,
      drapedGltfBytes: drapedGltfDl.buf.length,
    };
    await rCtx.close();
  }

  // ------------------------------------------------------------------ 3D item handles
  section("3D drag handles for an individual point and trim (not only the piece ring)");
  {
    const eErrors = [];
    const { context: eCtx, page: ep } = await openFreshPage(browser, base, eErrors);
    await ep.selectOption("#sim-template", "ensemble");
    await ep.waitForFunction(() => { const s = window.__muslin.status(); return s.template === "ensemble" && s.pattern && !s.hasResult; }, null, { timeout: 60000 });
    await ep.click("#btn-run");
    await ep.waitForFunction(() => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; }, null, { timeout: 180000 });
    await ep.click('.tm-view-tab[data-view="2d"]');
    await ep.waitForTimeout(250);
    await ep.evaluate(() => window.__muslin.renderNow());
    const picks3 = await ep.evaluate(() => {
      const hs = window.__muslin.handlePositions();
      const pts = window.__muslin.editablePointPositions();
      const marks = window.__muslin.markerPositions();
      const far = (list, x, y) => (list.length ? Math.min(...list.map((q) => Math.hypot(q.cssX - x, q.cssY - y))) : 1e9);
      const avoidH = [...pts.map((p) => ({ cssX: p.cssX, cssY: p.cssY })), ...marks.map((m) => ({ cssX: m.cssX, cssY: m.cssY }))];
      const trimH = hs.filter((h) => h.kind === "trim").map((h) => ({ ...h, d: far(avoidH, h.cssX, h.cssY) })).sort((a, b) => b.d - a.d)[0];
      const avoidP = [...hs.map((h) => ({ cssX: h.cssX, cssY: h.cssY })), ...marks.map((m) => ({ cssX: m.cssX, cssY: m.cssY }))];
      const pt = pts.filter((p) => p.field === "to").map((p) => ({ ...p, d: far(avoidP, p.cssX, p.cssY) })).sort((a, b) => b.d - a.d)[0];
      return { trimH, pt };
    });
    if (!picks3.trimH || !picks3.pt) throw new Error("3D item pick incomplete");
    await ep.keyboard.down("Shift");
    await ep.mouse.click(picks3.trimH.cssX, picks3.trimH.cssY);
    await ep.waitForTimeout(80);
    await ep.mouse.click(picks3.pt.cssX, picks3.pt.cssY);
    await ep.keyboard.up("Shift");
    await ep.waitForTimeout(120);
    const sel3 = await ep.evaluate(() => window.__muslin.selection());
    ok("shift+click selects one trim and one outline point for 3D item handles",
      sel3.length === 2 && sel3.some((it) => it.type === "trim") && sel3.some((it) => it.type === "point"),
      `selected: ${sel3.map((it) => it.key).join(", ")}`);
    await ep.click('.tm-view-tab[data-view="3d"]');
    await ep.waitForTimeout(350);
    const itemHs = await ep.evaluate(() => window.__muslin.drag3dItemHandles());
    const domItems = await ep.evaluate(() => document.querySelectorAll("#drag3d-items .tm-drag3d-item").length);
    ok("the 3D view draws one drag handle for the selected point and one for the selected trim",
      itemHs.length === 2 && domItems === 2 && itemHs.some((h) => h.type === "trim") && itemHs.some((h) => h.type === "point") && itemHs.every((h) => Number.isFinite(h.x) && Number.isFinite(h.y)),
      itemHs.map((h) => `${h.type} ${h.key} at (${h.x.toFixed(1)}, ${h.y.toFixed(1)}) px, anchor (${h.mm.map((v) => v.toFixed(1)).join(", ")}) mm`).join("; "));
    const snapE = () => ep.evaluate(() => {
      const s = window.__muslin.status();
      const sel = window.__muslin.selection();
      const ptItem = sel.find((it) => it.type === "point");
      const trimItem = sel.find((it) => it.type === "trim");
      const tr = trimItem ? s.pattern.trims.find((t) => t.id === trimItem.trim) : null;
      const pt = ptItem ? window.__muslin.editablePoint(ptItem.piece, ptItem.field === "start" ? "start" : ptItem.segment) : null;
      return { undo: s.undoDepth, hasResult: s.hasResult, message: s.message, trim: tr ? { start: Number(tr.start_mm), offset: Number(tr.offset_mm) } : null, point: pt ? [pt.x, pt.y] : null };
    });
    const baseE = await snapE();
    const dragItem = async (h, mmx, mmy) => {
      const b = await ep.evaluate((w) => window.__muslin.basisAt(w), h.world);
      const dwx = mmx / 1000, dwz = -mmy / 1000;
      const dx = b[0][0] * dwx + b[0][1] * dwz;
      const dy = b[1][0] * dwx + b[1][1] * dwz;
      await ep.mouse.move(h.x, h.y);
      await ep.mouse.down();
      await ep.mouse.move(h.x + dx, h.y + dy, { steps: 8 });
      await ep.mouse.up();
      await ep.waitForTimeout(280);
      return { b, dx, dy };
    };
    const trimH3 = itemHs.find((h) => h.type === "trim");
    const pointH3 = itemHs.find((h) => h.type === "point");
    await dragItem(trimH3, 30, 0);
    const afterTrimDrag = await snapE();
    const staleText = await ep.evaluate(() => document.getElementById("canvas-msg").textContent);
    ok("dragging the trim's 3D handle moves only that trim in the pattern plane as one edit and one undo step",
      afterTrimDrag.undo === baseE.undo + 1 && afterTrimDrag.hasResult === false && /Pattern changed/.test(staleText)
        && afterTrimDrag.trim && baseE.trim && (Math.abs(afterTrimDrag.trim.start - baseE.trim.start) > 0.1 || Math.abs(afterTrimDrag.trim.offset - baseE.trim.offset) > 0.1)
        && afterTrimDrag.point && baseE.point && Math.abs(afterTrimDrag.point[0] - baseE.point[0]) < 1e-9 && Math.abs(afterTrimDrag.point[1] - baseE.point[1]) < 1e-9
        && /Moved trim /.test(afterTrimDrag.message) && /on the 3D cloth/.test(afterTrimDrag.message) && /in one edit/.test(afterTrimDrag.message),
      `trim start/offset (${baseE.trim.start.toFixed(2)}, ${baseE.trim.offset.toFixed(2)}) → (${afterTrimDrag.trim.start.toFixed(2)}, ${afterTrimDrag.trim.offset.toFixed(2)}) mm; point unchanged ${Math.abs(afterTrimDrag.point[0] - baseE.point[0]) < 1e-9}; undo ${baseE.undo} → ${afterTrimDrag.undo}; stale text \"${staleText.slice(0, 60)}\"; message: ${afterTrimDrag.message}`);
    await ep.click("#btn-undo-edit");
    await ep.waitForFunction((want) => window.__muslin.status().undoDepth === want, baseE.undo, { timeout: 30000 });
    const undoTrim = await snapE();
    ok("undo of the 3D trim drag restores the trim start and offset exactly",
      Math.abs(undoTrim.trim.start - baseE.trim.start) < 1e-9 && Math.abs(undoTrim.trim.offset - baseE.trim.offset) < 1e-9,
      `trim start/offset (${undoTrim.trim.start.toFixed(3)}, ${undoTrim.trim.offset.toFixed(3)}) mm vs (${baseE.trim.start.toFixed(3)}, ${baseE.trim.offset.toFixed(3)}) mm`);
    // Undo leaves the result stale (the cloth for the old pattern is gone), so run the drape again
    // before dragging the point handle; the selection survives the re-run.
    await ep.click("#btn-run");
    await ep.waitForFunction((want) => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0 && s.undoDepth === want; }, baseE.undo, { timeout: 180000 });
    await ep.waitForTimeout(300);
    const itemHs2 = await ep.evaluate(() => window.__muslin.drag3dItemHandles());
    const pointH3b = itemHs2.find((h) => h.type === "point") || pointH3;
    await dragItem(pointH3b, 30, 0);
    const afterPointDrag = await snapE();
    ok("dragging the point's 3D handle moves only that outline point by the asked 30 mm in one edit and one undo step",
      afterPointDrag.undo === baseE.undo + 1 && afterPointDrag.hasResult === false
        && Math.abs(afterPointDrag.point[0] - baseE.point[0] - 30) < 0.05 && Math.abs(afterPointDrag.point[1] - baseE.point[1]) < 0.05
        && afterPointDrag.trim && Math.abs(afterPointDrag.trim.start - baseE.trim.start) < 1e-9 && Math.abs(afterPointDrag.trim.offset - baseE.trim.offset) < 1e-9
        && /Moved point /.test(afterPointDrag.message) && /on the 3D cloth/.test(afterPointDrag.message),
      `point (${baseE.point.map((v) => v.toFixed(2)).join(", ")}) → (${afterPointDrag.point.map((v) => v.toFixed(2)).join(", ")}) mm; trim unchanged ${Math.abs(afterPointDrag.trim.start - baseE.trim.start) < 1e-9}; undo ${afterPointDrag.undo}; message: ${afterPointDrag.message}`);
    await ep.click("#btn-undo-edit");
    await ep.waitForFunction((want) => window.__muslin.status().undoDepth === want, baseE.undo, { timeout: 30000 });
    const undoPoint = await snapE();
    ok("undo of the 3D point drag restores the point exactly",
      Math.abs(undoPoint.point[0] - baseE.point[0]) < 1e-9 && Math.abs(undoPoint.point[1] - baseE.point[1]) < 1e-9,
      `point (${undoPoint.point.map((v) => v.toFixed(3)).join(", ")}) mm vs (${baseE.point.map((v) => v.toFixed(3)).join(", ")}) mm`);
    ok("3D item handle check: page has no console errors", eErrors.length === 0, eErrors.join(" | "));
    numbers.drag3dItems = {
      trim: { before: baseE.trim, after: afterTrimDrag.trim },
      point: { before: baseE.point, after: afterPointDrag.point },
    };
    await eCtx.close();
  }

  // ------------------------------------------------------------------ multi-select pins/tacks/pleats/seam allowance + drag-select
  section("Multi-select of pins, tacks, pleats and seam allowances with rubber-band drag-select, group move and delete");
  {
    const bErrors = [];
    const { context: bCtx, page: bp } = await openFreshPage(browser, base, bErrors);
    await bp.selectOption("#sim-template", "ensemble");
    await bp.waitForFunction(() => { const s = window.__muslin.status(); return s.template === "ensemble" && s.pattern && !s.hasResult; }, null, { timeout: 60000 });
    await bp.click('.tm-view-tab[data-view="2d"]');
    await bp.waitForTimeout(250);
    const editPieceB = await bp.evaluate(() => { const s = window.__muslin.status(); return s.edit.piece || s.pattern.pieceIds[0]; });
    const bndB = await bp.evaluate((id) => window.__muslin.pieceBounds(id), editPieceB);
    const bBaseUndo = await bp.evaluate(() => window.__muslin.status().undoDepth);
    await bp.selectOption("#pin-target", "point");
    await bp.fill("#pin-x", String(Math.round((bndB.minX + 15) * 10) / 10));
    await bp.fill("#pin-y", String(Math.round((bndB.maxY - 15) * 10) / 10));
    await bp.click("#btn-add-pin");
    await bp.waitForFunction((want) => { const s = window.__muslin.status(); return s.undoDepth === want && s.pattern.pins.length >= 1; }, bBaseUndo + 1, { timeout: 30000 });
    await bp.fill("#sa-piece-mm", "10");
    await bp.click("#btn-set-piece-allowance");
    await bp.waitForFunction((want) => { const s = window.__muslin.status(); return s.undoDepth === want && s.pattern.seamAllowances.some((r) => r.segment == null && Math.abs(Number(r.allow_mm) - 10) < 1e-9); }, bBaseUndo + 2, { timeout: 30000 });
    await bp.waitForTimeout(150);
    await bp.evaluate(() => window.__muslin.renderNow());
    const marksB = await bp.evaluate(() => window.__muslin.markerPositions());
    const byTypeB = (t) => marksB.filter((m) => m.type === t);
    const pinM = byTypeB("pin")[0], tackM = byTypeB("tack")[0], pleatM = byTypeB("pleat")[0], saM = byTypeB("seam_allowance")[0];
    const fourM = [pinM, tackM, pleatM, saM];
    ok("the 2D view draws draggable markers for pins, tacks, pleats and seam allowances from the core anchors",
      fourM.every(Boolean) && fourM.every((m) => Number.isFinite(m.cssX) && Number.isFinite(m.cssY) && Number.isFinite(m.x) && Number.isFinite(m.y)),
      marksB.map((m) => `${m.type} ${m.id} (${m.x.toFixed(1)}, ${m.y.toFixed(1)}) mm`).join("; "));
    if (!fourM.every(Boolean)) throw new Error("marker picks incomplete: " + JSON.stringify(marksB.map((m) => m.type)));
    const bUndoMarks = await bp.evaluate(() => window.__muslin.status().undoDepth);
    await bp.keyboard.down("Shift");
    for (const m of fourM) {
      await bp.mouse.click(m.cssX, m.cssY);
      await bp.waitForTimeout(80);
    }
    await bp.keyboard.up("Shift");
    await bp.waitForTimeout(120);
    const selB = await bp.evaluate(() => window.__muslin.selection());
    const selDrawB = await bp.evaluate(() => window.__muslin.selectionDraw());
    const selTypesB = selB.map((it) => it.type);
    ok("shift+click selects a pin, a tack, a pleat and a piece seam allowance together without an edit",
      ["pin", "tack", "pleat", "seam_allowance"].every((t) => selTypesB.includes(t)) && selB.length === 4 && selDrawB && selDrawB.count === 4
        && (await bp.evaluate(() => window.__muslin.status().undoDepth)) === bUndoMarks,
      `${selB.length} selected: ${selB.map((it) => it.key).join(", ")}; undo ${bUndoMarks}; selectionDraw count ${selDrawB ? selDrawB.count : "?"}`);
    await bp.click("#btn-sel-clear");
    await bp.waitForTimeout(120);
    // Rubber-band drag-select from an empty canvas corner across the pleat marker.
    const bRect = await bp.evaluate(() => { const r = document.getElementById("viewport2d").getBoundingClientRect(); return { left: r.left, top: r.top, width: r.width, height: r.height }; });
    const bandStart = [bRect.left + 10, bRect.top + 10];
    const bandEnd = [pleatM.cssX + 2, pleatM.cssY + 2];
    await bp.mouse.move(bandStart[0], bandStart[1]);
    await bp.mouse.down();
    await bp.mouse.move(bandEnd[0], bandEnd[1], { steps: 10 });
    const bandMid = await bp.evaluate(() => ({ band: window.__muslin.bandDraw(), last: window.__muslin.bandLast() }));
    await bp.mouse.up();
    await bp.waitForTimeout(180);
    const bandAfter = await bp.evaluate(() => ({ sel: window.__muslin.selection(), last: window.__muslin.bandLast(), undo: window.__muslin.status().undoDepth }));
    ok("rubber-band drag-select selects the items whose anchors fall inside the band (including the pleat) without an edit",
      bandMid.band && bandMid.band.active && bandAfter.last && bandAfter.last.picked.includes(`pleat:${pleatM.id}`) && bandAfter.sel.some((it) => it.key === `pleat:${pleatM.id}`)
        && bandAfter.undo === bUndoMarks && bandAfter.last.rectMm[0] <= bandAfter.last.rectMm[2] && bandAfter.last.rectMm[1] <= bandAfter.last.rectMm[3],
      `band ${bandAfter.last ? bandAfter.last.rectMm.map((v) => v.toFixed(1)).join(", ") : "?"} mm; picked [${bandAfter.last ? bandAfter.last.picked.join(", ") : ""}]; selected [${bandAfter.sel.map((it) => it.key).join(", ")}]; undo ${bandAfter.undo}`);
    // Select exactly the pin, tack and pleat with shift+click, then drag the selection centre handle.
    const pinKey = `pin:${pinM.id}`, tackKey = `tack:${tackM.id}`, pleatKey = `pleat:${pleatM.id}`, saKey = `sa:${saM.id}`;
    await bp.click("#btn-sel-clear");
    await bp.waitForTimeout(100);
    await bp.keyboard.down("Shift");
    for (const m of [pinM, tackM, pleatM]) {
      await bp.mouse.click(m.cssX, m.cssY);
      await bp.waitForTimeout(80);
    }
    await bp.keyboard.up("Shift");
    await bp.waitForTimeout(120);
    const selBeforeMove = await bp.evaluate(() => window.__muslin.selection());
    const marksBefore = await bp.evaluate(() => window.__muslin.markerPositions());
    const shB = await bp.evaluate(() => window.__muslin.selectionHandles());
    const wantMm = (20 * shB.dpr) / shB.scale;
    const moveUndo0 = await bp.evaluate(() => window.__muslin.status().undoDepth);
    await bp.mouse.move(shB.centreCss.x, shB.centreCss.y);
    await bp.mouse.down();
    await bp.mouse.move(shB.centreCss.x + 20, shB.centreCss.y, { steps: 8 });
    await bp.mouse.up();
    await bp.waitForFunction((want) => { const s = window.__muslin.status(); return !s.hasResult && s.undoDepth === want; }, moveUndo0 + 1, { timeout: 30000 });
    await bp.waitForTimeout(120);
    await bp.evaluate(() => window.__muslin.renderNow());
    const marksAfter = await bp.evaluate(() => window.__muslin.markerPositions());
    const movedMsg = await bp.evaluate(() => window.__muslin.status().message);
    const findM = (list, type, id) => list.find((m) => m.type === type && m.id === id);
    const pin0 = findM(marksBefore, "pin", pinM.id), pin1 = findM(marksAfter, "pin", pinM.id);
    const tack0 = findM(marksBefore, "tack", tackM.id), tack1 = findM(marksAfter, "tack", tackM.id);
    const pleat0 = findM(marksBefore, "pleat", pleatM.id), pleat1 = findM(marksAfter, "pleat", pleatM.id);
    const near = (a, b, tol = 0.25) => Math.abs(a - b) <= tol;
    ok("dragging the selection centre moves the pin, tack and pleat group by the asked distance in one edit and one undo step",
      [pinKey, tackKey, pleatKey].every((k) => selBeforeMove.some((it) => it.key === k)) && pin0 && pin1 && tack0 && tack1 && pleat0 && pleat1
        && near(pin1.x - pin0.x, wantMm) && near(pin1.y - pin0.y, 0) && near(tack1.x - tack0.x, wantMm) && near(tack1.y - tack0.y, 0)
        && near(pleat1.start[0] - pleat0.start[0], wantMm) && near(pleat1.end[0] - pleat0.end[0], wantMm) && near(pleat1.start[1] - pleat0.start[1], 0)
        && /Moved 3 selected items/.test(movedMsg),
      `selection [${selBeforeMove.map((it) => it.key).join(", ")}]; asked ${wantMm.toFixed(2)} mm; pin Δ (${pin1 && pin0 ? (pin1.x - pin0.x).toFixed(2) : "?"}, ${pin1 && pin0 ? (pin1.y - pin0.y).toFixed(2) : "?"}), tack Δ (${tack1 && tack0 ? (tack1.x - tack0.x).toFixed(2) : "?"}, ${tack1 && tack0 ? (tack1.y - tack0.y).toFixed(2) : "?"}), pleat start Δ (${pleat1 && pleat0 ? (pleat1.start[0] - pleat0.start[0]).toFixed(2) : "?"}, ${pleat1 && pleat0 ? (pleat1.start[1] - pleat0.start[1]).toFixed(2) : "?"}) mm; message: ${movedMsg}`);
    await bp.click("#btn-undo-edit");
    await bp.waitForFunction((want) => window.__muslin.status().undoDepth === want, moveUndo0, { timeout: 30000 });
    await bp.waitForTimeout(120);
    await bp.evaluate(() => window.__muslin.renderNow());
    const marksBack = await bp.evaluate(() => window.__muslin.markerPositions());
    const pinB = findM(marksBack, "pin", pinM.id), tackB = findM(marksBack, "tack", tackM.id), pleatB = findM(marksBack, "pleat", pleatM.id);
    ok("undo of the group move restores the pin, tack and pleat positions exactly",
      pinB && tackB && pleatB && near(pinB.x, pin0.x, 1e-6) && near(pinB.y, pin0.y, 1e-6) && near(tackB.x, tack0.x, 1e-6) && near(tackB.y, tack0.y, 1e-6)
        && near(pleatB.start[0], pleat0.start[0], 1e-6) && near(pleatB.end[1], pleat0.end[1], 1e-6),
      `pin (${pinB ? pinB.x.toFixed(3) : "?"}, ${pinB ? pinB.y.toFixed(3) : "?"}) mm vs (${pin0.x.toFixed(3)}, ${pin0.y.toFixed(3)}); pleat start ${pleatB ? pleatB.start.map((v) => v.toFixed(3)).join(", ") : "?"}`);
    // Group delete: pin + tack + pleat + seam allowance in one edit.
    await bp.keyboard.down("Shift");
    await bp.mouse.click(saM.cssX, saM.cssY);
    await bp.keyboard.up("Shift");
    await bp.waitForTimeout(120);
    const selDelB = await bp.evaluate(() => window.__muslin.selection());
    const beforeDelB = await bp.evaluate(() => { const s = window.__muslin.status(); return { undo: s.undoDepth, pins: s.pattern.pins.length, tacks: s.pattern.tacks.length, pleats: s.pattern.pleats.length, sa: s.pattern.seamAllowances.filter((r) => r.piece === window.__muslin.status().edit.piece).length }; });
    await bp.click("#btn-sel-delete");
    await bp.waitForFunction((want) => window.__muslin.status().undoDepth === want, beforeDelB.undo + 1, { timeout: 30000 });
    await bp.waitForTimeout(120);
    const afterDelB = await bp.evaluate((pieceId) => { const s = window.__muslin.status(); return { undo: s.undoDepth, message: s.message, pins: s.pattern.pins.length, tacks: s.pattern.tacks.length, pleats: s.pattern.pleats.length, sa: s.pattern.seamAllowances.filter((r) => r.piece === pieceId).length, sel: window.__muslin.selection().length }; }, editPieceB);
    ok("Delete removes the selected pin, tack, pleat and seam allowance as one edit and one undo step",
      selDelB.length === 4 && [pinKey, tackKey, pleatKey, saKey].every((k) => selDelB.some((it) => it.key === k))
        && afterDelB.undo === beforeDelB.undo + 1 && /Deleted 4 selected items in one edit/.test(afterDelB.message)
        && afterDelB.pins === beforeDelB.pins - 1 && afterDelB.tacks === beforeDelB.tacks - 1 && afterDelB.pleats === beforeDelB.pleats - 1 && afterDelB.sa === 0 && afterDelB.sel === 0,
      `selection [${selDelB.map((it) => it.key).join(", ")}]; pins ${beforeDelB.pins} → ${afterDelB.pins}, tacks ${beforeDelB.tacks} → ${afterDelB.tacks}, pleats ${beforeDelB.pleats} → ${afterDelB.pleats}, seam-allowance rules on ${editPieceB} ${beforeDelB.sa} → ${afterDelB.sa}; undo ${afterDelB.undo}; ${afterDelB.message}`);
    await bp.click("#btn-undo-edit");
    await bp.waitForFunction((want) => window.__muslin.status().undoDepth === want, beforeDelB.undo, { timeout: 30000 });
    await bp.waitForTimeout(120);
    const undoDelB = await bp.evaluate((pieceId) => { const s = window.__muslin.status(); return { pins: s.pattern.pins.length, tacks: s.pattern.tacks.length, pleats: s.pattern.pleats.length, sa: s.pattern.seamAllowances.filter((r) => r.piece === pieceId).length }; }, editPieceB);
    ok("undo restores the deleted pin, tack, pleat and seam allowance in one step",
      undoDelB.pins === beforeDelB.pins && undoDelB.tacks === beforeDelB.tacks && undoDelB.pleats === beforeDelB.pleats && undoDelB.sa === beforeDelB.sa,
      `pins ${undoDelB.pins}, tacks ${undoDelB.tacks}, pleats ${undoDelB.pleats}, seam-allowance rules ${undoDelB.sa}`);
    ok("pin/tack/pleat/seam-allowance multi-select check: page has no console errors", bErrors.length === 0, bErrors.join(" | "));
    numbers.markerMultiSelect = {
      markers: { pin: pinM.id, tack: tackM.id, pleat: pleatM.id, seamAllowance: saM.piece },
      band: bandAfter.last ? { rectMm: bandAfter.last.rectMm, picked: bandAfter.last.picked } : null,
      askedMm: wantMm,
      pinDelta: pin1 && pin0 ? [pin1.x - pin0.x, pin1.y - pin0.y] : null,
      tackDelta: tack1 && tack0 ? [tack1.x - tack0.x, tack1.y - tack0.y] : null,
      pleatDelta: pleat1 && pleat0 ? [pleat1.start[0] - pleat0.start[0], pleat1.start[1] - pleat0.start[1]] : null,
    };
    await bCtx.close();
  }

  // ------------------------------------------------------------------ line/edge targeted tacks
  section("Tack targeting a line, a whole outline edge and a whole seam line");
  {
    const cErrors = [];
    const { context: cCtx, page: cp } = await openFreshPage(browser, base, cErrors);
    await cp.selectOption("#sim-template", "ensemble");
    await cp.waitForFunction(() => { const s = window.__muslin.status(); return s.template === "ensemble" && s.pattern && !s.hasResult; }, null, { timeout: 60000 });
    await cp.click('.tm-view-tab[data-view="2d"]');
    await cp.waitForTimeout(200);
    const cBefore = await cp.evaluate(() => window.__muslin.status());
    const cUndo0 = cBefore.undoDepth;
    await cp.selectOption("#tack-target-kind", "line");
    const lineHidden = await cp.evaluate(() => document.getElementById("tack-line-fields").hidden === false && document.getElementById("tack-point-fields").hidden === true);
    await cp.fill("#tack-line-x1", "0");
    await cp.fill("#tack-line-y1", "0");
    await cp.fill("#tack-line-x2", "100");
    await cp.fill("#tack-line-y2", "50");
    await cp.click("#btn-add-tack");
    await cp.waitForFunction((want) => { const s = window.__muslin.status(); return s.undoDepth === want && s.pattern.tacks.length > 0; }, cUndo0 + 1, { timeout: 30000 });
    const tacksAdd = await cp.evaluate(() => window.__muslin.status().pattern.tacks);
    const newTack = tacksAdd[tacksAdd.length - 1];
    ok("Add tack with target kind line creates a line-target tack (start + end) in one edit and one undo step",
      lineHidden && newTack && newTack.target.kind === "line" && newTack.target.start[0] === 0 && newTack.target.start[1] === 0 && newTack.target.end[0] === 100 && newTack.target.end[1] === 50,
      `kind select shows line fields ${lineHidden}; tack ${newTack ? newTack.id : "?"} target ${JSON.stringify(newTack ? newTack.target : null)}; undo ${cUndo0 + 1}`);
    await cp.selectOption("#edit-tack", newTack.id);
    await cp.waitForTimeout(200);
    const editKind0 = await cp.evaluate(() => ({ kind: document.getElementById("tack-edit-target-kind").value, lineHidden: document.getElementById("tack-edit-line-fields").hidden, pointHidden: document.getElementById("tack-edit-point-fields").hidden, editFields: document.getElementById("tack-edit-line-fields") !== null }));
    await cp.fill("#tack-edit-lx2", "140");
    await cp.fill("#tack-edit-ly2", "60");
    await cp.click("#btn-update-tack");
    await cp.waitForFunction((want) => window.__muslin.status().undoDepth === want, cUndo0 + 2, { timeout: 30000 });
    const tackLineEdited = await cp.evaluate((id) => window.__muslin.status().pattern.tacks.find((t) => t.id === id), newTack.id);
    ok("editing a line-target tack keeps it a line with the new endpoints in one edit and one undo step",
      editKind0.editFields && editKind0.kind === "line" && editKind0.lineHidden === false && editKind0.pointHidden === true
        && tackLineEdited.target.kind === "line" && tackLineEdited.target.end[0] === 140 && tackLineEdited.target.end[1] === 60,
      `edit form kind ${editKind0.kind} (line fields hidden ${editKind0.lineHidden}); target ${JSON.stringify(tackLineEdited.target)}`);
    const edgeOpts = await cp.evaluate(() => Array.from(document.querySelectorAll("#tack-edit-edge-id option")).map((o) => o.value));
    const pieceAC = tackLineEdited.piece_a;
    const segChoice = edgeOpts.find((v) => v.startsWith(`segment|${pieceAC}|`)) || edgeOpts.find((v) => v.startsWith("segment|"));
    const seamChoice = edgeOpts.find((v) => v.startsWith("seam|"));
    if (!segChoice || !seamChoice) throw new Error("no edge/seam choices for tack target");
    await cp.selectOption("#tack-edit-target-kind", "edge_segment");
    const segHidden = await cp.evaluate(() => ({ seg: document.getElementById("tack-edit-edge-fields").hidden, line: document.getElementById("tack-edit-line-fields").hidden }));
    await cp.selectOption("#tack-edit-edge-id", segChoice);
    await cp.click("#btn-update-tack");
    await cp.waitForFunction((want) => window.__muslin.status().undoDepth === want, cUndo0 + 3, { timeout: 30000 });
    const tackSeg = await cp.evaluate((id) => window.__muslin.status().pattern.tacks.find((t) => t.id === id), newTack.id);
    const segParts = segChoice.split("|");
    const msgSeg = await cp.evaluate(() => window.__muslin.status().message);
    ok("converting the tack to a whole outline edge stores TackTarget::Edge with segment on the target piece in one edit",
      segHidden.seg === false && segHidden.line === true && tackSeg.target.kind === "edge" && tackSeg.target.segment === segParts[2] && !tackSeg.target.seam && tackSeg.target.piece === segParts[1]
        && /edge target on edge/.test(msgSeg),
      `target ${JSON.stringify(tackSeg.target)}; message: ${msgSeg}`);
    await cp.evaluate(() => window.__muslin.renderNow());
    const marksSeg = await cp.evaluate(() => window.__muslin.markerPositions());
    const tackMarkSeg = marksSeg.find((m) => m.type === "tack" && m.id === newTack.id);
    const expectedSeg = await cp.evaluate(({ pieceId, segId }) => {
      const o = window.__muslin.pieceOutline(pieceId);
      if (!o) return null;
      const idx = o.segments.findIndex((sg) => sg.id === segId);
      if (idx < 0) return null;
      const start = idx === 0 ? o.start : o.segments[idx - 1].to;
      return [start, o.segments[idx].to];
    }, { pieceId: segParts[1], segId: segParts[2] });
    ok("the 2D view draws the edge-target tack line from the core helper endpoints (outline segment start to end)",
      tackMarkSeg && tackMarkSeg.targetKind === "edge" && tackMarkSeg.targetLine && expectedSeg
        && Math.abs(tackMarkSeg.targetLine[0][0] - expectedSeg[0][0]) < 1e-6 && Math.abs(tackMarkSeg.targetLine[0][1] - expectedSeg[0][1]) < 1e-6
        && Math.abs(tackMarkSeg.targetLine[1][0] - expectedSeg[1][0]) < 1e-6 && Math.abs(tackMarkSeg.targetLine[1][1] - expectedSeg[1][1]) < 1e-6
        && tackMarkSeg.targetLineCss && tackMarkSeg.targetLineCss.length === 2,
      `drawn line ${tackMarkSeg && tackMarkSeg.targetLine ? JSON.stringify(tackMarkSeg.targetLine.map((p) => p.map((v) => Number(v.toFixed(3))))) : "?"} mm vs segment start/end ${expectedSeg ? JSON.stringify(expectedSeg.map((p) => p.map((v) => Number(v.toFixed(3))))) : "?"}`);
    await cp.selectOption("#tack-edit-target-kind", "edge_seam");
    await cp.selectOption("#tack-edit-edge-id", seamChoice);
    await cp.click("#btn-update-tack");
    await cp.waitForFunction((want) => window.__muslin.status().undoDepth === want, cUndo0 + 4, { timeout: 30000 });
    const tackSeam = await cp.evaluate((id) => window.__muslin.status().pattern.tacks.find((t) => t.id === id), newTack.id);
    const seamParts = seamChoice.split("|");
    const msgSeam = await cp.evaluate(() => window.__muslin.status().message);
    ok("converting the tack to a whole seam line stores TackTarget::Edge with seam on the target piece in one edit",
      tackSeam.target.kind === "edge" && tackSeam.target.seam === seamParts[2] && !tackSeam.target.segment && tackSeam.target.piece === seamParts[1]
        && /edge target on seam/.test(msgSeam),
      `target ${JSON.stringify(tackSeam.target)}; message: ${msgSeam}`);
    await cp.evaluate(() => window.__muslin.renderNow());
    const marksSeam = await cp.evaluate(() => window.__muslin.markerPositions());
    const tackMarkSeam = marksSeam.find((m) => m.type === "tack" && m.id === newTack.id);
    const expectedSeam = await cp.evaluate(({ pieceId, seamId }) => {
      const o = window.__muslin.pieceOutline(pieceId);
      if (!o) return null;
      const seam = o.seams.find((sm) => sm.id === seamId);
      if (!seam || !seam.segment_ids.length) return null;
      const firstIdx = o.segments.findIndex((sg) => sg.id === seam.segment_ids[0]);
      const lastIdx = o.segments.findIndex((sg) => sg.id === seam.segment_ids[seam.segment_ids.length - 1]);
      if (firstIdx < 0 || lastIdx < 0) return null;
      const start = firstIdx === 0 ? o.start : o.segments[firstIdx - 1].to;
      return [start, o.segments[lastIdx].to];
    }, { pieceId: seamParts[1], seamId: seamParts[2] });
    ok("the 2D view draws the whole-seam tack line from the core helper endpoints (first segment start to last segment end)",
      tackMarkSeam && tackMarkSeam.targetKind === "edge" && tackMarkSeam.targetLine && expectedSeam
        && Math.abs(tackMarkSeam.targetLine[0][0] - expectedSeam[0][0]) < 1e-6 && Math.abs(tackMarkSeam.targetLine[0][1] - expectedSeam[0][1]) < 1e-6
        && Math.abs(tackMarkSeam.targetLine[1][0] - expectedSeam[1][0]) < 1e-6 && Math.abs(tackMarkSeam.targetLine[1][1] - expectedSeam[1][1]) < 1e-6,
      `drawn line ${tackMarkSeam && tackMarkSeam.targetLine ? JSON.stringify(tackMarkSeam.targetLine.map((p) => p.map((v) => Number(v.toFixed(3))))) : "?"} mm vs seam start/end ${expectedSeam ? JSON.stringify(expectedSeam.map((p) => p.map((v) => Number(v.toFixed(3))))) : "?"}`);
    const edgeAttr = await cp.evaluate(() => window.__muslin.status().attachments.tacks.find((t) => t.targetKind === "edge"));
    ok("the attachments payload exposes the edge-target tack with its target line for the 2D view",
      Boolean(edgeAttr && edgeAttr.targetKind === "edge" && Array.isArray(edgeAttr.targetLine) && edgeAttr.targetLine.length === 2),
      edgeAttr ? `tack ${edgeAttr.id}: kind ${edgeAttr.targetKind}, line ${JSON.stringify(edgeAttr.targetLine.map((p) => p.map((v) => Number(v.toFixed(2)))))} mm` : "no edge-target tack in attachments");
    ok("tack line/edge target check: page has no console errors", cErrors.length === 0, cErrors.join(" | "));
    numbers.tackTargets = { id: newTack.id, lineEnd: tackLineEdited.target.end, segment: tackSeg.target.segment, seam: tackSeam.target.seam, edgeLine: tackMarkSeam ? tackMarkSeam.targetLine : null };
    await cCtx.close();
  }

  // ------------------------------------------------------------------ manual UV with decimation/remesh
  section("Manual UV edit with decimation and remesh (mesh density) and UV distortion report");
  {
    const uErrors = [];
    const { context: uCtx, page: up } = await openFreshPage(browser, base, uErrors);
    const uBase = await waitStatus(up, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    const uBaseTri = uBase.result.triangles;
    await up.click("#btn-uv-new");
    const uUv1 = await waitStatus(up, () => window.__muslin.status().uv && window.__muslin.status().uv.islands > 0, 30000);
    const uDetail = await up.evaluate(() => window.__muslin.uvDetail());
    const uTri0 = uDetail.triangles[0];
    const uC0 = uDetail.cornerUvs ? uDetail.cornerUvs[0] : uTri0;
    const pu0 = uDetail.uvs[uC0[0]], pu1 = uDetail.uvs[uC0[1]];
    const uClick = [(pu0[0] + pu1[0]) / 2, (pu0[1] + pu1[1]) / 2];
    await up.locator("#uv-canvas").scrollIntoViewIfNeeded();
    await up.waitForTimeout(150);
    const uBox = await up.locator("#uv-canvas").boundingBox();
    await up.mouse.click(uBox.x + uClick[0] * uBox.width, uBox.y + (1 - uClick[1]) * uBox.height);
    await waitStatus(up, () => window.__muslin.status().uv && window.__muslin.status().uv.manualSeams === 1, 15000);
    await up.fill("#uv-du", "0.03");
    await up.fill("#uv-dv", "0");
    await up.click("#btn-uv-move");
    const uUv3 = await waitStatus(up, () => window.__muslin.status().uv && window.__muslin.status().uv.undoDepth === 2 && window.__muslin.status().uv.transforms === 1, 15000);
    await up.click('.tm-rail-btn[data-panel="export"]');
    await up.waitForTimeout(150);
    const controls = await up.evaluate(() => Boolean(document.getElementById("export-decimate") && document.getElementById("export-remesh") && document.getElementById("export-target-edge")));
    const decTarget = Math.max(4, Math.floor(uBaseTri / 2));
    await up.fill("#export-decimate", String(decTarget));
    await up.selectOption("#export-remesh", "none");
    await up.fill("#export-target-edge", "");
    const uObj = await grabDownload(up, () => up.click("#btn-export-obj"));
    const uObjText = uObj.buf.toString("utf8");
    const uFaces = uObjText.split("\n").filter((l) => l.startsWith("f ")).length;
    const uVts = uObjText.split("\n").filter((l) => l.startsWith("vt ")).map((l) => l.trim().split(/\s+/).slice(1).map(Number));
    const uRep = await up.evaluate(() => window.__muslin.status().exportReport);
    const uRepEl = await up.evaluate(() => document.getElementById("export-report").textContent);
    ok("mesh density controls appear in the Export panel and setting a decimate target is passed to the core",
      controls && uRep && uRep.method === "qem_decimate" && uRep.source_triangles === uBaseTri && uRep.output_triangles === uFaces && uRep.files && uRep.files.some((f) => f.name === "muslin-drape.obj"),
      `controls ${controls}; report method ${uRep ? uRep.method : "?"}: triangles ${uRep ? uRep.source_triangles : "?"} → ${uRep ? uRep.output_triangles : "?"} (asked target ${decTarget}); files ${uRep && uRep.files ? uRep.files.map((f) => `${f.name} ${f.bytes} B`).join(", ") : "?"}`);
    ok("manual UV edit survives QEM decimation: OBJ carries the manual UV marker, fewer triangles, valid in-range UVs and finite UV distortion",
      uObjText.includes("# uv source: manual UV edit (Pattern::uv_edit)") && uFaces > 0 && uFaces <= decTarget + 4 && uFaces < uBaseTri
        && uVts.length > 0 && uVts.every((v) => v.every((c) => Number.isFinite(c) && c >= 0 && c <= 1))
        && uRep && uRep.manualUv === true && uRep.seam_preserved === true
        && Number.isFinite(uRep.after.uv_stretch_error_mean) && Number.isFinite(uRep.after.uv_area_error_mean) && /qem_decimate/.test(uRepEl),
      `${uObj.name} ${uObj.buf.length} bytes; faces ${uBaseTri} → ${uFaces} (target ${decTarget}); vt ${uVts.length}, range [${Math.min(...uVts.map((v) => Math.min(v[0], v[1]))).toFixed(3)}, ${Math.max(...uVts.map((v) => Math.max(v[0], v[1]))).toFixed(3)}]; UV stretch mean ${uRep ? Number(uRep.after.uv_stretch_error_mean).toFixed(4) : "?"}, UV area error mean ${uRep ? Number(uRep.after.uv_area_error_mean).toFixed(4) : "?"}; seam kept ${uRep ? uRep.seam_preserved : "?"}; report line: ${uRepEl.slice(0, 110)}`);
    // glTF with manual UV + decimation.
    const uGltfDl = await grabDownload(up, () => up.click("#btn-export-gltf"));
    const uGltf = JSON.parse(uGltfDl.buf.toString("utf8"));
    const uPrims = uGltf.meshes.flatMap((m) => m.primitives);
    const uUri = (uGltf.buffers[0].uri || "").split(",")[1] || "";
    const uBin = Buffer.from(uUri, "base64");
    let uUvMin = Infinity, uUvMax = -Infinity, uUvFinite = true, uUvTotal = 0, uPosTotal = 0, uIndTotal = 0, uPairsOk = true;
    for (const prim of uPrims) {
      const posAcc = uGltf.accessors[prim.attributes.POSITION];
      const uvAcc = uGltf.accessors[prim.attributes.TEXCOORD_0];
      uPosTotal += posAcc.count;
      uUvTotal += uvAcc.count;
      uIndTotal += uGltf.accessors[prim.indices].count;
      if (!uvAcc || posAcc.count !== uvAcc.count) { uPairsOk = false; continue; }
      const view = uGltf.bufferViews[uvAcc.bufferView];
      const stride = view.byteStride || 8;
      for (let i = 0; i < uvAcc.count; i++) {
        const off = (view.byteOffset || 0) + (uvAcc.byteOffset || 0) + i * stride;
        const u = uBin.readFloatLE(off), v = uBin.readFloatLE(off + 4);
        if (!Number.isFinite(u) || !Number.isFinite(v)) { uUvFinite = false; continue; }
        uUvMin = Math.min(uUvMin, u, v);
        uUvMax = Math.max(uUvMax, u, v);
      }
    }
    const uRepG = await up.evaluate(() => window.__muslin.status().exportReport);
    ok("manual UV edit survives QEM decimation in glTF: every primitive has one in-range UV per vertex and the report matches the decimated mesh",
      uGltf.asset.version === "2.0" && uPairsOk && uPosTotal === uUvTotal && uUvTotal > 0 && uUvFinite && uUvMin >= 0 && uUvMax <= 1
        && uIndTotal / 3 === uFaces && uRepG && uRepG.method === "qem_decimate" && uRepG.output_triangles === uFaces && uRepG.manualUv === true,
      `${uGltfDl.name} ${uGltfDl.buf.length} bytes; ${uPrims.length} primitive(s): POSITION ${uPosTotal}, TEXCOORD_0 ${uUvTotal} (range ${uUvMin.toFixed(3)}..${uUvMax.toFixed(3)}), indices/3 ${uIndTotal / 3}; report ${uRepG ? `${uRepG.method} ${uRepG.output_triangles} tri, UV stretch ${Number(uRepG.after.uv_stretch_error_mean).toFixed(4)}` : "?"}`);
    // Uniform remesh with the manual UV edit.
    const remTarget = Math.max(4, Math.floor(uBaseTri * 0.7));
    await up.fill("#export-decimate", String(remTarget));
    await up.selectOption("#export-remesh", "uniform");
    await up.fill("#export-target-edge", "20");
    const uObj2 = await grabDownload(up, () => up.click("#btn-export-obj"));
    const uObj2Text = uObj2.buf.toString("utf8");
    const uFaces2 = uObj2Text.split("\n").filter((l) => l.startsWith("f ")).length;
    const uVts2 = uObj2Text.split("\n").filter((l) => l.startsWith("vt ")).map((l) => l.trim().split(/\s+/).slice(1).map(Number));
    const uRep2 = await up.evaluate(() => window.__muslin.status().exportReport);
    ok("manual UV edit survives uniform remesh: OBJ keeps the manual UV marker, in-range UVs and a uniform_remesh distortion report",
      uObj2Text.includes("# uv source: manual UV edit (Pattern::uv_edit)") && uFaces2 > 0 && uVts2.length > 0 && uVts2.every((v) => v.every((c) => Number.isFinite(c) && c >= 0 && c <= 1))
        && uRep2 && uRep2.method === "uniform_remesh" && uRep2.output_triangles === uFaces2 && uRep2.manualUv === true && uRep2.seam_preserved === true
        && Number.isFinite(uRep2.after.uv_stretch_error_mean) && Number.isFinite(uRep2.after.uv_area_error_mean),
      `${uObj2.name} ${uObj2.buf.length} bytes; faces ${uBaseTri} → ${uFaces2} at 20 mm target edge (remesh target ${remTarget}); vt ${uVts2.length}; method ${uRep2 ? uRep2.method : "?"}, UV stretch mean ${uRep2 ? Number(uRep2.after.uv_stretch_error_mean).toFixed(4) : "?"}, UV area error mean ${uRep2 ? Number(uRep2.after.uv_area_error_mean).toFixed(4) : "?"}`);
    ok("manual UV + decimation/remesh check: page has no console errors", uErrors.length === 0, uErrors.join(" | "));
    numbers.uvDensity = {
      baseTriangles: uBaseTri,
      decimateTarget: decTarget,
      decimatedTriangles: uFaces,
      uvStretchMean: uRep ? uRep.after.uv_stretch_error_mean : null,
      uvAreaErrorMean: uRep ? uRep.after.uv_area_error_mean : null,
      remeshTargetMm: 20,
      remeshedTriangles: uFaces2,
      remeshMethod: uRep2 ? uRep2.method : null,
    };
    await uCtx.close();
  }

  // ------------------------------------------------------------------ FBX, textured OBJ/MTL/PNG, textured glTF/GLB
  section("Browser exports: ASCII FBX, textured OBJ + MTL + PNG, textured glTF and GLB with baked fabric paint");
  {
    const fErrors = [];
    const { context: fCtx, page: fp } = await openFreshPage(browser, base, fErrors);
    const fBase = await waitStatus(fp, () => { const s = window.__muslin.status(); return s.hasResult && s.result && s.result.steps > 0; });
    await fp.click('.tm-rail-btn[data-panel="export"]');
    await fp.waitForTimeout(150);
    const fControls = await fp.evaluate(() => Boolean(document.getElementById("export-texture-pattern") && document.getElementById("export-texture-size") && document.getElementById("btn-export-fbx") && document.getElementById("btn-export-obj-textured") && document.getElementById("btn-export-gltf-textured") && document.getElementById("btn-export-glb-textured")));
    await fp.selectOption("#export-texture-pattern", "stripes");
    await fp.selectOption("#export-texture-size", "256");
    // FBX
    const fFbx = await grabDownload(fp, () => fp.click("#btn-export-fbx"));
    const fFbxText = fFbx.buf.toString("utf8");
    const fFbxReport = await fp.evaluate(() => window.__muslin.status().exportReport);
    const fFbxBack = await fp.evaluate((text) => window.__muslin.meshImport("fbx", text), fFbxText);
    ok("Download FBX writes an ASCII FBX 7.4 cloth mesh that the core FBX importer parses back with the same triangle count",
      fControls && fFbx.name === "muslin-drape.fbx" && fFbxText.startsWith("; FBX 7.4.0") && /PolygonVertexIndex/.test(fFbxText)
        && fFbxBack && fFbxBack.ok === true && fFbxBack.triangles === fBase.result.triangles && fFbxBack.vertices > 0 && fFbxBack.uvs === true && fFbxReport && fFbxReport.label === "ASCII FBX" && fFbxReport.format === "fbx",
      `${fFbx.name} ${fFbx.buf.length} bytes; header \"${fFbxText.slice(0, 20)}\"; core FBX import: ${fFbxBack ? `${fFbxBack.vertices} vertices, ${fFbxBack.triangles} triangles, uvs ${fFbxBack.uvs}, groups ${(fFbxBack.groups || []).length}` : "?"} (simulation ${fBase.result.triangles} triangles); report label ${fFbxReport ? fFbxReport.label : "?"}`);
    // Textured OBJ (three downloads).
    const fObjFiles = await grabDownloads(fp, 3, () => fp.click("#btn-export-obj-textured"));
    const fObjF = fObjFiles.find((x) => x.name.endsWith(".obj"));
    const fMtlF = fObjFiles.find((x) => x.name === "muslin.mtl");
    const fPngF = fObjFiles.find((x) => x.name === "muslin_fabric_texture.png");
    const fObjText = fObjF ? fObjF.buf.toString("utf8") : "";
    const fMtlText = fMtlF ? fMtlF.buf.toString("utf8") : "";
    const fPng = fPngF ? pngSize(fPngF.buf) : null;
    const fObjBack = fObjText ? await fp.evaluate((text) => window.__muslin.meshImport("obj", text), fObjText) : null;
    const fObjFaces = fObjText.split("\n").filter((l) => l.startsWith("f ")).length;
    ok("Download textured OBJ writes the OBJ, MTL and a 256x256 baked PNG; the OBJ imports back through the core and references the MTL material",
      fObjFiles.length === 3 && fObjF && fObjF.name === "muslin-drape-textured.obj" && fMtlF && fPngF && fPng && fPng.width === 256 && fPng.height === 256
        && fObjText.includes("mtllib muslin.mtl") && fObjText.includes("usemtl muslin_fabric_paint") && fObjText.includes("# texture: stripes") && /^vt /m.test(fObjText)
        && /map_Kd muslin_fabric_texture\.png/.test(fMtlText) && fObjBack && fObjBack.ok === true && fObjBack.triangles === fObjFaces && fObjBack.uvs === true,
      `files [${fObjFiles.map((x) => `${x.name} ${x.buf.length} B`).join(", ")}]; PNG ${fPng ? `${fPng.width}x${fPng.height}` : "?"}; OBJ faces ${fObjFaces}, core OBJ import triangles ${fObjBack ? fObjBack.triangles : "?"}; MTL map_Kd ${/map_Kd muslin_fabric_texture\.png/.test(fMtlText)}`);
    const fObjRep = await fp.evaluate(() => window.__muslin.status().exportReport);
    ok("the textured OBJ export reports its label, format and baked texture info",
      fObjRep && fObjRep.label === "Textured OBJ" && fObjRep.format === "obj-textured" && fObjRep.files.length === 3,
      fObjRep ? `${fObjRep.label} (${fObjRep.format}): ${fObjRep.files.map((x) => x.name).join(", ")}` : "no report");
    // Textured glTF.
    const fGltfDl = await grabDownload(fp, () => fp.click("#btn-export-gltf-textured"));
    let fGltf = null;
    try { fGltf = JSON.parse(fGltfDl.buf.toString("utf8")); } catch (e) {}
    let fGltfPng = false;
    if (fGltf && fGltf.buffers && fGltf.buffers[0] && typeof fGltf.buffers[0].uri === "string") {
      const b64 = fGltf.buffers[0].uri.split(",")[1] || "";
      const bin = Buffer.from(b64, "base64");
      const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
      const at = bin.indexOf(sig);
      fGltfPng = at >= 0 && pngSize(bin.subarray(at)) !== null;
    }
    const fMatTex = fGltf && fGltf.materials ? fGltf.materials.some((m) => m.pbrMetallicRoughness && m.pbrMetallicRoughness.baseColorTexture) : false;
    ok("Download textured glTF embeds the baked fabric-paint PNG as baseColorTexture",
      fGltfDl.name === "muslin-drape-textured.gltf" && fGltf && fGltf.asset && fGltf.asset.version === "2.0" && Array.isArray(fGltf.textures) && fGltf.textures.length >= 1
        && Array.isArray(fGltf.images) && fGltf.images.length >= 1 && fGltf.images.some((im) => im.mimeType === "image/png") && fMatTex && fGltfPng,
      `${fGltfDl.name} ${fGltfDl.buf.length} bytes; images ${fGltf && fGltf.images ? fGltf.images.length : "?"}, textures ${fGltf && fGltf.textures ? fGltf.textures.length : "?"}, baseColorTexture ${fMatTex}, embedded buffer is PNG ${fGltfPng}`);
    // Textured GLB.
    const fGlbDl = await grabDownload(fp, () => fp.click("#btn-export-glb-textured"));
    const fGlbMagic = fGlbDl.buf.subarray(0, 4).toString("latin1") === "glTF" && fGlbDl.buf.readUInt32LE(4) === 2;
    const fGlbJsonLen = fGlbDl.buf.readUInt32LE(12);
    let fGlb = null;
    try { fGlb = JSON.parse(fGlbDl.buf.subarray(20, 20 + fGlbJsonLen).toString("utf8")); } catch (e) {}
    const fGlbTex = fGlb && Array.isArray(fGlb.images) && fGlb.images.length >= 1 && fGlb.images.some((im) => im.mimeType === "image/png" && im.bufferView != null)
      && fGlb.materials && fGlb.materials.some((m) => m.pbrMetallicRoughness && m.pbrMetallicRoughness.baseColorTexture);
    const fGlbRep = await fp.evaluate(() => window.__muslin.status().exportReport);
    ok("Download textured GLB embeds the baked texture in the binary glTF container and reports Textured GLB",
      fGlbDl.name === "muslin-drape-textured.glb" && fGlbMagic && fGlbTex && fGlbRep && fGlbRep.label === "Textured GLB" && fGlbRep.format === "glb-textured",
      `${fGlbDl.name} ${fGlbDl.buf.length} bytes; glTF ${fGlbMagic}; images ${fGlb && fGlb.images ? fGlb.images.length : "?"}, texture material ${fGlbTex}; report ${fGlbRep ? fGlbRep.label : "?"} (${fGlbRep ? fGlbRep.format : "?"})`);
    ok("FBX and textured export check: page has no console errors", fErrors.length === 0, fErrors.join(" | "));
    numbers.browserExports = {
      fbxBytes: fFbx.buf.length,
      fbxTriangles: fFbxBack ? fFbxBack.triangles : null,
      texturedObj: fObjF ? fObjF.buf.length : null,
      mtl: fMtlF ? fMtlF.buf.length : null,
      png: fPngF ? fPngF.buf.length : null,
      pngSize: fPng ? [fPng.width, fPng.height] : null,
      texturedGltfBytes: fGltfDl.buf.length,
      texturedGlbBytes: fGlbDl.buf.length,
    };
    await fCtx.close();
  }

  // ------------------------------------------------------------------ Roadmap round: validation UI, seam preview, collision overlay, fabric swatches, avatar import
  section("Roadmap round: core-driven fabrics, texture preview, avatar import, seam preview and collision overlay");
  {
    const rErrors = [];
    const { context: rCtx, page: rp } = await openFreshPage(browser, base, rErrors);
    const r0 = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.hasResult && s.fabrics > 0 && s.fabricPreviewLoaded; });
    const swatchRects = await rp.evaluate(() => Array.from(document.querySelectorAll(".tm-swatch")).map((el) => { const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; }));
    const swatchOverlap = swatchRects.some((a, i) => swatchRects.some((b, j) => j > i && a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5));
    ok("fabric swatches and texture preview come from the core: 20 presets, swatch grid rendered without overlap, preview PNG loaded",
      r0.fabrics === 20 && swatchRects.length === 20 && !swatchOverlap && r0.fabricPreviewLoaded === true,
      `fabrics ${r0.fabrics}, swatches ${swatchRects.length}, overlap ${swatchOverlap}, preview loaded ${r0.fabricPreviewLoaded}`);
    ok("avatar size and pose controls come from the core enums: 3 sizes and 4 poses",
      r0.bodySizes === 3 && r0.bodyPoses === 4 && (await rp.locator("#sim-body-size option").count()) === 3 && (await rp.locator("#sim-body-pose option").count()) === 4,
      `sizes ${r0.bodySizes}, poses ${r0.bodyPoses}`);
    ok("validation status bar shows the core validation error count", (await rp.locator("#status-validation").textContent()).trim() === `${r0.validationCount} validation error(s)` && Array.isArray(r0.validation),
      `count ${r0.validationCount}, status "${(await rp.locator("#status-validation").textContent()).trim()}"`);
    const sw = await rp.locator(".tm-swatch[data-fabric=\"denim\"]");
    await sw.click();
    await rp.selectOption("#fabric-preview-pattern", "denim_twill");
    const rSw = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.fabric === "denim" && s.fabricPattern === "denim_twill" && s.fabricPreviewLoaded; });
    ok("clicking a fabric swatch changes the fabric and the core-baked texture preview pattern",
      rSw.fabric === "denim" && rSw.fabricPattern === "denim_twill" && rSw.fabricPreviewLoaded === true,
      `fabric ${rSw.fabric}, pattern ${rSw.fabricPattern}, preview ${rSw.fabricPreviewLoaded}`);
    // 3D cloth texture mapping: the same core-baked PNG is sampled on the cloth through
    // pattern-position UVs, and two paint patterns give visibly different triangles.
    await rp.click('.tm-view-tab[data-view="3d"]');
    const rTex = await waitStatus(rp, () => { const s = window.__muslin.status(); const t = s.clothTexture3d; return s.view === "3d" && t && t.mapped && t.fabric === "denim" && t.pattern === "denim_twill"; });
    const pxTexA = await rp.evaluate(() => window.__muslin.renderNow());
    await rp.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-cloth-texture.png") });
    await rp.selectOption("#fabric-preview-pattern", "plain");
    const rTexPlain = await waitStatus(rp, () => { const s = window.__muslin.status(); const t = s.clothTexture3d; return t && t.mapped && t.fabric === "denim" && t.pattern === "plain"; });
    const pxTexB = await rp.evaluate(() => window.__muslin.renderNow());
    const uvR = rTex.clothTexture3d.uvRange || [0, 0, 0, 0];
    ok("browser 3D cloth maps the core-baked fabric texture onto the cloth through pattern-position UVs",
      rTex.clothTexture3d.mapped === true && rTex.clothTexture3d.uvMapped === true && rTex.clothTexture3d.source === "muslin_core::solid_fabric_texture" && rTex.clothTexture3d.fabric === "denim" && rTex.clothTexture3d.pattern === "denim_twill" && rTex.clothTexture3d.size === 256 && uvR[1] - uvR[0] > 0.5 && uvR[3] - uvR[2] > 0.5 && rTexPlain.clothTexture3d.mapped === true && rTexPlain.clothTexture3d.pattern === "plain" && pxTexA && pxTexB && pxTexA.mode === "3d" && pxTexA.hash !== pxTexB.hash,
      `texture ${rTex.clothTexture3d.source} ${rTex.clothTexture3d.size}px ${rTex.clothTexture3d.fabric}/${rTex.clothTexture3d.pattern}, uvMapped ${rTex.clothTexture3d.uvMapped}, uv range u ${uvR[0]}..${uvR[1]} v ${uvR[2]}..${uvR[3]} (160 mm repeat); pixels ${pxTexA ? pxTexA.width : 0}x${pxTexA ? pxTexA.height : 0} denim_twill hash ${pxTexA ? pxTexA.hash : "?"} mean ${pxTexA ? pxTexA.mean.toFixed(2) : "?"} vs plain hash ${pxTexB ? pxTexB.hash : "?"} mean ${pxTexB ? pxTexB.mean.toFixed(2) : "?"}`);
    const sewText = (await rp.locator("#sew-preview").textContent()) || "";
    ok("seam mapping preview shows both seam lengths and the difference before a relation is added, with an absorber picker",
      /Seam A [0-9.]+ mm · Seam B [0-9.]+ mm · difference/.test(sewText) && (await rp.locator("#sew-ease option").count()) === 5 && (await rp.locator("#sew-ease").count()) === 1,
      sewText.replace(/\s+/g, " ").slice(0, 150));
    await rp.locator(".tm-rail-btn[data-panel=\"views\"]").click();
    await rp.waitForTimeout(150);
    const offBefore = await rp.evaluate(() => window.__muslin.status().showCollision);
    await rp.locator("#view-collision").check();
    const rCol = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.showCollision && s.collision; });
    const readout = ((await rp.locator("#collision-readout").textContent()) || "").trim();
    const canvasVisible = await rp.evaluate(() => { const c = document.getElementById("collision-overlay"); return c && !c.hidden && c.width > 0 && c.height > 0; });
    ok("collision overlay is off by default, toggles on, draws contacts and reports contact pairs, depth, cost and frame",
      offBefore === false && rCol.showCollision === true && rCol.collision && Number.isFinite(rCol.collision.contactPairs) && Number.isFinite(rCol.collision.maxDepthMm) && rCol.collision.elapsedMs >= 0 && /contact pair\(s\)/.test(readout) && canvasVisible,
      `off before ${offBefore}; pairs ${rCol.collision ? rCol.collision.contactPairs : "?"}, deepest ${rCol.collision ? rCol.collision.maxDepthMm.toFixed(2) : "?"} mm, ${rCol.collision ? rCol.collision.elapsedMs.toFixed(2) : "?"} ms, frame ${rCol.collision ? rCol.collision.frame + 1 : "?"}/${rCol.collision ? rCol.collision.frameCount : "?"}; readout "${readout}"; canvas ${canvasVisible}`);
    await rp.locator(".tm-rail-btn[data-panel=\"pattern\"]").click();
    await rp.waitForTimeout(150);
    await rp.selectOption("#sim-body-size", "l");
    await rp.selectOption("#sim-body-pose", "t_pose");
    await rp.setInputFiles("#avatar-file", path.join(here, "..", "..", "examples", "avatar-body.obj"));
    const rAv = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.importedAvatar && s.bodySize === "l" && s.bodyPose === "t_pose"; });
    ok("avatar import parses OBJ through the core importer and stores the summary; size and pose selections update",
      rAv.importedAvatar && rAv.importedAvatar.vertices > 0 && rAv.importedAvatar.triangles > 0 && rAv.importedAvatar.sourceFormat === "obj" && rAv.bodySize === "l" && rAv.bodyPose === "t_pose",
      `imported ${rAv.importedAvatar ? `${rAv.importedAvatar.name}: ${rAv.importedAvatar.vertices} vertices, ${rAv.importedAvatar.triangles} triangles (${rAv.importedAvatar.sourceFormat})` : "none"}; size ${rAv.bodySize}, pose ${rAv.bodyPose}`);
    ok("avatar mesh is present before import from the core mannequin mesh (vertices and triangles match the mannequin)",
      r0.avatarMesh && r0.avatarMesh.source === "mannequin" && r0.avatarMesh.vertices > 0 && r0.avatarMesh.triangles > 0,
      r0.avatarMesh ? `${r0.avatarMesh.source}: ${r0.avatarMesh.vertices} vertices, ${r0.avatarMesh.triangles} triangles` : "none");
    await rp.click("#btn-run-panel");
    const rAvRun = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.avatarMesh && s.avatarMesh.source === "imported" && s.avatarMesh.draws > 0; });
    await rp.locator(".tm-rail-btn[data-panel=\"views\"]").click();
    await rp.waitForTimeout(150);
    await rp.evaluate(() => window.__muslin.renderNow());
    const avPix = await rp.evaluate(() => window.__muslin.avatarPixels());
    ok("browser 3D view draws the imported avatar mesh with the same vertices, triangles and placement; body pixels are drawn",
      rAvRun.avatarMesh && rAvRun.avatarMesh.source === "imported" && rAvRun.avatarMesh.vertices === rAv.importedAvatar.vertices && rAvRun.avatarMesh.triangles === rAv.importedAvatar.triangles && avPix && avPix.drawn > 500 && avPix.avatar && avPix.avatar.vertices === rAv.importedAvatar.vertices,
      `mesh ${rAvRun.avatarMesh ? `${rAvRun.avatarMesh.source} ${rAvRun.avatarMesh.vertices} v / ${rAvRun.avatarMesh.triangles} tri (imported ${rAv.importedAvatar.vertices} v / ${rAv.importedAvatar.triangles} tri)` : "none"}; body pixels ${avPix ? avPix.drawn : "?"} of ${avPix ? avPix.width * avPix.height : "?"} at ${avPix ? `${avPix.width}x${avPix.height}` : "?"}`);
    await rp.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-avatar-mesh.png") });
    // Timeline playback: scrub, step, play/pause, loop and speed use the desktop state names.
    const tlLast = await rp.evaluate(() => window.__muslin.status());
    const tlPixLast = await rp.evaluate(() => window.__muslin.renderNow());
    await rp.locator("#tl-prev").click();
    const tlPrev = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.current_frame === 1 || s.current_frame < s.frames - 1; });
    await rp.locator("#tl-next").click();
    await rp.locator("#tl-track").evaluate((el) => { el.value = "0"; el.dispatchEvent(new Event("input", { bubbles: true })); });
    const tlFirst = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.current_frame === 0; });
    const tlPixFirst = await rp.evaluate(() => window.__muslin.renderNow());
    const tlLabel = ((await rp.locator("#tl-label").textContent()) || "").trim();
    const tlPixelDiff = tlPixLast && tlPixFirst ? Math.abs(tlPixLast.mean - tlPixFirst.mean) > 0.05 || tlPixLast.bright !== tlPixFirst.bright || tlPixLast.warm !== tlPixFirst.warm : false;
    ok("browser timeline records frames from the core, scrubs and steps to another frame, and the cloth state changes",
      tlLast.frames >= 2 && tlLast.frameSteps[0] === 0 && tlLast.current_frame === tlLast.frames - 1 && tlPrev.current_frame === tlLast.frames - 2 && tlFirst.current_frame === 0 && tlFirst.frameTimeS === 0 && tlLast.frameTimeS > 0 && tlPixelDiff && /^Frame 1 \/ \d+ \| 0\.00 s$/.test(tlLabel),
      `${tlLast.frames} frames at steps ${tlLast.frameSteps.join(",")}; final frame ${tlLast.current_frame + 1}/${tlLast.frames} at ${tlLast.frameTimeS.toFixed(2)} s; previous -> ${tlPrev.current_frame + 1}/${tlPrev.frames}; scrub -> ${tlFirst.current_frame + 1}/${tlFirst.frames} at ${tlFirst.frameTimeS.toFixed(2)} s; pixels final mean ${tlPixLast ? tlPixLast.mean.toFixed(2) : "?"} bright ${tlPixLast ? tlPixLast.bright : "?"} vs frame 1 mean ${tlPixFirst ? tlPixFirst.mean.toFixed(2) : "?"} bright ${tlPixFirst ? tlPixFirst.bright : "?"}; label "${tlLabel}"`);
    await rp.locator("#tl-speed").click();
    const speed2 = await rp.evaluate(() => window.__muslin.status().playback_speed);
    await rp.locator("#tl-speed").click();
    const speed05 = await rp.evaluate(() => window.__muslin.status().playback_speed);
    await rp.locator("#tl-speed").click();
    const speed1 = await rp.evaluate(() => window.__muslin.status().playback_speed);
    await rp.locator("#tl-loop").click();
    const loopOff = await rp.evaluate(() => ({ loop: window.__muslin.status().loop_playback, pressed: document.getElementById("tl-loop").getAttribute("aria-pressed") }));
    await rp.locator("#tl-loop").click();
    await rp.locator("#tl-play").click();
    const tlPlaying = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.playing; });
    const playLabel = await rp.locator("#tl-play").getAttribute("aria-label");
    await rp.waitForTimeout(500);
    const tlAfterPlay = await rp.evaluate(() => window.__muslin.status());
    await rp.locator("#tl-play").click();
    const tlPaused = await waitStatus(rp, () => { const s = window.__muslin.status(); return !s.playing; });
    const pauseLabel = await rp.locator("#tl-play").getAttribute("aria-label");
    ok("browser timeline Play/Pause, Loop playback and 0.5x/1x/2x speed work with the desktop control names and state",
      speed2 === 2 && speed05 === 0.5 && speed1 === 1 && loopOff.loop === false && loopOff.pressed === "false" && tlPlaying.playing === true && playLabel === "Pause timeline" && tlAfterPlay.current_frame !== tlPlaying.current_frame && pauseLabel === "Play timeline" && tlPaused.playing === false && tlPaused.loop_playback === true,
      `speed 1 -> ${speed2} -> ${speed05} -> ${speed1}; loop off ${loopOff.loop} pressed ${loopOff.pressed}; play label "${playLabel}", frame ${tlPlaying.current_frame + 1} -> ${tlAfterPlay.current_frame + 1} after 500 ms; pause label "${pauseLabel}"`);
    await rp.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-timeline.png") });
    // Avatar mapping preview: core avatar_wrap_map through wasm, same numbers as the
    // desktop initial drape placement (frame 0) and the same error on an impossible map.
    if (await rp.locator("#view-collision").isChecked()) await rp.locator("#view-collision").uncheck();
    await rp.locator("#btn-map-avatar").click();
    const rMap = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.mapping && s.mapping.active && s.mapping.particles > 0; });
    const mapPix = await rp.evaluate(() => window.__muslin.renderNow());
    const mapText = ((await rp.locator("#map-status").textContent()) || "").trim();
    const firstDelta = rMap.frameFirstPosition && rMap.mapping.firstPosition
      ? Math.max(...rMap.mapping.firstPosition.map((v, i) => Math.abs(v - rMap.frameFirstPosition[i]))) : null;
    ok("browser avatar mapping returns the core wrap placement on the body with the same numbers as the drape frame 0",
      rMap.mapping.active === true && rMap.mapping.particles > 100 && rMap.mapping.triangles > 100 && rMap.mapping.layerSpacingM > 0 && firstDelta !== null && firstDelta < 1e-6 && mapPix && mapPix.bright > 100 && /Showing mapped preview: \d+ particles, \d+ triangles on the l t_pose avatar/.test(mapText),
      `${rMap.mapping.particles} particles, ${rMap.mapping.triangles} triangles, layer spacing ${(rMap.mapping.layerSpacingM * 1000).toFixed(1)} mm on ${rMap.mapping.bodySize} ${rMap.mapping.bodyPose}; first mapped position [${rMap.mapping.firstPosition.map((v) => v.toFixed(4)).join(", ")}] vs drape frame 0 [${rMap.frameFirstPosition.map((v) => v.toFixed(4)).join(", ")}], max delta ${firstDelta.toExponential(2)}; render bright ${mapPix ? mapPix.bright : "?"}; "${mapText}"`);
    await rp.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-avatar-mapping.png") });
    await rp.locator(".tm-rail-btn[data-panel=\"pattern\"]").click();
    await rp.waitForTimeout(150);
    await rp.selectOption("#sim-template", "tshirt");
    await waitStatus(rp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    await rp.selectOption("#edit-piece", "front");
    await rp.locator("#btn-remove-piece").click();
    const rm1 = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.pattern && !s.pattern.pieceIds.includes("front") && s.pattern.pieceIds.length === 3; });
    await rp.selectOption("#edit-piece", "back");
    await rp.locator("#btn-remove-piece").click();
    const rm2 = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.pattern && !s.pattern.pieceIds.includes("back") && s.pattern.pieceIds.length === 2; });
    await rp.locator(".tm-rail-btn[data-panel=\"views\"]").click();
    await rp.waitForTimeout(150);
    await rp.locator("#btn-map-avatar").click();
    const rMapErr = await waitStatus(rp, () => { const s = window.__muslin.status(); return s.mapping && s.mapping.error; });
    const errText = ((await rp.locator("#map-status").textContent()) || "").trim();
    ok("browser avatar mapping refuses an impossible mapping with the exact core error wording",
      rm1.pattern.pieceIds.length === 3 && rm2.pattern.pieceIds.length === 2 && rMapErr.mapping.active === false && rMapErr.mapping.error === "simulation error: avatar layout needs at least one body piece" && errText === "Mapping refused: simulation error: avatar layout needs at least one body piece",
      `pieces left ${rm2.pattern.pieceIds.join(", ")}; error "${rMapErr.mapping.error}"; status "${errText}"`);
    ok("roadmap UI check: page has no console errors", rErrors.length === 0, rErrors.join(" | "));
    numbers.roadmapUi = {
      fabrics: r0.fabrics,
      swatches: await rp.locator(".tm-swatch").count(),
      bodySizes: r0.bodySizes,
      bodyPoses: r0.bodyPoses,
      validationCount: r0.validationCount,
      collision: rCol.collision,
      importedAvatar: rAv.importedAvatar,
      avatarMesh: rAvRun.avatarMesh,
      avatarPixels: avPix ? { drawn: avPix.drawn, width: avPix.width, height: avPix.height } : null,
      timeline: { frames: tlLast.frames, frameSteps: tlLast.frameSteps, currentFrame: tlLast.current_frame, frameTimeS: tlLast.frameTimeS },
      mapping: { particles: rMap.mapping.particles, triangles: rMap.mapping.triangles, layerSpacingM: rMap.mapping.layerSpacingM, firstPosition: rMap.mapping.firstPosition, frameFirstPosition: rMap.frameFirstPosition, error: rMapErr.mapping.error },
    };
    // Pattern import: SVG and DXF outlines with notch, seam-allowance and grainline
    // metadata through muslin_core::import_pattern_str.
    await rp.locator(".tm-rail-btn[data-panel=\"pattern\"]").click();
    await rp.waitForTimeout(150);
    const importResults = [];
    for (const [fileName, format, ignored] of [
      ["metadata_sample.svg", "svg", ["SVG attribute data-ignored", "SVG element text", "SVG element title", "SVG presentation attribute fill"]],
      ["metadata_sample.dxf", "dxf", ["DXF group code 62", "DXF header $ACADVER"]],
    ]) {
      const fixture = path.resolve(here, "..", "..", "examples", "patterns", fileName);
      await rp.setInputFiles("#file-pattern", fixture);
      const stImp = await waitStatus(rp, (fmt) => {
        const s = window.__muslin.status();
        return s.patternOrigin === "file" && s.patternImport && s.patternImport.format === fmt && s.pattern && s.pattern.pieceIds.includes("front") && s.pattern.pieceIds.includes("back");
      }, 120000, format);
      const note = ((await rp.locator("#pattern-import-note").textContent()) || "").replace(/\s+/g, " ").trim();
      const rep = stImp.patternImport;
      const notch = stImp.pattern.notches[0] || null;
      const allowances = stImp.pattern.seamAllowances || [];
      const okImport = rep.piece_count === 2 && rep.grainline_count === 1 && rep.notch_count === 1 && rep.seam_allowance_count === 3 && rep.ignored_metadata.length === ignored.length && rep.ignored_metadata.every((v, i) => v === ignored[i]) && notch && notch.id === "notch-1" && notch.piece === "front" && notch.segment === "p0" && notch.kind === "v" && Math.abs(notch.t - 0.4) < 1e-9 && Math.abs(notch.depth_mm - 9.5) < 1e-9 && notch.label === "center" && allowances.some((r) => r.piece === "front" && r.segment === null && Math.abs(r.allow_mm - 12) < 1e-9) && allowances.some((r) => r.piece === "front" && r.segment === "p1" && Math.abs(r.allow_mm - 8) < 1e-9) && allowances.some((r) => r.piece === "back" && r.segment === null && Math.abs(r.allow_mm - 10) < 1e-9) && note.includes("1 notches") && note.includes("3 seam allowance rules") && ignored.every((label) => note.includes(label));
      ok(`browser imports ${format.toUpperCase()} pattern metadata: outlines, grain line, notch and piece/per-edge seam allowances, with the exact ignored-metadata report`,
        okImport,
        `${fileName}: pieces ${rep.piece_count}, grain ${rep.grainline_count}, notches ${rep.notch_count} (${notch ? `${notch.kind} t=${notch.t} depth=${notch.depth_mm} label=${notch.label}` : "none"}), allowances ${rep.seam_allowance_count} [${allowances.map((r) => `${r.piece}:${r.segment ?? "*"}=${r.allow_mm}`).join(", ")}], ignored [${rep.ignored_metadata.join(", ")}], note "${note.slice(0, 180)}"`);
      importResults.push({ fileName, report: rep });
    }
    // CAD fixture: bulge arc, SPLINE tolerance, nested scaled/rotated INSERT, TEXT annotation,
    // HATCH refusal and missing-block refusal, all named in the core report and the note.
    const cadFixture = path.resolve(here, "..", "..", "examples", "patterns", "cad_sample.dxf");
    await rp.setInputFiles("#file-pattern", cadFixture);
    const cadSt = await waitStatus(rp, () => {
      const s = window.__muslin.status();
      return s.patternOrigin === "file" && s.patternImport && s.patternImport.format === "dxf" && s.patternImport.piece_count === 2 && s.patternImport.annotation_count === 1 && Array.isArray(s.patternImport.annotations) && s.patternImport.annotations.length === 1 && s.patternImport.annotations[0].text === "CAD grade note";
    }, 120000);
    const cadNote = ((await rp.locator("#pattern-import-note").textContent()) || "").replace(/\s+/g, " ").trim();
    const cadRep = cadSt.patternImport;
    ok("browser imports the CAD DXF fixture: bulge and SPLINE approximations with tolerance, nested INSERT blocks, TEXT annotations and named HATCH/missing-block refusals",
      cadRep.piece_count === 2 && cadRep.annotation_count === 1 && (cadRep.annotations || []).length === 1 && cadRep.annotations[0].text === "CAD grade note" && (cadRep.approximations || []).length === 2 && cadRep.approximations.every((a) => /0\.10 mm|0\.25 mm/.test(a)) && (cadRep.refusals || []).length === 2 && cadRep.refusals.some((r) => /HATCH/.test(r) && /ANSI31/.test(r)) && cadRep.refusals.some((r) => /NOPE/.test(r)) && /1 annotations/.test(cadNote) && /Approximations: .*0\.10 mm.*0\.25 mm/.test(cadNote) && /Refusals: .*HATCH.*NOPE/.test(cadNote),
      `pieces ${cadRep.piece_count}, annotations ${cadRep.annotation_count} (${(cadRep.annotations || []).map((a) => a.text).join(", ")}), approximations ${(cadRep.approximations || []).length}, refusals ${(cadRep.refusals || []).length}; note "${cadNote.slice(0, 200)}"`);
    numbers.patternImportCad = cadRep;
    numbers.patternImport = importResults;
    await rCtx.close();
    // Browser animation clips, rigs and body motion: shared core implementation.
    const aCtx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const ap = await aCtx.newPage();
    const aErrors = [];
    ap.on("console", (m) => { if (m.type() === "error") aErrors.push(m.text()); });
    ap.on("pageerror", (e) => aErrors.push("pageerror: " + e.message));
    await ap.goto(base);
    await ap.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
    await ap.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await ap.waitForTimeout(150);
    await ap.selectOption("#sim-template", "tshirt");
    await waitStatus(ap, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await ap.locator("#sim-avatar").isChecked())) await ap.locator("#sim-avatar").check();
    await ap.selectOption("#sim-body-motion", "walk");
    await ap.waitForTimeout(150);
    if (!(await ap.locator("#sim-rig").isChecked())) await ap.locator("#sim-rig").check();
    await ap.click("#btn-run-panel");
    const wSt = await waitStatus(ap, () => { const s = window.__muslin.status(); return s.result && s.bodyMotion === "walk" && s.rig; });
    const walkA = await ap.evaluate(() => { window.__muslin.applyFrame(0); return window.__muslin.status(); });
    const walkB = await ap.evaluate(() => { window.__muslin.applyFrame(3); return window.__muslin.status(); });
    const walkBodyDelta = Math.abs((walkB.bodyFrame.checksum || 0) - (walkA.bodyFrame.checksum || 0));
    const walkClothDelta = Math.hypot((walkB.clothCentroidXZ || [0, 0])[0] - (walkA.clothCentroidXZ || [0, 0])[0], (walkB.clothCentroidXZ || [0, 0])[1] - (walkA.clothCentroidXZ || [0, 0])[1]);
    const wTimes = wSt.frameTimesS || [];
    const wRateOk = wTimes.length === 7 && Math.abs(wSt.frameIntervalS - 1 / 12) < 1e-9 && Math.abs(wSt.playbackIntervalS - 1 / 12) < 1e-9 && wTimes.every((t, i) => Math.abs(t - i / 12) < 1e-9) && wSt.result && wSt.result.simulatedTimeS === 0.5;
    const wClips = (wSt.rig && wSt.rig.clips) || [];
    const wRigOk = wSt.rig && wSt.rig.jointCount === 13 && wClips.length === 2 && wClips.some((c) => c.name === "walk" && c.timesS.length === 7 && c.trackCount === 7) && wClips.some((c) => c.name === "turn" && c.timesS.length === 7 && c.trackCount === 1) && wClips.every((c) => c.timesS.every((t, i) => Math.abs(t - i / 12) < 1e-9));
    ok("browser body motion Walk moves the jointed mannequin, the cloth follows it through core collision, and the rig bakes walk/turn clips on the frame times",
      wRigOk && wRateOk && wSt.bodyMotionPeakDisplacementM > 0.001 && walkBodyDelta > 1e-3 && walkClothDelta > 1e-4 && walkA.bodyFrame.bodyMotion === "walk" && walkB.bodyFrame.bodyMotion === "walk" && walkA.bodyFrame.vertices === 8088 && walkB.bodyFrame.vertices === 8088,
      `${wSt.result.particles} particles, ${wSt.result.triangles} triangles, ${wSt.result.steps} steps in ${wSt.message.match(/in (\d+) ms/)?.[1] || "?"} ms; peak cloth centroid displacement ${(wSt.bodyMotionPeakDisplacementM * 1000).toFixed(2)} mm; body vertex checksum delta frame 0 -> 3 ${walkBodyDelta.toFixed(1)}; cloth centroid delta ${(walkClothDelta * 1000).toFixed(2)} mm; rig ${wSt.rig ? wSt.rig.jointCount : 0} joints, clips ${wClips.map((c) => c.name + ":" + c.timesS.length + " keys/" + c.trackCount + " tracks").join(", ")}; frame interval ${wSt.frameIntervalS.toFixed(5)} s = ${(1 / wSt.frameIntervalS).toFixed(2)} fps; frame times [${wTimes.map((t) => t.toFixed(4)).join(", ")}}]`);
    await ap.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-body-motion.png") });
    await ap.selectOption("#sim-body-motion", "none");
    await ap.waitForTimeout(150);
    await ap.setInputFiles("#avatar-file", path.resolve(here, "..", "..", "examples", "avatar-rigged.glb"));
    const impSt = await waitStatus(ap, () => { const s = window.__muslin.status(); return s.importedAvatar && s.importedAvatar.animated && s.importedAvatar.clips && s.importedAvatar.clips.includes("sway"); }, 60000);
    const clipChoice = await ap.locator("#avatar-clip").inputValue();
    await ap.click("#btn-run-panel");
    const cSt = await waitStatus(ap, () => { const s = window.__muslin.status(); return s.result && s.importedAvatar && s.importedAvatar.animated && s.bodyFrame && s.bodyFrame.bodyMotion === "clip"; });
    const clipFrames = [];
    for (const idx of [0, 2, 4, 6]) {
      const s = await ap.evaluate((i) => { window.__muslin.applyFrame(i); return window.__muslin.status(); }, idx);
      clipFrames.push({ index: idx, timeS: s.bodyFrame.simulatedTimeS, bodyMotion: s.bodyFrame.bodyMotion, checksum: s.bodyFrame.checksum, centroid: s.clothCentroidXZ });
    }
    const cTimes = cSt.frameTimesS || [];
    const cRateOk = cTimes.length === 7 && Math.abs(cSt.frameIntervalS - 1 / 12) < 1e-9 && Math.abs(cSt.playbackIntervalS - 1 / 12) < 1e-9 && cTimes.every((t, i) => Math.abs(t - i / 12) < 1e-9) && cSt.result.simulatedTimeS === 0.5;
    const cBodyDelta = Math.max(...clipFrames.map((f) => f.checksum)) - Math.min(...clipFrames.map((f) => f.checksum));
    const cClothDelta = Math.hypot(clipFrames[3].centroid[0] - clipFrames[0].centroid[0], clipFrames[3].centroid[1] - clipFrames[0].centroid[1]);
    const clipTimesOk = clipFrames.every((f) => f.bodyMotion === "clip" && Math.abs(f.timeS - f.index / 12) < 1e-9);
    ok("browser plays the imported glTF clip at the core frame rate: body pose and cloth follow the clip, and playback uses the simulated frame interval",
      impSt.importedAvatar.clip === "sway" && impSt.importedAvatar.clips.length === 1 && impSt.importedAvatar.durationS === 2 && clipChoice === "sway" && clipTimesOk && cRateOk && cBodyDelta > 1e-3 && cClothDelta > 1e-3 && cSt.avatarMesh && cSt.avatarMesh.source === "imported" && cSt.result.particles === 482,
      `imported ${impSt.importedAvatar.sourceFormat} ${impSt.importedAvatar.vertices} vertices/${impSt.importedAvatar.triangles} triangles, clip ${impSt.importedAvatar.clip} ${impSt.importedAvatar.durationS} s, select "${clipChoice}"; run ${cSt.result.particles} particles, ${cSt.result.triangles} triangles, ${cSt.result.steps} steps in ${cSt.message.match(/in (\d+) ms/)?.[1] || "?"} ms; frame interval ${cSt.frameIntervalS.toFixed(5)} s = ${(1 / cSt.frameIntervalS).toFixed(2)} fps; body checksum range ${cBodyDelta.toFixed(1)}; cloth centroid delta frame 0 -> 6 ${(cClothDelta * 1000).toFixed(2)} mm; clip frames ${clipFrames.map((f) => f.index + "@" + f.timeS.toFixed(4) + "s").join(", ")}`);
    await ap.screenshot({ path: path.join(here, "..", "..", "docs", "measurements", "web-gltf-clip.png") });
    numbers.animation = {
      bodyMotion: { particles: wSt.result.particles, triangles: wSt.result.triangles, steps: wSt.result.steps, peakDisplacementM: wSt.bodyMotionPeakDisplacementM, bodyChecksumDelta: walkBodyDelta, clothCentroidDeltaM: walkClothDelta, frameIntervalS: wSt.frameIntervalS, frameTimesS: wTimes, rigJoints: wSt.rig.jointCount, rigClips: wClips.map((c) => ({ name: c.name, keys: c.timesS.length, tracks: c.trackCount })) },
      gltfClip: { clip: impSt.importedAvatar.clip, durationS: impSt.importedAvatar.durationS, vertices: impSt.importedAvatar.vertices, triangles: impSt.importedAvatar.triangles, particles: cSt.result.particles, triangles: cSt.result.triangles, steps: cSt.result.steps, frameIntervalS: cSt.frameIntervalS, frameTimesS: cTimes, bodyChecksumRange: cBodyDelta, clothCentroidDeltaM: cClothDelta, frames: clipFrames },
      pageErrors: aErrors,
    };
    ok("animation check: page has no console errors", aErrors.length === 0, aErrors.join(" | "));
    await aCtx.close();
  }

  // -------------------------------------------- browser rig editing and rigged export
  section("Browser rig editing, bind pose, clip authoring and rigged glTF export");
  {
    const rgErrors = [];
    const { context: rgCtx, page: rgp } = await openFreshPage(browser, base, rgErrors);
    await rgp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await rgp.waitForTimeout(150);
    await rgp.selectOption("#sim-template", "tshirt");
    await waitStatus(rgp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await rgp.locator("#sim-avatar").isChecked())) await rgp.locator("#sim-avatar").check();
    if (!(await rgp.locator("#sim-rig").isChecked())) await rgp.locator("#sim-rig").check();
    await setNumber(rgp, "sim-steps", 20);
    await rgp.click("#btn-run-panel");
    const rgBase = await waitStatus(rgp, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.clips && s.rig.clips.length >= 2 && s.rig.joints && s.rig.joints.length === 13; }, 180000);
    const rigControls = await rgp.evaluate(() => Boolean(document.getElementById("rig-editor") && document.getElementById("rig-joint") && document.getElementById("btn-rig-update") && document.getElementById("btn-rig-add") && document.getElementById("btn-rig-remove") && document.getElementById("rig-clip") && document.getElementById("btn-rig-create-clip") && document.getElementById("btn-rig-set-key") && document.getElementById("btn-rig-delete-clip")));
    const baseSpine = rgBase.rig.joints[1];
    // 1. Joint edit + bind pose edit through the panel.
    await rgp.selectOption("#rig-joint", "1");
    await rgp.waitForTimeout(100);
    await rgp.fill("#rig-joint-name", "spine_authored");
    await rgp.fill("#rig-joint-x", (Number(baseSpine.restPositionM[0]) + 0.025).toFixed(4));
    await rgp.click("#btn-rig-update");
    const rgJ = await waitStatus(rgp, () => { const s = window.__muslin.status(); return s.rig && s.rig.joints[1].name === "spine_authored"; });
    const bindDelta = Math.abs(Number(rgJ.rig.joints[1].restPositionM[0]) - Number(baseSpine.restPositionM[0]));
    const parentKept = rgJ.rig.joints[1].parent === baseSpine.parent;
    // 2. Add a joint.
    await rgp.fill("#rig-joint-name", "prop_joint");
    await rgp.selectOption("#rig-joint-parent", "");
    await rgp.fill("#rig-joint-x", "0.10");
    await rgp.fill("#rig-joint-y", "0.60");
    await rgp.fill("#rig-joint-z", "0.12");
    await rgp.click("#btn-rig-add");
    const rgA = await waitStatus(rgp, () => { const s = window.__muslin.status(); return s.rig && s.rig.joints.length === 14 && s.rig.joints[13].name === "prop_joint"; });
    // 3. Create a clip and author keys at 0.25 s and 0.0 s (out-of-order key inserts sorted).
    await rgp.selectOption("#rig-joint", "1");
    await rgp.waitForTimeout(100);
    await rgp.fill("#rig-new-clip", "authored");
    await rgp.click("#btn-rig-create-clip");
    await waitStatus(rgp, () => { const s = window.__muslin.status(); return s.rig && s.rig.clips.some((c) => c.name === "authored"); });
    await rgp.selectOption("#rig-key-joint", "spine_authored");
    await rgp.fill("#rig-key-time", "0.25");
    await rgp.fill("#rig-key-qx", "0");
    await rgp.fill("#rig-key-qy", "0");
    await rgp.fill("#rig-key-qz", "0.382683");
    await rgp.fill("#rig-key-qw", "0.92388");
    await rgp.click("#btn-rig-set-key");
    await waitStatus(rgp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "authored"); return c && (c.tracks || []).some((t) => t.rotations && t.rotations.length === 3); });
    await rgp.fill("#rig-key-time", "0.05");
    await rgp.fill("#rig-key-qz", "0");
    await rgp.fill("#rig-key-qw", "1");
    await rgp.click("#btn-rig-set-key");
    const rgK = await waitStatus(rgp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "authored"); return c && (c.tracks || []).some((t) => t.rotations && t.rotations.length === 4); });
    const authClip = rgK.rig.clips.find((c) => c.name === "authored");
    const spineIdx = rgK.rig.joints.findIndex((j) => j.name === "spine_authored");
    const authTrack = authClip.tracks.find((t) => t.joint === spineIdx);
    const authMessage = rgK.rigEditMessage || "";
    const timesSorted = authClip.timesS.every((t, i, a) => i === 0 || t > a[i - 1]);
    const keyAtQuarter = authTrack && authClip.timesS.map((t, i) => [t, authTrack.rotations[i]]).find(([t]) => Math.abs(t - 0.25) < 1e-9);
    ok("browser rig editor changes a joint name and bind pose, adds a joint, and authors a sorted clip key through the core rig functions",
      rigControls && rgBase.rig.jointCount === 13 && bindDelta > 0.0249 && bindDelta < 0.0251 && parentKept && rgA.rig.jointCount === 14 && rgA.rig.joints[13].parent === null && authClip && authClip.timesS.length === 4 && timesSorted && authTrack && authTrack.rotations.length === 4 && keyAtQuarter && Math.abs(keyAtQuarter[1][2] - 0.382683432365) < 1e-4 && /Set key/.test(authMessage),
      `base ${rgBase.rig.jointCount} joints, bind delta ${bindDelta.toFixed(4)} m, parent kept ${parentKept}; after add ${rgA.rig.jointCount} joints; authored clip keys [${authClip ? authClip.timesS.join(", ") : "?"}], spine track ${authTrack ? authTrack.rotations.length : 0} rotations, quarter key qz ${keyAtQuarter ? keyAtQuarter[1][2].toFixed(6) : "?"}, message "${authMessage.slice(0, 90)}"`);
    // 4. Export rigged glTF, GLB and rig JSON through the Export panel buttons.
    await rgp.locator('.tm-rail-btn[data-panel="export"]').click();
    await rgp.waitForTimeout(150);
    const dlRigGltf = await grabDownload(rgp, () => rgp.click("#btn-export-rig-gltf"));
    let rigGltf = null;
    try { rigGltf = JSON.parse(dlRigGltf.buf.toString("utf8")); } catch (e) {}
    const dlRigGlb = await grabDownload(rgp, () => rgp.click("#btn-export-rig-glb"));
    let rigGlb = null;
    if (dlRigGlb.buf.length > 20 && dlRigGlb.buf.subarray(0, 4).toString("latin1") === "glTF") {
      const jsonLen = dlRigGlb.buf.readUInt32LE(12);
      try { rigGlb = JSON.parse(dlRigGlb.buf.subarray(20, 20 + jsonLen).toString("utf8")); } catch (e) {}
    }
    const dlRigJson = await grabDownload(rgp, () => rgp.click("#btn-export-rig-json"));
    let rigJson = null;
    try { rigJson = JSON.parse(dlRigJson.buf.toString("utf8")); } catch (e) {}
    const rgEnd = await rgp.evaluate(() => window.__muslin.status());
    const rigGltfNames = rigGltf && Array.isArray(rigGltf.animations) ? rigGltf.animations.map((a) => a.name) : [];
    const rigGlbNames = rigGlb && Array.isArray(rigGlb.animations) ? rigGlb.animations.map((a) => a.name) : [];
    const authAnim = rigGltf && Array.isArray(rigGltf.animations) ? rigGltf.animations.find((a) => a.name === "authored") : null;
    const skinJoints = rigGltf && rigGltf.skins && rigGltf.skins[0] && Array.isArray(rigGltf.skins[0].joints) ? rigGltf.skins[0].joints.length : 0;
    const animChannels = authAnim && Array.isArray(authAnim.channels) ? authAnim.channels.length : 0;
    const jsonClip = rigJson && Array.isArray(rigJson.clips) ? rigJson.clips.find((c) => c.name === "authored") : null;
    ok("browser rig export writes glTF and GLB with the binding skin, bind pose and every authored clip, plus Rig JSON with the authored keys",
      rigGltf && rigGltf.asset && rigGltf.asset.version === "2.0" && Array.isArray(rigGltf.skins) && rigGltf.skins.length === 1 && skinJoints === 14 && rigGltfNames.includes("walk") && rigGltfNames.includes("turn") && rigGltfNames.includes("authored") && animChannels >= 1 && rigGlb && Array.isArray(rigGlb.skins) && rigGlbNames.includes("authored") && rigJson && jsonClip && jsonClip.tracks.some((t) => t.joint === spineIdx && t.rotations.length === 4) && dlRigGltf.name === "muslin-tshirt-rig.gltf" && dlRigGlb.name === "muslin-tshirt-rig.glb" && dlRigJson.name === "muslin-tshirt-rig.rig.json" && rgEnd.rigExport && rgEnd.rigExport.kind === "rig_json" && rgEnd.rigExport.clips.includes("authored"),
      `glTF ${dlRigGltf.buf.length} bytes animations [${rigGltfNames.join(", ")}] skin joints ${skinJoints} authored channels ${animChannels}; GLB ${dlRigGlb.buf.length} bytes animations [${rigGlbNames.join(", ")}]; rig JSON ${dlRigJson.buf.length} bytes clips [${rigJson ? rigJson.clips.map((c) => c.name).join(", ") : "?"}]; files ${dlRigGltf.name}, ${dlRigGlb.name}, ${dlRigJson.name}`);
    await rgp.screenshot({ path: path.join(CHECKS, "desktop-rig-editor-1440.png") });
    numbers.rigEditor = {
      baseJoints: rgBase.rig.jointCount,
      editedJoints: rgK.rig.jointCount,
      bindDeltaM: bindDelta,
      clips: rgK.rig.clips.map((c) => ({ name: c.name, keys: c.timesS.length, tracks: c.trackCount })),
      authoredTimesS: authClip ? authClip.timesS : [],
      authoredTrackKeys: authTrack ? authTrack.rotations.length : 0,
      gltf: { name: dlRigGltf.name, bytes: dlRigGltf.buf.length, animations: rigGltfNames, skinJoints, channels: animChannels },
      glb: { name: dlRigGlb.name, bytes: dlRigGlb.buf.length, animations: rigGlbNames },
      rigJson: { name: dlRigJson.name, bytes: dlRigJson.buf.length },
      pageErrors: rgErrors,
    };
    ok("rig editor check: page has no console errors", rgErrors.length === 0, rgErrors.join(" | "));
    await rgCtx.close();
  }

  numbers.wasmBytes = st0.wasmBytes;
  // ------------------------------------------------------------------ share link v5
  section("Share link v5 (timeline frames, rig clips and view/camera/theme/panel state)");
  {
    const vErrors = [];
    const { context: vCtx, page: vp } = await openFreshPage(browser, base, vErrors);
    await vp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await vp.waitForTimeout(150);
    await vp.selectOption("#sim-template", "tshirt");
    await waitStatus(vp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await vp.locator("#sim-avatar").isChecked())) await vp.locator("#sim-avatar").check();
    if (!(await vp.locator("#sim-rig").isChecked())) await vp.locator("#sim-rig").check();
    await vp.click("#btn-run-panel");
    await waitStatus(vp, () => { const s = window.__muslin.status(); return s.hasResult && s.simPath === "worker" && s.result && s.rig && document.getElementById("busy-msg").hidden; }, 180000);
    const vSource = await vp.evaluate(() => {
      window.__muslin.applyFrame(1);
      const s = window.__muslin.status();
      return { frames: s.frames, current_frame: s.current_frame, rig: s.rig, particles: s.result.particles, triangles: s.result.triangles, steps: s.result.steps };
    });
    await vp.click('[data-theme-mode="light"]');
    await vp.click('.tm-view-tab[data-view="2d"]');
    await vp.locator('.tm-rail-btn[data-panel="views"]').click();
    await vp.waitForTimeout(100);
    if ((await vp.locator("#tl-loop").getAttribute("aria-pressed")) === "true") await vp.click("#tl-loop");
    await vp.click("#tl-speed");
    await vp.evaluate(() => window.__muslin.applyFrame(1));
    const vBefore = await vp.evaluate(() => window.__muslin.status());
    await vp.locator("#btn-share").click();
    const vShare = await waitStatus(vp, () => {
      const s = window.__muslin.status();
      return Boolean(s.shareV5) && s.shareV5.version === 5 && s.shareV5.drape === true && s.shareV5.timelineFrames >= 2 && s.shareV5.rigClips === 2 && s.shareV5.viewState === true &&
        document.getElementById("share-v5-link") && document.getElementById("share-v5-link").value.startsWith("http") && document.getElementById("btn-share-v5-copy") && !document.getElementById("btn-share-v5-copy").disabled;
    }, 60000);
    const vLink = await vp.inputValue("#share-v5-link");
    const vRunLink = await vp.inputValue("#share-v5-run-link");
    const vToken = vLink.slice(vLink.indexOf("#"));
    const vRunToken = vRunLink.slice(vRunLink.indexOf("#"));
    const vFmt = /^v5([zp])\.([A-Za-z0-9_-]+)$/.exec(vToken.slice("#pattern=".length));
    const vRunFmt = /^v5([zp])\.([A-Za-z0-9_-]+)$/.exec(vRunToken.slice("#run=".length));
    const vStateText = ((await vp.locator("#share-v5-state").textContent()) || "").replace(/\s+/g, " ");
    const vRunStateText = ((await vp.locator("#share-v5-run-state").textContent()) || "").replace(/\s+/g, " ");
    const vNotes = ((await vp.locator("#share-v5-not-carried").textContent()) || "").replace(/\s+/g, " ");
    const vAnalysis = vShare.shareV5PatAnalysis;
    ok("share v5: builds v5 pattern and run links with timeline frames, rig clips and view/camera/theme/panel state under the measured 64,000-character cap",
      Boolean(vFmt) && Boolean(vRunFmt) && vShare.shareV5.v5 === true && vShare.shareV5Run.v5 === true && vShare.shareV5.cap === 64000 && vShare.shareV5Run.cap === 64000 && !vShare.shareV5.overCap && !vShare.shareV5Run.overCap && vLink.length <= 64000 && vRunLink.length <= 64000 && vLink.length > 8000 && /Format v5/.test(vStateText) && /timeline frames/.test(vStateText) && /rig clips/.test(vStateText) && /view\/camera\/theme\/panel state/.test(vStateText) && /64,000/.test(vNotes) && /Still cannot travel/.test(vNotes) && /trim\/buttonhole\/tack overlays/.test(vNotes) && /undo\/redo history/.test(vNotes) && vAnalysis && Array.isArray(vAnalysis.contributors) && vAnalysis.contributors.some((c) => /timeline frames/.test(c.name)) && vAnalysis.contributors.some((c) => /rig clips/.test(c.name)) && vAnalysis.contributors.some((c) => /view, camera, theme and panel state/.test(c.name)),
      `v5 pattern link ${vLink.length} chars (${vFmt ? vFmt[1] : "?"}), payload ${vShare.shareV5.payloadBytes} bytes, carrier ${JSON.stringify({ frames: vShare.shareV5.timelineFrames, rigClips: vShare.shareV5.rigClips, viewState: vShare.shareV5.viewState })}, run link ${vRunLink.length} chars (${vRunFmt ? vRunFmt[1] : "?"}); state "${vStateText.slice(0, 150)}"; notes "${vNotes.slice(0, 160)}"`);
    // Clean refusal for an over-cap v5 link built through the same share.js code.
    const vOverProbe = await vp.evaluate(async () => {
      const sh = await import("./src/share.js");
      const pattern = JSON.parse(window.__muslin.patternJsonText());
      const one = { step: 0, simulatedTimeS: 0, positions: new Array(60).fill(0.01) };
      const frames = [];
      for (let i = 0; i < 120; i++) frames.push({ ...one, step: i, simulatedTimeS: i / 12, positions: new Array(60).fill(0.01 * (i + 1)) });
      const hugeRig = { schema_version: 1, joints: [{ name: "root", parent: null, rest_position_m: [0, 0, 0], local_translation_m: [0, 0, 0] }], skin_joints: [0], vertex_joints: [], vertex_weights: [], source_frame_count: 1, clips: Array.from({ length: 8 }, (_, c) => ({ name: "clip" + c, times_s: Array.from({ length: 300 }, (_, i) => i / 30), tracks: [{ joint: 0, rotations: Array.from({ length: 300 }, (_, i) => [Math.sin(i * 1.2345 + c) * 0.3, Math.cos(i * 0.9876 + c) * 0.3, Math.sin(i * 0.5551 + c) * 0.3, Math.cos(i * 1.1111 + c) * 0.9]) }] })) };
      const out = await sh.buildShareLink(location.href.split("#")[0], "", [], { v5: true, fullPattern: pattern, timeline: frames, rig: hugeRig, view: { view: "2d", panel: "share", theme: "light" } });
      let refused = "";
      try { await sh.decodeShareLink(out.link); } catch (e) { refused = String(e.message || e); }
      return { length: out.length, cap: out.cap, overCap: out.overCap, overBy: out.overBy, refused };
    });
    ok("share v5: an over-cap v5 link is refused cleanly with its measured length, 64,000-character cap and a named reason, not cut down",
      vOverProbe.overCap === true && vOverProbe.length > 64000 && vOverProbe.cap === 64000 && vOverProbe.overBy === vOverProbe.length - 64000 && /above the 64,000-character cap/.test(vOverProbe.refused),
      `over-cap link ${vOverProbe.length} chars (${vOverProbe.overBy} over the 64,000 cap), decode error "${vOverProbe.refused.slice(0, 140)}"`);
    // Open the v5 link in a fresh page: timeline frames, rig clips, view, camera, theme, panel and playback state restore without running the solver.
    const vvErrors = [];
    const { context: vvCtx, page: vv } = await boot(browser, base + vToken, { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }, vvErrors);
    const vFresh = await waitStatus(vv, () => {
      const s = window.__muslin.status();
      return s.shareBoot && s.shareBoot.ok && s.shareBoot.version === 5 && s.shareBoot.drapeLoaded && s.hasResult && s.frames >= 2;
    }, 60000);
    const vFreshState = await vv.evaluate(() => ({
      theme: document.documentElement.getAttribute("data-color-mode"),
      frameTimesS: window.__muslin.status().frameTimesS,
      currentFrame: window.__muslin.status().current_frame,
      loop: window.__muslin.status().loop_playback,
      speed: window.__muslin.status().playback_speed,
      rigFull: window.__muslin.status().rigFull,
      view: window.__muslin.status().view,
      panel: window.__muslin.status().panel,
      camera: window.__muslin.status().camera,
      message: window.__muslin.status().message,
      boot: window.__muslin.status().shareBoot,
    }));
    const vSameCam = Math.abs(vFreshState.camera.yaw - vBefore.camera.yaw) < 1e-6 && Math.abs(vFreshState.camera.pitch - vBefore.camera.pitch) < 1e-6 && Math.abs(vFreshState.camera.dist - vBefore.camera.dist) < 1e-6;
    const vFreshRig = vFreshState.rigFull && vFreshState.rigFull.joints === 13 && vFreshState.rigFull.clips.length === 2 && vFreshState.rigFull.clips.every((c) => c.timesS.length >= 2 && c.tracks.length >= 1 && c.tracks.every((t) => t.keys === c.timesS.length));
    ok("share v5: opening a v5 link in a fresh page restores the timeline frames, rig clips, view, camera, theme, panel and playback state",
      vFresh.shareBoot.version === 5 && vFresh.shareBoot.drapeLoaded === true && vFresh.shareBoot.timelineFramesCarried === vSource.frames && vFresh.frames === vSource.frames && vFresh.frameTimesS.length === vSource.frames && vFresh.frameTimesS.every((t, i) => Math.abs(t - i / 12) < 1e-6) && vFreshState.currentFrame === vSource.current_frame && vFreshState.loop === false && Math.abs(vFreshState.speed - vBefore.playback_speed) < 1e-9 && vFreshState.theme === "light" && vFreshState.view === "2d" && vFreshState.panel === "share" && vSameCam && vFreshState.rigFull && vFreshRig && vFresh.shareBoot.rigClipsCarried === 2 && vvErrors.length === 0 && /v5 link/.test(vFreshState.message) && /Still cannot travel/.test(vFreshState.message),
      `fresh frames ${vFresh.frames}/${vSource.frames}, frame times [${vFresh.frameTimesS.map((t) => t.toFixed(3)).join(", ")}], current ${vFreshState.currentFrame}, speed ${vFreshState.speed}x, loop ${vFreshState.loop}, theme ${vFreshState.theme}, view ${vFreshState.view}, panel ${vFreshState.panel}, camera ${JSON.stringify(vFreshState.camera)} vs ${JSON.stringify(vBefore.camera)}, rig joints ${vFreshState.rigFull ? vFreshState.rigFull.joints : 0}, clips ${vFreshState.rigFull ? vFreshState.rigFull.clips.map((c) => `${c.name}:${c.timesS.length} keys/${c.tracks.length} tracks`).join(",") : "none"}, console errors ${vvErrors.length}`);
    ok("share v5: opening a v5 link produces no console errors and old v1-v4 links still open (covered by the earlier share sections)",
      vvErrors.length === 0, vvErrors.join(" | "));
    numbers.shareV5 = {
      sourceFrames: vSource.frames,
      sourceParticles: vSource.particles,
      sourceTriangles: vSource.triangles,
      sourceSteps: vSource.steps,
      patternLinkLength: vLink.length,
      patternLinkMode: vFmt ? vFmt[1] : null,
      patternPayloadBytes: vShare.shareV5.payloadBytes,
      runLinkLength: vRunLink.length,
      runLinkMode: vRunFmt ? vRunFmt[1] : null,
      runPayloadBytes: vShare.shareV5Run.payloadBytes,
      cap: vShare.shareV5.cap,
      timelineFrames: vShare.shareV5.timelineFrames,
      rigClips: vShare.shareV5.rigClips,
      rigJoints: vSource.rig ? vSource.rig.jointCount : null,
      viewState: vShare.shareV5.viewState,
      restoredFrames: vFresh.frames,
      restoredCurrentFrame: vFreshState.currentFrame,
      restoredPlaybackSpeed: vFreshState.speed,
      restoredLoop: vFreshState.loop,
      restoredTheme: vFreshState.theme,
      restoredView: vFreshState.view,
      restoredPanel: vFreshState.panel,
      restoredCamera: vFreshState.camera,
      restoredRigClips: vFreshState.rigFull ? vFreshState.rigFull.clips.map((c) => ({ name: c.name, keys: c.timesS.length, tracks: c.tracks.length })) : [],
      overCapLength: vOverProbe.length,
      overCapOverBy: vOverProbe.overBy,
      overCapCap: vOverProbe.cap,
      overCapError: vOverProbe.refused,
      contributors: vAnalysis ? vAnalysis.contributors.map((c) => ({ name: c.name, chars: c.chars })) : [],
      notCarried: vNotes,
    };
    await vp.screenshot({ path: path.join(CHECKS, "desktop-share-v5-1440.png") });
    await vvCtx.close();
    await vCtx.close();
  }

  // -------------------------------------------- v2.9.0 item 3: live authored clip driving cloth
  section("v2.9.0 live authored clip driving cloth before export (default t-shirt size, spacing 40 mm)");
  {
    const lcErrors = [];
    const { context: lcCtx, page: lcp } = await openFreshPage(browser, base, lcErrors);
    await lcp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await lcp.waitForTimeout(150);
    await lcp.selectOption("#sim-template", "tshirt");
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await lcp.locator("#sim-avatar").isChecked())) await lcp.locator("#sim-avatar").check();
    if (!(await lcp.locator("#sim-rig").isChecked())) await lcp.locator("#sim-rig").check();
    await setNumber(lcp, "sim-steps", 20);
    await setNumber(lcp, "sim-spacing", 40);
    await lcp.click("#btn-run-panel");
    const lcBase = await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.joints && s.rig.joints.length === 13 && s.rig.clips && s.rig.clips.length >= 2 && s.frames >= 2 && document.getElementById("busy-msg").hidden; }, 180000);
    const lcControls = await lcp.evaluate(() => Boolean(document.getElementById("rig-preview-clip") && document.getElementById("rig-preview-time") && document.getElementById("rig-preview-time-n") && document.getElementById("btn-rig-preview-play") && document.getElementById("btn-rig-preview-exit") && document.getElementById("rig-preview-skeleton") && document.getElementById("rig-overlay") && document.getElementById("rig-preview-status")));
    const timelinePositions = await lcp.evaluate(() => Array.from(window.__muslin.positionsSnapshot()));
    // Author a clip in the panel: identity at 0 s, 45 degrees about Z on the spine at 0.5 s.
    await lcp.fill("#rig-new-clip", "live_bend");
    await lcp.click("#btn-rig-create-clip");
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rig && s.rig.clips.some((c) => c.name === "live_bend" && c.timesS.length === 2); });
    await lcp.fill("#rig-key-time", "0");
    await lcp.selectOption("#rig-key-joint", "spine");
    await lcp.fill("#rig-key-qx", "0");
    await lcp.fill("#rig-key-qy", "0");
    await lcp.fill("#rig-key-qz", "0");
    await lcp.fill("#rig-key-qw", "1");
    await lcp.click("#btn-rig-set-key");
    await lcp.fill("#rig-key-time", "0.5");
    await lcp.selectOption("#rig-key-joint", "spine");
    await lcp.fill("#rig-key-qx", "0");
    await lcp.fill("#rig-key-qy", "0");
    await lcp.fill("#rig-key-qz", "0.3826834323650898");
    await lcp.fill("#rig-key-qw", "0.9238795325112867");
    await lcp.click("#btn-rig-set-key");
    const lcAuthored = await waitStatus(lcp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "live_bend"); return c && c.timesS.length === 2 && c.trackCount === 1; });
    // Pick the authored clip in the live preview. t = 0 is the identity key: cloth is at rest.
    await lcp.selectOption("#rig-preview-clip", "live_bend");
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rigPreview && s.rigPreview.clip === "live_bend" && Math.abs(s.rigPreview.timeS) < 1e-9; });
    const restPreview = await lcp.evaluate(() => ({ pose: window.__muslin.status().rigPreview, positions: Array.from(window.__muslin.positionsSnapshot()) }));
    const maxDiff = (a, b) => { let m = 0; for (let i = 0; i < a.length; i++) { const d = Math.abs(a[i] - b[i]); if (d > m) m = d; } return m; };
    const restTimelineDiff = maxDiff(restPreview.positions, timelinePositions);
    // Scrub the number field to 0.5 s: the cloth bends with the spine by live skinning.
    await lcp.evaluate(() => { const el = document.getElementById("rig-preview-time-n"); el.value = "0.5"; el.dispatchEvent(new Event("change", { bubbles: true })); });
    const midState = await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rigPreview && s.rigPreview.clip === "live_bend" && Math.abs(s.rigPreview.timeS - 0.5) < 1e-9 && s.rigPreview.maxDisplacementM > 0.001; });
    const midPreview = await lcp.evaluate(() => ({ pose: window.__muslin.status().rigPreview, positions: Array.from(window.__muslin.positionsSnapshot()) }));
    const midMaxDisp = maxDiff(midPreview.positions, restPreview.positions);
    let midMoved = 0;
    for (let i = 0; i < midPreview.positions.length; i += 3) {
      const dx = midPreview.positions[i] - restPreview.positions[i];
      const dy = midPreview.positions[i + 1] - restPreview.positions[i + 1];
      const dz = midPreview.positions[i + 2] - restPreview.positions[i + 2];
      if (Math.hypot(dx, dy, dz) > 1e-6) midMoved++;
    }
    const headIdx = lcBase.rig.joints.findIndex((j) => j.name === "head");
    const headMove = Math.hypot(
      midPreview.pose.jointWorldPositions[headIdx][0] - restPreview.pose.jointWorldPositions[headIdx][0],
      midPreview.pose.jointWorldPositions[headIdx][1] - restPreview.pose.jointWorldPositions[headIdx][1],
      midPreview.pose.jointWorldPositions[headIdx][2] - restPreview.pose.jointWorldPositions[headIdx][2]);
    // Scrub with the range input to 0.25 s (interpolated key, halfway between the two poses).
    await lcp.evaluate(() => { const el = document.getElementById("rig-preview-time"); el.value = "0.25"; el.dispatchEvent(new Event("input", { bubbles: true })); });
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rigPreview && Math.abs(s.rigPreview.timeS - 0.25) < 1e-9; });
    const quarterPositions = await lcp.evaluate(() => Array.from(window.__muslin.positionsSnapshot()));
    const quarterFromRest = maxDiff(quarterPositions, restPreview.positions);
    const quarterFromMid = maxDiff(quarterPositions, midPreview.positions);
    // Cost at the default pattern size: 24 scrubs through the authored clip, core pose time.
    const poseCost = await lcp.evaluate(async () => {
      const range = document.getElementById("rig-preview-time");
      const samples = [];
      for (let i = 0; i < 24; i++) {
        range.value = String((i / 24) * 0.5);
        range.dispatchEvent(new Event("input", { bubbles: true }));
        samples.push(Number(window.__muslin.status().rigPreview.elapsedMs));
        await new Promise((r) => requestAnimationFrame(r));
      }
      const mean = samples.reduce((a, b) => a + b, 0) / samples.length;
      return { samples, meanMs: mean, minMs: Math.min(...samples), maxMs: Math.max(...samples), last: window.__muslin.status().rigPreview };
    });
    await lcp.evaluate(() => { const el = document.getElementById("rig-preview-time"); el.value = "0.5"; el.dispatchEvent(new Event("input", { bubbles: true })); });
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rigPreview && Math.abs(s.rigPreview.timeS - 0.5) < 1e-9; });
    // Skeleton overlay pixels, and toggle off/on through the checkbox.
    const overlayPixels = async () => lcp.evaluate(() => {
      const o = document.getElementById("rig-overlay");
      if (!o) return null;
      const ctx = o.getContext("2d");
      const d = ctx.getImageData(0, 0, o.width, o.height).data;
      let painted = 0;
      for (let i = 3; i < d.length; i += 4) if (d[i] > 0) painted++;
      return { hidden: o.hidden, width: o.width, height: o.height, painted };
    });
    const overlayOn = await overlayPixels();
    await lcp.uncheck("#rig-preview-skeleton");
    const overlayOff = await overlayPixels();
    await lcp.check("#rig-preview-skeleton");
    const overlayOnAgain = await overlayPixels();
    // Play/pause through the real button at 2x speed; time must advance then stop.
    await lcp.selectOption("#rig-preview-speed", "2");
    const beforePlay = await lcp.evaluate(() => window.__muslin.status().rigPreview.timeS);
    await lcp.click("#btn-rig-preview-play");
    await waitStatus(lcp, () => window.__muslin.status().rigPreviewPlaying === true);
    await lcp.waitForTimeout(450);
    const duringPlay = await lcp.evaluate(() => ({ timeS: window.__muslin.status().rigPreview.timeS, playing: window.__muslin.status().rigPreviewPlaying, speed: window.__muslin.status().rigPreviewSpeed }));
    await lcp.click("#btn-rig-preview-play");
    await waitStatus(lcp, () => window.__muslin.status().rigPreviewPlaying === false);
    const playedDelta = Math.abs(duringPlay.timeS - beforePlay);
    await lcp.evaluate(() => { const el = document.getElementById("rig-preview-time-n"); el.value = "0.5"; el.dispatchEvent(new Event("change", { bubbles: true })); });
    await waitStatus(lcp, () => { const s = window.__muslin.status(); return s.rigPreview && Math.abs(s.rigPreview.timeS - 0.5) < 1e-9; });
    const lcScreenshot = path.join(CHECKS, "desktop-rig-live-clip-1440.png");
    await lcp.screenshot({ path: lcScreenshot });
    const statusText = ((await lcp.locator("#rig-preview-status").textContent()) || "").replace(/\s+/g, " ");
    // Exit preview: the timeline frame positions return.
    await lcp.click("#btn-rig-preview-exit");
    await waitStatus(lcp, () => window.__muslin.status().rigPreview === null);
    const afterExit = await lcp.evaluate(() => ({ positions: Array.from(window.__muslin.positionsSnapshot()), status: window.__muslin.status() }));
    const restoredDiff = maxDiff(afterExit.positions, timelinePositions);
    // Export reflects the same authored clip: glTF animation and Rig JSON.
    await lcp.locator('.tm-rail-btn[data-panel="export"]').click();
    await lcp.waitForTimeout(150);
    const dlLcGltf = await grabDownload(lcp, () => lcp.click("#btn-export-rig-gltf"));
    let lcGltf = null;
    try { lcGltf = JSON.parse(dlLcGltf.buf.toString("utf8")); } catch (e) {}
    const dlLcJson = await grabDownload(lcp, () => lcp.click("#btn-export-rig-json"));
    let lcJson = null;
    try { lcJson = JSON.parse(dlLcJson.buf.toString("utf8")); } catch (e) {}
    const lcGltfAnims = lcGltf && Array.isArray(lcGltf.animations) ? lcGltf.animations.map((a) => a.name) : [];
    const lcAnim = lcGltf && Array.isArray(lcGltf.animations) ? lcGltf.animations.find((a) => a.name === "live_bend") : null;
    const lcAnimChannels = lcAnim && Array.isArray(lcAnim.channels) ? lcAnim.channels.length : 0;
    const lcJsonClip = lcJson && Array.isArray(lcJson.clips) ? lcJson.clips.find((c) => c.name === "live_bend") : null;
    const lcJsonTimes = lcJsonClip ? (lcJsonClip.times_s || lcJsonClip.timesS || []) : [];
    const lcJsonTrack = lcJsonClip && Array.isArray(lcJsonClip.tracks) ? lcJsonClip.tracks.find((t) => t.joint === 1) : null;
    ok("live clip preview: the panel authors a clip, picks it, scrubs and plays it to deform the cloth before export, shows the skeleton overlay, and restores the timeline on exit",
      lcControls && lcBase.spacingMm === 40 && lcBase.result.particles === poseCost.last.vertices && restTimelineDiff < 1e-5 && midState.rigPreview.vertices === lcBase.result.particles && midState.rigPreview.joints === 13 && midState.rigPreview.iterations === 1 && midMaxDisp > 0.002 && midMoved > 0 && headMove > 0.01 && quarterFromRest > 0.0002 && quarterFromMid > 0.0002 && overlayOn && !overlayOn.hidden && overlayOn.painted > 0 && overlayOff && overlayOff.hidden && overlayOnAgain && !overlayOnAgain.hidden && overlayOnAgain.painted > 0 && duringPlay.playing && playedDelta > 0.01 && Math.abs(duringPlay.speed - 2) < 1e-9 && restoredDiff < 1e-5 && poseCost.meanMs > 0 && /Live preview 'live_bend'/.test(statusText) && /max move/.test(statusText) && lcErrors.length === 0,
      `particles ${lcBase.result.particles}, triangles ${lcBase.result.triangles}, joints 13, spacing ${lcBase.spacingMm} mm; t=0 rest diff vs timeline ${restTimelineDiff.toExponential(2)}; t=0.5 max move ${midMaxDisp.toFixed(4)} m on ${midMoved} vertices, head joint moved ${headMove.toFixed(4)} m; t=0.25 max move vs rest ${quarterFromRest.toFixed(4)} m vs mid ${quarterFromMid.toFixed(4)} m; pose cost mean ${poseCost.meanMs.toFixed(3)} ms (min ${poseCost.minMs.toFixed(3)}, max ${poseCost.maxMs.toFixed(3)}) over 24 scrubs; overlay pixels on ${overlayOn.painted}, off hidden ${overlayOff.hidden}, on again ${overlayOnAgain.painted}; play 2x moved ${playedDelta.toFixed(3)} s in 450 ms; exit restored diff ${restoredDiff.toExponential(2)}; status "${statusText.slice(0, 160)}"; errors ${lcErrors.length}`);
    ok("live clip preview: the same authored clip is in the exported glTF animation and Rig JSON, and the check has no console errors",
      lcAuthored.rig.clips.some((c) => c.name === "live_bend") && lcGltf && Array.isArray(lcGltf.skins) && lcGltf.skins.length === 1 && lcGltfAnims.includes("live_bend") && lcAnimChannels >= 1 && lcJsonClip && lcJsonTimes.length === 2 && lcJsonTrack && lcJsonTrack.rotations.length === 2 && Math.abs(lcJsonTrack.rotations[1][2] - 0.382683432365) < 1e-6 && lcErrors.length === 0,
      `glTF ${dlLcGltf.buf.length} bytes animations [${lcGltfAnims.join(", ")}] live_bend channels ${lcAnimChannels} skin joints ${lcGltf && lcGltf.skins ? lcGltf.skins[0].joints.length : 0}; rig JSON ${dlLcJson.buf.length} bytes live_bend keys [${lcJsonTimes.join(", ")}] spine qz ${lcJsonTrack ? lcJsonTrack.rotations[1][2].toFixed(6) : "?"}; page errors ${lcErrors.join(" | ")}`);
    numbers.rigLiveClip = {
      particles: lcBase.result.particles,
      triangles: lcBase.result.triangles,
      vertices: midState.rigPreview.vertices,
      joints: midState.rigPreview.joints,
      spacingMm: lcBase.spacingMm,
      steps: lcBase.result.steps,
      simulationWallMs: Math.round(lcBase.lastMs),
      authoredClip: { name: "live_bend", timesS: lcJsonTimes, keys: lcJsonTrack ? lcJsonTrack.rotations.length : 0 },
      restTimelineDiffM: restTimelineDiff,
      maxDisplacementM: midMaxDisp,
      movedVertices: midMoved,
      headJointMoveM: headMove,
      quarterFromRestM: quarterFromRest,
      quarterFromMidM: quarterFromMid,
      poseCostMs: { mean: poseCost.meanMs, min: poseCost.minMs, max: poseCost.maxMs, samples: poseCost.samples.length },
      overlay: { onPainted: overlayOn.painted, offHidden: overlayOff.hidden, onAgainPainted: overlayOnAgain.painted, width: overlayOn.width, height: overlayOn.height },
      play: { speed: duringPlay.speed, movedS: playedDelta },
      restoredTimelineDiffM: restoredDiff,
      statusText,
      gltf: { name: dlLcGltf.name, bytes: dlLcGltf.buf.length, animations: lcGltfAnims, liveBendChannels: lcAnimChannels },
      rigJson: { name: dlLcJson.name, bytes: dlLcJson.buf.length },
      screenshot: path.relative(path.resolve(here, "..", ".."), lcScreenshot).replace(/\\/g, "/"),
      pageErrors: lcErrors,
    };
    await lcCtx.close();
  }

  // -------------------------------------------- v2.9.0 items 1-2: IK handles and clip editing
  section("v2.9.0 browser IK handles and clip editing (translation keys, key deletion, easing, retarget)");
  {
    const ikErrors = [];
    const { context: ikCtx, page: ikp } = await openFreshPage(browser, base, ikErrors);
    await ikp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await ikp.waitForTimeout(150);
    await ikp.selectOption("#sim-template", "tshirt");
    await waitStatus(ikp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await ikp.locator("#sim-avatar").isChecked())) await ikp.locator("#sim-avatar").check();
    if (!(await ikp.locator("#sim-rig").isChecked())) await ikp.locator("#sim-rig").check();
    await setNumber(ikp, "sim-steps", 20);
    await ikp.click("#btn-run-panel");
    const ikBase = await waitStatus(ikp, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.joints && s.rig.joints.length === 13 && s.rig.clips && s.rig.clips.length >= 2; }, 180000);
    const ikControls = await ikp.evaluate(() => Boolean(document.getElementById("rig-ik-handle") && document.getElementById("btn-rig-add-ik") && document.getElementById("btn-rig-solve-ik") && document.getElementById("rig-ik-pad") && document.getElementById("btn-rig-delete-key") && document.getElementById("btn-rig-apply-easing") && document.getElementById("btn-rig-retarget") && document.getElementById("rig-key-use-translation")));
    // ---- Item 1: create an IK handle on the forearm, drag the target pad, update and solve it.
    await ikp.selectOption("#rig-joint", "6");
    await ikp.waitForTimeout(120);
    const forearm = ikBase.rig.joints[6];
    const rest = forearm.restPositionM.map(Number);
    await ikp.fill("#rig-ik-id", "ik_arm");
    await ikp.fill("#rig-ik-x", (rest[0] + 0.05).toFixed(4));
    await ikp.fill("#rig-ik-y", (rest[1] + 0.06).toFixed(4));
    await ikp.fill("#rig-ik-z", (rest[2] + 0.02).toFixed(4));
    await ikp.fill("#rig-ik-iterations", "32");
    await ikp.click("#btn-rig-add-ik");
    const ikAdded = await waitStatus(ikp, () => { const s = window.__muslin.status(); return s.rig && s.rig.ikHandles && s.rig.ikHandles.length === 1 && s.rig.ikHandles[0].id === "ik_arm"; });
    const ikHandle = ikAdded.rig.ikHandles[0];
    const ikAddOk = ikHandle.joint === 6 && ikHandle.chainRoot === 2 && ikAdded.rig.joints[2].name === "chest" && ikHandle.iterations === 32 && Math.abs(Number(ikHandle.targetPositionM[1]) - (rest[1] + 0.06)) < 1e-4 && /Added IK handle 'ik_arm'/.test(ikAdded.rigEditMessage || "");
    // Drag the target pad 30 px right and 20 px up => +0.030 m in X and +0.020 m in Y.
    await ikp.locator("#rig-ik-pad").scrollIntoViewIfNeeded();
    await ikp.waitForTimeout(150);
    const padBox = await ikp.locator("#rig-ik-pad").boundingBox();
    await ikp.mouse.move(padBox.x + padBox.width / 2, padBox.y + padBox.height / 2);
    await ikp.mouse.down();
    await ikp.mouse.move(padBox.x + padBox.width / 2 + 30, padBox.y + padBox.height / 2 - 20, { steps: 6 });
    await ikp.mouse.up();
    const ikDragged = await waitStatus(ikp, (arg) => {
      const s = window.__muslin.status();
      const h = s.rig && s.rig.ikHandles && s.rig.ikHandles[0];
      return h && Number(h.targetPositionM[0]) > arg.x + 0.075 && Number(h.targetPositionM[1]) > arg.y + 0.075;
    }, 60000, { x: rest[0], y: rest[1] });
    const dragTarget = ikDragged.rig.ikHandles[0].targetPositionM.map(Number);
    const dragDelta = [dragTarget[0] - (rest[0] + 0.05), dragTarget[1] - (rest[1] + 0.06), dragTarget[2] - (rest[2] + 0.02)];
    const dragOk = Math.abs(dragDelta[0] - 0.03) < 0.002 && Math.abs(dragDelta[1] - 0.02) < 0.002 && Math.abs(dragDelta[2]) < 2e-4 && /Updated IK handle 'ik_arm'/.test(ikDragged.rigEditMessage || "");
    // Set the target back through the numeric fields with Update IK, then solve into a new clip.
    const solveTarget = [rest[0] + 0.05, rest[1] + 0.06, rest[2] + 0.02];
    const expectedBefore = Math.hypot(0.05, 0.06, 0.02);
    await ikp.fill("#rig-ik-x", solveTarget[0].toFixed(4));
    await ikp.fill("#rig-ik-y", solveTarget[1].toFixed(4));
    await ikp.fill("#rig-ik-z", solveTarget[2].toFixed(4));
    await ikp.click("#btn-rig-update-ik");
    await waitStatus(ikp, (arg) => {
      const s = window.__muslin.status();
      const h = s.rig && s.rig.ikHandles && s.rig.ikHandles[0];
      return h && Math.abs(Number(h.targetPositionM[0]) - arg[0]) < 1e-4 && Math.abs(Number(h.targetPositionM[1]) - arg[1]) < 1e-4 && Math.abs(Number(h.targetPositionM[2]) - arg[2]) < 1e-4;
    }, 60000, solveTarget);
    await ikp.fill("#rig-ik-clip-name", "ik_arm_clip");
    await ikp.click("#btn-rig-solve-ik");
    const ikSolved = await waitStatus(ikp, () => {
      const s = window.__muslin.status();
      return s.rigIkReport && s.rigIkReport.afterErrorM < 0.01 && s.rig.clips.some((c) => c.name === "ik_arm_clip");
    }, 60000);
    const rep = ikSolved.rigIkReport;
    const ikClip = ikSolved.rig.clips.find((c) => c.name === "ik_arm_clip");
    const ikTrackJoints = ikClip ? ikClip.tracks.map((t) => t.joint).sort((a, b) => a - b) : [];
    const ikReportOk = rep && rep.handleId === "ik_arm" && rep.joint === "left_forearm" && rep.chainRoot === "chest" && rep.chainJoints === 3 && rep.iterations === 32 && Math.abs(rep.beforeErrorM - expectedBefore) < 2e-4 && rep.afterErrorM < rep.beforeErrorM * 0.25 && rep.afterErrorM < 0.01 && ikClip && ikClip.timesS.length === 2 && ikTrackJoints.join(",") === "2,5,6" && /Applied IK handle 'ik_arm' into clip 'ik_arm_clip'/.test(ikSolved.rigEditMessage || "");
    const reportText = await ikp.locator("#rig-ik-report").innerText();
    ok("browser IK handle: create on the selected joint, drag the target pad in the panel, update the target and solve it into a clip with measured before/after end-effector error",
      ikControls && ikAddOk && dragOk && ikReportOk && /before/.test(reportText) && /after/.test(reportText),
      `flags controls ${ikControls} add ${ikAddOk} drag ${dragOk} solve ${ikReportOk} reportText ${/before/.test(reportText) && /after/.test(reportText)}; handle ${ikHandle.id} on joint ${ikHandle.joint} (${forearm.name}) chain root ${ikHandle.chainRoot} (${ikAdded.rig.joints[ikHandle.chainRoot].name}) ${ikHandle.iterations} iterations; drag delta (${dragDelta.map((v) => v.toFixed(4)).join(", ")}) m; solve before ${rep ? Number(rep.beforeErrorM).toFixed(6) : "?"} m -> after ${rep ? Number(rep.afterErrorM).toFixed(6) : "?"} m (${rep ? rep.chainJoints : 0} joints, ${rep ? rep.iterations : 0} iterations); clip ik_arm_clip ${ikClip ? ikClip.timesS.length : 0} keys, tracks [${ikTrackJoints.join(", ")}]`);
    // ---- Item 2: translation keys, key deletion, easing curves and retargeting onto a second rig.
    await ikp.selectOption("#rig-joint", "1");
    await ikp.waitForTimeout(100);
    await ikp.fill("#rig-new-clip", "v29clip");
    await ikp.click("#btn-rig-create-clip");
    await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); return c && c.timesS.length === 2; });
    await ikp.selectOption("#rig-clip", "v29clip");
    await ikp.selectOption("#rig-key-joint", "spine");
    await ikp.fill("#rig-key-time", "0.25");
    await ikp.fill("#rig-key-qx", "0");
    await ikp.fill("#rig-key-qy", "0");
    await ikp.fill("#rig-key-qz", "0.382683");
    await ikp.fill("#rig-key-qw", "0.92388");
    if (!(await ikp.locator("#rig-key-use-translation").isChecked())) await ikp.locator("#rig-key-use-translation").check();
    await ikp.fill("#rig-key-tx", "0.01");
    await ikp.fill("#rig-key-ty", "0.02");
    await ikp.fill("#rig-key-tz", "0");
    await ikp.click("#btn-rig-set-key");
    await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); const t = c && c.tracks.find((tr) => tr.joint === 1); return c && c.timesS.length === 3 && t && t.translations && t.translations.length === 3; });
    // Add a temporary key at 0.4 s, then delete it through the panel.
    await ikp.fill("#rig-key-time", "0.4");
    await ikp.fill("#rig-key-qz", "0");
    await ikp.fill("#rig-key-qw", "1");
    if (await ikp.locator("#rig-key-use-translation").isChecked()) await ikp.locator("#rig-key-use-translation").uncheck();
    await ikp.waitForTimeout(150);
    await ikp.click("#btn-rig-set-key");
    await ikp.waitForTimeout(150);
    await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); return c && c.timesS.length === 4 && c.timesS.some((t) => Math.abs(t - 0.4) < 1e-6); });
    await ikp.selectOption("#rig-delete-key-time", "0.4");
    await ikp.click("#btn-rig-delete-key");
    const ikDeleted = await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); return c && c.timesS.length === 3 && !c.timesS.some((t) => Math.abs(t - 0.4) < 1e-9); });
    // Easing on segment 0 (ease_in_out) and segment 1 (ease_out).
    await ikp.selectOption("#rig-easing-time", "0");
    await ikp.selectOption("#rig-key-easing", "ease_in_out");
    await ikp.click("#btn-rig-apply-easing");
    await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); return c && c.easings && c.easings[0] === "ease_in_out"; });
    await ikp.selectOption("#rig-easing-time", "0.25");
    await ikp.selectOption("#rig-key-easing", "ease_out");
    await ikp.click("#btn-rig-apply-easing");
    const ikEased = await waitStatus(ikp, () => { const s = window.__muslin.status(); const c = s.rig && s.rig.clips.find((x) => x.name === "v29clip"); return c && c.easings && c.easings[1] === "ease_out"; });
    const editedClip = ikEased.rig.clips.find((c) => c.name === "v29clip");
    const editedTrack = editedClip.tracks.find((t) => t.joint === 1);
    const clipEditOk = editedClip.timesS.join(",") === "0,0.25,0.5" && editedClip.easings.join(",") === "ease_in_out,ease_out,linear" && editedTrack && editedTrack.rotations.length === 3 && Math.abs(editedTrack.rotations[1][2] - 0.382683) < 1e-4 && editedTrack.translations && editedTrack.translations.length === 3 && Math.abs(editedTrack.translations[1][1] - 0.02) < 1e-9 && /Deleted key/.test(ikDeleted.rigEditMessage || "") && /Set easing/.test(ikEased.rigEditMessage || "");
    // Retarget the clip onto a second, shorter rig.
    await ikp.selectOption("#rig-retarget-clip", "v29clip");
    await ikp.fill("#rig-retarget-name", "v29clip_short");
    await ikp.click("#btn-rig-retarget");
    const ikRetargeted = await waitStatus(ikp, () => { const s = window.__muslin.status(); return s.rig && s.rig.secondaryRig && s.rig.secondaryRig.clips && s.rig.secondaryRig.clips.some((c) => c.name === "v29clip_short"); });
    const second = ikRetargeted.rig.secondaryRig;
    const secondClip = second.clips.find((c) => c.name === "v29clip_short");
    const secondTrack = secondClip && secondClip.tracks.find((t) => t.joint === 1);
    const secondaryStatus = await ikp.locator("#rig-secondary-status").innerText();
    const retargetOk = second && second.joints.length === 13 && second.clips.length === 1 && secondClip.timesS.join(",") === "0,0.25,0.5" && secondClip.easings.join(",") === "ease_in_out,ease_out,linear" && secondClip.tracks.length === 1 && secondTrack && secondTrack.translations.length === 3 && second.joints[4].restPositionM[1] < ikBase.rig.joints[4].restPositionM[1] && /v29clip_short/.test(secondaryStatus) && /Retargeted clip 'v29clip'/.test(ikRetargeted.rigEditMessage || "");
    ok("browser clip editing: translation keys, key deletion, per-segment easing curves and retargeting onto a second rig all run through the shared core rig functions",
      clipEditOk && retargetOk,
      `clip v29clip keys [${editedClip.timesS.join(", ")}], easings [${editedClip.easings.join(", ")}], spine keys ${editedTrack ? editedTrack.rotations.length : 0}, translations ${editedTrack && editedTrack.translations ? editedTrack.translations.length : 0}, translation Y at 0.25 s ${editedTrack && editedTrack.translations ? editedTrack.translations[1][1] : "?"}; secondary rig ${second ? second.joints.length : 0} joints, clips [${second ? second.clips.map((c) => c.name).join(", ") : ""}], retargeted keys [${secondClip ? secondClip.timesS.join(", ") : ""}] easings [${secondClip ? secondClip.easings.join(", ") : ""}] tracks ${secondClip ? secondClip.tracks.length : 0}`);
    // ---- Export glTF, GLB and rig JSON, then import the rig JSON in a fresh page.
    await ikp.locator("#rig-ik-pad").scrollIntoViewIfNeeded();
    await ikp.screenshot({ path: path.join(CHECKS, "v29-ik-clips-1440.png") });
    await ikp.locator('.tm-rail-btn[data-panel="export"]').click();
    await ikp.waitForTimeout(150);
    const dlIkGltf = await grabDownload(ikp, () => ikp.click("#btn-export-rig-gltf"));
    let ikGltf = null;
    try { ikGltf = JSON.parse(dlIkGltf.buf.toString("utf8")); } catch (e) {}
    const dlIkGlb = await grabDownload(ikp, () => ikp.click("#btn-export-rig-glb"));
    let ikGlb = null;
    if (dlIkGlb.buf.length > 20 && dlIkGlb.buf.subarray(0, 4).toString("latin1") === "glTF") {
      const jsonLen = dlIkGlb.buf.readUInt32LE(12);
      try { ikGlb = JSON.parse(dlIkGlb.buf.subarray(20, 20 + jsonLen).toString("utf8")); } catch (e) {}
    }
    const dlIkJson = await grabDownload(ikp, () => ikp.click("#btn-export-rig-json"));
    let ikRigJson = null;
    try { ikRigJson = JSON.parse(dlIkJson.buf.toString("utf8")); } catch (e) {}
    const gltfAnims = ikGltf && Array.isArray(ikGltf.animations) ? ikGltf.animations : [];
    const gltfAnimNames = gltfAnims.map((a) => a.name);
    const gltfNodes = ikGltf && Array.isArray(ikGltf.nodes) ? ikGltf.nodes : [];
    const spineNodeIdx = gltfNodes.findIndex((n) => n.name === "joint_spine");
    const secondaryNode = gltfNodes.some((n) => n.name === "secondary_joint_spine");
    const authoredAnim = gltfAnims.find((a) => a.name === "v29clip");
    const spineRotChannel = authoredAnim && authoredAnim.channels.find((ch) => ch.target && ch.target.node === spineNodeIdx && ch.target.path === "rotation");
    const spineTransChannel = authoredAnim && authoredAnim.channels.find((ch) => ch.target && ch.target.node === spineNodeIdx && ch.target.path === "translation");
    const accessors = ikGltf && Array.isArray(ikGltf.accessors) ? ikGltf.accessors : [];
    const rotIn = spineRotChannel ? accessors[authoredAnim.samplers[spineRotChannel.sampler].input] : null;
    const rotOut = spineRotChannel ? accessors[authoredAnim.samplers[spineRotChannel.sampler].output] : null;
    const jsonClip = ikRigJson && Array.isArray(ikRigJson.clips) ? ikRigJson.clips.find((c) => c.name === "v29clip") : null;
    const jsonSecond = ikRigJson && ikRigJson.secondary_rig ? ikRigJson.secondary_rig : null;
    const gltfOk = ikGltf && ikGltf.asset && ikGltf.asset.version === "2.0" && gltfAnimNames.includes("ik_arm_clip") && gltfAnimNames.includes("v29clip") && gltfAnimNames.includes("v29clip_short") && secondaryNode && gltfNodes.some((n) => n.name === "joint_spine") && rotIn && rotOut && rotIn.count > 3 && rotOut.count === rotIn.count && spineTransChannel && ikGlb && Array.isArray(ikGlb.animations) && ikGlb.animations.map((a) => a.name).includes("v29clip_short") && ikGlb.nodes.some((n) => n.name === "secondary_joint_spine");
    const jsonOk = jsonClip && jsonClip.times_s.join(",") === "0,0.25,0.5" && jsonClip.easings.join(",") === "ease_in_out,ease_out,linear" && jsonClip.tracks.some((t) => t.joint === 1 && t.translations.length === 3) && jsonSecond && jsonSecond.clips.some((c) => c.name === "v29clip_short" && c.easings.join(",") === "ease_in_out,ease_out,linear");
    // Fresh page: run a short simulation, import the rig JSON exported above and check keys, easing, IK and the retargeted clip survive.
    const frErrors = [];
    const { context: frCtx, page: frp } = await openFreshPage(browser, base, frErrors);
    await frp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await frp.waitForTimeout(150);
    await frp.selectOption("#sim-template", "tshirt");
    await waitStatus(frp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await frp.locator("#sim-avatar").isChecked())) await frp.locator("#sim-avatar").check();
    if (!(await frp.locator("#sim-rig").isChecked())) await frp.locator("#sim-rig").check();
    await setNumber(frp, "sim-steps", 20);
    await frp.click("#btn-run-panel");
    await waitStatus(frp, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.joints && s.rig.joints.length === 13; }, 180000);
    const imported = await frp.evaluate((text) => window.__muslin.rigImportJson(text), dlIkJson.buf.toString("utf8"));
    const importedClip = imported.clips.find((c) => c.name === "v29clip");
    const importedSecond = imported.secondaryRig;
    const importOk = imported.ikHandles.length === 1 && imported.ikHandles[0].id === "ik_arm" && imported.ikHandles[0].iterations === 32 && importedClip && importedClip.timesS.join(",") === "0,0.25,0.5" && importedClip.easings.join(",") === "ease_in_out,ease_out,linear" && importedClip.tracks.some((t) => t.joint === 1 && t.translations.length === 3 && Math.abs(t.translations[1][1] - 0.02) < 1e-9) && importedSecond && importedSecond.clips.some((c) => c.name === "v29clip_short" && c.easings.join(",") === "ease_in_out,ease_out,linear");
    ok("browser rig export and re-import: glTF/GLB carry the eased, translated clip and the retargeted secondary clip, rig JSON keeps easings, translations and the secondary rig, and a fresh page imports it with no errors",
      gltfOk && jsonOk && importOk && ikErrors.length === 0 && frErrors.length === 0,
      `glTF ${dlIkGltf.buf.length} bytes animations [${gltfAnimNames.join(", ")}] secondary node ${secondaryNode}, v29clip spine rotation keys ${rotIn ? rotIn.count : 0} (output ${rotOut ? rotOut.count : 0}), translation channel ${Boolean(spineTransChannel)}; GLB ${dlIkGlb.buf.length} bytes; rig JSON ${dlIkJson.buf.length} bytes clips [${ikRigJson ? ikRigJson.clips.map((c) => c.name).join(", ") : "?"}], secondary clips [${jsonSecond ? jsonSecond.clips.map((c) => c.name).join(", ") : "?"}]; fresh page import ${importOk ? "ok" : "failed"} (errors ${ikErrors.length}/${frErrors.length})`);
    numbers.rigIkClips = {
      baseJoints: ikBase.rig.jointCount,
      ik: {
        handleId: ikHandle.id,
        joint: forearm.name,
        chainRoot: ikAdded.rig.joints[ikHandle.chainRoot].name,
        iterations: ikHandle.iterations,
        dragDeltaM: dragDelta,
        beforeErrorM: rep ? rep.beforeErrorM : null,
        afterErrorM: rep ? rep.afterErrorM : null,
        chainJoints: rep ? rep.chainJoints : null,
        clip: ikClip ? { name: ikClip.name, keys: ikClip.timesS.length, tracks: ikTrackJoints } : null,
      },
      clip: editedClip ? { name: editedClip.name, timesS: editedClip.timesS, easings: editedClip.easings, tracks: editedClip.tracks.map((t) => ({ joint: t.joint, keys: t.rotations.length, translations: t.translations.length })) } : null,
      retarget: secondClip ? { rigJoints: second.joints.length, clip: secondClip.name, timesS: secondClip.timesS, easings: secondClip.easings, tracks: secondClip.tracks.length } : null,
      gltf: { name: dlIkGltf.name, bytes: dlIkGltf.buf.length, animations: gltfAnimNames, v29clipSpineRotationKeys: rotIn ? rotIn.count : 0, secondaryNode },
      glb: { name: dlIkGlb.name, bytes: dlIkGlb.buf.length, animations: ikGlb ? ikGlb.animations.map((a) => a.name) : [] },
      rigJson: { name: dlIkJson.name, bytes: dlIkJson.buf.length },
      freshImport: importOk,
      pageErrors: ikErrors,
      freshPageErrors: frErrors,
    };
    await frCtx.close();
    await ikCtx.close();
  }

  // -------------------------------------------- v2.9.0 item 5: SVG <text> annotations and DXF ATTRIB/arrays
  section("v2.9.0 SVG <text> annotation export and DXF ATTRIB/array import");
  {
    const sgErrors = [];
    const { context: sgCtx, page: sgp } = await openFreshPage(browser, base, sgErrors);
    await sgp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await sgp.waitForTimeout(150);
    const fixture = path.resolve(here, "..", "..", "examples", "patterns", "cad_attrib_array.dxf");
    await sgp.setInputFiles("#file-pattern", fixture);
    const sgImp = await waitStatus(sgp, () => { const s = window.__muslin.status(); return s.patternOrigin === "file" && s.patternImport && s.patternImport.format === "dxf" && s.patternImport.piece_count === 9 && s.patternImport.annotation_count === 4; }, 120000);
    const rep = sgImp.patternImport;
    const names = (rep.annotations || []).map((a) => `${a.name}=${a.text}`).join(" | ");
    const importOk = rep.piece_count === 9 && rep.annotation_count === 4 && rep.annotations.some((a) => a.name === "PART" && a.text === "front & back panel" && a.layer === "NOTES" && Math.abs(a.position_mm[0] - 110) < 1e-6 && Math.abs(a.position_mm[1] - 110) < 1e-6) && rep.annotations.some((a) => a.name === "NOTES" && a.text === "Array note") && rep.approximations.length === 2 && rep.approximations.some((a) => /array 3x2/.test(a) && /6 instances/.test(a) && /column spacing 40\.00 mm/.test(a) && /row spacing 30\.00 mm/.test(a)) && rep.approximations.some((a) => /array 2x1/.test(a) && /column spacing 20\.00 mm/.test(a)) && rep.refusals.length === 0 && !rep.ignored_metadata.includes("DXF entity ATTRIB");
    const note = ((await sgp.locator("#pattern-import-note").textContent()) || "").replace(/\s+/g, " ").trim();
    ok("browser imports the ATTRIB + INSERT/MINSERT array DXF fixture: 9 pieces, 4 named annotations, 2 array approximations, 0 refusals", importOk && note.includes("4 annotations"), `${names}; approximations [${rep.approximations.join(" | ")}]; refusals [${rep.refusals.join(" | ")}]; note "${note.slice(0, 220)}"`);
    await sgp.locator('.tm-rail-btn[data-panel="export"]').click();
    await sgp.waitForTimeout(150);
    const svgControls = await sgp.evaluate(() => Boolean(document.getElementById("btn-export-pattern-svg")));
    const dlPatSvg = await grabDownload(sgp, () => sgp.click("#btn-export-pattern-svg"));
    const svgText = dlPatSvg.buf.toString("utf8");
    const textCount = (svgText.match(/<text class="muslin-annotation"/g) || []).length;
    const svgOk = svgControls && dlPatSvg.name === "imported-pattern.svg" && svgText.includes('<g id="annotations"') && textCount === 4 && svgText.includes('data-annotation-name="PART"') && svgText.includes("front &amp; back panel</text>") && svgText.includes('data-layer="NOTES"') && /x="110" y="110"/.test(svgText);
    ok("browser pattern SVG export writes real <text> annotations for the imported ATTRIB/TEXT annotations with escaped content", svgOk, `file ${dlPatSvg.name} ${dlPatSvg.buf.length} bytes, <text class="muslin-annotation"> elements ${textCount}, has group ${svgText.includes('<g id="annotations"')}`);
    await sgp.screenshot({ path: path.join(CHECKS, "desktop-svg-annotations-1440.png") });
    numbers.svgAnnotations = { fixture: "cad_attrib_array.dxf", pieces: rep.piece_count, annotations: rep.annotations, approximationCount: rep.approximations.length, approximations: rep.approximations, refusals: rep.refusals, patternImportNote: note, svg: { name: dlPatSvg.name, bytes: dlPatSvg.buf.length, textElements: textCount }, pageErrors: sgErrors };
    ok("SVG annotation check: page has no console errors", sgErrors.length === 0, sgErrors.join(" | "));
    await sgCtx.close();
  }

  // -------------------------------------------- v2.9.0 item 4: skin weight painting
  section("v2.9.0 browser skin weight painting (pick joint, falloff brush, deformed pose preview, rig JSON + glTF skin)");
  {
    const skErrors = [];
    const { context: skCtx, page: skp } = await openFreshPage(browser, base, skErrors);
    await skp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await skp.waitForTimeout(150);
    await skp.selectOption("#sim-template", "tshirt");
    await waitStatus(skp, () => { const s = window.__muslin.status(); return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4; });
    if (!(await skp.locator("#sim-avatar").isChecked())) await skp.locator("#sim-avatar").check();
    if (!(await skp.locator("#sim-rig").isChecked())) await skp.locator("#sim-rig").check();
    await setNumber(skp, "sim-steps", 20);
    await skp.click("#btn-run-panel");
    const skBase = await waitStatus(skp, () => { const s = window.__muslin.status(); return s.result && s.rig && s.rig.joints && s.rig.joints.length === 13; }, 180000);
    await skp.click('.tm-view-tab[data-view="3d"]');
    await skp.waitForTimeout(250);
    const skControls = await skp.evaluate(() => Boolean(document.getElementById("rig-paint-joint") && document.getElementById("rig-paint-radius") && document.getElementById("rig-paint-strength") && document.getElementById("rig-paint-falloff") && document.getElementById("rig-paint-mode") && document.getElementById("rig-pose-enabled") && document.getElementById("btn-rig-reset-weights") && document.getElementById("btn-rig-undo-weights")));
    await skp.selectOption("#rig-paint-joint", "left_upper_arm");
    await skp.fill("#rig-paint-radius", "0.12");
    await skp.fill("#rig-paint-strength", "0.7");
    await skp.selectOption("#rig-paint-falloff", "smooth");
    await skp.waitForTimeout(120);
    const probe = await skp.evaluate(() => window.__muslin.rigPaintProbe("left_upper_arm"));
    const weightsBefore = await skp.evaluate(() => window.__muslin.rigSkinWeights("left_upper_arm"));
    await skp.locator("#rig-paint-mode").scrollIntoViewIfNeeded();
    await skp.locator("#rig-paint-mode").check();
    await skp.waitForTimeout(120);
    const px = Math.round(probe.css.x), py = Math.round(probe.css.y);
    await skp.mouse.move(px, py);
    await skp.mouse.down();
    await skp.mouse.move(px + 12, py - 6, { steps: 4 });
    await skp.mouse.up();
    const skAfter = await waitStatus(skp, () => window.__muslin.rigSkinState().strokes > 0, 60000);
    const skState = await skp.evaluate(() => window.__muslin.rigSkinState());
    const weightsAfter = await skp.evaluate(() => window.__muslin.rigSkinWeights("left_upper_arm"));
    let changed = 0, maxDelta = 0;
    for (let i = 0; i < weightsAfter.weights.length; i++) {
      const d = Math.abs(weightsAfter.weights[i] - weightsBefore.weights[i]);
      if (d > 1e-7) changed++;
      if (d > maxDelta) maxDelta = d;
    }
    const probeBefore = weightsBefore.weights[probe.vertex] || 0;
    const probeAfter = weightsAfter.weights[probe.vertex] || 0;
    const baseJoints = skBase.rig.joints.length;
    // Deformed pose preview: rotate the painted joint 45 deg about Z.
    await skp.locator("#rig-pose-enabled").scrollIntoViewIfNeeded();
    await skp.locator("#rig-pose-enabled").check();
    await waitStatus(skp, () => window.__muslin.rigSkinState().poseActive === true, 60000);
    const poseState = await skp.evaluate(() => window.__muslin.rigSkinState());
    const poseSnap = await skp.evaluate(() => ({ pose: window.__muslin.poseSnapshot(), base: window.__muslin.positionsSnapshot() }));
    let poseMoved = 0, poseMax = 0;
    for (let i = 0; i < poseSnap.pose.length; i += 3) {
      const d = Math.hypot(poseSnap.pose[i] - poseSnap.base[i], poseSnap.pose[i + 1] - poseSnap.base[i + 1], poseSnap.pose[i + 2] - poseSnap.base[i + 2]);
      if (d > 1e-6) poseMoved++;
      if (d > poseMax) poseMax = d;
    }
    await skp.locator("#rig-pose-enabled").uncheck();
    await skp.waitForTimeout(100);
    // Export rigged glTF, GLB and rig JSON through the Export panel.
    await skp.locator('.tm-rail-btn[data-panel="export"]').click();
    await skp.waitForTimeout(150);
    const dlSkGltf = await grabDownload(skp, () => skp.click("#btn-export-rig-gltf"));
    const dlSkGlb = await grabDownload(skp, () => skp.click("#btn-export-rig-glb"));
    const dlSkJson = await grabDownload(skp, () => skp.click("#btn-export-rig-json"));
    const skGltf = JSON.parse(dlSkGltf.buf.toString("utf8"));
    const skJson = JSON.parse(dlSkJson.buf.toString("utf8"));
    let skGlb = null;
    if (dlSkGlb.buf.length > 20 && dlSkGlb.buf.subarray(0, 4).toString("latin1") === "glTF") {
      const jsonLen = dlSkGlb.buf.readUInt32LE(12);
      try { skGlb = JSON.parse(dlSkGlb.buf.subarray(20, 20 + jsonLen).toString("utf8")); } catch (e) {}
    }
    const attrs = skGltf.meshes[0].primitives[0].attributes;
    const wAcc = skGltf.accessors[attrs.WEIGHTS_0];
    const jAcc = skGltf.accessors[attrs.JOINTS_0];
    const wView = skGltf.bufferViews[wAcc.bufferView];
    const jView = skGltf.bufferViews[jAcc.bufferView];
    const bin = Buffer.from(skGltf.buffers[0].uri.split(",")[1], "base64");
    const wOff = (wView.byteOffset || 0) + (wAcc.byteOffset || 0);
    const jOff = (jView.byteOffset || 0) + (jAcc.byteOffset || 0);
    const nVerts = skJson.vertex_weights.length;
    let weightSumMin = Infinity, weightSumMax = -Infinity, maxWeightErr = 0, maxJointErr = 0, paintedInGltf = 0;
    const jointIndex = skJson.joints.findIndex((j) => j.name === "left_upper_arm");
    for (let v = 0; v < nVerts; v++) {
      let sum = 0;
      for (let s = 0; s < 4; s++) {
        const actual = bin.readFloatLE(wOff + (v * 4 + s) * 4);
        const expected = skJson.vertex_weights[v][s];
        sum += actual;
        maxWeightErr = Math.max(maxWeightErr, Math.abs(actual - expected));
        const jActual = bin.readUInt16LE(jOff + (v * 4 + s) * 2);
        maxJointErr = Math.max(maxJointErr, Math.abs(jActual - skJson.vertex_joints[v][s]));
        if (jActual === jointIndex && actual > 0) paintedInGltf++;
      }
      weightSumMin = Math.min(weightSumMin, sum);
      weightSumMax = Math.max(weightSumMax, sum);
    }
    let jsonColumnErr = 0;
    for (let v = 0; v < nVerts; v++) {
      let w = 0;
      for (let s = 0; s < 4; s++) if (skJson.vertex_joints[v][s] === jointIndex) w += skJson.vertex_weights[v][s];
      jsonColumnErr = Math.max(jsonColumnErr, Math.abs(w - weightsAfter.weights[v]));
    }
    const skinPaintOk = skControls && skBase.result.particles === nVerts && skState.report && skState.report.affectedVertices > 0 && skState.report.maxWeightDelta > 0.01 && changed > 0 && maxDelta >= skState.report.maxWeightDelta - 1e-4 && probeAfter > probeBefore + 0.05 && /Painted/i.test(skAfter.rigEditMessage || "") && poseState.pose && poseMoved > 0 && poseMax > 0.001 && Math.abs(poseState.pose.maxDisplacementM - poseMax) < 1e-3 && maxWeightErr < 1e-5 && maxJointErr === 0 && jsonColumnErr < 1e-6 && weightSumMin > 0.99 && weightSumMax < 1.01 && skGlb && skGlb.meshes[0].primitives[0].attributes.WEIGHTS_0 !== undefined && dlSkGlb.buf.length > 50000 && dlSkJson.buf.length > 20000 && skErrors.length === 0;
    ok("browser skin weight painting: pick a joint, paint with a falloff brush on the 3D cloth, see the deformed pose preview, and keep the weights in rig JSON and the glTF/GLB skin", skinPaintOk, `joint left_upper_arm, probe vertex ${probe.vertex} weight ${probeBefore.toFixed(4)} -> ${probeAfter.toFixed(4)}, changed ${changed} vertices, max delta ${maxDelta.toFixed(4)}, report ${skState.report ? skState.report.affectedVertices + " vertices / max " + Number(skState.report.maxWeightDelta).toFixed(4) : "none"}; pose ${poseState.pose ? poseState.pose.jointName + " " + poseState.pose.angleDeg + " deg, " + poseState.pose.movedVertices + " vertices, max " + (poseState.pose.maxDisplacementM * 1000).toFixed(2) + " mm" : "none"}; rig JSON ${dlSkJson.buf.length} bytes ${nVerts} vertices column err ${jsonColumnErr.toExponential(1)}; glTF ${dlSkGltf.buf.length} bytes weights max err ${maxWeightErr.toExponential(1)}, joints max err ${maxJointErr}, weight sums ${weightSumMin.toFixed(4)}..${weightSumMax.toFixed(4)}, glb ${dlSkGlb.buf.length} bytes; errors ${skErrors.length}`);
    // Undo stroke restores the pre-paint weights; paint again then Reset restores generated weights.
    await skp.locator('.tm-rail-btn[data-panel="pattern"]').click();
    await skp.waitForTimeout(150);
    await skp.locator("#btn-rig-undo-weights").scrollIntoViewIfNeeded();
    await skp.click("#btn-rig-undo-weights");
    await waitStatus(skp, () => { const r = window.__muslin.rigSkinState().report; return r && r.restored === true; }, 60000);
    const weightsUndo = await skp.evaluate(() => window.__muslin.rigSkinWeights("left_upper_arm"));
    let undoErr = 0;
    for (let i = 0; i < nVerts; i++) undoErr = Math.max(undoErr, Math.abs(weightsUndo.weights[i] - weightsBefore.weights[i]));
    await skp.locator("#rig-paint-mode").scrollIntoViewIfNeeded();
    if (!(await skp.locator("#rig-paint-mode").isChecked())) await skp.locator("#rig-paint-mode").check();
    await skp.waitForTimeout(100);
    await skp.mouse.move(px, py);
    await skp.mouse.down();
    await skp.mouse.move(px + 10, py - 5, { steps: 3 });
    await skp.mouse.up();
    await waitStatus(skp, () => window.__muslin.rigSkinState().strokes >= 2, 60000);
    await skp.locator("#rig-paint-mode").uncheck();
    await skp.locator("#btn-rig-reset-weights").scrollIntoViewIfNeeded();
    await skp.click("#btn-rig-reset-weights");
    await waitStatus(skp, () => { const r = window.__muslin.rigSkinState().report; return r && r.reset === true; }, 60000);
    const weightsReset = await skp.evaluate(() => window.__muslin.rigSkinWeights("left_upper_arm"));
    let resetErr = 0;
    for (let i = 0; i < nVerts; i++) resetErr = Math.max(resetErr, Math.abs(weightsReset.weights[i] - weightsBefore.weights[i]));
    ok("browser skin weight painting: Undo stroke restores the pre-stroke weights and Reset weights returns the generated weights",
      undoErr < 1e-6 && resetErr < 1e-6 && skErrors.length === 0,
      `undo weights max err ${undoErr.toExponential(1)}; reset max err ${resetErr.toExponential(1)}; page errors ${skErrors.length}`);
    await skp.screenshot({ path: path.join(CHECKS, "v29-skin-weights-1440.png") });
    numbers.skinWeights = {
      baseJoints, vertexCount: nVerts, probe: { joint: "left_upper_arm", vertex: probe.vertex, before: probeBefore, after: probeAfter },
      changed, maxDelta, report: skState.report, pose: poseState.pose, gltf: { bytes: dlSkGltf.buf.length, weightsMaxErr: maxWeightErr, jointsMaxErr: maxJointErr, weightSumMin, weightSumMax, paintedInGltf },
      glbBytes: dlSkGlb.buf.length, rigJsonBytes: dlSkJson.buf.length, undoErr, resetErr, pageErrors: skErrors,
    };
    await skCtx.close();
  }

  const report = {
    generatedAt: new Date().toISOString(),
    userAgent: await (async () => { const c = await browser.newContext(); const p = await c.newPage(); const ua = await p.evaluate(() => navigator.userAgent); await c.close(); return ua; })(),
    passed: results.length - failed,
    failed,
    total: results.length,
    numbers,
    results,
  };
  fs.writeFileSync(path.join(CHECKS, "report.json"), JSON.stringify(report, null, 2) + "\n");
  console.log(`\n${results.length - failed}/${results.length} checks passed${failed ? ", " + failed + " FAILED" : ""}. Report: web/checks/report.json`);
  process.exitCode = failed ? 1 : 0;
} finally {
  await browser.close();
  server.close();
  fs.rmSync(TMP, { recursive: true, force: true });
}
