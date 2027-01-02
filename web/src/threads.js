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

/**
 * Load the shared-memory threaded wasm and start the worker pool.
 *
 * The module must import `env.memory` and export `__stack_pointer`,
 * `tm_thread_reserve`, `tm_thread_start` and `tm_worker_run` (the
 * `--features threads` build in crates/muslin-web). Every worker instantiates
 * the same module on the shared memory, then gets its own stack region. Only
 * call this when the page is cross-origin isolated.
 */
export async function loadThreadedEngine(url, options = {}) {
  if (typeof SharedArrayBuffer === "undefined" || globalThis.crossOriginIsolated !== true) {
    throw new Error("threaded solver needs SharedArrayBuffer and crossOriginIsolated");
  }
  const response = await fetch(url);
  if (!response.ok) throw new Error(`could not load threaded muslin-core (${response.status} ${response.statusText})`);
  const bytes = await response.arrayBuffer();
  const module = await WebAssembly.compile(bytes);
  const hw = self.navigator ? self.navigator.hardwareConcurrency : 0;
  const workerCount = Math.max(1, Math.min(THREADS_MAX_WORKERS, Math.floor(Number(options.workers) || planWorkerPool(hw))));
  const memory = new WebAssembly.Memory({ initial: 64, maximum: 1024, shared: true });
  const instance = await WebAssembly.instantiate(module, { env: { memory } });
  const ex = instance.exports;
  const workerUrl = new URL("./threads-worker.js", import.meta.url);
  const workers = [];
  await Promise.all(
    Array.from({ length: workerCount }, (_, workerId) =>
      new Promise((resolve, reject) => {
        const w = new Worker(workerUrl, { type: "module" });
        w.onerror = (ev) => reject(new Error(ev.message || "threads worker failed to start"));
        w.onmessage = (ev) => {
          const msg = ev.data || {};
          if (msg.type === "instantiated") { workers[workerId] = w; resolve(); }
          else if (msg.type === "error") reject(new Error(msg.error || "threads worker failed"));
        };
        w.postMessage({ type: "init", module, memory, workerId });
      }),
    ),
  );
  // All workers instantiated (their data segments are now written). Only now
  // reserve stacks and enable the pool, so the main instance's allocator state
  // is not reset afterwards.
  const stackSize = Number(options.stackSize) || 256 * 1024;
  const stackBase = ex.tm_thread_reserve(stackSize * workerCount);
  for (let workerId = 0; workerId < workerCount; workerId += 1) {
    workers[workerId].postMessage({ type: "start", stackTop: stackBase + (workerId + 1) * stackSize - 16, workerId });
  }
  const started = ex.tm_thread_start(workerCount);
  const { createEngine } = await import("./wasm.js");
  const engine = createEngine(instance, bytes.byteLength, {
    __memory: memory,
    solverThreads: {
      mode: "multi-thread",
      workers: started,
      threads: started + 1,
      stackBytes: stackSize * workerCount,
      sharedMemoryBytes: memory.buffer.byteLength,
    },
    disposeThreads() {
      for (const w of workers) w.terminate();
    },
  });
  return engine;
}
