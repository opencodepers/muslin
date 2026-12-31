// Share links for Muslin Web: compact, versioned links in the URL fragment,
// with no backend. The fragment never leaves the browser.
//
// Format:
//   #pattern=v1<mode>.<base64url payload>   pattern link
//   #run=v2<mode>.<base64url payload>       pattern + full run-settings link
//   mode "z": payload bytes are deflate-raw compressed (CompressionStream)
//   mode "p": payload bytes are plain (no CompressionStream, or compression
//             did not make the payload smaller)
//   pattern payload: UTF-8 JSON {"v":1,"t":"<template id>","e":[<edit ops>]}
//   run payload:     UTF-8 JSON {"v":2,"t":"<template id>","e":[<edit ops>],
//                     "r":{"steps":<1..1000>,"fabric":"<preset id>",
//                          "spacingMm":<20..80>,"substeps":<1..4>,
//                          "iterations":<1..12>,"windSpeedMS":<0..10>,
//                          "avatar":<bool>,"selfCollision":<bool>}}
//   Legacy run links written by 2.6.0-web.1 are still read:
//   #run=v1<mode>.<base64url payload> with "r":{"steps":..,"fabric":..}; the
//   missing settings take the page defaults (spacingMm 45, substeps 1,
//   iterations 4, windSpeedMS 0, avatar = the template default,
//   selfCollision false).
// The payload carries the template id, the edit operations accepted by
// muslin-core and (for a run link) every setting passed to the solver, not the
// pattern mesh, not the simulated mesh/drape and not manual UV edits. Replaying
// the ops on the template rebuilds the pattern; the receiving browser computes
// the mesh itself. A run link also opens straight into a run: the page restores
// all carried settings and starts the drape on load.
//
// Full v4 links (built for a pattern opened from a .muslin file, or from the
// "Full link" / "Full run link" fields) carry the full pattern object `p`
// (including manual `uv_edit`), the run settings `r` for run links, and the
// final drape `d` ({q: scale, pos: base64url little-endian int16 xyz, s:
// summary}). The drape positions are quantized to 1/DRAPE_SCALE m (0.1 mm).
//
// Cap: the whole shared URL must be SHARE_LINK_MAX characters or fewer
// (v2/v4 run links and pattern links). Desktop v3p run links use RUN_V3_MAX.

export const SHARE_VERSION = 1;
export const RUN_VERSION = 2;
export const RUN_V3_VERSION = 3;
export const FULL_VERSION = 4;
export const V5_VERSION = 5;
export const DRAPE_SCALE = 10000;
export const SHARE_LINK_MAX = 8000;
export const V5_MAX = 64000;
export const V5_MAX_FRAMES = 120;
export const RUN_V3_MAX = 200000;
export const RUN_BODY_SIZES = ["s", "m", "l"];
export const RUN_BODY_POSES = ["a_pose", "t_pose", "arms_down", "sitting"];
export const SHARE_HASH_PREFIX = "#pattern=";
export const RUN_HASH_PREFIX = "#run=";
export const RUN_MIN_STEPS = 1;
export const RUN_MAX_STEPS = 1000;
export const RUN_LIMITS = {
  spacingMm: [20, 80],
  substeps: [1, 4],
  iterations: [1, 12],
  windSpeedMS: [0, 10],
};
export const RUN_DEFAULTS = {
  spacingMm: 45,
  substeps: 1,
  iterations: 4,
  windSpeedMS: 0,
  avatar: null, // null: use the template's default (legacy v1 links)
  selfCollision: false,
  bodySize: "m",
  bodyPose: "a_pose",
  avatarMeasurements: null,
  poseBlend: null,
  importedAvatar: null,
};

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function encodeDrape(positions, summary) {
  const count = Math.floor(positions.length / 3);
  const bytes = new Uint8Array(count * 6);
  for (let i = 0; i < count * 3; i++) {
    const v = Math.round(Number(positions[i]) * DRAPE_SCALE);
    if (!Number.isFinite(v) || v < -32768 || v > 32767) {
      throw new Error("drape position is outside the share-link range (about 3.27 m from the origin)");
    }
    const u = v < 0 ? v + 65536 : v;
    bytes[2 * i] = u & 0xff;
    bytes[2 * i + 1] = (u >> 8) & 0xff;
  }
  return { q: DRAPE_SCALE, pos: bytesToB64u(bytes), s: summary };
}

