// Share links for Muslin Web: compact, versioned links in the URL fragment,
// with no backend. The fragment never leaves the browser.
//
// Format (version 1):
//   #pattern=v1<mode>.<base64url payload>   pattern link
//   #run=v1<mode>.<base64url payload>       pattern + run settings link
//   mode "z": payload bytes are deflate-raw compressed (CompressionStream)
//   mode "p": payload bytes are plain (no CompressionStream, or compression
//             did not make the payload smaller)
//   pattern payload: UTF-8 JSON {"v":1,"t":"<template id>","e":[<edit ops>]}
//   run payload:     UTF-8 JSON {"v":1,"t":"<template id>","e":[<edit ops>],
//                                "r":{"steps":<1..1000>,"fabric":"<preset id>"}}
// The payload carries the template id, the edit operations accepted by
// muslin-core and (for a run link) the run settings, not the pattern mesh,
// not the simulated mesh/drape and not manual UV edits. Replaying the ops on
// the template rebuilds the pattern; the receiving browser computes the mesh
// itself. A run link also opens straight into a run: the page restores the
// steps and fabric preset and starts the drape on load.
//
// Cap: the whole shared URL must be SHARE_LINK_MAX characters or fewer.

export const SHARE_VERSION = 1;
export const SHARE_LINK_MAX = 8000;
export const SHARE_HASH_PREFIX = "#pattern=";
export const RUN_HASH_PREFIX = "#run=";
export const RUN_MIN_STEPS = 1;
export const RUN_MAX_STEPS = 1000;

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

/**
 * Builds a share link for the template id and the list of applied edit ops.
 * Pass `options.run = { steps, fabric }` to build a run link that also carries
 * the run settings; without it the link is the pattern-only format (unchanged).
 */
export async function buildShareLink(baseUrl, template, ops, options = {}) {
  const cleanBase = String(baseUrl || "").split("#")[0];
  const kind = options && options.run ? "run" : "pattern";
  const payload = { v: SHARE_VERSION, t: String(template || ""), e: ops || [] };
  let run = null;
  if (kind === "run") {
    const steps = Number(options.run.steps);
    const fabric = String(options.run.fabric || "");
    run = { steps, fabric };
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
  const token = `v${SHARE_VERSION}${mode}.${bytesToB64u(body)}`;
  const prefix = kind === "run" ? RUN_HASH_PREFIX : SHARE_HASH_PREFIX;
  const hash = prefix + token;
  const link = cleanBase + hash;
  return {
    kind,
    version: SHARE_VERSION,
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
  const match = /^v(\d+)([zp])\.([A-Za-z0-9_-]+)$/.exec(token);
  if (!match) {
    throw new Error(`malformed share link: expected #${kind}=v1z.<data> or #${kind}=v1p.<data>`);
  }
  const version = Number(match[1]);
  if (version !== SHARE_VERSION) {
    throw new Error(`unsupported share link version v${version}; this build reads v${SHARE_VERSION}`);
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
  if (payload.v !== SHARE_VERSION) {
    throw new Error(`unsupported share link version ${JSON.stringify(payload.v)}; this build reads v${SHARE_VERSION}`);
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
    run = { steps, fabric: r.fabric };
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
