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

  numbers.editor = {
    template: "ensemble", pieceId, pleatId: pleat0.id, pleatWidthFrom: pleat0.width_mm, pleatWidthTo: newWidth,
    dartLine: firstDart.line, dartIntakeMm: intakeNow ? intakeNow.intakeMm : null,
    notchId: keepNotch ? keepNotch.id : null, notchKind: keepNotch ? keepNotch.kind : null,
    segmentsBefore: segCount0, segmentsAfterSplit: segCount1, pieceName: st.pattern.pieceNames[0],
    undoDepth: st.undoDepth,
  };
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-1440.png") });

  // Save .muslin, reload the page and open the file again.
  const dlMuslin = await grabDownload(page, () => page.click("#btn-save-muslin"));
  let savedMuslin = null;
  try { savedMuslin = JSON.parse(dlMuslin.buf.toString("utf8")); } catch (err) { savedMuslin = null; }
  const savedNames = savedMuslin && Array.isArray(savedMuslin.pieces) ? savedMuslin.pieces.map((pc) => pc.name) : [];
  ok("Save .muslin writes the edited pattern document from the core", dlMuslin.name.endsWith(".muslin") && savedMuslin !== null && Array.isArray(savedMuslin.pieces) && savedMuslin.pieces.length === st.pattern.pieceIds.length && savedNames.includes("Front edited"),
    `${dlMuslin.name}, ${dlMuslin.buf.length} bytes, ${savedMuslin ? savedMuslin.pieces.length : 0} pieces (page has ${st.pattern.pieceIds.length}), names ${savedNames.join(", ")}`);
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
  ok(".muslin open after a page reload restores the edits (pleat width, dart intake, notch, piece name)",
    rPleat && Math.abs(Number(rPleat.width_mm) - newWidth) < 1e-6 && rDart && Math.abs(rDart.intakeMm - 18.5) < 0.4 && rNotch && rNotch.kind === "double"
      && stReloaded.pattern.pieceNames[0] === "Front edited" && stReloaded.undoDepth === 0,
    `pleat ${rPleat ? rPleat.width_mm : "?"} mm, dart intake ${rDart ? rDart.intakeMm.toFixed(1) : "?"} mm, notch ${rNotch ? rNotch.id + " " + rNotch.kind : "?"}, piece "${stReloaded.pattern.pieceNames[0]}", undo ${stReloaded.undoDepth}`);
  await page.screenshot({ path: path.join(CHECKS, "desktop-editor-reloaded-1440.png") });
  await page.click('.tm-rail-btn[data-panel="pattern"]');
  await setNumber(page, "sim-steps", 20);
  await page.click("#btn-run-panel");
  const stLoadedRun = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.hasResult && s.simPath === "worker" && s.result && s.result.steps === 20 && /Web Worker/.test(s.message) && document.getElementById("busy-msg").hidden;
  }, 180000);
  ok("the loaded .muslin pattern drapes in the worker solver", stLoadedRun.result.steps === 20 && stLoadedRun.result.pieces === savedMuslin.pieces.length && stLoadedRun.result.particles > 50,
    `${stLoadedRun.result.steps} steps, ${stLoadedRun.result.particles} particles, ${stLoadedRun.result.pieces} pieces, ${stLoadedRun.lastMs.toFixed(0)} ms`);
  numbers.muslinRoundTrip = { file: dlMuslin.name, bytes: dlMuslin.buf.length, restoredPleatWidth: rPleat ? Number(rPleat.width_mm) : null, restoredDartIntake: rDart ? Number(rDart.intakeMm.toFixed(2)) : null, restoredNotch: rNotch ? rNotch.kind : null, workerSteps: stLoadedRun.result.steps };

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