function decodeDrape(d) {
  if (!d || typeof d !== "object" || Array.isArray(d)) throw new Error("malformed share link: the drape data is not an object");
  if (!Number.isInteger(d.q) || d.q < 1 || d.q > 1000000) throw new Error("malformed share link: the drape scale is invalid");
  if (typeof d.pos !== "string") throw new Error("malformed share link: the drape positions are missing");
  if (!d.s || typeof d.s !== "object" || Array.isArray(d.s)) throw new Error("malformed share link: the drape summary is missing");
  let bytes;
  try {
    bytes = b64uToBytes(d.pos);
  } catch (e) {
    throw new Error("malformed share link: the drape positions are not valid base64url");
  }
  if (bytes.length === 0 || bytes.length % 6 !== 0) throw new Error("malformed share link: the drape positions have the wrong length");
  const count = bytes.length / 6;
  if (d.s.particle_count !== count) throw new Error("malformed share link: the drape particle count does not match its summary");
  if (!Number.isInteger(d.s.triangle_count) || d.s.triangle_count < 1) throw new Error("malformed share link: the drape summary has no triangle count");
  const positions = new Array(count * 3);
  for (let i = 0; i < count * 3; i++) {
    let u = bytes[2 * i] | (bytes[2 * i + 1] << 8);
    if (u & 0x8000) u -= 0x10000;
    positions[i] = u / d.q;
  }
  return { scale: d.q, positions, summary: d.s };
}

export function encodeTimeline(frames) {
  if (!Array.isArray(frames)) throw new Error("v5 timeline frames must be an array");
  if (frames.length > V5_MAX_FRAMES) {
    throw new Error(`v5 link refuses the timeline: it has ${frames.length} frames, above the ${V5_MAX_FRAMES}-frame limit; only ${V5_MAX_FRAMES} frames can travel`);
  }
  const out = [];
  for (const frame of frames) {
    const positions = frame && frame.positions ? Array.from(frame.positions) : null;
    if (!positions || positions.length === 0 || positions.length % 3 !== 0) {
      throw new Error("v5 link timeline frame has no particle positions");
    }
    const count = positions.length / 3;
    const bytes = new Uint8Array(count * 6);
    for (let i = 0; i < count * 3; i++) {
      const v = Math.round(Number(positions[i]) * DRAPE_SCALE);
      if (!Number.isFinite(v) || v < -32768 || v > 32767) {
        throw new Error("v5 link timeline frame position is outside the share-link range (about 3.27 m from the origin)");
      }
      const u = v < 0 ? v + 65536 : v;
      bytes[2 * i] = u & 0xff;
      bytes[2 * i + 1] = (u >> 8) & 0xff;
    }
    out.push({ s: Number(frame.step) || 0, t: Number(frame.simulatedTimeS) || 0, p: bytesToB64u(bytes) });
  }
  return { q: DRAPE_SCALE, f: out };
}

function decodeTimeline(t, particleCount) {
  if (!t || typeof t !== "object" || Array.isArray(t)) throw new Error("malformed share link: the v5 timeline is not an object");
  if (t.q !== DRAPE_SCALE) throw new Error("malformed share link: the v5 timeline scale is invalid");
  if (!Array.isArray(t.f) || t.f.length === 0) throw new Error("malformed share link: the v5 timeline has no frames");
  if (t.f.length > V5_MAX_FRAMES) throw new Error(`malformed share link: the v5 timeline has ${t.f.length} frames, above the ${V5_MAX_FRAMES}-frame limit`);
  const frames = [];
  let lastTime = -Infinity;
  for (const frame of t.f) {
    if (!frame || typeof frame !== "object" || Array.isArray(frame) || typeof frame.p !== "string") {
      throw new Error("malformed share link: a v5 timeline frame is invalid");
    }
    let bytes;
    try { bytes = b64uToBytes(frame.p); } catch (e) { throw new Error("malformed share link: a v5 timeline frame is not valid base64url"); }
    if (bytes.length === 0 || bytes.length % 6 !== 0) throw new Error("malformed share link: a v5 timeline frame has the wrong length");
    const count = bytes.length / 6;
    if (particleCount && count !== particleCount) throw new Error("malformed share link: a v5 timeline frame particle count does not match the drape");
    const positions = new Array(count * 3);
    for (let i = 0; i < count * 3; i++) {
      let u = bytes[2 * i] | (bytes[2 * i + 1] << 8);
      if (u & 0x8000) u -= 0x10000;
      positions[i] = u / DRAPE_SCALE;
    }
    const time = Number(frame.t);
    if (!Number.isFinite(time) || time < lastTime) throw new Error("malformed share link: v5 timeline frame times are not in order");
    lastTime = time;
    frames.push({ step: Number(frame.s) || 0, simulatedTimeS: time, positions });
  }
  return frames;
}

