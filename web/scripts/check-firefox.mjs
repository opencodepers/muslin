#!/usr/bin/env node
// Firefox browser evidence for Muslin Web.
//
// Serves web/dist, opens the app in headless Playwright Firefox, waits for the real core
// simulation, and records what this browser actually did: core/fabric/avatar data from
// the core ABI, a core-baked texture preview, collision overlay, avatar import and the
// validation count. Writes web/checks/firefox-report.json and a screenshot in
// docs/measurements/audit-firefox-web.png. It records WebGL availability honestly; if
// the headless environment cannot create a WebGL context, the report says so instead of
// claiming the 3D view ran.
//
// Run: node web/scripts/check-firefox.mjs
// (needs `npx playwright install firefox`; in a minimal container Firefox also needs
// its shared libraries and `PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS=1`)

import { firefox } from "playwright";
import { startServer } from "./serve-web.mjs";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const CHECKS = path.resolve(here, "..", "checks");
const MEASURE = path.resolve(here, "..", "..", "docs", "measurements");
fs.mkdirSync(CHECKS, { recursive: true });
fs.mkdirSync(MEASURE, { recursive: true });

const { server, port } = await startServer(0);
const base = `http://127.0.0.1:${port}/`;
const browser = await firefox.launch({
  headless: true,
  firefoxUserPrefs: { "webgl.force-enabled": true, "webgl.disabled": false },
});
const errors = [];
const warnings = [];
let failed = 0;
const checks = [];
function ok(name, pass, detail = "") {
  if (!pass) failed++;
  checks.push({ name, ok: Boolean(pass), detail: String(detail) });
  console.log(`${pass ? "ok  " : "FAIL"} ${name}${detail ? "  [" + detail + "]" : ""}`);
}
try {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  page.on("console", (m) => {
    if (m.type() === "error") errors.push("console: " + m.text().replace(/\s+/g, " ").slice(0, 200));
    if (m.type() === "warning") warnings.push(m.text().replace(/\s+/g, " ").slice(0, 200));
  });
  page.on("pageerror", (e) => errors.push("pageerror: " + String(e.message).slice(0, 200)));
  await page.goto(base, { waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready && window.__muslin.status().hasResult, null, { timeout: 120000 });
  const s0 = await page.evaluate(() => window.__muslin.status());
  const gl = await page.evaluate(() => {
    const probe = (kind) => {
      const c = document.createElement("canvas");
      let statusMessage = "";
      c.addEventListener("webglcontextcreationerror", (e) => { statusMessage = e.statusMessage || "webglcontextcreationerror with empty statusMessage"; });
      const g = c.getContext(kind);
      if (!g) return { ok: false, kind, error: statusMessage || "getContext returned null" };
      const ext = g.getExtension("WEBGL_debug_renderer_info");
      return { ok: true, kind, version: g.getParameter(g.VERSION), renderer: ext ? g.getParameter(ext.UNMASKED_RENDERER_WEBGL) : g.getParameter(g.RENDERER), vendor: ext ? g.getParameter(ext.UNMASKED_VENDOR_WEBGL) : g.getParameter(g.VENDOR) };
    };
    const gl2 = probe("webgl2");
    if (gl2.ok) return gl2;
    const gl1 = probe("webgl");
    if (gl1.ok) return gl1;
    return { ok: false, kind: "webgl2 then webgl", attempts: [gl2, gl1], error: gl2.error };
  });
  ok("Firefox loads the app and runs the core simulation", s0.ready && s0.hasResult && s0.result && s0.result.particles > 0 && s0.result.triangles > 0,
    `${s0.coreVersion}, ${s0.result ? `${s0.result.steps} steps, ${s0.result.particles} particles, ${s0.result.triangles} triangles` : "no result"}`);
  ok("Firefox renders the 20 core fabric swatches and loads the core-baked texture preview",
    s0.fabrics === 20 && (await page.locator(".tm-swatch").count()) === 20 && s0.fabricPreviewLoaded === true,
    `fabrics ${s0.fabrics}, swatches ${await page.locator(".tm-swatch").count()}, preview ${s0.fabricPreviewLoaded}`);
  ok("Firefox gets 3 avatar sizes and 4 poses from the core enums", s0.bodySizes === 3 && s0.bodyPoses === 4,
    `sizes ${s0.bodySizes}, poses ${s0.bodyPoses}`);
  ok("Firefox reports the core validation error count in the status bar",
    (await page.locator("#status-validation").textContent()).trim() === `${s0.validationCount} validation error(s)`,
    `count ${s0.validationCount}`);
  await page.locator('.tm-swatch[data-fabric="denim"]').click();
  await page.selectOption("#fabric-preview-pattern", "denim_twill");
  await page.waitForTimeout(500);
  const sSw = await page.evaluate(() => window.__muslin.status());
  ok("Firefox changes fabric and paint pattern from the swatch and reloads the preview",
    sSw.fabric === "denim" && sSw.fabricPattern === "denim_twill" && sSw.fabricPreviewLoaded === true,
    `${sSw.fabric}, ${sSw.fabricPattern}`);
  const sewText = (await page.locator("#sew-preview").textContent()) || "";
  ok("Firefox shows the seam length preview and the absorber picker before a relation is added",
    /Seam A [0-9.]+ mm · Seam B [0-9.]+ mm · difference/.test(sewText) && (await page.locator("#sew-ease option").count()) === 5,
    sewText.replace(/\s+/g, " ").slice(0, 140));
  // Collision overlay.
  await page.locator('.tm-rail-btn[data-panel="views"]').click();
  await page.waitForTimeout(150);
  const offBefore = await page.evaluate(() => window.__muslin.status().showCollision);
  await page.locator("#view-collision").check();
  await page.waitForTimeout(600);
  const sCol = await page.evaluate(() => ({ status: window.__muslin.status(), panel: document.getElementById("collision-readout-panel")?.textContent || "" }));
  ok("Firefox toggles the collision overlay off->on and reads contact pairs from the core",
    offBefore === false && sCol.status.showCollision === true && sCol.status.collision && Number.isFinite(sCol.status.collision.contactPairs),
    sCol.status.collision
      ? `pairs ${sCol.status.collision.contactPairs}, deepest ${sCol.status.collision.maxDepthMm.toFixed(2)} mm, ${sCol.status.collision.elapsedMs.toFixed(2)} ms, frame ${sCol.status.collision.frame + 1}/${sCol.status.collision.frameCount}`
      : sCol.panel);
  // Avatar import.
  await page.locator('.tm-rail-btn[data-panel="pattern"]').click();
  await page.waitForTimeout(150);
  await page.selectOption("#sim-body-size", "l");
  await page.selectOption("#sim-body-pose", "t_pose");
  await page.setInputFiles("#avatar-file", path.resolve(here, "..", "..", "examples", "avatar-body.obj"));
  await page.waitForTimeout(600);
  const sAv = await page.evaluate(() => window.__muslin.status());
  ok("Firefox imports an OBJ avatar through the core importer and stores the summary",
    sAv.importedAvatar && sAv.importedAvatar.vertices > 0 && sAv.importedAvatar.triangles > 0 && sAv.bodySize === "l" && sAv.bodyPose === "t_pose",
    sAv.importedAvatar ? `${sAv.importedAvatar.name}: ${sAv.importedAvatar.vertices} vertices, ${sAv.importedAvatar.triangles} triangles (${sAv.importedAvatar.sourceFormat})` : "none");
  ok("Firefox page has no console or page errors", errors.length === 0, errors.join(" | "));
  await page.screenshot({ path: path.join(MEASURE, "audit-firefox-web.png") });
  const report = {
    generatedAt: new Date().toISOString(),
    browser: "Firefox (Playwright headless)",
    userAgent: await page.evaluate(() => navigator.userAgent),
    coreVersion: s0.coreVersion,
    backend: s0.backend,
    webgl: gl,
    appBackendLabel: s0.backend,
    webglNote: gl.ok ? `WebGL context created (${gl.kind}, ${gl.version}, ${gl.renderer})` : `WebGL context could not be created in this headless environment: ${gl.error}; the 3D WebGL view was not exercised; the 2D pattern view, simulation, validation, swatches, texture preview, seam preview, collision data and avatar import were checked.`,
    checks,
    passed: checks.length - failed,
    failed,
    consoleErrors: errors,
    consoleWarnings: warnings.slice(0, 5),
  };
  fs.writeFileSync(path.join(CHECKS, "firefox-report.json"), JSON.stringify(report, null, 2) + "\n");
  console.log(`\n${checks.length - failed}/${checks.length} Firefox checks passed${failed ? ", " + failed + " FAILED" : ""}. Report: web/checks/firefox-report.json`);
  if (failed) process.exitCode = 1;
} finally {
  await browser.close();
  server.close();
}
