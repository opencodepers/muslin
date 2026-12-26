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
// Cap: the whole shared URL must be SHARE_LINK_MAX characters or fewer.

export const SHARE_VERSION = 1;
export const RUN_VERSION = 2;
export const SHARE_LINK_MAX = 8000;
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
};

const encoder = new TextEncoder();
const decoder = new TextDecoder();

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
  const version = kind === "run" ? RUN_VERSION : SHARE_VERSION;
  const payload = { v: version, t: String(template || ""), e: ops || [] };
  let run = null;
  if (kind === "run") {
    const src = options.run;
    const spacingMm = src.spacingMm === undefined ? RUN_DEFAULTS.spacingMm : Number(src.spacingMm);
    const substeps = src.substeps === undefined ? RUN_DEFAULTS.substeps : Number(src.substeps);
    const iterations = src.iterations === undefined ? RUN_DEFAULTS.iterations : Number(src.iterations);
    const windSpeedMS = src.windSpeedMS === undefined ? RUN_DEFAULTS.windSpeedMS : Number(src.windSpeedMS);
    const avatar = src.avatar === undefined || src.avatar === null ? true : Boolean(src.avatar);
    const selfCollision = Boolean(src.selfCollision);
    run = {
      steps: Number(src.steps),
      fabric: String(src.fabric || ""),
      spacingMm,
      substeps,
      iterations,
      windSpeedMS,
      avatar,
      selfCollision,
    };
    payload.r = run;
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
  return {
    kind,
    version,
    template: payload.t,
    edits: payload.e.length,
    run,
    mode,
    compressed: mode === "z",
    token,
    hash,
    link,
    length: link.length,
    cap: SHARE_LINK_MAX,
    overCap: link.length > SHARE_LINK_MAX,
    overBy: Math.max(0, link.length - SHARE_LINK_MAX),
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
  if (linkLength > SHARE_LINK_MAX) {
    throw new Error(`share link is ${linkLength} characters, above the ${SHARE_LINK_MAX}-character cap`);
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
  const maxVersion = kind === "run" ? RUN_VERSION : SHARE_VERSION;
  const match = /^v(\d+)([zp])\.([A-Za-z0-9_-]+)$/.exec(token);
  if (!match) {
    const expected = kind === "run" ? `#run=v${maxVersion}z.<data> or #run=v${maxVersion}p.<data>` : `#pattern=v1z.<data> or #pattern=v1p.<data>`;
    throw new Error(`malformed share link: expected ${expected}`);
  }
  const version = Number(match[1]);
  const allowedVersions = kind === "run" ? [1, RUN_VERSION] : [SHARE_VERSION];
  if (!allowedVersions.includes(version)) {
    const reads = kind === "run" ? `v1 and v${RUN_VERSION}` : `v${SHARE_VERSION}`;
    throw new Error(`unsupported share link version v${version}; this build reads ${reads} for ${kind} links`);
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
      run = {
        steps,
        fabric: r.fabric,
        spacingMm: r.spacingMm,
        substeps: r.substeps,
        iterations: r.iterations,
        windSpeedMS: r.windSpeedMS,
        avatar: r.avatar,
        selfCollision: r.selfCollision,
        legacy: false,
      };
    }
  }
  return {
    kind,
    version,
    template: payload.t,
    ops: payload.e,
    run,
    token,
    mode,
    linkLength,
    payloadBytes: jsonBytes.length,
  };
}