function bytesToB64u(bytes) {
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function b64uToBytes(text) {
  if (!/^[A-Za-z0-9_-]*$/.test(text)) throw new Error("malformed share link data");
  const padded = text.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (text.length % 4)) % 4);
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) out[i] = binary.charCodeAt(i);
  return out;
}

async function deflateRaw(bytes) {
  if (typeof CompressionStream === "undefined") return null;
  try {
    const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream("deflate-raw"));
    return new Uint8Array(await new Response(stream).arrayBuffer());
  } catch (e) {
    return null;
  }
}

async function inflateRaw(bytes) {
  if (typeof DecompressionStream === "undefined") {
    throw new Error("this browser cannot decompress a share link (DecompressionStream is missing)");
  }
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

function numberInRange(value, lo, hi) {
  return typeof value === "number" && Number.isFinite(value) && value >= lo && value <= hi;
}

/**
 * Builds a share link for the template id and the list of applied edit ops.
 * Pass `options.run` with the run settings to build a run link; without it the
 * link is the pattern-only format (unchanged).
 */
export async function buildShareLink(baseUrl, template, ops, options = {}) {
  const cleanBase = String(baseUrl || "").split("#")[0];
  const kind = options && options.run ? "run" : "pattern";
  const v5 = Boolean(options && options.v5);
  const full = Boolean(options && (options.fullPattern || options.drape || v5));
  if (full && (!options.fullPattern || typeof options.fullPattern !== "object" || Array.isArray(options.fullPattern) || !Array.isArray(options.fullPattern.pieces))) {
    throw new Error("a full share link needs the full pattern object (with a pieces array)");
  }
  const version = v5 ? V5_VERSION : full ? FULL_VERSION : kind === "run" ? RUN_VERSION : SHARE_VERSION;
  let run = null;
  if (kind === "run") {
    const src = options.run;
    const spacingMm = src.spacingMm === undefined ? RUN_DEFAULTS.spacingMm : Number(src.spacingMm);
    const substeps = src.substeps === undefined ? RUN_DEFAULTS.substeps : Number(src.substeps);
    const iterations = src.iterations === undefined ? RUN_DEFAULTS.iterations : Number(src.iterations);
    const windSpeedMS = src.windSpeedMS === undefined ? RUN_DEFAULTS.windSpeedMS : Number(src.windSpeedMS);
    const avatar = src.avatar === undefined || src.avatar === null ? true : Boolean(src.avatar);
    const selfCollision = Boolean(src.selfCollision);
    const bodySize = src.bodySize === undefined || src.bodySize === null ? RUN_DEFAULTS.bodySize : String(src.bodySize);
    const bodyPose = src.bodyPose === undefined || src.bodyPose === null ? RUN_DEFAULTS.bodyPose : String(src.bodyPose);
    const avatarMeasurements = src.avatarMeasurements === undefined ? null : src.avatarMeasurements;
    const poseBlend = src.poseBlend === undefined ? null : src.poseBlend;
    const importedAvatar = src.importedAvatar === undefined ? null : src.importedAvatar;
    run = {
      steps: Number(src.steps),
      fabric: String(src.fabric || ""),
      spacingMm,
      substeps,
      iterations,
      windSpeedMS,
      avatar,
      selfCollision,
      bodySize,
      bodyPose,
      avatarMeasurements,
      poseBlend,
      importedAvatar,
    };
  }
  let payload;
  let timelineMeta = null;
  if (v5) {
    payload = { v: V5_VERSION, p: options.fullPattern };
    if (kind === "run") payload.r = run;
    if (options.drape) payload.d = encodeDrape(options.drape.positions, options.drape.summary);
    if (options.timeline) {
      payload.t = encodeTimeline(options.timeline);
      timelineMeta = { frames: payload.t.f.length, scale: payload.t.q };
    }
    if (options.rig) payload.g = options.rig;
    if (options.view) payload.c = options.view;
  } else if (full) {
    payload = { v: FULL_VERSION, p: options.fullPattern };
    if (kind === "run") payload.r = run;
    if (options.drape) payload.d = encodeDrape(options.drape.positions, options.drape.summary);
  } else {
    payload = { v: version, t: String(template || ""), e: ops || [] };
    if (kind === "run") payload.r = run;
  }
  const jsonBytes = encoder.encode(JSON.stringify(payload));
  const deflated = await deflateRaw(jsonBytes);
  let mode = "p";
  let body = jsonBytes;
  if (deflated && deflated.length < jsonBytes.length) {
    mode = "z";
    body = deflated;
  }
  const token = `v${version}${mode}.${bytesToB64u(body)}`;
  const prefix = kind === "run" ? RUN_HASH_PREFIX : SHARE_HASH_PREFIX;
  const hash = prefix + token;
  const link = cleanBase + hash;
  const cap = version === V5_VERSION ? V5_MAX : SHARE_LINK_MAX;
  return {
    kind,
    version,
    template: full ? "" : payload.t,
    edits: full ? 0 : payload.e.length,
    full: full,
    v5,
    drape: Boolean(full && payload.d),
    timelineFrames: timelineMeta ? timelineMeta.frames : 0,
    rigClips: payload.g && Array.isArray(payload.g.clips) ? payload.g.clips.length : 0,
    viewState: Boolean(payload.c),
    run,
    mode,
    compressed: mode === "z",
    token,
    hash,
    link,
    length: link.length,
    cap,
    overCap: link.length > cap,
    overBy: Math.max(0, link.length - cap),
    payloadBytes: jsonBytes.length,
    encodedBytes: body.length,
    urlBytes: link.length,
  };
}

/**
 * Reads a share link (full URL or `#pattern=...` / `#run=...` fragment or bare
 * `pattern=...` / `run=...`). Returns { kind, version, template, ops, run,... }.
 * Throws a clear error for malformed, over-cap or unsupported-version links.
 */
export async function decodeShareLink(input) {
  let text = String(input || "").trim();
  if (!text) throw new Error("no share link given");
  let hash = "";
  let linkLength = 0;
  if (text.includes("#")) {
    linkLength = text.length;
    hash = text.slice(text.indexOf("#"));
  } else if (text.startsWith("pattern=") || text.startsWith("run=")) {
    hash = "#" + text;
    linkLength = hash.length;
  } else {
    throw new Error("malformed share link: expected a #pattern=... or #run=... fragment or a full share URL");
  }
  let kind;
  let prefixLen;
  if (hash.startsWith(SHARE_HASH_PREFIX)) {
    kind = "pattern";
    prefixLen = SHARE_HASH_PREFIX.length;
  } else if (hash.startsWith(RUN_HASH_PREFIX)) {
    kind = "run";
    prefixLen = RUN_HASH_PREFIX.length;
  } else {
    throw new Error("malformed share link: the URL has no #pattern= or #run= fragment");
  }
  const token = hash.slice(prefixLen);
  const maxVersion = kind === "run" ? RUN_V3_VERSION : SHARE_VERSION;
  const match = /^v(\d+)([zp])\.([A-Za-z0-9_-]+)$/.exec(token);
  if (!match) {
    const expected = kind === "run" ? `#run=v${RUN_VERSION}z.<data> or #run=v${RUN_VERSION}p.<data>` : `#pattern=v1z.<data> or #pattern=v1p.<data>`;
    throw new Error(`malformed share link: expected ${expected}`);
  }
  const version = Number(match[1]);
  const allowedVersions = kind === "run" ? [1, RUN_VERSION, RUN_V3_VERSION, FULL_VERSION, V5_VERSION] : [SHARE_VERSION, FULL_VERSION, V5_VERSION];
  if (!allowedVersions.includes(version)) {
    const reads = kind === "run" ? `v1, v${RUN_VERSION}, v${RUN_V3_VERSION}, v${FULL_VERSION} and v${V5_VERSION}` : `v${SHARE_VERSION}, v${FULL_VERSION} and v${V5_VERSION}`;
    throw new Error(`unsupported share link version v${version}; this build reads ${reads} for ${kind} links`);
  }
  const linkLimit = kind === "run" && version === RUN_V3_VERSION ? RUN_V3_MAX : version === V5_VERSION ? V5_MAX : SHARE_LINK_MAX;
  if (linkLength > linkLimit) {
    throw new Error(`share link is ${linkLength} characters, above the ${linkLimit.toLocaleString("en-US")}-character cap`);
  }
  const mode = match[2];
  let body;
  try {
    body = b64uToBytes(match[3]);
  } catch (e) {
    throw new Error("malformed share link: the data is not valid base64url");
  }
  let jsonBytes = body;
  if (mode === "z") {
    try {
      jsonBytes = await inflateRaw(body);
    } catch (e) {
      throw new Error("malformed share link: the compressed data could not be read");
    }
  }
  let payload;
  try {
    payload = JSON.parse(decoder.decode(jsonBytes));
  } catch (e) {
    throw new Error("malformed share link: the payload is not JSON");
  }
  if (!payload || typeof payload !== "object" || Array.isArray(payload)) {
    throw new Error("malformed share link: the payload is not an object");
  }
  if (payload.v !== version) {
    throw new Error(`unsupported share link version ${JSON.stringify(payload.v)}; token says v${version}`);
  }
  let fullPattern = null;
  if ((kind === "run" && version === RUN_V3_VERSION) || version === FULL_VERSION || version === V5_VERSION) {
    if (!payload.p || typeof payload.p !== "object" || Array.isArray(payload.p) || !Array.isArray(payload.p.pieces)) {
      throw new Error("malformed share link: the full pattern is missing");
    }
    fullPattern = payload.p;
  } else {
    if (typeof payload.t !== "string" || !payload.t) {
      throw new Error("malformed share link: the template id is missing");
    }
    if (!Array.isArray(payload.e)) {
      throw new Error("malformed share link: the edit list is missing");
    }
    for (const op of payload.e) {
      if (!op || typeof op !== "object" || Array.isArray(op) || typeof op.op !== "string") {
        throw new Error("malformed share link: an edit entry has no op name");
      }
    }
  }
  let run = null;
  if (kind === "run") {
    const r = payload.r;
    if (!r || typeof r !== "object" || Array.isArray(r)) {
      throw new Error("malformed share link: the run settings are missing");
    }
    const steps = r.steps;
    if (!Number.isInteger(steps) || steps < RUN_MIN_STEPS || steps > RUN_MAX_STEPS) {
      throw new Error(`malformed share link: run steps must be an integer from ${RUN_MIN_STEPS} to ${RUN_MAX_STEPS}`);
    }
    if (typeof r.fabric !== "string" || !r.fabric) {
      throw new Error("malformed share link: the run fabric preset is missing");
    }
    if (version === 1) {
      // Legacy run link (2.6.0-web.1): only steps and fabric, rest default.
      run = { steps, fabric: r.fabric, ...RUN_DEFAULTS, legacy: true };
    } else {
      if (!numberInRange(r.spacingMm, ...RUN_LIMITS.spacingMm)) {
        throw new Error(`malformed share link: run spacingMm must be a number from ${RUN_LIMITS.spacingMm[0]} to ${RUN_LIMITS.spacingMm[1]}`);
      }
      if (!Number.isInteger(r.substeps) || r.substeps < RUN_LIMITS.substeps[0] || r.substeps > RUN_LIMITS.substeps[1]) {
        throw new Error(`malformed share link: run substeps must be an integer from ${RUN_LIMITS.substeps[0]} to ${RUN_LIMITS.substeps[1]}`);
      }
      if (!Number.isInteger(r.iterations) || r.iterations < RUN_LIMITS.iterations[0] || r.iterations > RUN_LIMITS.iterations[1]) {
        throw new Error(`malformed share link: run iterations must be an integer from ${RUN_LIMITS.iterations[0]} to ${RUN_LIMITS.iterations[1]}`);
      }
      if (!numberInRange(r.windSpeedMS, ...RUN_LIMITS.windSpeedMS)) {
        throw new Error(`malformed share link: run windSpeedMS must be a number from ${RUN_LIMITS.windSpeedMS[0]} to ${RUN_LIMITS.windSpeedMS[1]}`);
      }
      if (typeof r.avatar !== "boolean") {
        throw new Error("malformed share link: run avatar must be true or false");
      }
      if (typeof r.selfCollision !== "boolean") {
        throw new Error("malformed share link: run selfCollision must be true or false");
      }
      const bodySize = r.bodySize === undefined || r.bodySize === null ? RUN_DEFAULTS.bodySize : r.bodySize;
      const bodyPose = r.bodyPose === undefined || r.bodyPose === null ? RUN_DEFAULTS.bodyPose : r.bodyPose;
      if (!RUN_BODY_SIZES.includes(bodySize)) {
        throw new Error(`malformed share link: run bodySize must be one of ${RUN_BODY_SIZES.join(", ")}`);
      }
      if (!RUN_BODY_POSES.includes(bodyPose)) {
        throw new Error(`malformed share link: run bodyPose must be one of ${RUN_BODY_POSES.join(", ")}`);
      }
      const avatarMeasurements = r.avatarMeasurements === undefined ? null : r.avatarMeasurements;
      const poseBlend = r.poseBlend === undefined ? null : r.poseBlend;
      const importedAvatar = r.importedAvatar === undefined ? null : r.importedAvatar;
      for (const [key, value] of [["avatarMeasurements", avatarMeasurements], ["poseBlend", poseBlend], ["importedAvatar", importedAvatar]]) {
        if (value !== null && (typeof value !== "object" || Array.isArray(value))) {
          throw new Error(`malformed share link: run ${key} must be an object or null`);
        }
      }
      run = {
        steps,
        fabric: r.fabric,
        spacingMm: r.spacingMm,
        substeps: r.substeps,
        iterations: r.iterations,
        windSpeedMS: r.windSpeedMS,
        avatar: r.avatar,
        selfCollision: r.selfCollision,
        bodySize,
        bodyPose,
        avatarMeasurements,
        poseBlend,
        importedAvatar,
        legacy: false,
      };
    }
  }
  let drape = null;
  if ((version === FULL_VERSION || version === V5_VERSION) && payload.d !== undefined) {
    drape = decodeDrape(payload.d);
  }
  if (version === FULL_VERSION && kind === "run" && payload.d === undefined && fullPattern && payload.t !== undefined) {
    throw new Error("malformed share link: a v4 run link must not mix template and full pattern fields");
  }
  let timeline = null;
  let rig = null;
  let viewState = null;
  if (version === V5_VERSION) {
    const particleCount = drape ? drape.summary.particle_count : (payload.d && payload.d.s ? payload.d.s.particle_count : 0);
    if (payload.t !== undefined) timeline = decodeTimeline(payload.t, particleCount);
    if (payload.g !== undefined && payload.g !== null) {
      if (typeof payload.g !== "object" || Array.isArray(payload.g) || !Array.isArray(payload.g.joints) || !Array.isArray(payload.g.clips)) {
        throw new Error("malformed share link: the v5 rig clips are invalid");
      }
      rig = payload.g;
    }
    if (payload.c !== undefined && payload.c !== null) {
      if (typeof payload.c !== "object" || Array.isArray(payload.c)) throw new Error("malformed share link: the v5 view state is invalid");
      viewState = payload.c;
    }
    if (kind === "run" && payload.d === undefined && payload.t !== undefined && !payload.p) {
      throw new Error("malformed share link: a v5 run link must not mix template and full pattern fields");
    }
  }
  return {
    kind,
    version,
    full: version === FULL_VERSION || version === V5_VERSION,
    v5: version === V5_VERSION,
    template: fullPattern ? "" : payload.t,
    ops: fullPattern ? [] : payload.e,
    pattern: fullPattern,
    drape,
    timeline,
    rig,
    viewState,
    run,
    token,
    mode,
    linkLength,
    payloadBytes: jsonBytes.length,
  };
}

// ---------------------------------------------------------------------------
// Link length analysis: what each run setting and edit contributes to the
// whole-URL length, plus single-setting cap risk. All lengths are measured by
// building real links with the same builder; nothing is estimated.
// ---------------------------------------------------------------------------

export const RUN_SETTING_LABELS = {
  steps: "steps",
  fabric: "fabric preset",
  spacingMm: "mesh spacing",
  substeps: "substeps",
  iterations: "constraint iterations",
  windSpeedMS: "wind speed",
  avatar: "avatar placement",
  selfCollision: "self-collision",
  bodySize: "avatar size",
  bodyPose: "avatar pose",
  avatarMeasurements: "custom measurements",
  poseBlend: "pose blend",
  importedAvatar: "imported avatar",
};
export const RUN_SETTING_ORDER = ["steps", "fabric", "spacingMm", "substeps", "iterations", "windSpeedMS", "avatar", "selfCollision", "bodySize", "bodyPose", "avatarMeasurements", "poseBlend", "importedAvatar"];

const DEFAULT_FABRICS = ["cotton_poplin", "denim", "silk", "knit_jersey", "wool", "leather", "organza", "neoprene", "linen", "chiffon", "satin", "crepe", "flannel", "corduroy", "canvas", "tweed", "velvet", "nylon", "fleece", "tulle"];

// Values the page's own controls allow (steps 10..300 in steps of 10, spacing
// 20..80 in steps of 5, substeps 1..4, iterations 1..12, wind 0..10 in steps
// of 0.5, avatar and self-collision on/off, the listed fabric presets), plus
// the current value if it came from a link outside the UI range.
function settingTestValues(key, fabricIds, current) {
  const uniq = (list) => {
    const out = [];
    for (const v of list) {
      if (!out.some((x) => x === v || (typeof x === "number" && typeof v === "number" && x === v))) out.push(v);
    }
    return out;
  };
  switch (key) {
    case "steps": {
      const list = [];
      for (let v = 10; v <= 300; v += 10) list.push(v);
      if (typeof current === "number") list.push(current);
      return uniq(list).sort((a, b) => a - b);
    }
    case "fabric": return uniq([...(fabricIds && fabricIds.length ? fabricIds : DEFAULT_FABRICS), current]).filter(Boolean);
    case "spacingMm": {
      const list = [];
      for (let v = 20; v <= 80; v += 5) list.push(v);
      if (typeof current === "number") list.push(current);
      return uniq(list).sort((a, b) => a - b);
    }
    case "substeps": {
      const list = [1, 2, 3, 4];
      if (typeof current === "number") list.push(current);
      return uniq(list).sort((a, b) => a - b);
    }
    case "iterations": {
      const list = [];
      for (let v = 1; v <= 12; v++) list.push(v);
      if (typeof current === "number") list.push(current);
      return uniq(list).sort((a, b) => a - b);
    }
    case "windSpeedMS": {
      const list = [];
      for (let v = 0; v <= 10; v += 0.5) list.push(v);
      if (typeof current === "number") list.push(current);
      return uniq(list).sort((a, b) => a - b);
    }
    case "avatar": return [false, true];
    case "selfCollision": return [false, true];
    case "bodySize": return uniq([...RUN_BODY_SIZES, current]).filter(Boolean);
    case "bodyPose": return uniq([...RUN_BODY_POSES, current]).filter(Boolean);
    default: return [current];
  }
}

export function describeRunSettingValue(key, value) {
  if (key === "avatar" || key === "selfCollision") return value ? "on" : "off";
  if (key === "avatarMeasurements" || key === "poseBlend") return value ? "custom" : "none";
  if (key === "importedAvatar") return value ? `imported (${value.name || "avatar"})` : "none";
  return String(value);
}

export function describeEditOp(op) {
  if (!op || typeof op !== "object") return "edit";
  const base = String(op.op || "edit");
  if (typeof op.name === "string" && op.name.length > 24) return `${base} (${op.name.length.toLocaleString("en-US")}-character name)`;
  if (typeof op.name === "string" && op.name.length > 0) return `${base} "${op.name}"`;
  if (typeof op.piece === "string") return `${base} (${op.piece})`;
  return base;
}

function editSummary(ops, largest) {
  const n = ops.length;
  const counts = new Map();
  for (const op of ops) counts.set(op.op, (counts.get(op.op) || 0) + 1);
  const kinds = [...counts.entries()].slice(0, 3).map(([k, c]) => `${c} × ${k}`).join(", ");
  const kindText = counts.size > 3 ? `${kinds}, ${counts.size - 3} more kind(s)` : kinds;
  return `${n} edit${n === 1 ? "" : "s"}${kindText ? `: ${kindText}` : ""}${largest ? `; largest: ${largest.label} +${largest.chars} chars` : ""}`;
}

/** Per-edit char contribution for a pattern-only link or any link. */
async function editContributions(baseUrl, template, ops, options) {
  const full = await buildShareLink(baseUrl, template, ops, options);
  const none = await buildShareLink(baseUrl, template, [], options);
  const items = [];
  for (let i = 0; i < ops.length; i++) {
    const without = ops.slice(0, i).concat(ops.slice(i + 1));
    const r = await buildShareLink(baseUrl, template, without, options);
    items.push({ index: i, op: ops[i].op, label: describeEditOp(ops[i]), chars: full.length - r.length });
  }
  const sorted = items.slice().sort((a, b) => b.chars - a.chars);
  return { full, noEdits: none, editsContribution: full.length - none.length, items, largest: sorted.length && sorted[0].chars > 0 ? sorted[0] : null };
}

/**
 * Measures a run link against its edits and each run setting.
 * Returns per-setting char cost (link length minus the cheapest tested value of
 * that setting, other settings as they are), the pattern-edit cost, the
 * largest edit, and whether one setting alone can push a fitting link over the
 * 8,000-character cap.
 */
export async function analyzeRunLink(baseUrl, template, ops, run, options = {}) {
  const fabrics = options.fabrics || DEFAULT_FABRICS;
  const editInfo = await editContributions(baseUrl, template, ops, { run });
  const full = editInfo.full;
  const settings = {};
  let singleSetting = null;
  let maxSingleSettingAdd = 0;
  for (const key of RUN_SETTING_ORDER) {
    const values = settingTestValues(key, fabrics, run[key]);
    const rows = [];
    for (const v of values) {
      const r = await buildShareLink(baseUrl, template, ops, { run: { ...run, [key]: v } });
      rows.push({ value: v, length: r.length });
    }
    rows.sort((a, b) => (typeof a.value === "number" && typeof b.value === "number" ? a.value - b.value : String(a.value).localeCompare(String(b.value))));
    let cheapest = rows[0], longest = rows[0];
    for (const row of rows) {
      if (row.length < cheapest.length) cheapest = row;
      if (row.length > longest.length) longest = row;
    }
    const currentRow = rows.find((row) => row.value === run[key]) || { value: run[key], length: full.length };
    const contribution = Math.max(0, full.length - cheapest.length);
    const maxAdd = Math.max(0, longest.length - currentRow.length);
    settings[key] = {
      key, label: RUN_SETTING_LABELS[key], value: run[key],
      cheapestValue: cheapest.value, cheapestLength: cheapest.length,
      maxValue: longest.value, maxLength: longest.length,
      currentLength: currentRow.length, contribution, maxAdd,
    };
    if (maxAdd > maxSingleSettingAdd) maxSingleSettingAdd = maxAdd;
    if (!singleSetting && !full.overCap && longest.length > full.cap) {
      const hit = rows.find((row) => row.length > full.cap && row.value !== run[key]);
      if (hit) singleSetting = { key, label: RUN_SETTING_LABELS[key], value: hit.value, length: hit.length, overBy: hit.length - full.cap };
    }
  }
  const contributors = [];
  if (ops && ops.length && editInfo.editsContribution > 0) {
    contributors.push({
      name: `pattern edits (${editSummary(ops, editInfo.largest)})`,
      chars: editInfo.editsContribution, kind: "edits",
    });
  }
  for (const key of RUN_SETTING_ORDER) {
    const st = settings[key];
    if (st.contribution > 0) contributors.push({
      name: `${st.label} = ${describeRunSettingValue(key, st.value)}`,
      chars: st.contribution, kind: "setting", key,
    });
  }
  contributors.sort((a, b) => b.chars - a.chars);
  const zeroSettings = RUN_SETTING_ORDER.filter((key) => settings[key].contribution === 0).length;
  return {
    kind: "run",
    link: full.link, length: full.length, cap: full.cap, overCap: full.overCap, overBy: full.overBy,
    headroom: Math.max(0, full.cap - full.length),
    payloadBytes: full.payloadBytes, encodedBytes: full.encodedBytes, mode: full.mode,
    edits: ops ? ops.length : 0,
    editsContribution: editInfo.editsContribution,
    largestEdit: editInfo.largest,
    editItems: editInfo.items,
    settings,
    settingZeroCount: zeroSettings,
    contributors,
    singleSetting,
    maxSingleSettingAdd,
  };
}

/** Per-edit char contribution for a pattern-only link. */
export async function analyzePatternLink(baseUrl, template, ops) {
  const editInfo = await editContributions(baseUrl, template, ops, {});
  const full = editInfo.full;
  const contributors = [];
  if (ops && ops.length && editInfo.editsContribution > 0) {
    contributors.push({ name: `pattern edits (${editSummary(ops, editInfo.largest)})`, chars: editInfo.editsContribution, kind: "edits" });
  }
  return {
    kind: "pattern",
    link: full.link, length: full.length, cap: full.cap, overCap: full.overCap, overBy: full.overBy,
    headroom: Math.max(0, full.cap - full.length),
    payloadBytes: full.payloadBytes, encodedBytes: full.encodedBytes, mode: full.mode,
    edits: ops ? ops.length : 0,
    editsContribution: editInfo.editsContribution,
    largestEdit: editInfo.largest,
    editItems: editInfo.items,
    contributors,
  };
}
