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
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const CHECKS = path.resolve(here, "..", "checks");
fs.mkdirSync(CHECKS, { recursive: true });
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

async function layoutScan(page) {
  return page.evaluate(() => {
    const w = window.innerWidth;
    const bad = [];
    const skip = ".sr-only, svg, option, select, input, textarea, script, style";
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

async function waitStatus(page, predicate, timeout = 120000) {
  await page.waitForFunction(predicate, null, { timeout });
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

  const st0 = await waitStatus(page, () => window.__muslin.status().hasResult && window.__muslin.status().result.steps > 0);
  const px0 = await page.evaluate(() => window.__muslin.renderNow());
  const statusLine = await page.locator("#status-line").innerText();
  numbers.boot = {
    core: st0.coreVersion, wasmBytes: st0.wasmBytes, backend: st0.backend, template: st0.template,
    steps: st0.result.steps, particles: st0.result.particles, triangles: st0.result.triangles,
    wallMs: Math.round(st0.lastMs), simulatedTimeS: st0.result.simulatedTimeS, summary: st0.result.summary,
  };
  ok("boots with muslin-core in WebAssembly and WebGL", st0.ready && st0.coreVersion === "2.1.0" && st0.wasmBytes > 400000 && /WebGL [12]/.test(st0.backend),
    `core ${st0.coreVersion}, wasm ${(st0.wasmBytes / 1024).toFixed(0)} KB, ${st0.backend}`);
  ok("opening drape pattern comes from the core template", st0.template === "drape" && st0.pattern && st0.pattern.pieces >= 2 && st0.pattern.sewing >= 1,
    `${st0.pattern.pieces} pieces, ${st0.pattern.sewing} sewing relations`);
  ok("opening simulation ran the real solver with a real step count and timing", st0.result.steps === 60 && st0.result.particles > 100 && st0.result.triangles > 100 && st0.lastMs > 0 && st0.result.simulatedTimeS > 0,
    `${st0.result.steps} steps, ${st0.result.particles} particles, ${st0.result.triangles} triangles, ${st0.lastMs.toFixed(0)} ms, ${st0.result.simulatedTimeS.toFixed(3)} s simulated`);
  ok("summary is populated by the core (stretch, stitch gap, area, mass)", Number.isFinite(st0.result.summary.stretch_error_max_ratio) && Number.isFinite(st0.result.summary.stitch_gap_max_mm) && st0.result.summary.total_area_m2 > 0 && st0.result.summary.fabric_mass_kg > 0,
    `area ${st0.result.summary.total_area_m2.toFixed(3)} m², mass ${st0.result.summary.fabric_mass_kg.toFixed(3)} kg, stretch max ${st0.result.summary.stretch_error_max_ratio.toFixed(4)}, stitch gap max ${st0.result.summary.stitch_gap_max_mm.toFixed(2)} mm`);
  ok("status line names solver version, pattern, simulation, renderer and limits", /Muslin core 2\.1\.0 \(wasm32\)/.test(statusLine) && /pattern drape/.test(statusLine) && /simulation 60 steps/.test(statusLine) && /ms/.test(statusLine) && /renderer WebGL [12]/.test(statusLine) && /limits:/.test(statusLine),
    statusLine.replace(/\s+/g, " ").slice(0, 200));
  ok("3D drape viewport renders real cloth triangles", px0 && px0.mode === "3d" && px0.mean > 10 && px0.bright > 50 && px0.warm > 50,
    `mean ${px0.mean.toFixed(2)}, bright ${px0.bright}, warm fabric ${px0.warm} of ${Math.round(px0.width * px0.height / Math.max(1, Math.floor((px0.width * px0.height) / 20000)))} samples`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-dark-1440.png") });

  // orbit drag
  const cam0 = await page.evaluate(() => window.__muslin.status().camera);
  const box = await page.locator("#viewport3d").boundingBox();
  await page.mouse.move(box.x + box.width * 0.45, box.y + box.height * 0.5);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.58, box.y + box.height * 0.56, { steps: 6 });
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
  ok("theme toggles dark and light Primer colours", theme === "light" && lightColors.body !== "rgb(13, 17, 23)" && lightColors.fg !== "rgb(230, 237, 243)",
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
  ok("simulation JSON is the core's SimulationResult with the real steps", dlRes.name === "tshirt.sim.json" && resJson && resJson.muslin_version === "2.1.0" && resJson.summary && resJson.summary.step_count === 10 && Array.isArray(resJson.positions_m) && resJson.positions_m.length === st10.result.particles,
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
    `scrollWidth ${layP.scrollWidth}/${layP.innerWidth}, issues ${layP.bad.join("; ") || "none"}`);
  await phone.click('.tm-view-tab[data-view="2d"]');
  await phone.waitForTimeout(200);
  const p2d = await phone.evaluate(() => window.__muslin.renderNow());
  await setTheme(phone, "light");
  await phone.waitForTimeout(150);
  await phone.screenshot({ path: path.join(CHECKS, "phone-light-390.png") });
  const layP2 = await layoutScan(phone);
  ok("phone: 2D pattern view draws and light theme keeps the layout", p2d.drawn > 1500 && layP2.scrollWidth <= layP2.innerWidth && layP2.bad.length === 0,
    `2D drawn ${p2d.drawn}, scrollWidth ${layP2.scrollWidth}`);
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

  numbers.wasmBytes = st0.wasmBytes;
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
