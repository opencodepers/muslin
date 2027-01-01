// Short share links and link history for Muslin Web.
//
// Share links are long URL fragments (`#run=v5z...`, up to 64,000 characters). An optional
// small server (`muslin-share-server`, see crates/muslin-share-server) stores one payload
// behind a short id: POST /api/share creates it and GET /<id> returns it. With no base URL
// configured, or when the server cannot be reached, the long link stays the fallback and
// nothing breaks.
//
// The base URL is configurable: a field in the Share panel (persisted in localStorage),
// `window.MUSLIN_SHARE_BASE`, or a `?shareBase=` URL parameter. The payload cap (64,000
// characters), base URL rules, id rules and history trimming mirror `muslin_core::share_link`;
// the browser also calls the same core functions through wasm when an engine is available.

export const SHARE_BASE_KEY = "muslin.shareBase.v1";
export const SHARE_HISTORY_KEY = "muslin.shareHistory.v1";
export const SHARE_HISTORY_MAX = 50;
export const SHARE_HISTORY_MAX_CHARS = 2000000;
export const SHARE_PAYLOAD_MAX = 64000;
export const SHARE_CREATE_PATH = "/api/share";
export const SHORT_ID_RE = /^[A-Za-z0-9_-]{4,32}$/;

function storageGet(key) {
  try {
    return window.localStorage.getItem(key);
  } catch (e) {
    return null;
  }
}

function storageSet(key, value) {
  try {
    window.localStorage.setItem(key, value);
    return true;
  } catch (e) {
    return false;
  }
}

function storageRemove(key) {
  try {
    window.localStorage.removeItem(key);
    return true;
  } catch (e) {
    return false;
  }
}

