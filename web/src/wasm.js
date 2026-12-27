// Loader for the Muslin WebAssembly core (crates/muslin-web).
//
// Plain Rust compiled to wasm32-unknown-unknown with no imports and no
// wasm-bindgen. The browser build runs the repository's own pattern templates,
// particle cloth solver and exporters.

export async function loadEngine(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`could not load muslin-core (${response.status} ${response.statusText})`);
  const bytes = await response.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const ex = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const memory = () => ex.memory.buffer;

  function writeInput(data) {
    const buf = typeof data === "string" ? encoder.encode(data) : data;
    const ptr = ex.tm_input_ptr(buf.length);
    new Uint8Array(memory(), ptr, buf.length).set(buf);
    return buf.length;
  }
  function message() {
    const len = ex.tm_message_len();
    if (!len) return "";
    return decoder.decode(new Uint8Array(memory(), ex.tm_message_ptr(), len));
  }
  function outputBytes() {
    return new Uint8Array(memory(), ex.tm_output_ptr(), ex.tm_output_len()).slice();
  }
  function outputText() {
    return decoder.decode(outputBytes());
  }
  function call(code) {
    if (code !== 0) throw new Error(message() || "muslin-core rejected the call");
  }

  const version = decoder.decode(new Uint8Array(memory(), ex.tm_version_ptr(), ex.tm_version_len()));

  return {
    wasmBytes: bytes.byteLength,
    version,

    templates() {
      call(ex.tm_templates());
      return JSON.parse(outputText());
    },
    newPattern(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_new());
      return JSON.parse(outputText());
    },
    simulate(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_simulate());
      return JSON.parse(outputText());
    },
    stats() {
      call(ex.tm_stats());
      return JSON.parse(outputText());
    },
    /** Applies one edit to the current pattern through the core; returns the pattern JSON. */
    edit(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_edit());
      return JSON.parse(outputText());
    },
    undo() {
      writeInput("");
      call(ex.tm_undo());
      return JSON.parse(outputText());
    },
    redo() {
      writeInput("");
      call(ex.tm_redo());
      return JSON.parse(outputText());
    },
    /** Manual UV seam and island edit on the simulated mesh (muslin_core::uv_edit). */
    uv(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_uv());
      return JSON.parse(outputText());
    },
    patternJson() {
      writeInput("");
      call(ex.tm_pattern_json());
      return outputBytes();
    },
    /** 2D pattern geometry of trims and buttonholes built by the core trim mesh builders. */
    attachments() {
      writeInput("attachments");
      call(ex.tm_attachments());
      return JSON.parse(outputText());
    },
    /** Opens a `.muslin` pattern document through the core reader; returns pattern JSON. */
    loadPattern(text) {
      writeInput(text);
      call(ex.tm_load_pattern());
      return JSON.parse(outputText());
    },
    /** Loads a simulation result computed by another wasm instance (worker). */
    loadResult(text) {
      writeInput(text);
      call(ex.tm_load_result());
      return true;
    },
    resultJson() {
      writeInput("");
      call(ex.tm_result_json());
      return outputBytes();
    },
    exportFormat(format) {
      writeInput(format);
      call(ex.tm_export());
      return outputBytes();
    },
    /** JSON export request: mesh density, texture paint and file list with base64 bytes. */
    exportRequest(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_export());
      return JSON.parse(outputText());
    },
    /** Parse an exported OBJ or FBX mesh through the core importer and return its summary. */
    meshImport(format, text) {
      writeInput(JSON.stringify({ format, text }));
      call(ex.tm_import_mesh());
      return JSON.parse(outputText());
    },
    lastMessage: message,
  };
}
