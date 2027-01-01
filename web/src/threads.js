// Solver thread-mode detection for the browser build.
//
// The muslin-web wasm module in this build is single-threaded (no shared
// memory, no worker pool). A multi-threaded solver needs three things at
// once: a wasm build with shared memory and atomics, a fixed pool of Web
// Workers that instantiate that same module on the shared memory, and a page
// served cross-origin isolated (COOP/COEP response headers) so that
// SharedArrayBuffer exists. GitHub Pages cannot send those headers for this
// repository, so the hosted build always runs the single-thread path.
//
// detectSolverThreads() reports what this page would do and why. The
// single-thread path is the fallback and is chosen automatically when
// SharedArrayBuffer is missing, when the page is not cross-origin isolated,
// or when no threaded wasm module is shipped (the current state).

/** Largest worker pool we would start when a threaded wasm module exists. */
export const THREADS_MAX_WORKERS = 7;

/** Worker count for a threaded run: hardwareConcurrency - 1 (the main thread works too). */
export function planWorkerPool(hardwareConcurrency) {
  const hw = Math.floor(Number(hardwareConcurrency) || 0);
  if (!(hw > 1)) return 1;
  return Math.max(1, Math.min(THREADS_MAX_WORKERS, hw - 1));
}

/**
 * Decide the solver thread mode for the current page.
 *
 * `options.threadedWasm` is true only when a shared-memory threaded wasm
 * module is shipped and loaded; it is false in this build.
 */
export function detectSolverThreads(env = globalThis, options = {}) {
  const nav = env && env.navigator ? env.navigator : {};
  const hw = Math.floor(Number(nav.hardwareConcurrency) || 0);
  const sharedArrayBuffer = typeof env.SharedArrayBuffer !== "undefined";
  const crossOriginIsolated = env.crossOriginIsolated === true;
  const threadedWasm = options.threadedWasm === true;
  const base = {
    hardwareConcurrency: hw,
    sharedArrayBuffer,
    crossOriginIsolated,
    threadedWasm,
    plannedWorkers: planWorkerPool(hw),
    plannedThreads: planWorkerPool(hw) + 1,
  };
  if (!sharedArrayBuffer) {
    return { ...base, mode: "single-thread", threads: 1, workers: 0, reason: "SharedArrayBuffer is not available in this browser" };
  }
  if (!crossOriginIsolated) {
    return { ...base, mode: "single-thread", threads: 1, workers: 0, reason: "page is not cross-origin isolated (server sent no COOP/COEP headers)" };
  }
  if (!threadedWasm) {
    return { ...base, mode: "single-thread", threads: 1, workers: 0, reason: "no threaded wasm solver is shipped in this build" };
  }
  if (planWorkerPool(hw) < 1 || hw < 2) {
    return { ...base, mode: "single-thread", threads: 1, workers: 0, reason: "hardwareConcurrency below 2" };
  }
  return { ...base, mode: "multi-thread", threads: planWorkerPool(hw) + 1, workers: planWorkerPool(hw), reason: "shared memory, cross-origin isolation and threaded wasm are all available" };
}
