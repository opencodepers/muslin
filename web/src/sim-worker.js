// Web Worker that runs the muslin-core cloth solver off the main thread.
//
// The worker owns its own wasm instance of muslin-web. The page sends the
// current pattern JSON (as a .muslin document) and the simulation settings;
// the worker parses the pattern with the core reader, runs the same
// `sim::simulate` solver and sends back the result JSON. The page loads that
// result into its own engine for exports, so both sides see the same data.

import { loadEngine } from "./wasm.js";
import { loadThreadedEngine } from "./threads.js";

let enginePromise = null;
let solverMode = "single-thread";
function engine() {
  if (!enginePromise) {
    const single = () => {
      solverMode = "single-thread";
      return loadEngine(new URL("../muslin_web.wasm", import.meta.url).href);
    };
    if (self.crossOriginIsolated === true && typeof SharedArrayBuffer !== "undefined") {
      enginePromise = loadThreadedEngine(new URL("../muslin_web_threads.wasm", import.meta.url).href)
        .then((engine) => {
          solverMode = `multi-thread (${engine.solverThreads.workers} workers + main = ${engine.solverThreads.threads} threads)`;
          return engine;
        })
        .catch(() => single());
    } else {
      enginePromise = single();
    }
  }
  return enginePromise;
}

self.onmessage = async (ev) => {
  const { id, method, params, patternText } = ev.data || {};
  try {
    const ex = await engine();
    if (method === "init") {
      self.postMessage({ id, ok: true, ready: true, version: ex.version, wasmBytes: ex.wasmBytes });
      return;
    }
    if (typeof patternText === "string" && patternText.length > 0) ex.loadPattern(patternText);
    const data = ex.simulate(params || {});
    const decoder = new TextDecoder();
    const resultText = decoder.decode(ex.resultJson());
    self.postMessage({ id, ok: true, worker: true, solverMode, data, resultText });
  } catch (err) {
    self.postMessage({ id, ok: false, error: String((err && err.message) || err) });
  }
};
