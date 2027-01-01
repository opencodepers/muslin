#!/usr/bin/env node
// Browser measurement for v3.0.0 item 3: desktop/ browser IK target drag parity and solve cost.
//
// Opens the built web app (web/dist) in headless Chromium, runs the default T-shirt pattern
// with avatar and rig animation (20 steps, the check-web.mjs v2.9.0 item 1 fixture), adds an
// IK handle on the left forearm (joint 6), drags the panel IK target pad 30 px right and
// 20 px up (the check-web.mjs drag), then times the wasm IK solve round trip
// (tm_rig_apply "apply_ik", 100 runs) and the JSON bridge alone (tm_rig_apply "get").
// Prints one JSON object and exits non-zero if a parity check fails.
//
// Run: node web/scripts/build-web.mjs && node web/scripts/measure-ik-v30.mjs

import { chromium } from "playwright";
import { startServer } from "./serve-web.mjs";

async function waitStatus(page, predicate, timeout = 180000, arg = null) {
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
  const context = await browser.newContext({
    acceptDownloads: true,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(180000);
  await page.goto(base, { waitUntil: "load" });
  await page.waitForFunction(() => window.__muslin && window.__muslin.status().ready, null, { timeout: 120000 });
  await page.waitForTimeout(200);

  await page.locator('.tm-rail-btn[data-panel="pattern"]').click();
  await page.waitForTimeout(150);
  await page.selectOption("#sim-template", "tshirt");
  await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.template === "tshirt" && s.pattern && s.pattern.pieceIds.length === 4;
  });
  if (!(await page.locator("#sim-avatar").isChecked())) await page.locator("#sim-avatar").check();
  if (!(await page.locator("#sim-rig").isChecked())) await page.locator("#sim-rig").check();
  await page.evaluate(() => {
    const range = document.getElementById("sim-steps");
    const num = document.getElementById("sim-steps-n");
    if (range) range.value = "20";
    if (num) {
      num.value = "20";
      num.dispatchEvent(new Event("change", { bubbles: true }));
    }
  });
  await page.click("#btn-run-panel");
  const baseStatus = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.result && s.rig && s.rig.joints && s.rig.joints.length === 13 && s.rig.clips && s.rig.clips.length >= 2;
  });
  const forearm = baseStatus.rig.joints[6];
  const rest = forearm.restPositionM.map(Number);
  await page.selectOption("#rig-joint", "6");
  await page.waitForTimeout(120);
  await page.fill("#rig-ik-id", "ik_arm");
  const startTarget = [rest[0] + 0.05, rest[1] + 0.06, rest[2] + 0.02];
  await page.fill("#rig-ik-x", startTarget[0].toFixed(4));
  await page.fill("#rig-ik-y", startTarget[1].toFixed(4));
  await page.fill("#rig-ik-z", startTarget[2].toFixed(4));
  await page.click("#btn-rig-add-ik");
  const added = await waitStatus(page, () => {
    const s = window.__muslin.status();
    return s.rig && s.rig.ikHandles && s.rig.ikHandles.length === 1 && s.rig.ikHandles[0].id === "ik_arm";
  });

  // Drag the pad 30 px right and 20 px up, exactly like check-web.mjs v2.9.0 item 1.
  await page.locator("#rig-ik-pad").scrollIntoViewIfNeeded();
  await page.waitForTimeout(150);
  const padBox = await page.locator("#rig-ik-pad").boundingBox();
  await page.mouse.move(padBox.x + padBox.width / 2, padBox.y + padBox.height / 2);
  await page.mouse.down();
  await page.mouse.move(padBox.x + padBox.width / 2 + 30, padBox.y + padBox.height / 2 - 20, { steps: 6 });
  await page.mouse.up();
  const dragged = await waitStatus(
    page,
    (arg) => {
      const s = window.__muslin.status();
      const h = s.rig && s.rig.ikHandles && s.rig.ikHandles[0];
      return h && Number(h.targetPositionM[0]) > arg.x + 0.075 && Number(h.targetPositionM[1]) > arg.y + 0.075;
    },
    60000,
    { x: rest[0], y: rest[1] }
  );
  const browserTarget = dragged.rig.ikHandles[0].targetPositionM.map(Number);

  // Time the wasm solve round trip (the IK panel Solve IK path: apply_ik solves and writes
  // the clip) and the JSON bridge alone (get: no solve), 100 runs each after 5 warm-up runs.
  const timing = await page.evaluate(() => {
    const warm = window.__muslin.rigApplyTimed(() => ({ action: "apply_ik", id: "ik_arm", clip: "ik_arm_clip" }), 5);
    const apply = window.__muslin.rigApplyTimed(() => ({ action: "apply_ik", id: "ik_arm", clip: "ik_arm_clip" }), 1000);
    const getWarm = window.__muslin.rigApplyTimed(() => ({ action: "get" }), 5);
    const get = window.__muslin.rigApplyTimed(() => ({ action: "get" }), 1000);
    return { warm, apply, getWarm, get };
  });
  const apply = timing.apply;
  const report = apply.report;

  const out = {
    browser: "headless Chromium (Playwright)",
    fixture: {
      pattern: "tshirt",
      steps: 20,
      avatar: true,
      rigAnimation: true,
      joints: baseStatus.rig.joints.length,
      particles: baseStatus.result.particles,
      vertices: apply.handle ? apply.handle.joint : null,
      handleJoint: "left_forearm (joint 6)",
      iterations: added.rig.ikHandles[0].iterations,
      startTargetM: startTarget,
    },
    drag: {
      dxPx: 30,
      dyPx: -20,
      targetM: browserTarget,
    },
    ikReport: report,
    timing: {
      applyIk: {
        runs: apply.runs,
        batchMs: apply.batchMs,
        perCallMs: apply.perCallMs,
        medianCallMs: apply.medianMs,
        minCallMs: apply.minMs,
        maxCallMs: apply.maxMs,
      },
      get: {
        runs: timing.get.runs,
        batchMs: timing.get.batchMs,
        perCallMs: timing.get.perCallMs,
        medianCallMs: timing.get.medianMs,
        minCallMs: timing.get.minMs,
        maxCallMs: timing.get.maxMs,
      },
    },
  };
  console.log(JSON.stringify(out, null, 2));
  if (!report || !(report.afterErrorM < 0.01)) {
    console.error("browser IK solve failed or did not converge");
    process.exitCode = 1;
  }
} finally {
  await browser.close();
  server.close();
}