/** Normalise a short-link server base URL. Returns "" for empty or invalid input. */
export function normalizeShareBase(base) {
  const trimmed = String(base === undefined || base === null ? "" : base).trim();
  if (!trimmed || trimmed.length > 2048) return "";
  if (/[\u0000-\u0020"'<>]/.test(trimmed)) return "";
  const lower = trimmed.toLowerCase();
  let scheme = "";
  if (lower.startsWith("https://")) scheme = "https://";
  else if (lower.startsWith("http://")) scheme = "http://";
  else return "";
  const rest = trimmed.slice(scheme.length).replace(/\/+$/, "");
  if (!rest || rest.includes("?") || rest.includes("#")) return "";
  const host = rest.split("/")[0];
  if (!host || host.startsWith(":") || host.endsWith(":") || host.includes("::") || host.includes("@")) return "";
  const colon = host.lastIndexOf(":");
  if (colon >= 0) {
    const port = host.slice(colon + 1);
    if (port && (!/^\d+$/.test(port) || Number(port) > 65535)) return "";
  }
  return `${trimmed.slice(0, scheme.length)}${rest}`;
}

/** Base URL configured for this page: localStorage field, then window config, then ?shareBase=. */
export function readShareBase() {
  const saved = normalizeShareBase(storageGet(SHARE_BASE_KEY) || "");
  if (saved) return saved;
  const globalBase = typeof window !== "undefined" ? normalizeShareBase(window.MUSLIN_SHARE_BASE || "") : "";
  if (globalBase) return globalBase;
  try {
    const param = new URLSearchParams(window.location.search || "").get("shareBase");
    const fromParam = normalizeShareBase(param || "");
    if (fromParam) return fromParam;
  } catch (e) {}
  return "";
}

/** Save (or clear) the configured base URL. Returns the normalised value ("" when cleared). */
export function writeShareBase(base) {
  const normalized = normalizeShareBase(base);
  if (normalized) storageSet(SHARE_BASE_KEY, normalized);
  else storageRemove(SHARE_BASE_KEY);
  return normalized;
}

/** Parse `http(s)://host[:port]/<id>` into { base, id }, else null. */
export function parseShortLink(url) {
  const trimmed = String(url === undefined || url === null ? "" : url).trim();
  if (!trimmed || trimmed.includes("#") || trimmed.includes("?")) return null;
  if (!/^https?:\/\//i.test(trimmed)) return null;
  const schemeEnd = trimmed.indexOf("//") + 2;
  const rest = trimmed.slice(schemeEnd);
  const slash = rest.indexOf("/");
  if (slash < 0) return null;
  const host = rest.slice(0, slash);
  const path = rest.slice(slash + 1);
  if (!host || !path || path.includes("/")) return null;
  if (!SHORT_ID_RE.test(path)) return null;
  const base = normalizeShareBase(trimmed.slice(0, schemeEnd + host.length));
  if (!base) return null;
  return { base, id: path };
}

function withTimeout(options) {
  const fetchImpl = options.fetchImpl || (typeof fetch === "function" ? fetch.bind(globalThis) : null);
  if (!fetchImpl) return { error: "fetch is not available" };
  const controller = typeof AbortController === "function" ? new AbortController() : null;
  const timeoutMs = Math.max(100, Number(options.timeoutMs) || 4000);
  const timer = controller ? setTimeout(() => controller.abort(), timeoutMs) : null;
  return { fetchImpl, signal: controller ? controller.signal : undefined, clear: () => timer && clearTimeout(timer) };
}

/**
 * Store one long share payload behind a short id: POST `<base>/api/share`.
 * Returns { ok:true, id, url, base, chars, elapsedMs } or
 * { ok:false, skipped?, status?, elapsedMs, error }.
 */
export async function createShortShare(base, payload, options = {}) {
  const baseNorm = normalizeShareBase(base);
  if (!baseNorm) {
    return { ok: false, skipped: true, error: "no short-link server base URL configured; the long link is used" };
  }
  const text = String(payload === undefined || payload === null ? "" : payload);
  const chars = [...text].length;
  if (chars === 0) return { ok: false, error: "share payload is empty" };
  if (chars > SHARE_PAYLOAD_MAX) {
    return { ok: false, error: `share payload is ${chars} characters, above the ${SHARE_PAYLOAD_MAX}-character cap` };
  }
  if (/[\u0000-\u0008\u000a-\u001f]/.test(text)) {
    return { ok: false, error: "share payload must be a single line without control characters" };
  }
  const net = withTimeout(options);
  if (net.error) return { ok: false, skipped: true, error: net.error };
  const started = typeof performance !== "undefined" ? performance.now() : Date.now();
  try {
    const res = await net.fetchImpl(`${baseNorm}${SHARE_CREATE_PATH}`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ payload: text }),
      signal: net.signal,
    });
    const bodyText = await res.text();
    const elapsedMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - started;
    let body = null;
    try {
      body = JSON.parse(bodyText);
    } catch (e) {}
    if (!res.ok) {
      return { ok: false, status: res.status, elapsedMs, error: (body && body.error) || bodyText || `HTTP ${res.status}` };
    }
    if (!body || typeof body.id !== "string" || !SHORT_ID_RE.test(body.id)) {
      return { ok: false, status: res.status, elapsedMs, error: "server returned no valid short id" };
    }
    return { ok: true, id: body.id, url: `${baseNorm}/${body.id}`, base: baseNorm, chars: Number(body.chars) || chars, elapsedMs };
  } catch (e) {
    const elapsedMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - started;
    return { ok: false, elapsedMs, error: String((e && e.message) || e) };
  } finally {
    net.clear();
  }
}

/**
 * Fetch the payload stored behind a short id: GET `<base>/<id>`.
 * Returns { ok:true, payload, elapsedMs } or { ok:false, status?, elapsedMs, error }.
 */
export async function fetchShortPayload(base, id, options = {}) {
  const baseNorm = normalizeShareBase(base);
  if (!baseNorm) return { ok: false, error: "no short-link server base URL configured" };
  if (!SHORT_ID_RE.test(String(id || ""))) return { ok: false, error: "invalid short id" };
  const net = withTimeout(options);
  if (net.error) return { ok: false, error: net.error };
  const started = typeof performance !== "undefined" ? performance.now() : Date.now();
  try {
    const res = await net.fetchImpl(`${baseNorm}/${encodeURIComponent(id)}`, { method: "GET", signal: net.signal });
    const bodyText = await res.text();
    const elapsedMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - started;
    if (!res.ok) {
      let reason = bodyText;
      try {
        const parsed = JSON.parse(bodyText);
        if (parsed && parsed.error) reason = parsed.error;
      } catch (e) {}
      return { ok: false, status: res.status, elapsedMs, error: reason || `HTTP ${res.status}` };
    }
    if (!bodyText) return { ok: false, status: res.status, elapsedMs, error: "server returned an empty payload" };
    return { ok: true, payload: bodyText, elapsedMs };
  } catch (e) {
    const elapsedMs = (typeof performance !== "undefined" ? performance.now() : Date.now()) - started;
    return { ok: false, elapsedMs, error: String((e && e.message) || e) };
  } finally {
    net.clear();
  }
}

