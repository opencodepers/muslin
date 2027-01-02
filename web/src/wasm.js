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
  return createEngine(instance, bytes.byteLength);
}

/**
 * Wrap an instantiated muslin-web wasm instance in the engine API.
 * Shared by the single-thread loader and the shared-memory threaded loader.
 */
export function createEngine(instance, wasmByteLength, extras = {}) {
  const ex = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const memory = () => (extras.__memory ? extras.__memory.buffer : ex.memory.buffer);

  function writeInput(data) {
    const buf = typeof data === "string" ? encoder.encode(data) : data;
    const ptr = ex.tm_input_ptr(buf.length);
    new Uint8Array(memory(), ptr, buf.length).set(buf);
    return buf.length;
  }
  function message() {
    const len = ex.tm_message_len();
    if (!len) return "";
    return decoder.decode(new Uint8Array(memory(), ex.tm_message_ptr(), len).slice());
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

  const version = decoder.decode(new Uint8Array(memory(), ex.tm_version_ptr(), ex.tm_version_len()).slice());

  return {
    ...extras,
    wasmBytes: wasmByteLength,
    memoryBytes: () => memory().byteLength,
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
    avatarWrap(params) {
      writeInput(JSON.stringify(params || {}));
      call(ex.tm_avatar_wrap());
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
    /** Every pattern validation issue from the core validator: [{ message, piece_id, segment_id }]. */
    validation() {
      writeInput("");
      call(ex.tm_validation());
      return JSON.parse(outputText());
    },
    /** Fabric preset catalogue and material factors from the core. */
    fabrics() {
      writeInput("");
      call(ex.tm_fabrics());
      return JSON.parse(outputText());
    },
    /** PNG bytes of a core-baked full-square fabric texture preview. */
    fabricPreviewPng(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_fabric_preview());
      return outputBytes();
    },
    /** Avatar size and pose presets from the same core enums as the desktop editor. */
    avatarOptions() {
      writeInput("");
      call(ex.tm_avatar_options());
      return JSON.parse(outputText());
    },
    /** Import an avatar file (OBJ/glTF/GLB bytes) through the core importer. */
    avatarImport(bytes) {
      writeInput(bytes);
      call(ex.tm_avatar_import());
      return JSON.parse(outputText());
    },
    avatarClear() {
      writeInput("");
      call(ex.tm_avatar_clear());
      return true;
    },
    /** Re-imports the held glTF/GLB avatar with another animation clip selected by name. */
    avatarClip(clip) {
      writeInput(JSON.stringify({ clip }));
      call(ex.tm_avatar_clip());
      return JSON.parse(outputText());
    },
    /** Animated body mesh for one captured simulation frame (glTF clip or built-in body motion). */
    bodyFrame(frame) {
      writeInput(JSON.stringify({ frame }));
      call(ex.tm_body_frame());
      return JSON.parse(outputText());
    },
    /** Self-collision contact overlay for one simulation frame (default frame 0/final). */
    collisionOverlay(params = {}) {
      writeInput(JSON.stringify(params));
      const t0 = performance.now();
      call(ex.tm_collision_overlay());
      const data = JSON.parse(outputText());
      if (data && data.overlay) data.overlay.elapsed_ms = performance.now() - t0;
      return data;
    },
    /** Live seam length preview before a sewing relation exists: lengths, diff and warning. */
    seamPreview(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_seam_preview());
      return JSON.parse(outputText());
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
    /** Imports SVG or DXF pattern text through `muslin_core::import_pattern_str`. */
    importPattern(text) {
      writeInput(text);
      call(ex.tm_import_pattern());
      return JSON.parse(outputText());
    },
    /** Full RigData JSON (joints and clips with rotations/translations) of the current result, or null. */
    rigJson() {
      writeInput("");
      call(ex.tm_rig_json());
      return JSON.parse(outputText());
    },
    /** Rebuilds the current result from a v4/v5 full share link's pattern, settings and carried drape. */
    loadSharedDrape(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_load_shared_drape());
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
    /** Pattern SVG export from shared core `export_pattern_svg` (real <text> annotations). */
    patternSvg() {
      writeInput("");
      call(ex.tm_pattern_svg());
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
    /** Parse binary mesh bytes (base64) through the core importer (FBX auto-detects ASCII/binary). */
    meshImportBytes(format, base64) {
      writeInput(JSON.stringify({ format, base64 }));
      call(ex.tm_import_mesh());
      return JSON.parse(outputText());
    },
    /** Rig edits through the shared core rig functions; returns {ok, message, rig}. */
    rigApply(params) {
      writeInput(JSON.stringify(params));
      call(ex.tm_rig_apply());
      return JSON.parse(outputText());
    },
    /** Pose a rig clip on the live cloth before export; returns {ok, message, rig, pose}. */
    rigPose(clip, timeS) {
      const started = performance.now();
      writeInput(JSON.stringify({ action: "pose_clip", clip, time: timeS }));
      call(ex.tm_rig_apply());
      const result = JSON.parse(outputText());
      if (result && result.pose) result.pose.elapsedMs = performance.now() - started;
      return result;
    },
    /** Import rig JSON onto the current result; returns the imported rig JSON. */
    rigImport(text) {
      writeInput(String(text));
      call(ex.tm_rig_import());
      return JSON.parse(outputText());
    },
    /** Normalise a short-link server base URL through `muslin_core::normalize_share_base`. */
    shareBase(base) {
      writeInput(String(base));
      call(ex.tm_share_base());
      return JSON.parse(outputText());
    },
    /** Validate a share payload through `muslin_core::validate_share_payload`. */
    shareValidatePayload(text) {
      writeInput(String(text));
      call(ex.tm_share_payload());
      return JSON.parse(outputText());
    },
    /** Parse a short link URL through `muslin_core::parse_short_link_url`. */
    shareParseShortUrl(url) {
      writeInput(String(url));
      call(ex.tm_share_parse_short());
      return JSON.parse(outputText());
    },
    /** Push one entry into the link history through `muslin_core::push_share_history`. */
    shareHistoryPush(entries, entry) {
      writeInput(JSON.stringify({ entries: entries || [], entry }));
      call(ex.tm_share_history_push());
      return JSON.parse(outputText());
    },
    /** Rigged glTF/GLB (skin, bind pose and every authored clip) or rig JSON bytes. */
    rigExport(format) {
      writeInput(String(format || "glb"));
      call(ex.tm_rig_export());
      return outputBytes();
    },
    lastMessage: message,
  };
}
