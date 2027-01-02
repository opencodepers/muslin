// A solver worker for the shared-memory threaded wasm build.
//
// Receives the compiled module and the shared WebAssembly.Memory, instantiates
// the same module on that memory, waits for its stack region from the page,
// then enters the exported `tm_worker_run` loop and stays in wasm.

let instance = null;

self.onmessage = async (ev) => {
  const msg = ev.data || {};
  try {
    if (msg.type === "init") {
      instance = await WebAssembly.instantiate(msg.module, { env: { memory: msg.memory } });
      self.postMessage({ type: "instantiated", workerId: msg.workerId });
      return;
    }
    if (msg.type === "start") {
      const ex = instance.exports;
      ex.__stack_pointer.value = msg.stackTop;
      self.postMessage({ type: "running", workerId: msg.workerId });
      try {
        ex.tm_worker_run(msg.workerId);
      } catch (err) {
        self.postMessage({ type: "error", workerId: msg.workerId, error: String((err && err.stack) || err) });
      }
    }
  } catch (err) {
    self.postMessage({ type: "error", workerId: msg.workerId, error: String((err && err.stack) || err) });
  }
};