/** Resolve a pasted short link URL to its long payload. Returns { ok, payload, base, id, error? }. */
export async function resolveShortLink(url, options = {}) {
  const parsed = parseShortLink(url);
  if (!parsed) return { ok: false, notShort: true, error: "not a short link" };
  const got = await fetchShortPayload(parsed.base, parsed.id, options);
  return { ...got, base: parsed.base, id: parsed.id };
}

// ---------------------------------------------------------------------------
// Link history (localStorage). The trimming mirrors `muslin_core::push_share_history`
// (newest first, duplicate URLs replaced, at most 50 entries and 2,000,000 URL characters).
// ---------------------------------------------------------------------------

export function makeShareHistoryEntry(fields = {}) {
  const url = String(fields.url || "");
  return {
    id: String(fields.id || ""),
    kind: String(fields.kind || ""),
    url,
    short: Boolean(fields.short),
    base: String(fields.base || ""),
    template: String(fields.template || ""),
    chars: Number.isFinite(Number(fields.chars)) ? Number(fields.chars) : [...url].length,
    payload_chars: Number.isFinite(Number(fields.payloadChars)) ? Number(fields.payloadChars) : 0,
    created_at_ms: Number.isFinite(Number(fields.createdAtMs)) ? Number(fields.createdAtMs) : Date.now(),
    label: String(fields.label || ""),
  };
}

/** JS mirror of `muslin_core::push_share_history`; returns { entries, trimmed }. */
export function trimShareHistory(entries, entry) {
  const list = (Array.isArray(entries) ? entries : []).filter((e) => e && typeof e.url === "string");
  const rest = list.filter((e) => e.url !== entry.url);
  rest.unshift(entry);
  let trimmed = false;
  while (rest.length > SHARE_HISTORY_MAX) {
    rest.pop();
    trimmed = true;
  }
  let total = rest.reduce((sum, e) => sum + [...e.url].length, 0);
  while (total > SHARE_HISTORY_MAX_CHARS && rest.length > 1) {
    const dropped = rest.pop();
    total -= [...dropped.url].length;
    trimmed = true;
  }
  return { entries: rest, trimmed };
}

export function readShareHistory() {
  const raw = storageGet(SHARE_HISTORY_KEY);
  if (!raw) return [];
  try {
    const list = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    return list.filter((e) => e && typeof e.url === "string" && typeof e.chars === "number");
  } catch (e) {
    return [];
  }
}

export function writeShareHistory(entries) {
  let list = Array.isArray(entries) ? entries.slice() : [];
  while (true) {
    try {
      if (list.length === 0) {
        storageRemove(SHARE_HISTORY_KEY);
        return [];
      }
      if (storageSet(SHARE_HISTORY_KEY, JSON.stringify(list))) return list;
    } catch (e) {}
    if (list.length <= 1) {
      storageRemove(SHARE_HISTORY_KEY);
      return [];
    }
    list = list.slice(0, list.length - 1);
  }
}

/**
 * Add one entry to the stored history. Uses the core trimming through the wasm engine when
 * available, else the JS mirror. Returns the new list.
 */
export function addShareHistoryEntry(fields, engine = null) {
  const entry = makeShareHistoryEntry(fields);
  const current = readShareHistory();
  let next = null;
  if (engine && typeof engine.shareHistoryPush === "function") {
    try {
      const res = engine.shareHistoryPush(current, entry);
      if (res && res.ok && Array.isArray(res.entries)) next = res.entries;
    } catch (e) {}
  }
  if (!next) next = trimShareHistory(current, entry).entries;
  return writeShareHistory(next);
}

export function clearShareHistory() {
  storageRemove(SHARE_HISTORY_KEY);
}
