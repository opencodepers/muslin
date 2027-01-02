// Muslin Web: browser studio around muslin-core (WebAssembly). The core builds
// the pattern templates, runs the real particle cloth solver and writes the
// exports. This file is the Spectrum 2 workspace, the WebGL 3D drape view, the 2D
// pattern canvas and the export buttons.

import { loadEngine } from "./wasm.js";
import { detectSolverThreads, planWorkerPool, THREADS_MAX_WORKERS } from "./threads.js";
import { icon } from "./icons.js";
import { buildShareLink, decodeShareLink, SHARE_LINK_MAX, analyzeRunLink, analyzePatternLink, RUN_SETTING_ORDER, describeRunSettingValue } from "./share.js";
import { readShareBase, writeShareBase, normalizeShareBase, createShortShare, fetchShortPayload, parseShortLink, readShareHistory, addShareHistoryEntry, clearShareHistory } from "./share-links.js";
import { installPrimitives, openDialog, closeDialog, syncAllSliderFills, syncSliderFill, showToast, Table } from "./primitives.js";

const enginePromise = loadEngine("muslin_web.wasm");

const state = {
  engine: null,
  templates: [],
  backend: "WebGL 2",
  gl: null,
  gl2: false,
  ctx2d: null,
  ready: false,
  view: "3d",
  panel: "pattern",
  wireframe: false,
  showCollision: false,
  collision: null,
  template: "drape",
  fabric: "cotton_poplin",
  fabricPattern: "plain",
  fabrics: [],
  fabricPreviewImg: null,
  fabricPreviewImgToken: -1,
  fabricPreviewToken: 0,
  fabricPreviewUrl: "",
  bodySize: "m",
  bodyPose: "a_pose",
  bodyMotion: "none",
  bodyMotionCycles: 1,
  rigAnimation: false,
  rig: null,
  rigJoint: 0,
  rigClip: "",
  rigHandle: "",
  rigKeyTime: null,
  rigEasingTime: null,
  rigKeyEasing: "linear",
  rigIkReport: null,
  rigEditMessage: "",
  rigExport: null,
  rigPreview: null,
  rigPreviewClip: "",
  rigPreviewTime: 0,
  rigPreviewPlaying: false,
  rigPreviewSpeed: 1.0,
  rigPreviewRaf: null,
  rigPreviewLast: null,
  rigPreviewClock: 0,
  rigPreviewShowSkeleton: true,
  rigPaintJoint: "",
  rigPaintRadius: 0.12,
  rigPaintStrength: 0.6,
  rigPaintFalloff: "smooth",
  rigPaintMode: false,
  rigPaintReport: null,
  rigPaintStroke: null,
  rigPaintStrokeId: 0,
  rigStrokes: 0,
  rigPoseEnabled: false,
  rigPoseAxis: "z",
  rigPoseAngle: 45,
  rigPose: null,
  bodyMotionPeakDisplacementM: 0,
  frameIntervalS: null,
  bodyFrameInfo: null,
  avatarOptions: { sizes: [], poses: [] },
  mapping: null,
  mappingError: null,
  viewMapping: false,
  importedAvatar: null,
  importedAvatarSummary: null,
  avatarMeasurements: null,
  poseBlend: null,
  steps: 60,
  spacingMm: 45,
  substeps: 1,
  iterations: 4,
  avatar: false,
  windSpeedMS: 0,
  selfCollision: false,
  frames: [],
  current_frame: 0,
  playing: false,
  loop_playback: true,
  playback_speed: 1.0,
  playAccum: 0,
  playRaf: null,
  validation: [],
  pattern: null,
  patternOrigin: "template",
  patternImport: null,
  editLog: [],
  redoLog: [],
  share: null,
  shareRun: null,
  shareFull: null,
  shareFullRun: null,
  shareV5: null,
  shareV5Run: null,
  shareV5PatAnalysis: null,
  shareV5Analysis: null,
  rigFull: null,
  shareLast: null,
  shareBoot: null,
  sharePatAnalysis: null,
  shareAnalysis: null,
  shareNotCarried: null,
  shareShort: null,
  shareHistory: [],
  notCarriedAtCopy: null,
  simCapWarning: "",
  edit: { piece: null, point: "start" },
  editSel: {},
  selection: [],
  selDrag: null,
  selectionDraw: null,
  uv: null,
  uvIsland: 0,
  simPath: "main",
  undoDepth: 0,
  redoDepth: 0,
  result: null,
  positions: null,
  triangles: null,
  trims: [],
  buttonholes: [],
  attachments: null,
  attachmentDraw: null,
  markerDraw: null,
  band: null,
  bandDraw: null,
  bandLast: null,
  drag: null,
  drag3d: null,
  drag3dItems: null,
  patternPositions: null,
  exportReport: null,
  pieceRegions: [],
  wallMs: 0,
  view3d: null,
  view2d: null,
  camera: { yaw: 0.72, pitch: 0.34, dist: 2.35 },
  pointer: { down: false, lastX: 0, lastY: 0 },
  busy: false,
  message: "",
  lastError: "",
};

const $ = (id) => document.getElementById(id);
// Spectrum 2 tokens for canvas drawing: every colour comes from the generated
// token layer (web/vendor/spectrum2.css), never from a colour literal here.
function tok(name) {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}
function rgbAlpha(rgb, alpha) {
  const fn = "rgb" + "a";
  return `${fn}(${Math.round(rgb[0] * 255)}, ${Math.round(rgb[1] * 255)}, ${Math.round(rgb[2] * 255)}, ${alpha})`;
}
function tokAlpha(name, alpha) {
  const m = tok(name).match(/[\d.]+/g) || ["0", "0", "0"];
  const fn = "rgb" + "a";
  const a = (m.length > 3 ? Number(m[3]) : 1) * alpha;
  return `${fn}(${m[0]}, ${m[1]}, ${m[2]}, ${a.toFixed(3)})`;
}
// Pattern outliner colours per piece: 2D fills use a hue per piece, mixed from
// one S2 visual token so no raw colour is written here.
function pieceAlpha(idx, alpha) {
  const cols = ["--spectrum-accent-visual-color", "--spectrum-positive-visual-color", "--spectrum-notice-visual-color", "--spectrum-informative-visual-color", "--spectrum-negative-visual-color"];
  return tokAlpha(cols[idx % cols.length], alpha);
}
const canvas3d = $("viewport3d");
const canvas2d = $("viewport2d");
function fabricList() {
  return state.fabrics.length ? state.fabrics.map((f) => [f.id, f.name]) : FABRICS;
}
function fabricInfo(id) {
  return state.fabrics.find((f) => f.id === id) || null;
}
function fabricLabel(id) {
  const info = fabricInfo(id);
  if (info) return info.name;
  const legacy = FABRICS.find(([fid]) => fid === id);
  return legacy ? legacy[1] : id;
}
function avatarSizes() {
  return state.avatarOptions.sizes.length ? state.avatarOptions.sizes.map((v) => [v.id, v.label]) : [["s", "S"], ["m", "M"], ["l", "L"]];
}
function avatarPoses() {
  return state.avatarOptions.poses.length ? state.avatarOptions.poses.map((v) => [v.id, v.label]) : [["a_pose", "A-pose"], ["t_pose", "T-pose"], ["arms_down", "Arms down"], ["sitting", "Sitting"]];
}
function linearBaseToSrgb(info) {
  const c = info && info.base_color ? info.base_color : [0.87, 0.82, 0.74];
  const convert = (v) => {
    const x = Math.max(0, Math.min(1, v));
    return x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055;
  };
  return [convert(c[0]), convert(c[1]), convert(c[2])];
}
const FABRICS = [
  ["cotton_poplin", "Cotton poplin"], ["denim", "Denim"], ["silk", "Silk"], ["knit_jersey", "Knit jersey"],
  ["wool", "Wool"], ["leather", "Leather"], ["organza", "Organza"], ["neoprene", "Neoprene"],
  ["linen", "Linen"], ["chiffon", "Chiffon"], ["satin", "Satin"], ["crepe", "Crepe"],
  ["flannel", "Flannel"], ["corduroy", "Corduroy"], ["canvas", "Canvas"], ["tweed", "Tweed"],
  ["velvet", "Velvet"], ["nylon", "Nylon"], ["fleece", "Fleece"], ["tulle", "Tulle"],
];
const PIECE_COLORS = [
  [0.79, 0.47, 0.25], [0.30, 0.55, 0.76], [0.84, 0.68, 0.32], [0.35, 0.65, 0.46],
  [0.65, 0.42, 0.74], [0.82, 0.52, 0.36], [0.42, 0.68, 0.78], [0.74, 0.72, 0.64],
];

// ---------------------------------------------------------------------------
// Matrix helpers for orbit camera and projection.
// ---------------------------------------------------------------------------
function perspective(fovy, aspect, near, far) {
  const f = 1 / Math.tan(fovy / 2);
  const nf = 1 / (near - far);
  return new Float32Array([
    f / aspect, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (far + near) * nf, -1,
    0, 0, 2 * far * near * nf, 0,
  ]);
}
function normalize3(v) {
  const l = Math.hypot(v[0], v[1], v[2]) || 1;
  return [v[0] / l, v[1] / l, v[2] / l];
}
function cross3(a, b) {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}
function dot3(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
function lookAt(eye, target, up) {
  const z = normalize3([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
  const x = normalize3(cross3(up, z));
  const y = cross3(z, x);
  return new Float32Array([
    x[0], y[0], z[0], 0,
    x[1], y[1], z[1], 0,
    x[2], y[2], z[2], 0,
    -dot3(x, eye), -dot3(y, eye), -dot3(z, eye), 1,
  ]);
}
function mul4(a, b) {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c++) {
    for (let r = 0; r < 4; r++) {
      out[c * 4 + r] =
        a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// WebGL setup for the 3D drape view.
// ---------------------------------------------------------------------------
const clothVS = `
attribute vec3 a_pos; attribute vec3 a_nrm; attribute vec3 a_col; attribute vec2 a_uv;
uniform mat4 u_mvp; uniform float u_pos_scale; varying vec3 v_nrm; varying vec3 v_col; varying vec2 v_uv;
void main() { v_nrm = a_nrm; v_col = a_col; v_uv = a_uv; gl_Position = u_mvp * vec4(a_pos * u_pos_scale, 1.0); }`;
const clothFS = `
precision mediump float;
varying vec3 v_nrm; varying vec3 v_col; varying vec2 v_uv; uniform float u_wire; uniform float u_use_tex; uniform float u_tex_mean; uniform sampler2D u_tex;
void main() {
  if (u_wire > 0.5) { gl_FragColor = vec4(0.96, 0.86, 0.62, 1.0); return; }
  vec3 n = normalize(v_nrm);
  vec3 l1 = normalize(vec3(0.5, 0.8, 0.45));
  vec3 l2 = normalize(vec3(-0.6, 0.25, -0.5));
  float d1 = abs(dot(n, l1));
  float d2 = abs(dot(n, l2));
  float rim = pow(1.0 - abs(n.z), 2.0) * 0.25;
  vec3 rimc = vec3(0.12, 0.10, 0.08) * rim;
  // Core-baked fabric texture mapped by pattern-position UVs: its weave luminance
  // modulates the warm cloth palette so every fabric pattern reads on the 3D cloth.
  float tl = dot(texture2D(u_tex, v_uv).rgb, vec3(0.299, 0.587, 0.114));
  float detail = clamp(1.0 + (tl - u_tex_mean) * 4.5, 0.55, 1.6);
  vec3 base = mix(v_col, v_col * detail, u_use_tex);
  vec3 c = base * (0.28 + 0.62 * d1 + 0.22 * d2) + rimc;
  gl_FragColor = vec4(pow(c, vec3(0.92)), 1.0);
}`;

const gfx = { prog: null, fill: null, wire: null, fabricTex: null };

function compileShader(type, src) {
  const gl = state.gl;
  const s = gl.createShader(type);
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) || "shader compile failed");
  return s;
}
function linkProgram(vs, fs) {
  const gl = state.gl;
  const p = gl.createProgram();
  gl.attachShader(p, compileShader(gl.VERTEX_SHADER, vs));
  gl.attachShader(p, compileShader(gl.FRAGMENT_SHADER, fs));
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) || "program link failed");
  return p;
}

function initGL() {
  const opts = { antialias: true, preserveDrawingBuffer: true, alpha: false };
  const force1 = new URLSearchParams(location.search).get("gl") === "1";
  let gl = null;
  if (!force1) {
    try { gl = canvas3d.getContext("webgl2", opts); } catch (e) { gl = null; }
  }
  state.gl2 = Boolean(gl);
  if (!gl) gl = canvas3d.getContext("webgl", opts) || canvas3d.getContext("experimental-webgl", opts);
  if (!gl) throw new Error("WebGL is not available in this browser");
  state.gl = gl;
  state.backend = state.gl2 ? "WebGL 2" : "WebGL 1";
  gfx.prog = linkProgram(clothVS, clothFS);
  state.ctx2d = canvas2d.getContext("2d");
  resizeCanvases();
  if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => { resizeCanvases(); draw(); }).observe($("canvas-wrap"));
  window.addEventListener("resize", () => { resizeCanvases(); draw(); });
}
function resizeCanvases() {
  const wrap = $("canvas-wrap");
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(1, Math.round(wrap.clientWidth * dpr));
  const h = Math.max(1, Math.round(wrap.clientHeight * dpr));
  if (canvas3d.width !== w || canvas3d.height !== h) {
    canvas3d.width = w;
    canvas3d.height = h;
    if (state.gl) state.gl.viewport(0, 0, w, h);
  }
  if (canvas2d.width !== w || canvas2d.height !== h) {
    canvas2d.width = w;
    canvas2d.height = h;
  }
}

function cameraMatrices() {
  const { yaw, pitch, dist } = state.camera;
  const cp = Math.cos(pitch);
  const eye = [dist * cp * Math.sin(yaw), dist * Math.sin(pitch), dist * cp * Math.cos(yaw)];
  const view = lookAt(eye, [0, 0, 0], [0, 1, 0]);
  const aspect = canvas3d.width > 0 && canvas3d.height > 0 ? canvas3d.width / canvas3d.height : 1.6;
  const proj = perspective((45 * Math.PI) / 180, aspect, 0.05, 60);
  return { eye, view, proj, vp: mul4(proj, view) };
}

// ---------------------------------------------------------------------------
// 3D cloth drag handle: the mean cloth particle of the selected piece, projected
// through the same camera matrices as the mesh. A screen drag is solved to a
// world X/Z delta and mapped to a pattern-space translation in millimetres.
// ---------------------------------------------------------------------------
function projectWorldCss(w) {
  const m = state.view3d;
  if (!m || !state.gl) return null;
  const { vp } = cameraMatrices();
  const k = m.k, c = m.center;
  const nx = (w[0] - c[0]) * k, ny = (w[1] - c[1]) * k, nz = (w[2] - c[2]) * k;
  const cx = vp[0] * nx + vp[4] * ny + vp[8] * nz + vp[12];
  const cy = vp[1] * nx + vp[5] * ny + vp[9] * nz + vp[13];
  const cw = vp[3] * nx + vp[7] * ny + vp[11] * nz + vp[15];
  if (!(cw > 1e-6)) return null;
  const rect = canvas3d.getBoundingClientRect();
  return {
    x: rect.left + (cx / cw * 0.5 + 0.5) * rect.width,
    y: rect.top + (1 - (cy / cw * 0.5 + 0.5)) * rect.height,
  };
}
function pieceRegionMean(pieceId) {
  const region = (state.pieceRegions || []).find((r) => r.id === pieceId);
  if (!region || !state.positions) return null;
  const [start, end] = region.particles;
  if (!(end > start) || end * 3 > state.positions.length) return null;
  const sum = [0, 0, 0];
  for (let i = start; i < end; i++) {
    for (let a = 0; a < 3; a++) sum[a] += state.positions[i * 3 + a];
  }
  const n = end - start;
  return [sum[0] / n, sum[1] / n, sum[2] / n];
}
function drag3dHandle() {
  if (state.view !== "3d" || !state.view3d || !state.result) return null;
  const piece = currentPiece();
  if (!piece) return null;
  const world = pieceRegionMean(piece.id);
  if (!world) return null;
  const css = projectWorldCss(world);
  if (!css) return null;
  return { piece: piece.id, x: css.x, y: css.y, world };
}
function drag3dBasis(world) {
  const step = 0.01;
  const p0 = projectWorldCss(world);
  const px = projectWorldCss([world[0] + step, world[1], world[2]]);
  const pz = projectWorldCss([world[0], world[1], world[2] + step]);
  if (!p0 || !px || !pz) return null;
  const j = [
    [(px.x - p0.x) / step, (pz.x - p0.x) / step],
    [(px.y - p0.y) / step, (pz.y - p0.y) / step],
  ];
  const det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
  if (!Number.isFinite(det) || Math.abs(det) < 1e-6) return null;
  return j;
}
function drag3dTranslation(basis, dx, dy) {
  const det = basis[0][0] * basis[1][1] - basis[0][1] * basis[1][0];
  if (!Number.isFinite(det) || Math.abs(det) < 1e-6) return null;
  // Δscreen = J * [Δwx, Δwz]; pattern mm = (Δwx * 1000, -Δwz * 1000).
  const dwx = (dx * basis[1][1] - basis[0][1] * dy) / det;
  const dwz = (basis[0][0] * dy - dx * basis[1][0]) / det;
  return [dwx * 1000, -dwz * 1000];
}
// The rotation knob sits 30 CSS px above the move ring. A drag turns the piece
// about its own mean (the piece outline bounding-box centre, the same pivot as
// the 2D rotation handle) in the cloth plane: the pointer vector from the ring
// is mapped through the inverse handle basis to pattern millimetres, and the
// change of its pattern-space angle is the rotation in degrees.
const DRAG3D_ROT_OFFSET_PX = 30;
function drag3dRotateHandle() {
  const h = drag3dHandle();
  if (!h) return null;
  const piece = currentPiece();
  if (!piece) return null;
  const b = pieceBounds(piece);
  return {
    piece: h.piece, x: h.x, y: h.y, world: h.world,
    knobX: h.x, knobY: h.y - DRAG3D_ROT_OFFSET_PX,
    pivot: [(b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2],
  };
}
function drag3dRotateDeg(drag, clientX, clientY) {
  const v = drag3dTranslation(drag.basis, clientX - drag.x, clientY - drag.y);
  if (!v) return drag.deg || 0;
  return ((Math.atan2(v[1], v[0]) - drag.startAngle) * 180) / Math.PI;
}
let drag3dEl = null;
let drag3dRotEl = null;
function updateDrag3dHandle() {
  if (!drag3dEl) {
    drag3dEl = document.createElement("div");
    drag3dEl.id = "drag3d-handle";
    drag3dEl.className = "tm-drag3d-handle";
    drag3dEl.hidden = true;
    canvas3d.parentElement.appendChild(drag3dEl);
  }
  if (!drag3dRotEl) {
    drag3dRotEl = document.createElement("div");
    drag3dRotEl.id = "drag3d-rot";
    drag3dRotEl.className = "tm-drag3d-rot";
    drag3dRotEl.hidden = true;
    canvas3d.parentElement.appendChild(drag3dRotEl);
  }
  const h = state.view === "3d" ? drag3dHandle() : null;
  if (!h) { drag3dEl.hidden = true; drag3dRotEl.hidden = true; return; }
  const wrap = canvas3d.parentElement.getBoundingClientRect();
  const off = state.drag3d || { dx: 0, dy: 0 };
  drag3dEl.hidden = false;
  drag3dEl.style.transform = `translate(${h.x - wrap.left + off.dx}px, ${h.y - wrap.top + off.dy}px)`;
  drag3dEl.dataset.piece = h.piece;
  drag3dEl.classList.toggle("active", Boolean(state.drag3d && state.drag3d.kind !== "rotate"));
  const rh = drag3dRotateHandle();
  if (!rh) { drag3dRotEl.hidden = true; return; }
  drag3dRotEl.hidden = false;
  drag3dRotEl.style.transform = `translate(${rh.knobX - wrap.left}px, ${rh.knobY - wrap.top}px)`;
  drag3dRotEl.dataset.piece = rh.piece;
  drag3dRotEl.classList.toggle("active", Boolean(state.drag3d && state.drag3d.kind === "rotate"));
}

// 3D drag handles for individual selection items (points, trims, buttonholes).
// Each handle sits on the cloth particle nearest to the item's pattern-space anchor;
// dragging it moves only that item in the pattern plane through transform_selection.
function patternAnchorWorld(pieceId, mm) {
  const region = (state.pieceRegions || []).find((r) => r.id === pieceId);
  const pp = state.patternPositions;
  if (!region || !pp || !state.positions || !region.particles) return null;
  const [start, end] = region.particles;
  if (!(end > start) || end * 2 > pp.length || end * 3 > state.positions.length) return null;
  let best = -1, bestD = Infinity;
  for (let i = start; i < end; i++) {
    const dx = pp[i * 2] - mm[0], dy = pp[i * 2 + 1] - mm[1];
    const d = dx * dx + dy * dy;
    if (d < bestD) { bestD = d; best = i; }
  }
  if (best < 0) return null;
  return [state.positions[best * 3], state.positions[best * 3 + 1], state.positions[best * 3 + 2]];
}
function drag3dItemHandles() {
  if (!state.result) return [];
  if (state.view !== "3d" || !state.view3d || !state.pattern) return [];
  const out = [];
  for (const item of state.selection || []) {
    if (!["point", "trim", "buttonhole"].includes(item.type)) continue;
    const geo = selectionItemGeometry(item);
    if (!geo || !geo.points.length) continue;
    let pieceId = item.piece;
    if (!pieceId && item.type === "trim") {
      const tr = (state.pattern.trims || []).find((t) => t.id === item.trim);
      pieceId = tr ? tr.piece : null;
    } else if (!pieceId && item.type === "buttonhole") {
      const bh = (state.pattern.buttonholes || []).find((b) => b.id === item.buttonhole);
      pieceId = bh ? bh.piece : null;
    }
    if (!pieceId) continue;
    const mm = geo.points[0];
    const world = patternAnchorWorld(pieceId, mm);
    if (!world) continue;
    const css = projectWorldCss(world);
    if (!css) continue;
    out.push({ key: selectionKey(item), item, type: item.type, piece: pieceId, mm, world, x: css.x, y: css.y });
  }
  return out;
}
let drag3dItemsEl = null;
function updateDrag3dItemHandles() {
  if (!drag3dItemsEl) {
    drag3dItemsEl = document.createElement("div");
    drag3dItemsEl.id = "drag3d-items";
    canvas3d.parentElement.appendChild(drag3dItemsEl);
  }
  const handles = state.view === "3d" ? drag3dItemHandles() : [];
  const wrap = canvas3d.parentElement.getBoundingClientRect();
  const d = state.drag3d && state.drag3d.kind === "item" ? state.drag3d : null;
  while (drag3dItemsEl.children.length > handles.length) drag3dItemsEl.removeChild(drag3dItemsEl.lastChild);
  handles.forEach((h, i) => {
    let el = drag3dItemsEl.children[i];
    if (!el) {
      el = document.createElement("div");
      el.className = "tm-drag3d-item";
      drag3dItemsEl.appendChild(el);
    }
    el.dataset.kind = h.type;
    el.dataset.key = h.key;
    const active = d && d.key === h.key;
    el.style.transform = `translate(${h.x - wrap.left + (active ? d.dx : 0)}px, ${h.y - wrap.top + (active ? d.dy : 0)}px)`;
    el.classList.toggle("active", Boolean(active));
  });
  state.drag3dItems = handles.map((h) => ({ key: h.key, type: h.type, piece: h.piece, x: h.x, y: h.y, mm: h.mm }));
}

// ---------------------------------------------------------------------------
// Cloth geometry: normalised positions, per-vertex normals and vertex colours.
// ---------------------------------------------------------------------------
function disposeView(view) {
  const gl = state.gl;
  if (!view || !gl) return;
  for (const k of ["vbo", "nbo", "cbo", "ubo", "ibo", "wireIbo"]) if (view[k]) gl.deleteBuffer(view[k]);
  if (view.avatar) for (const k of ["vbo", "nbo", "cbo", "ibo"]) if (view.avatar[k]) gl.deleteBuffer(view.avatar[k]);
  for (const overlay of view.overlays || []) {
    for (const part of [overlay.body, overlay.thread]) {
      if (!part) continue;
      for (const k of ["vbo", "nbo", "cbo", "ibo"]) if (part[k]) gl.deleteBuffer(part[k]);
    }
  }
}

// Builds one normalized WebGL mesh for a simulated trim or buttonhole (metres in, same
// centre/scale as the cloth view). Returns null when there is no geometry.
function makeOverlayMesh(rawVerts, rawTris, color, center, k) {
  const gl = state.gl;
  if (!gl || !rawVerts || !rawTris || rawVerts.length === 0 || rawTris.length === 0) return null;
  const n = Math.floor(rawVerts.length / 3);
  if (n === 0) return null;
  const pos = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    for (let a = 0; a < 3; a++) pos[i * 3 + a] = (rawVerts[i * 3 + a] - center[a]) * k;
  }
  const nrm = new Float32Array(n * 3);
  for (let t = 0; t + 2 < rawTris.length; t += 3) {
    const ia = rawTris[t] * 3, ib = rawTris[t + 1] * 3, ic = rawTris[t + 2] * 3;
    if (ia + 2 >= n * 3 || ib + 2 >= n * 3 || ic + 2 >= n * 3) continue;
    const ux = pos[ib] - pos[ia], uy = pos[ib + 1] - pos[ia + 1], uz = pos[ib + 2] - pos[ia + 2];
    const vx = pos[ic] - pos[ia], vy = pos[ic + 1] - pos[ia + 1], vz = pos[ic + 2] - pos[ia + 2];
    const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    for (const idx of [ia, ib, ic]) { nrm[idx] += nx; nrm[idx + 1] += ny; nrm[idx + 2] += nz; }
  }
  for (let i = 0; i < n; i++) {
    const l = Math.hypot(nrm[i * 3], nrm[i * 3 + 1], nrm[i * 3 + 2]) || 1;
    nrm[i * 3] /= l; nrm[i * 3 + 1] /= l; nrm[i * 3 + 2] /= l;
  }
  const col = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) { col[i * 3] = color[0]; col[i * 3 + 1] = color[1]; col[i * 3 + 2] = color[2]; }
  const use32 = n - 1 > 65535;
  const can32 = state.gl2 || !!gl.getExtension("OES_element_index_uint");
  if (use32 && !can32) return null;
  const IndexArray = use32 ? Uint32Array : Uint16Array;
  const idx = new IndexArray(rawTris.length);
  idx.set(rawTris);
  const vbo = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, vbo); gl.bufferData(gl.ARRAY_BUFFER, pos, gl.STATIC_DRAW);
  const nbo = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, nbo); gl.bufferData(gl.ARRAY_BUFFER, nrm, gl.STATIC_DRAW);
  const cbo = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, cbo); gl.bufferData(gl.ARRAY_BUFFER, col, gl.STATIC_DRAW);
  const ibo = gl.createBuffer(); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, idx, gl.STATIC_DRAW);
  return { vbo, nbo, cbo, ibo, count: idx.length, type: use32 && can32 ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT };
}

function buildClothView() {
  const gl = state.gl;
  if (!gl) return;
  const prev3d = state.view3d;
  const prev2d = state.view2d;
  state.view3d = null;
  state.view2d = null;
  disposeView(prev3d);
  disposeView(prev2d);
  const useMap = state.viewMapping && state.mapping;
  // Skin pose preview swaps in the deformed cloth positions computed by muslin-core.
  const posePos = !useMap && state.rigPose && state.rigPose.active && state.rigPose.positions && state.positions && state.rigPose.positions.length === state.positions.length ? state.rigPose.positions : null;
  const pos = useMap ? state.mapping.positions : (posePos || state.positions);
  const tris = useMap ? state.mapping.triangles : state.triangles;
  if (!pos || !tris || pos.length === 0) return;
  const n = pos.length / 3;
  let min = [Infinity, Infinity, Infinity];
  let max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < n; i++) {
    for (let a = 0; a < 3; a++) {
      const v = pos[i * 3 + a];
      if (v < min[a]) min[a] = v;
      if (v > max[a]) max[a] = v;
    }
  }
  const center = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
  const extent = Math.max(max[0] - min[0], max[1] - min[1], max[2] - min[2], 1e-6);
  const k = 1.7 / extent;
  const npos = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    for (let a = 0; a < 3; a++) npos[i * 3 + a] = (pos[i * 3 + a] - center[a]) * k;
  }
  const nrm = new Float32Array(n * 3);
  for (let t = 0; t < tris.length; t += 3) {
    const ia = tris[t] * 3, ib = tris[t + 1] * 3, ic = tris[t + 2] * 3;
    const ux = npos[ib] - npos[ia], uy = npos[ib + 1] - npos[ia + 1], uz = npos[ib + 2] - npos[ia + 2];
    const vx = npos[ic] - npos[ia], vy = npos[ic + 1] - npos[ia + 1], vz = npos[ic + 2] - npos[ia + 2];
    const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
    for (const idx of [ia, ib, ic]) {
      nrm[idx] += nx; nrm[idx + 1] += ny; nrm[idx + 2] += nz;
    }
  }
  for (let i = 0; i < n; i++) {
    const l = Math.hypot(nrm[i * 3], nrm[i * 3 + 1], nrm[i * 3 + 2]) || 1;
    nrm[i * 3] /= l; nrm[i * 3 + 1] /= l; nrm[i * 3 + 2] /= l;
  }
  // Fabric colours: shade by height with a warm cloth palette.
  const col = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    const y = (npos[i * 3 + 1] + 0.85) / 1.7;
    const t = Math.min(1, Math.max(0, y));
    col[i * 3] = 0.66 + 0.18 * t;
    col[i * 3 + 1] = 0.44 + 0.20 * t;
    col[i * 3 + 2] = 0.30 + 0.18 * t;
  }
  const wireIdx = [];
  for (let t = 0; t < tris.length; t += 3) {
    wireIdx.push(tris[t], tris[t + 1], tris[t + 1], tris[t + 2], tris[t + 2], tris[t]);
  }
  // One buffer set for the fill and one wireframe index list. Use Uint32 when
  // vertex count needs it and the context can; otherwise fall back to Uint16.
  const maxIndex = n - 1;
  const use32 = maxIndex > 65535;
  const can32 = state.gl2 || !!gl.getExtension("OES_element_index_uint");
  const IndexArray = use32 ? (can32 ? Uint32Array : Uint16Array) : Uint16Array;
  if (use32 && !can32) return;
  function make(posArr, nrmArr, colArr, uvArr, indices, elementType) {
    const vbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, posArr, gl.STATIC_DRAW);
    const nbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, nbo);
    gl.bufferData(gl.ARRAY_BUFFER, nrmArr, gl.STATIC_DRAW);
    const cbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, cbo);
    gl.bufferData(gl.ARRAY_BUFFER, colArr, gl.STATIC_DRAW);
    let ubo = null;
    if (uvArr) {
      ubo = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, ubo);
      gl.bufferData(gl.ARRAY_BUFFER, uvArr, gl.STATIC_DRAW);
    }
    const ibo = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    return { vbo, nbo, cbo, ubo, ibo, count: indices.length, type: elementType };
  }
  // Cloth UVs: the pattern-plane position in mm scaled to a 160 mm tile, so the
  // core-baked fabric texture (muslin_core::solid_fabric_texture) repeats across
  // each piece at a fixed physical scale. Missing pattern positions give zero UVs.
  const pp = state.patternPositions;
  const uv = new Float32Array(n * 2);
  let uMin = Infinity, uMax = -Infinity, vMin = Infinity, vMax = -Infinity;
  if (pp && pp.length >= n * 2) {
    for (let i = 0; i < n; i++) {
      const u = pp[i * 2] / 160, v = pp[i * 2 + 1] / 160;
      uv[i * 2] = u; uv[i * 2 + 1] = v;
      if (u < uMin) uMin = u; if (u > uMax) uMax = u;
      if (v < vMin) vMin = v; if (v > vMax) vMax = v;
    }
  }
  state.view3dUvMapped = Boolean(pp && pp.length >= n * 2);
  state.view3dUvRange = state.view3dUvMapped ? [uMin, uMax, vMin, vMax] : null;
  const triIdx = new IndexArray(tris.length);
  triIdx.set(tris);
  state.view3d = make(npos, nrm, col, uv, triIdx, use32 && can32 ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT);
  state.view3d.center = center;
  state.view3d.k = k;
  const wireArr = new IndexArray(wireIdx.length);
  wireArr.set(wireIdx);
  const wireIbo = gl.createBuffer();
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, wireIbo);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, wireArr, gl.STATIC_DRAW);
  state.view3d.wireIbo = wireIbo;
  state.view3d.wireCount = wireArr.length;
  // Trim and buttonhole geometry from the simulation result, drawn over the cloth.
  const overlays = [];
  for (const trim of state.trims || []) {
    // Fabric base colour from the core preset (linear RGB, the same factors glTF/GLB
    // export writes as baseColorFactor). Kind colours are only a fallback if a trim
    // record has no colour.
    const color = Array.isArray(trim.color) ? trim.color : (trim.kind === "button" ? [1.0, 0.86, 0.22] : trim.kind === "zipper" ? [0.20, 0.78, 1.0] : [0.86, 0.32, 0.95]);
    const body = makeOverlayMesh(trim.vertices, trim.triangles, color, center, k);
    if (!body) continue;
    const thread = makeOverlayMesh(trim.vertices, trim.threadTriangles, [0.30, 0.22, 0.14], center, k);
    overlays.push({ id: trim.id, kind: trim.kind, material: trim.material || null, color, piece: trim.piece, body, thread });
  }
  for (const hole of state.buttonholes || []) {
    const body = makeOverlayMesh(hole.vertices, hole.triangles, [1.0, 0.22, 0.16], center, k);
    if (body) overlays.push({ id: hole.id, kind: "buttonhole", piece: hole.piece, material: null, color: [1.0, 0.22, 0.16], body, thread: null });
  }
  state.view3d.overlays = overlays;
  // Avatar body mesh from muslin-core (`mannequin_mesh_custom` / imported mesh), in the same
  // centre/scale as the cloth so the body sits where the collision primitives sit.
  const av = state.avatarMesh;
  if (av && av.vertices > 0 && av.indices.length > 0) {
    const vn = av.vertices;
    const apos = new Float32Array(vn * 3);
    const anrm = new Float32Array(vn * 3);
    const acol = new Float32Array(vn * 3);
    for (let i = 0; i < vn * 3; i += 3) {
      apos[i] = (av.positions[i] - center[0]) * k;
      apos[i + 1] = (av.positions[i + 1] - center[1]) * k;
      apos[i + 2] = (av.positions[i + 2] - center[2]) * k;
      anrm[i] = av.normals[i];
      anrm[i + 1] = av.normals[i + 1];
      anrm[i + 2] = av.normals[i + 2];
      acol[i] = 0.60;
      acol[i + 1] = 0.58;
      acol[i + 2] = 0.54;
    }
    const avUse32 = vn - 1 > 65535;
    const avCan32 = state.gl2 || !!gl.getExtension("OES_element_index_uint");
    if (!avUse32 || avCan32) {
      const AvIndexArray = avUse32 ? Uint32Array : Uint16Array;
      const aIdx = new AvIndexArray(av.indices.length);
      aIdx.set(av.indices);
      state.view3d.avatar = make(apos, anrm, acol, null, aIdx, avUse32 ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT);
      state.view3d.avatar.source = av.source;
      state.view3d.avatar.vertices = vn;
      state.view3d.avatar.triangles = av.indices.length / 3;
      state.view3d.avatar.bodySize = av.bodySize;
      state.view3d.avatar.bodyPose = av.bodyPose;
    }
  }
  state.view2d = { pieces: state.pattern ? state.pattern.pieces : [] };
}

// Uploads the core-baked fabric preview image once per fabric/pattern change and
// returns the WebGL texture used by the cloth fragment shader.
function ensureFabricTexture() {
  const gl = state.gl;
  const img = state.fabricPreviewImg;
  if (!gl || !img || state.fabricPreviewImgToken !== state.fabricPreviewToken || !img.complete || img.naturalWidth === 0) return null;
  if (gfx.fabricTex && gfx.fabricTex.img === img && gfx.fabricTex.fabric === state.fabric && gfx.fabricTex.pattern === state.fabricPattern) return gfx.fabricTex;
  if (gfx.fabricTex && gfx.fabricTex.tex) gl.deleteTexture(gfx.fabricTex.tex);
  const tex = gl.createTexture();
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  // Mean luminance of the baked texture, so the cloth shader centres the weave
  // contrast for both light (cotton) and dark (denim) presets.
  let mean = 0.8;
  try {
    const cv = document.createElement("canvas");
    cv.width = img.naturalWidth; cv.height = img.naturalHeight;
    const c2 = cv.getContext("2d", { willReadFrequently: true });
    c2.drawImage(img, 0, 0);
    const d = c2.getImageData(0, 0, cv.width, cv.height).data;
    let sum = 0, cnt = 0;
    for (let i = 0; i < d.length; i += 16) {
      sum += (0.299 * d[i] + 0.587 * d[i + 1] + 0.114 * d[i + 2]) / 255;
      cnt++;
    }
    if (cnt) mean = sum / cnt;
  } catch (e) {}
  gfx.fabricTex = { tex, img, fabric: state.fabric, pattern: state.fabricPattern, size: img.naturalWidth, mean };
  return gfx.fabricTex;
}

function draw3d(onlyOverlays = false, onlyAvatar = false) {
  const gl = state.gl;
  if (!gl) { drawCollisionOverlayCanvas(); drawRigOverlayCanvas(); return; }
  resizeCanvases();
  gl.viewport(0, 0, canvas3d.width, canvas3d.height);
  gl.clearColor(0.018, 0.025, 0.036, 1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.disable(gl.DEPTH_TEST);
  for (let i = 0; i < 8; i++) gl.disableVertexAttribArray(i);
  const mesh = state.view3d;
  if (!mesh) { drawCollisionOverlayCanvas(); drawRigOverlayCanvas(); return; }
  const { vp } = cameraMatrices();
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.disable(gl.CULL_FACE);
  gl.useProgram(gfx.prog);
  gl.uniformMatrix4fv(gl.getUniformLocation(gfx.prog, "u_mvp"), false, vp);
  const aPos = gl.getAttribLocation(gfx.prog, "a_pos");
  const aNrm = gl.getAttribLocation(gfx.prog, "a_nrm");
  const aCol = gl.getAttribLocation(gfx.prog, "a_col");
  const aUv = gl.getAttribLocation(gfx.prog, "a_uv");
  const fabricTex = ensureFabricTexture();
  gl.activeTexture(gl.TEXTURE0);
  if (fabricTex) gl.bindTexture(gl.TEXTURE_2D, fabricTex.tex);
  gl.uniform1i(gl.getUniformLocation(gfx.prog, "u_tex"), 0);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_tex_mean"), fabricTex ? fabricTex.mean : 0.8);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_use_tex"), 0);
  const drawAvatar = () => {
    const avatar = mesh.avatar;
    if (!avatar) return;
    if (aUv >= 0) gl.disableVertexAttribArray(aUv);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 0);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_use_tex"), 0);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.0);
    gl.bindBuffer(gl.ARRAY_BUFFER, avatar.vbo);
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, avatar.nbo);
    gl.enableVertexAttribArray(aNrm);
    gl.vertexAttribPointer(aNrm, 3, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, avatar.cbo);
    gl.enableVertexAttribArray(aCol);
    gl.vertexAttribPointer(aCol, 3, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, avatar.ibo);
    gl.drawElements(gl.TRIANGLES, avatar.count, avatar.type, 0);
  };
  const avatar = mesh.avatar || null;
  state.drawnAvatar = avatar ? { source: avatar.source, vertices: avatar.vertices, triangles: avatar.triangles, bodySize: avatar.bodySize, bodyPose: avatar.bodyPose, draws: 1 } : null;
  if (onlyAvatar) {
    drawAvatar();
    return;
  }
  if (!onlyOverlays) {
    drawAvatar();
    gl.bindBuffer(gl.ARRAY_BUFFER, mesh.vbo);
    gl.enableVertexAttribArray(aPos);
    gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, mesh.nbo);
    gl.enableVertexAttribArray(aNrm);
    gl.vertexAttribPointer(aNrm, 3, gl.FLOAT, false, 0, 0);
    gl.bindBuffer(gl.ARRAY_BUFFER, mesh.cbo);
    gl.enableVertexAttribArray(aCol);
    gl.vertexAttribPointer(aCol, 3, gl.FLOAT, false, 0, 0);
    if (aUv >= 0 && mesh.ubo) {
      gl.bindBuffer(gl.ARRAY_BUFFER, mesh.ubo);
      gl.enableVertexAttribArray(aUv);
      gl.vertexAttribPointer(aUv, 2, gl.FLOAT, false, 0, 0);
    } else if (aUv >= 0) gl.disableVertexAttribArray(aUv);

    const texOn = fabricTex ? 1 : 0;
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 0);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_use_tex"), texOn);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.ibo);
    gl.drawElements(gl.TRIANGLES, mesh.count, mesh.type, 0);
    state.drawnTexture = fabricTex ? { mapped: true, source: "muslin_core::solid_fabric_texture", fabric: fabricTex.fabric, pattern: fabricTex.pattern, size: fabricTex.size, uvMapped: Boolean(state.view3dUvMapped), uvRange: state.view3dUvRange ? state.view3dUvRange.map((v) => Number(v.toFixed(3))) : null } : { mapped: false, source: "muslin_core::solid_fabric_texture", fabric: state.fabric, pattern: state.fabricPattern, size: 0, uvMapped: false, uvRange: null };

    if (state.wireframe) {
      gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 1);
      gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_use_tex"), 0);
      gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.003);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.wireIbo);
      gl.drawElements(gl.LINES, mesh.wireCount, mesh.type, 0);
    }
  }
  // Trims and buttonholes: the simulation result's bound meshes at the final pose.
  if (aUv >= 0) gl.disableVertexAttribArray(aUv);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 0);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_use_tex"), 0);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.0);
  let overlayDraws = 0;
  let overlayTriangles = 0;
  for (const overlay of mesh.overlays || []) {
    for (const part of [overlay.body, overlay.thread]) {
      if (!part) continue;
      gl.bindBuffer(gl.ARRAY_BUFFER, part.vbo);
      gl.enableVertexAttribArray(aPos);
      gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, part.nbo);
      gl.enableVertexAttribArray(aNrm);
      gl.vertexAttribPointer(aNrm, 3, gl.FLOAT, false, 0, 0);
      gl.bindBuffer(gl.ARRAY_BUFFER, part.cbo);
      gl.enableVertexAttribArray(aCol);
      gl.vertexAttribPointer(aCol, 3, gl.FLOAT, false, 0, 0);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, part.ibo);
      gl.drawElements(gl.TRIANGLES, part.count, part.type, 0);
      overlayDraws++;
      overlayTriangles += part.count / 3;
    }
  }
  state.drawnOverlays = (mesh.overlays || []).map((o) => ({
    id: o.id, kind: o.kind, piece: o.piece, material: o.material || null, color: o.color || null,
    triangles: o.body ? o.body.count / 3 : 0,
    threadTriangles: o.thread ? o.thread.count / 3 : 0,
  }));
  state.overlayDraw = { draws: overlayDraws, triangles: Math.round(overlayTriangles) };
  drawCollisionOverlayCanvas();
  drawRigOverlayCanvas();
}

// Live rig clip preview: pose through muslin_core::pose_rig_clip in the core and show the
// skinned cloth plus a skeleton overlay before export.
function rigPreviewClipDuration(clipName) {
  const clip = state.rig && (state.rig.clips || []).find((c) => c.name === clipName);
  const times = clip && Array.isArray(clip.timesS) ? clip.timesS : [];
  return times.length ? Math.max(0, Number(times[times.length - 1]) || 0) : 0;
}
function rigPreviewStatusText() {
  const p = state.rigPreview;
  if (!p) return "No live preview yet. Pick a clip, scrub the time or press Play preview: the cloth deforms from the clip keys before export.";
  return `Live preview '${p.clip}' at ${Number(p.timeS).toFixed(3)} s / ${Number(p.durationS).toFixed(2)} s · ${p.vertices} vertices · ${p.movedVertices} moved · max move ${Number(p.maxDisplacementM).toFixed(4)} m · pose ${Number(p.elapsedMs).toFixed(3)} ms${state.rigPreviewPlaying ? " · playing" : ""}`;
}
function updateRigPreviewStatusDom() {
  const status = $("rig-preview-status");
  if (status) status.textContent = rigPreviewStatusText();
  const clipSel = $("rig-preview-clip");
  if (clipSel && state.rigPreviewClip) clipSel.value = state.rigPreviewClip;
  const t = Number(state.rigPreviewTime) || 0;
  const range = $("rig-preview-time");
  const num = $("rig-preview-time-n");
  const max = rigPreviewClipDuration(state.rigPreviewClip);
  if (range) {
    if (max > 0) range.max = String(max);
    if (document.activeElement !== range) range.value = String(t);
    syncSliderFill(range);
  }
  if (num && document.activeElement !== num) num.value = t.toFixed(2);
  const play = $("btn-rig-preview-play");
  if (play) play.textContent = state.rigPreviewPlaying ? "Pause preview" : "Play preview";
}
function stopRigPreviewPlayback() {
  state.rigPreviewPlaying = false;
  if (state.rigPreviewRaf) {
    cancelAnimationFrame(state.rigPreviewRaf);
    state.rigPreviewRaf = null;
  }
  state.rigPreviewLast = null;
  updateRigPreviewStatusDom();
}
function poseRigPreview(clip, timeS) {
  if (!state.rig || !state.result) {
    setMessage("Run a simulation with Rig animation enabled first.", true);
    return null;
  }
  const clipName = clip || state.rigPreviewClip || state.rigClip || ((state.rig.clips || [])[0] || {}).name || "";
  if (!clipName) {
    setMessage("No rig clip to preview: create a clip first.", true);
    return null;
  }
  try {
    const res = state.engine.rigPose(clipName, Number(timeS) || 0);
    if (!res || !res.pose) throw new Error("pose_clip returned no pose");
    if (res.rig) state.rig = res.rig;
    const pose = res.pose;
    state.rigPreview = {
      clip: pose.clip,
      timeS: pose.sampledTimeS,
      requestedTimeS: pose.timeS,
      durationS: pose.durationS,
      elapsedMs: pose.elapsedMs,
      maxDisplacementM: pose.maxDisplacementM,
      movedVertices: pose.movedVertices,
      vertices: pose.vertices,
      joints: pose.joints,
      iterations: pose.iterations,
      jointWorldPositions: pose.jointWorldPositions,
      jointWorldRotations: pose.jointWorldRotations,
    };
    state.rigPreviewClip = pose.clip;
    state.rigPreviewTime = pose.sampledTimeS;
    state.positions = Float32Array.from(pose.positions);
    state.drag3d = null;
    buildClothView();
    draw();
    updateRigPreviewStatusDom();
    return state.rigPreview;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return null;
  }
}
function tickRigPreview(ts) {
  if (!state.rigPreviewPlaying) {
    state.rigPreviewRaf = null;
    return;
  }
  if (!state.rigPreviewLast) state.rigPreviewLast = ts;
  const dt = Math.min(0.1, Math.max(0, (ts - state.rigPreviewLast) / 1000));
  state.rigPreviewLast = ts;
  const clip = state.rigPreviewClip;
  const duration = rigPreviewClipDuration(clip);
  const base = Number.isFinite(state.rigPreviewClock) ? state.rigPreviewClock : state.rigPreviewTime;
  state.rigPreviewClock = base + dt * Math.max(0.25, state.rigPreviewSpeed || 1);
  const t = duration > 0 ? state.rigPreviewClock % duration : 0;
  if (!poseRigPreview(clip, t)) {
    stopRigPreviewPlayback();
    return;
  }
  if (state.rigPreviewPlaying) state.rigPreviewRaf = requestAnimationFrame(tickRigPreview);
  else state.rigPreviewRaf = null;
}
function toggleRigPreviewPlayback() {
  if (state.rigPreviewPlaying) {
    stopRigPreviewPlayback();
    return;
  }
  const clip = state.rigPreviewClip || state.rigClip || ((state.rig && (state.rig.clips || [])[0]) || {}).name || "";
  if (!clip) { setMessage("Create a clip first.", true); return; }
  if (!state.rigPreview && !poseRigPreview(clip, state.rigPreviewTime)) return;
  state.rigPreviewPlaying = true;
  state.rigPreviewClock = state.rigPreviewTime;
  state.rigPreviewLast = null;
  state.rigPreviewRaf = requestAnimationFrame(tickRigPreview);
  updateRigPreviewStatusDom();
}
function exitRigPreview(restore = true) {
  const had = Boolean(state.rigPreview);
  if (state.rigPreviewPlaying || state.rigPreviewRaf) {
    state.rigPreviewPlaying = false;
    if (state.rigPreviewRaf) cancelAnimationFrame(state.rigPreviewRaf);
    state.rigPreviewRaf = null;
  }
  state.rigPreview = null;
  state.rigPreviewTime = 0;
  state.rigPreviewLast = null;
  if (had && restore) {
    applyFrame(state.current_frame);
  } else {
    drawRigOverlayCanvas();
    updateRigPreviewStatusDom();
  }
}
// Skeleton overlay for the live clip preview, projected through the same camera as the cloth.
function drawRigOverlayCanvas() {
  const overlay = $("rig-overlay");
  if (!overlay) return;
  const rect = canvas3d.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.round(rect.width * dpr));
  const h = Math.max(1, Math.round(rect.height * dpr));
  if (overlay.width !== w || overlay.height !== h) { overlay.width = w; overlay.height = h; }
  const ctx = overlay.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, rect.width, rect.height);
  const preview = state.rigPreview;
  const mesh = state.view3d;
  if (state.view !== "3d" || !preview || !state.rigPreviewShowSkeleton || !mesh || !state.rig) { overlay.hidden = true; return; }
  overlay.hidden = false;
  const { vp } = cameraMatrices();
  const k = mesh.k, c = mesh.center;
  const project = (p) => {
    if (!p) return null;
    const nx = (p[0] - c[0]) * k, ny = (p[1] - c[1]) * k, nz = (p[2] - c[2]) * k;
    const cx = vp[0] * nx + vp[4] * ny + vp[8] * nz + vp[12];
    const cy = vp[1] * nx + vp[5] * ny + vp[9] * nz + vp[13];
    const cw = vp[3] * nx + vp[7] * ny + vp[11] * nz + vp[15];
    if (!(cw > 1e-6)) return null;
    return [(cx / cw * 0.5 + 0.5) * rect.width, (1 - (cy / cw * 0.5 + 0.5)) * rect.height];
  };
  const joints = state.rig.joints || [];
  const pts = (preview.jointWorldPositions || []).map(project);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = tokAlpha("--spectrum-accent-visual-color", 0.9);
  for (let i = 0; i < joints.length; i++) {
    const parent = joints[i].parent;
    if (parent === null || parent === undefined || !pts[i] || !pts[parent]) continue;
    ctx.beginPath();
    ctx.moveTo(pts[parent][0], pts[parent][1]);
    ctx.lineTo(pts[i][0], pts[i][1]);
    ctx.stroke();
  }
  const accent = tok("--spectrum-accent-visual-color");
  const bone = tok("--spectrum-neutral-content-color-default");
  for (const p of pts) {
    if (!p) continue;
    ctx.beginPath();
    ctx.arc(p[0], p[1], 3, 0, Math.PI * 2);
    ctx.fillStyle = accent;
    ctx.fill();
    ctx.lineWidth = 1;
    ctx.strokeStyle = bone;
    ctx.stroke();
  }
}

// Self-collision overlay: contacts from muslin_core::collision_overlay_vec3, projected
// through the same camera as the cloth and drawn on a 2D canvas above the WebGL view.
function refreshCollisionOverlay() {
  if (!state.showCollision || !state.result) { state.collision = null; return null; }
  try {
    state.collision = state.engine.collisionOverlay({});
  } catch (err) {
    state.collision = null;
    state.collisionError = err.message || String(err);
  }
  return state.collision;
}
function collisionReadoutText() {
  const box = $("collision-readout");
  const panelLine = $("collision-readout-panel");
  if (!state.showCollision) {
    if (box) box.hidden = true;
    if (panelLine) panelLine.textContent = "Overlay is off.";
    return;
  }
  if (!state.collision) {
    if (box) box.hidden = true;
    if (panelLine) panelLine.textContent = state.collisionError ? `Overlay unavailable: ${state.collisionError}` : "Run a simulation to count contacts.";
    return;
  }
  const o = state.collision.overlay;
  const frameText = state.collision.frameCount > 1 ? `frame ${state.collision.frame + 1}/${state.collision.frameCount}` : "final frame";
  const text = `${o.contact_pairs} self-collision contact pair(s) · deepest ${o.max_depth_mm.toFixed(2)} mm · overlay ${o.elapsed_ms.toFixed(2)} ms · ${frameText}`;
  if (box) { box.textContent = text; box.hidden = state.view !== "3d"; }
  if (panelLine) panelLine.textContent = text;
}
function drawCollisionOverlayCanvas() {
  const overlay = $("collision-overlay");
  if (!overlay) return;
  collisionReadoutText();
  const rect = canvas3d.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.round(rect.width * dpr));
  const h = Math.max(1, Math.round(rect.height * dpr));
  if (overlay.width !== w || overlay.height !== h) { overlay.width = w; overlay.height = h; }
  const ctx = overlay.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, rect.width, rect.height);
  const data = state.collision;
  const mesh = state.view3d;
  if (state.view !== "3d" || !state.showCollision || !data || !mesh) { overlay.hidden = true; return; }
  overlay.hidden = false;
  const { vp } = cameraMatrices();
  const k = mesh.k, c = mesh.center;
  const shallow = tok("--spectrum-notice-visual-color");
  const deep = tok("--spectrum-negative-visual-color");
  const maxDepth = data.overlay.max_depth_mm || 1;
  for (const contact of data.overlay.contacts) {
    const [x, y, z] = contact.point_m;
    const nx = (x - c[0]) * k, ny = (y - c[1]) * k, nz = (z - c[2]) * k;
    const cx = vp[0] * nx + vp[4] * ny + vp[8] * nz + vp[12];
    const cy = vp[1] * nx + vp[5] * ny + vp[9] * nz + vp[13];
    const cw = vp[3] * nx + vp[7] * ny + vp[11] * nz + vp[15];
    if (!(cw > 1e-6)) continue;
    const sx = (cx / cw * 0.5 + 0.5) * rect.width;
    const sy = (1 - (cy / cw * 0.5 + 0.5)) * rect.height;
    const ratio = Math.max(0, Math.min(1, contact.depth_mm / maxDepth));
    const radius = 2.5 + 4.5 * ratio;
    ctx.beginPath();
    ctx.arc(sx, sy, radius, 0, Math.PI * 2);
    ctx.fillStyle = tokAlpha(ratio > 0.5 ? "--spectrum-negative-visual-color" : "--spectrum-notice-visual-color", 0.72);
    ctx.fill();
    ctx.lineWidth = 1.25;
    ctx.strokeStyle = ratio > 0.5 ? deep : shallow;
    ctx.stroke();
  }
}

// Draws only the trim and buttonhole overlays into the 3D canvas and counts the pixels they
// cover; then redraws the full scene. Used by the browser check as pixel evidence.
function readOverlayPixels() {
  const gl = state.gl;
  if (!gl) return null;
  draw3d(true);
  const w = canvas3d.width;
  const h = canvas3d.height;
  const px = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
  let drawn = 0, bright = 0;
  for (let i = 0; i < w * h; i++) {
    const sum = px[i * 4] + px[i * 4 + 1] + px[i * 4 + 2];
    if (sum > 45) {
      drawn++;
      if (sum > 150) bright++;
    }
  }
  draw3d();
  return { width: w, height: h, drawn, bright, overlays: state.drawnOverlays || [], draw: state.overlayDraw || null };
}

// Draws only the avatar body mesh and counts the pixels it covers, then redraws the full
// scene. Used by the browser check as pixel evidence that the body is drawn.
function readAvatarPixels() {
  const gl = state.gl;
  if (!gl) return null;
  draw3d(false, true);
  const w = canvas3d.width;
  const h = canvas3d.height;
  const px = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
  let drawn = 0;
  for (let i = 0; i < w * h; i++) {
    if (px[i * 4] + px[i * 4 + 1] + px[i * 4 + 2] > 45) drawn++;
  }
  draw3d();
  const avatar = state.view3d && state.view3d.avatar;
  return { width: w, height: h, drawn, avatar: avatar ? { source: avatar.source, vertices: avatar.vertices, triangles: avatar.triangles, bodySize: avatar.bodySize, bodyPose: avatar.bodyPose } : null };
}

function readGLPixels() {
  const gl = state.gl;
  if (!gl) return null;
  draw3d();
  const w = canvas3d.width;
  const h = canvas3d.height;
  const px = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
  let sum = 0, bright = 0, warm = 0, count = 0, hash = 2166136261;
  const step = Math.max(1, Math.floor((w * h) / 20000));
  for (let i = 0; i < w * h; i += step) {
    const r = px[i * 4], g = px[i * 4 + 1], b = px[i * 4 + 2];
    const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    sum += lum;
    count++;
    if (lum > 80) bright++;
    if (r > g + 20 && r > b + 20) warm++;
    hash = Math.imul(hash ^ r, 16777619);
    hash = Math.imul(hash ^ g, 16777619);
    hash = Math.imul(hash ^ b, 16777619);
  }
  return { mode: "3d", width: w, height: h, mean: count ? sum / count : 0, bright, warm, hash: hash >>> 0 };
}

// ---------------------------------------------------------------------------
// 2D pattern view drawn from the pattern JSON the core returns.
// ---------------------------------------------------------------------------
// Vec2 serialises as [x, y] in the core's pattern JSON; accept {x, y} too.
function xy(v) {
  return Array.isArray(v) ? [v[0], v[1]] : [v.x, v.y];
}
function flattenOutline(piece) {
  const pts = [];
  const outline = piece.outline;
  if (!outline || !outline.start) return pts;
  let cur = xy(outline.start);
  pts.push(cur);
  for (const seg of outline.segments || []) {
    if (seg.kind === "cubic") {
      const c1 = xy(seg.c1), c2 = xy(seg.c2), to = xy(seg.to);
      for (let i = 1; i <= 10; i++) {
        const t = i / 10;
        const mt = 1 - t;
        const x = mt * mt * mt * cur[0] + 3 * mt * mt * t * c1[0] + 3 * mt * t * t * c2[0] + t * t * t * to[0];
        const y = mt * mt * mt * cur[1] + 3 * mt * mt * t * c1[1] + 3 * mt * t * t * c2[1] + t * t * t * to[1];
        pts.push([x, y]);
      }
      cur = to;
    } else if (seg.to) {
      cur = xy(seg.to);
      pts.push(cur);
    }
  }
  return pts;
}

function allowanceLabel(pattern, piece) {
  const rules = (pattern && pattern.seam_allowances) || [];
  const base = rules.find((r) => r.piece === piece.id && r.segment == null);
  const baseMm = base ? Number(base.allow_mm) : 0;
  const overrides = rules.filter((r) => r.piece === piece.id && r.segment != null).length;
  if (!baseMm && !overrides) return "SA 0 mm";
  return overrides ? `SA ${baseMm.toFixed(1)} mm + ${overrides} edge` : `SA ${baseMm.toFixed(1)} mm`;
}

// Linear RGB (core fabric base colour) to sRGB for the 2D canvas, the same way a glTF
// viewer displays baseColorFactor.
function linearToSrgbChannel(c) {
  const v = Math.min(1, Math.max(0, c));
  return v <= 0.0031308 ? 12.92 * v : 1.055 * Math.pow(v, 1 / 2.4) - 0.055;
}
function linearToSrgb(rgb) {
  return [linearToSrgbChannel(rgb[0]), linearToSrgbChannel(rgb[1]), linearToSrgbChannel(rgb[2])];
}

function drawAttachment(ctx, item, kind, subkind, rgb, ox, oy, scale, dpr, summary, offset) {
  const verts = item.vertices || [];
  const tris = item.triangles || [];
  if (!verts.length || !tris.length) return;
  const offsetMm = offset || [0, 0];
  const sx = (p) => ox + (p[0] + offsetMm[0]) * scale;
  const sy = (p) => oy - (p[1] + offsetMm[1]) * scale;
  ctx.save();
  ctx.beginPath();
  for (const tri of tris) {
    const a = verts[tri[0]], b = verts[tri[1]], c = verts[tri[2]];
    if (!a || !b || !c) continue;
    ctx.moveTo(sx(a), sy(a)); ctx.lineTo(sx(b), sy(b)); ctx.lineTo(sx(c), sy(c)); ctx.closePath();
  }
  ctx.globalAlpha = 0.94;
  ctx.fillStyle = rgbAlpha(rgb, 1);
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.strokeStyle = tokAlpha("--spectrum-background-base-color", 0.7);
  ctx.lineWidth = Math.max(0.7, dpr);
  ctx.stroke();
  if (item.threadTriangles && item.threadTriangles.length) {
    ctx.beginPath();
    for (const tri of item.threadTriangles) {
      const a = verts[tri[0]], b = verts[tri[1]], c = verts[tri[2]];
      if (!a || !b || !c) continue;
      ctx.moveTo(sx(a), sy(a)); ctx.lineTo(sx(b), sy(b)); ctx.lineTo(sx(c), sy(c)); ctx.closePath();
    }
    ctx.fillStyle = tok("--spectrum-notice-visual-color");
    ctx.fill();
  }
  ctx.restore();
  // Sample the centre of the first triangle to prove the attachment is painted on the canvas.
  const t0 = tris[0];
  const pa = verts[t0[0]], pb = verts[t0[1]], pc = verts[t0[2]];
  let probe = null;
  if (pa && pb && pc) {
    // Sample four points inside the first triangle (centroid and three points
    // near its corners) and keep the most opaque one. A single centroid sample
    // can land on the anti-aliased edge of a small buttonhole ring when the
    // canvas scale is large.
    const xs = [pa[0], pb[0], pc[0]], ys = [pa[1], pb[1], pc[1]];
    for (const [wa, wb, wc] of [[1 / 3, 1 / 3, 1 / 3], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]]) {
      const cx = Math.round(sx([wa * xs[0] + wb * xs[1] + wc * xs[2], 0]));
      const cy = Math.round(sy([0, wa * ys[0] + wb * ys[1] + wc * ys[2]]));
      if (cx < 0 || cy < 0 || cx >= ctx.canvas.width || cy >= ctx.canvas.height) continue;
      const d = ctx.getImageData(cx, cy, 1, 1).data;
      if (!probe || d[3] > probe.rgba[3]) probe = { x: cx, y: cy, rgba: [d[0], d[1], d[2], d[3]] };
    }
  }
  summary.push({
    id: item.id, kind, subkind, piece: item.piece,
    material: item.material || null, colorLinear: Array.isArray(item.color) ? item.color : null,
    rgb: rgb.map((v) => Math.round(v * 255)),
    vertices: verts.length, triangles: tris.length, threadTriangles: (item.threadTriangles || []).length,
    probe,
  });
}

// ---------------------------------------------------------------------------
// 2D drag handles for trims and buttonholes.
//
// Each trim has one handle at the centre of its core-built 2D mesh; its drag
// maps the pointer onto the trim's attachment edge (start along the edge,
// offset from the edge). Each buttonhole has one handle at its centre; its
// drag moves the centre. Releases call muslin_core::edit::set_trim /
// set_buttonhole once, so one drag is one undo step.
// ---------------------------------------------------------------------------
function polylineLength2d(pts) {
  let total = 0;
  for (let i = 1; i < pts.length; i++) total += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
  return total;
}

/** Nearest point on a 2D polyline: arc length s, signed left offset and distance. */
function projectOnPolyline(pts, x, y) {
  let best = null;
  let acc = 0;
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1], b = pts[i];
    const dx = b[0] - a[0], dy = b[1] - a[1];
    const len = Math.hypot(dx, dy);
    if (len < 1e-9) continue;
    const tx = dx / len, ty = dy / len;
    const t = Math.max(0, Math.min(len, (x - a[0]) * tx + (y - a[1]) * ty));
    const nx = a[0] + tx * t, ny = a[1] + ty * t;
    // muslin_core::trims::left_normal(tangent) is (-ty, tx).
    const side = (x - nx) * (-ty) + (y - ny) * tx;
    const dist = Math.hypot(x - nx, y - ny);
    if (!best || dist < best.dist) best = { s: acc + t, side, dist };
    acc += len;
  }
  return best;
}

/** Flattened polyline of the seam or internal line a trim follows (same 10-step cubic sampling as flattenOutline). */
function trimEdgePolyline2d(pattern, trim) {
  const piece = (pattern.pieces || []).find((pc) => pc.id === trim.piece);
  if (!piece) return null;
  if (trim.attachment === "internal_line" || (trim.line && !trim.seam)) {
    const line = (piece.internal_lines || []).find((ln) => ln.id === trim.line);
    return line ? flattenOutline({ outline: line.path }) : null;
  }
  const seam = (piece.seam_lines || []).find((sm) => sm.id === trim.seam);
  if (!seam || !piece.outline) return null;
  const byId = new Map();
  let cur = xy(piece.outline.start);
  for (const seg of piece.outline.segments || []) {
    byId.set(seg.id, { seg, start: cur });
    cur = xy(seg.to);
  }
  const pts = [];
  for (const id of seam.segment_ids || []) {
    const item = byId.get(id);
    if (!item) continue;
    const { seg, start } = item;
    if (seg.kind === "cubic") {
      const c1 = xy(seg.c1), c2 = xy(seg.c2), to = xy(seg.to);
      if (!pts.length) pts.push(start);
      for (let i = 1; i <= 10; i++) {
        const t = i / 10, mt = 1 - t;
        pts.push([
          mt * mt * mt * start[0] + 3 * mt * mt * t * c1[0] + 3 * mt * t * t * c2[0] + t * t * t * to[0],
          mt * mt * mt * start[1] + 3 * mt * mt * t * c1[1] + 3 * mt * t * t * c2[1] + t * t * t * to[1],
        ]);
      }
    } else if (seg.to) {
      if (!pts.length) pts.push(start);
      pts.push(xy(seg.to));
    }
  }
  return pts.length >= 2 ? pts : null;
}

function attachmentHandles(pattern = state.pattern, att = state.attachments) {
  const handles = [];
  if (!pattern) return handles;
  if (att) {
    for (const item of att.trims || []) {
      const trim = (pattern.trims || []).find((tr) => tr.id === item.id);
      const verts = item.vertices || [];
      if (!trim || !verts.length) continue;
      let sx = 0, sy = 0;
      for (const v of verts) { sx += v[0]; sy += v[1]; }
      handles.push({ kind: "trim", id: trim.id, piece: trim.piece, x: sx / verts.length, y: sy / verts.length, subkind: trim.kind });
    }
  }
  for (const hole of pattern.buttonholes || []) {
    const at = xy(hole.at);
    handles.push({ kind: "buttonhole", id: hole.id, piece: hole.piece, x: at[0], y: at[1], subkind: "buttonhole" });
  }
  return handles;
}

// ---------------------------------------------------------------------------
// 2D multi-select and rotation handles.
//
// Shift+click toggles a point, piece, dart, trim or buttonhole in the
// selection. The selection gets a centre handle (drag to move) and a rotation
// handle above it (drag to rotate around the selection centre). Release sends
// one muslin_core::edit::transform_selection call; Delete sends one
// delete_selection call. One action is one core edit and one undo step.
// ---------------------------------------------------------------------------
/** Markers for pins, tacks, pleats and seam allowances, with positions from the core helpers. */
function markerEntries(pattern = state.pattern, att = state.attachments) {
  if (!pattern) return [];
  const entries = [];
  const source = att || {};
  const pins = source.pins || (pattern.pins || []).map((pin) => ({
    id: pin.id, piece: pin.piece, kind: pin.target && pin.target.kind === "point" ? "point" : "seam",
    at: pin.target && pin.target.kind === "point" ? xy(pin.target.at) : null,
  }));
  for (const pin of pins) {
    if (!pin.at) continue;
    entries.push({ type: "pin", pin: pin.id, piece: pin.piece, x: pin.at[0], y: pin.at[1], label: `pin ${pin.id}` });
  }
  const tacks = source.tacks || (pattern.tacks || []).map((tk) => ({
    id: tk.id, name: tk.name, pieceA: tk.piece_a, atA: xy(tk.at_a), targetKind: tk.target.kind,
    targetPiece: tk.target.piece, targetAt: tk.target.kind === "point" ? xy(tk.target.at) : null,
    targetLine: tk.target.kind === "line" ? [xy(tk.target.start), xy(tk.target.end)] : null,
    segment: tk.target.segment || null, seam: tk.target.seam || null,
  }));
  for (const tk of tacks) {
    const atA = xy(tk.atA);
    entries.push({
      type: "tack", tack: tk.id, piece: tk.pieceA, x: atA[0], y: atA[1], label: `tack ${tk.id}`,
      targetKind: tk.targetKind, targetPiece: tk.targetPiece,
      targetAt: tk.targetAt ? xy(tk.targetAt) : null,
      targetLine: tk.targetLine ? tk.targetLine.map((p) => xy(p)) : null,
      segment: tk.segment || null, seam: tk.seam || null,
    });
  }
  for (const pl of source.pleats || []) {
    const start = xy(pl.start), end = xy(pl.end);
    const mid = pl.at ? xy(pl.at) : [(start[0] + end[0]) / 2, (start[1] + end[1]) / 2];
    entries.push({ type: "pleat", pleat: pl.id, piece: pl.piece, x: mid[0], y: mid[1], label: `pleat ${pl.id}`, start, end });
  }
  for (const sa of source.seamAllowances || []) {
    const rules = (pattern.seam_allowances || []).filter((r) => r.piece === sa.piece);
    if (!rules.length) continue;
    const at = xy(sa.at);
    entries.push({ type: "seam_allowance", piece: sa.piece, x: at[0], y: at[1], label: `seam allowance ${sa.piece}`, rules });
  }
  return entries;
}
function selectionItemFromMarker(m) {
  if (m.type === "pin") return { type: "pin", pin: m.pin, piece: m.piece };
  if (m.type === "tack") return { type: "tack", tack: m.tack, piece: m.piece };
  if (m.type === "pleat") return { type: "pleat", pleat: m.pleat, piece: m.piece };
  return { type: "seam_allowance", piece: m.piece };
}
function selectionKey(item) {
  if (item.type === "point") return `point:${item.piece}:${item.field === "start" ? "" : item.segment}:${item.field}`;
  if (item.type === "piece") return `piece:${item.piece}`;
  if (item.type === "dart") return `dart:${item.piece}:${item.line}`;
  if (item.type === "trim") return `trim:${item.trim}`;
  if (item.type === "pin") return `pin:${item.pin}`;
  if (item.type === "tack") return `tack:${item.tack}`;
  if (item.type === "pleat") return `pleat:${item.pleat}`;
  if (item.type === "seam_allowance") return `sa:${item.piece}`;
  return `buttonhole:${item.buttonhole}`;
}
function selectionLabel(item) {
  if (item.type === "point") return `point ${item.piece}.${item.field === "start" ? "start" : item.segment + "." + item.field}`;
  if (item.type === "piece") return `piece ${item.piece}`;
  if (item.type === "dart") return `dart ${item.piece}/${item.line}`;
  if (item.type === "trim") return `trim ${item.trim}`;
  if (item.type === "pin") return `pin ${item.pin}`;
  if (item.type === "tack") return `tack ${item.tack}`;
  if (item.type === "pleat") return `pleat ${item.pleat}`;
  if (item.type === "seam_allowance") return `seam allowance ${item.piece}`;
  return `buttonhole ${item.buttonhole}`;
}
function selectionItemExists(item, pattern = state.pattern) {
  if (!pattern) return false;
  if (item.type === "piece") return (pattern.pieces || []).some((pc) => pc.id === item.piece);
  if (item.type === "trim") return (pattern.trims || []).some((tr) => tr.id === item.trim);
  if (item.type === "buttonhole") return (pattern.buttonholes || []).some((bh) => bh.id === item.buttonhole);
  if (item.type === "pin") return (pattern.pins || []).some((pin) => pin.id === item.pin);
  if (item.type === "tack") return (pattern.tacks || []).some((tk) => tk.id === item.tack);
  if (item.type === "pleat") return (pattern.pleats || []).some((pl) => pl.id === item.pleat);
  if (item.type === "seam_allowance") return (pattern.seam_allowances || []).some((r) => r.piece === item.piece);
  if (item.type === "dart") {
    const pc = (pattern.pieces || []).find((p) => p.id === item.piece);
    return Boolean(pc && (pc.internal_lines || []).some((ln) => ln.id === item.line && ln.dart));
  }
  if (item.type === "point") {
    const pc = (pattern.pieces || []).find((p) => p.id === item.piece);
    if (!pc) return false;
    if (item.field === "start") return Boolean(pc.outline && pc.outline.start);
    return Boolean((pc.outline.segments || []).some((sg) => sg.id === item.segment));
  }
  return false;
}
function pruneSelection() {
  state.selection = (state.selection || []).filter((item) => selectionItemExists(item));
  if (!state.selection.length) state.selectionDraw = null;
}
function toggleSelection(item) {
  const key = selectionKey(item);
  const at = state.selection.findIndex((it) => selectionKey(it) === key);
  if (at >= 0) state.selection.splice(at, 1);
  else state.selection.push(item);
  if (state.selection.length && state.panel === "pattern") renderPanel();
  return at < 0;
}
function payloadItem(item) {
  if (item.type === "point") return { type: "point", piece: item.piece, segment: item.field === "start" ? null : item.segment, field: item.field };
  if (item.type === "seam_allowance") return { type: "seam_allowance", piece: item.piece };
  if (item.type === "pin") return { type: "pin", pin: item.pin };
  if (item.type === "tack") return { type: "tack", tack: item.tack };
  if (item.type === "pleat") return { type: "pleat", pleat: item.pleat };
  return { type: item.type, ...item };
}
function selectionPayload() {
  return state.selection.map(payloadItem);
}
function selectionItemGeometry(item, pattern = state.pattern) {
  if (!pattern) return null;
  if (item.type === "point") {
    const pt = editablePoints(pattern).find((p) => p.piece === item.piece && p.point === (item.field === "start" ? "start" : item.segment));
    return pt ? { points: [[pt.x, pt.y]] } : null;
  }
  if (item.type === "piece") {
    const pc = (pattern.pieces || []).find((p) => p.id === item.piece);
    if (!pc) return null;
    return { points: flattenOutline(pc), closed: true };
  }
  if (item.type === "dart") {
    const pc = (pattern.pieces || []).find((p) => p.id === item.piece);
    const ln = pc && (pc.internal_lines || []).find((l) => l.id === item.line && l.dart);
    if (!ln) return null;
    const d = ln.dart;
    const apex = xy(d.apex), a = xy(d.leg_a), b = xy(d.leg_b);
    return { points: [apex, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], a, b] };
  }
  if (item.type === "trim") {
    const h = attachmentHandles(pattern, state.attachments).find((x) => x.kind === "trim" && x.id === item.trim);
    return h ? { points: [[h.x, h.y]] } : null;
  }
  if (item.type === "buttonhole") {
    const hole = (pattern.buttonholes || []).find((bh) => bh.id === item.buttonhole);
    return hole ? { points: [xy(hole.at)] } : null;
  }
  if (["pin", "tack", "pleat", "seam_allowance"].includes(item.type)) {
    const m = markerEntries(pattern).find((e) => e.type === item.type && selectionKey(selectionItemFromMarker(e)) === selectionKey(item));
    if (!m) return null;
    const points = [[m.x, m.y]];
    if (m.type === "pleat" && m.start && m.end) points.push(m.start, m.end);
    return { points };
  }
  return null;
}
/** Bounding box and centre of the current selection in pattern millimetres. */
function selectionFrame(pattern = state.pattern) {
  if (!pattern || !state.selection.length) return null;
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity, count = 0;
  const parts = [];
  for (const item of state.selection) {
    const geo = selectionItemGeometry(item, pattern);
    if (!geo || !geo.points.length) continue;
    parts.push({ item, ...geo });
    for (const [x, y] of geo.points) {
      if (x < minX) minX = x; if (x > maxX) maxX = x;
      if (y < minY) minY = y; if (y > maxY) maxY = y;
      count++;
    }
  }
  if (!count) return null;
  return { parts, minX, minY, maxX, maxY, cx: (minX + maxX) / 2, cy: (minY + maxY) / 2, pointCount: count };
}
function rotateMm(point, pivot, deg) {
  const a = (deg * Math.PI) / 180, sin = Math.sin(a), cos = Math.cos(a);
  const rx = point[0] - pivot[0], ry = point[1] - pivot[1];
  return [pivot[0] + rx * cos - ry * sin, pivot[1] + rx * sin + ry * cos];
}
/** Screen position of the rotation handle: 44 CSS px above the selection centre. */
function selectionKnobPx(t, frame, dpr) {
  return [t.ox + frame.cx * t.scale, t.oy - frame.cy * t.scale - 44 * dpr];
}
function deleteSelection() {
  pruneSelection();
  if (!state.selection.length) return;
  const items = selectionPayload();
  const count = items.length;
  const ok = editAction({ op: "delete_selection", items }, `Deleted ${count} selected item${count === 1 ? "" : "s"} in one edit`);
  if (ok) {
    state.selection = [];
    state.selDrag = null;
    if (state.panel === "pattern" || state.panel === "views") renderPanel();
    if (state.view === "2d") drawPattern();
  }
}
function rotateSelection(deg) {
  pruneSelection();
  const frame = selectionFrame();
  if (!frame || !state.selection.length) return;
  const items = selectionPayload();
  const count = items.length;
  const ok = editAction({ op: "transform_selection", items, pivot: [frame.cx, frame.cy], translation: [0, 0], rotationDeg: deg },
    `Rotated ${count} selected item${count === 1 ? "" : "s"} by ${deg} deg around (${frame.cx.toFixed(1)}, ${frame.cy.toFixed(1)}) mm`);
  if (ok && state.panel === "pattern") renderPanel();
  if (state.view === "2d") drawPattern();
}

const round1 = (v) => Math.round(v * 10) / 10;

function drawPattern() {
  const ctx = state.ctx2d;
  if (!ctx) return;
  resizeCanvases();
  const w = canvas2d.width;
  const h = canvas2d.height;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const pattern = state.pattern;
  if (!pattern || !pattern.pieces || pattern.pieces.length === 0) return;
  const fg = tok("--spectrum-neutral-content-color-default");
  const polys = pattern.pieces.map((piece) => flattenOutline(piece));
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const pts of polys) for (const [x, y] of pts) {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  const spanX = Math.max(maxX - minX, 1);
  const spanY = Math.max(maxY - minY, 1);
  const pad = Math.min(w, h) * 0.08;
  const scale = Math.min((w - pad * 2) / spanX, (h - pad * 2) / spanY);
  const ox = (w - spanX * scale) / 2 - minX * scale;
  const oy = (h - spanY * scale) / 2 + maxY * scale;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  state.view2d = { ox, oy, scale, w, h, dpr, left: minX, bottom: maxY };
  ctx.lineWidth = Math.max(1.4, 1.5 * dpr);
  ctx.font = `${Math.max(11, 12 * dpr)}px "Source Sans 3", "Inter", sans-serif`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  pattern.pieces.forEach((piece, idx) => {
    const pts = polys[idx];
    if (pts.length < 3) return;
    const col = PIECE_COLORS[idx % PIECE_COLORS.length];
    ctx.beginPath();
    ctx.moveTo(ox + pts[0][0] * scale, oy - pts[0][1] * scale);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(ox + pts[i][0] * scale, oy - pts[i][1] * scale);
    ctx.closePath();
    ctx.fillStyle = pieceAlpha(idx, 0.42);
    ctx.fill();
    ctx.strokeStyle = fg;
    ctx.stroke();
    // Internal lines (guides, grainlines, darts).
    for (const line of piece.internal_lines || []) {
      const lpts = flattenOutline({ outline: line.path });
      if (lpts.length < 2) continue;
      ctx.beginPath();
      ctx.moveTo(ox + lpts[0][0] * scale, oy - lpts[0][1] * scale);
      for (let i = 1; i < lpts.length; i++) ctx.lineTo(ox + lpts[i][0] * scale, oy - lpts[i][1] * scale);
      ctx.save();
      ctx.globalAlpha = 0.65;
      ctx.setLineDash([4 * dpr, 4 * dpr]);
      ctx.lineWidth = Math.max(1, dpr);
      ctx.stroke();
      ctx.restore();
    }
    let cx = 0, cy = 0;
    for (const [x, y] of pts) { cx += x; cy += y; }
    cx /= pts.length; cy /= pts.length;
    const label = `${piece.name}`;
    const tx = ox + cx * scale;
    const ty = oy - cy * scale;
    ctx.fillStyle = fg;
    ctx.fillText(label, tx, ty - 7 * dpr);
    ctx.save();
    ctx.globalAlpha = 0.75;
    ctx.fillText(`${pts.length} pts · layer ${piece.layer ?? 0} · ${allowanceLabel(pattern, piece)}`, tx, ty + 8 * dpr);
    ctx.restore();
  });
  // Validation highlights: the offending piece outline and segment in the S2 negative colour.
  if ((state.validation || []).length) {
    const neg = tok("--spectrum-negative-visual-color");
    const flattenSegment = (piece, segmentId) => {
      const outline = piece.outline;
      if (!outline || !outline.start) return [];
      let cur = xy(outline.start);
      for (const seg of outline.segments || []) {
        const pts = [cur];
        if (seg.kind === "cubic") {
          const c1 = xy(seg.c1), c2 = xy(seg.c2), to = xy(seg.to);
          for (let i = 1; i <= 10; i++) {
            const t = i / 10, mt = 1 - t;
            pts.push([
              mt * mt * mt * cur[0] + 3 * mt * mt * t * c1[0] + 3 * mt * t * t * c2[0] + t * t * t * to[0],
              mt * mt * mt * cur[1] + 3 * mt * mt * t * c1[1] + 3 * mt * t * t * c2[1] + t * t * t * to[1],
            ]);
          }
          cur = to;
        } else if (seg.to) {
          cur = xy(seg.to);
          pts.push(cur);
        } else continue;
        if (seg.id === segmentId) return pts;
      }
      return [];
    };
    const highlighted = new Set();
    for (const issue of state.validation || []) {
      const idx = pattern.pieces.findIndex((pc) => pc.id === issue.piece_id);
      if (idx < 0) continue;
      const piece = pattern.pieces[idx];
      const pts = polys[idx];
      const key = `${piece.id}|${issue.segment_id || ""}`;
      if (highlighted.has(key)) continue;
      highlighted.add(key);
      ctx.save();
      ctx.lineJoin = "round";
      if (!issue.segment_id) {
        if (pts.length >= 2) {
          ctx.beginPath();
          ctx.moveTo(ox + pts[0][0] * scale, oy - pts[0][1] * scale);
          for (let i = 1; i < pts.length; i++) ctx.lineTo(ox + pts[i][0] * scale, oy - pts[i][1] * scale);
          ctx.closePath();
          ctx.strokeStyle = neg;
          ctx.lineWidth = Math.max(2.6, 3.2 * dpr);
          ctx.stroke();
        }
      } else {
        const segPts = flattenSegment(piece, issue.segment_id);
        if (segPts.length >= 2) {
          ctx.beginPath();
          ctx.moveTo(ox + segPts[0][0] * scale, oy - segPts[0][1] * scale);
          for (let i = 1; i < segPts.length; i++) ctx.lineTo(ox + segPts[i][0] * scale, oy - segPts[i][1] * scale);
          ctx.strokeStyle = neg;
          ctx.lineWidth = Math.max(3.4, 4.4 * dpr);
          ctx.stroke();
          const mid = segPts[Math.floor(segPts.length / 2)];
          const mx = ox + mid[0] * scale, my = oy - mid[1] * scale;
          ctx.beginPath();
          ctx.arc(mx, my, 9 * dpr, 0, Math.PI * 2);
          ctx.fillStyle = neg;
          ctx.fill();
          ctx.fillStyle = tok("--spectrum-white");
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText("!", mx, my + 0.5 * dpr);
        } else {
          // Zero-length segment: ring its start point.
          const start = xy(piece.outline.start);
          ctx.beginPath();
          ctx.arc(ox + start[0] * scale, oy - start[1] * scale, 10 * dpr, 0, Math.PI * 2);
          ctx.strokeStyle = neg;
          ctx.lineWidth = Math.max(2.4, 2.8 * dpr);
          ctx.stroke();
        }
      }
      ctx.restore();
    }
  }
  // Trims and buttonholes: the core-built 2D meshes from tm_attachments.
  const att = state.attachments;
  const attDrawn = [];
  const drag = state.drag;
  const dragOffset = (kind, id) => (drag && drag.moved && drag.kind === kind && drag.id === id ? [drag.dxMm, drag.dyMm] : null);
  if (att) {
    // Trims are painted in the base colour of their chosen fabric preset (linear RGB from
    // the core, shown as sRGB on the 2D canvas). The kind colour is only a fallback.
    const kindFallback = (kind) => kind === "zipper" ? [0.20, 0.78, 1.0] : kind === "piping" ? [0.86, 0.32, 0.95] : [0.98, 0.82, 0.20];
    for (const trim of att.trims || []) {
      const rgb = Array.isArray(trim.color) ? linearToSrgb(trim.color) : kindFallback(trim.kind);
      drawAttachment(ctx, trim, "trim", trim.kind, rgb, ox, oy, scale, dpr, attDrawn, dragOffset("trim", trim.id));
    }
    for (const hole of att.buttonholes || []) drawAttachment(ctx, hole, "buttonhole", "buttonhole", [0.95, 0.25, 0.18], ox, oy, scale, dpr, attDrawn, dragOffset("buttonhole", hole.id));
  }
  state.attachmentDraw = {
    trims: att && att.trims ? att.trims.length : 0,
    buttonholes: att && att.buttonholes ? att.buttonholes.length : 0,
    items: attDrawn,
  };
  // Attachment drag handles: one ring per trim and per buttonhole. While a
  // handle is dragged the ring (and the preview mesh) follows the pointer.
  const handles = attachmentHandles(pattern, att);
  if (handles.length) {
    for (const h of handles) {
      let hx = h.x, hy = h.y;
      const active = drag && drag.kind === h.kind && drag.id === h.id;
      if (active && drag.moved) { hx += drag.dxMm; hy += drag.dyMm; }
      const px = ox + hx * scale;
      const py = oy - hy * scale;
      ctx.save();
      ctx.beginPath();
      ctx.arc(px, py, (active ? 7 : 5.5) * dpr, 0, Math.PI * 2);
      ctx.fillStyle = tokAlpha("--spectrum-background-base-color", 0.78);
      ctx.fill();
      ctx.lineWidth = Math.max(1.4, 1.6 * dpr);
      ctx.strokeStyle = h.kind === "trim" ? tok("--spectrum-notice-visual-color") : tok("--spectrum-negative-visual-color");
      ctx.stroke();
      if (active) {
        ctx.beginPath();
        ctx.arc(px, py, 2.2 * dpr, 0, Math.PI * 2);
        ctx.fillStyle = tok("--spectrum-white");
        ctx.fill();
      }
      ctx.restore();
    }
  }
  state.handleDraw = {
    count: handles.length,
    items: handles.map((h) => ({ kind: h.kind, id: h.id, piece: h.piece, subkind: h.subkind, x: h.x, y: h.y })),
  };
  // Pins, tacks, pleats and seam allowances: draggable markers from the core anchors.
  const markers = markerEntries(pattern, att);
  if (markers.length) {
    const rectCss = canvas2d.getBoundingClientRect();
    const toCss = (pxv, pyv) => ({ x: rectCss.left + pxv / dpr, y: rectCss.top + pyv / dpr });
    for (const m of markers) {
      const pxv = ox + m.x * scale;
      const pyv = oy - m.y * scale;
      ctx.save();
      if (m.type === "pleat" && m.start && m.end) {
        ctx.beginPath();
        ctx.moveTo(ox + m.start[0] * scale, oy - m.start[1] * scale);
        ctx.lineTo(ox + m.end[0] * scale, oy - m.end[1] * scale);
        ctx.strokeStyle = tok("--spectrum-positive-visual-color");
        ctx.lineWidth = Math.max(1.6, 1.8 * dpr);
        ctx.setLineDash([5 * dpr, 3 * dpr]);
        ctx.stroke();
        ctx.setLineDash([]);
      }
      if (m.type === "tack" && m.targetLine && m.targetLine.length === 2) {
        const [a, b] = m.targetLine;
        ctx.beginPath();
        ctx.moveTo(ox + a[0] * scale, oy - a[1] * scale);
        ctx.lineTo(ox + b[0] * scale, oy - b[1] * scale);
        ctx.strokeStyle = tok("--spectrum-informative-visual-color");
        ctx.lineWidth = Math.max(1.4, 1.6 * dpr);
        ctx.setLineDash([6 * dpr, 3 * dpr]);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.beginPath();
        ctx.moveTo(pxv, pyv);
        ctx.lineTo(ox + ((a[0] + b[0]) / 2) * scale, oy - ((a[1] + b[1]) / 2) * scale);
        ctx.strokeStyle = tokAlpha("--spectrum-informative-visual-color", 0.55);
        ctx.lineWidth = Math.max(1, dpr);
        ctx.stroke();
      }
      ctx.translate(pxv, pyv);
      ctx.rotate(Math.PI / 4);
      const r = 5 * dpr;
      ctx.fillStyle = m.type === "pin" ? tokAlpha("--spectrum-informative-visual-color", 0.9) : m.type === "tack" ? tokAlpha("--spectrum-accent-visual-color", 0.9) : m.type === "pleat" ? tokAlpha("--spectrum-positive-visual-color", 0.9) : tokAlpha("--spectrum-notice-visual-color", 0.95);
      ctx.fillRect(-r, -r, r * 2, r * 2);
      ctx.strokeStyle = tok("--spectrum-background-base-color");
      ctx.lineWidth = Math.max(1.2, 1.4 * dpr);
      ctx.strokeRect(-r, -r, r * 2, r * 2);
      ctx.restore();
    }
    state.markerDraw = markers.map((m) => {
      const c = toCss(ox + m.x * scale, oy - m.y * scale);
      const tline = m.targetLine && m.targetLine.length === 2 ? m.targetLine.map((p) => toCss(ox + p[0] * scale, oy - p[1] * scale)) : null;
      return {
        type: m.type, id: m.pin || m.tack || m.pleat || m.piece, piece: m.piece,
        x: m.x, y: m.y, cssX: c.x, cssY: c.y, label: m.label,
        targetKind: m.targetKind || null, targetLine: m.targetLine || null, targetLineCss: tline,
        start: m.start || null, end: m.end || null,
      };
    });
  } else {
    state.markerDraw = [];
  }
  // Highlight the point selected for editing.
  const sel = selectedEditablePoint();
  if (sel) {
    const px = ox + sel.x * scale;
    const py = oy - sel.y * scale;
    const r = 7 * dpr;
    ctx.save();
    ctx.beginPath();
    ctx.arc(px, py, r + 2 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = tokAlpha("--spectrum-notice-visual-color", 0.35);
    ctx.fill();
    ctx.beginPath();
    ctx.arc(px, py, r - 2 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = tok("--spectrum-notice-visual-color");
    ctx.fill();
    ctx.lineWidth = Math.max(1.4, 1.6 * dpr);
    ctx.strokeStyle = fg;
    ctx.stroke();
    ctx.restore();
  }
  // Multi-selection highlight, centre handle and rotation handle.
  if (state.selection.length) {
    const frame = selectionFrame();
    if (!frame) state.selectionDraw = null;
    const sd = state.selDrag;
    const toPx = (p) => {
      let q = p;
      if (sd && sd.kind === "move" && sd.moved) q = [p[0] + sd.dx, p[1] + sd.dy];
      else if (sd && sd.kind === "rotate" && sd.moved) q = rotateMm(p, [frame.cx, frame.cy], sd.deg);
      return [ox + q[0] * scale, oy - q[1] * scale];
    };
    ctx.save();
    ctx.strokeStyle = tok("--spectrum-accent-content-color-default");
    ctx.fillStyle = tok("--spectrum-accent-content-color-default");
    ctx.lineWidth = Math.max(2, 2.2 * dpr);
    for (const part of frame.parts) {
      if (part.item.type === "piece") {
        const pts = part.points.map(toPx);
        if (pts.length >= 3) {
          ctx.beginPath();
          ctx.moveTo(pts[0][0], pts[0][1]);
          for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
          ctx.closePath();
          ctx.save();
          ctx.globalAlpha = 0.16;
          ctx.fill();
          ctx.restore();
          ctx.stroke();
        }
      } else if (part.item.type === "dart") {
        const [ap, mo, la, lb] = part.points.map(toPx);
        ctx.beginPath();
        ctx.moveTo(ap[0], ap[1]); ctx.lineTo(mo[0], mo[1]);
        ctx.moveTo(ap[0], ap[1]); ctx.lineTo(la[0], la[1]);
        ctx.moveTo(ap[0], ap[1]); ctx.lineTo(lb[0], lb[1]);
        ctx.stroke();
      } else {
        const [px, py] = toPx(part.points[0]);
        ctx.beginPath();
        ctx.arc(px, py, (part.item.type === "point" ? 8 : 9) * dpr, 0, Math.PI * 2);
        ctx.save();
        ctx.globalAlpha = 0.35;
        ctx.fill();
        ctx.restore();
        ctx.stroke();
      }
    }
    const c = sd && sd.kind === "move" && sd.moved
      ? [ox + (frame.cx + sd.dx) * scale, oy - (frame.cy + sd.dy) * scale]
      : [ox + frame.cx * scale, oy - frame.cy * scale];
    const knob = [ox + frame.cx * scale, oy - frame.cy * scale - 44 * dpr];
    ctx.beginPath();
    ctx.moveTo(c[0], c[1]); ctx.lineTo(knob[0], knob[1]);
    ctx.lineWidth = Math.max(1.2, 1.4 * dpr);
    ctx.stroke();
    // Centre handle: drag to move the selection.
    ctx.beginPath();
    ctx.arc(c[0], c[1], 6 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = sd && sd.kind === "move" ? tok("--spectrum-accent-background-color-default") : tokAlpha("--spectrum-accent-content-color-default", 0.9);
    ctx.fill();
    ctx.strokeStyle = tok("--spectrum-background-base-color");
    ctx.stroke();
    // Rotation handle: drag to rotate around the selection centre.
    ctx.beginPath();
    ctx.arc(knob[0], knob[1], (sd && sd.kind === "rotate" ? 9 : 7.5) * dpr, 0, Math.PI * 2);
    ctx.fillStyle = sd && sd.kind === "rotate" ? tok("--spectrum-accent-background-color-default") : tok("--spectrum-background-base-color");
    ctx.fill();
    ctx.strokeStyle = tok("--spectrum-accent-content-color-default");
    ctx.lineWidth = Math.max(1.8, 2 * dpr);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(knob[0], knob[1], 4 * dpr, -Math.PI * 0.85, Math.PI * 0.25);
    ctx.stroke();
    ctx.restore();
    state.selectionDraw = {
      count: state.selection.length,
      items: state.selection.map((it) => ({ ...it, key: selectionKey(it), label: selectionLabel(it) })),
      centre: [frame.cx, frame.cy],
      centrePx: { x: c[0] / dpr, y: c[1] / dpr },
      knobPx: { x: knob[0] / dpr, y: knob[1] / dpr },
      pivot: [frame.cx, frame.cy],
      mode: sd ? sd.kind : null,
      moved: sd ? Boolean(sd.moved) : false,
      angleDeg: sd && sd.kind === "rotate" ? sd.deg : 0,
      translationMm: sd && sd.kind === "move" ? [sd.dx, sd.dy] : [0, 0],
      preview: Boolean(sd && sd.moved),
    };
  } else {
    state.selectionDraw = null;
  }
  // Rubber-band selection rectangle.
  const band = state.band;
  if (band && band.active) {
    const bx0 = ox + Math.min(band.startMm[0], band.endMm[0]) * scale;
    const bx1 = ox + Math.max(band.startMm[0], band.endMm[0]) * scale;
    const by0 = oy - Math.max(band.startMm[1], band.endMm[1]) * scale;
    const by1 = oy - Math.min(band.startMm[1], band.endMm[1]) * scale;
    ctx.save();
    ctx.fillStyle = tokAlpha("--spectrum-accent-content-color-default", 0.12);
    ctx.strokeStyle = tok("--spectrum-accent-content-color-default");
    ctx.lineWidth = Math.max(1.2, 1.4 * dpr);
    ctx.setLineDash([5 * dpr, 4 * dpr]);
    ctx.fillRect(bx0, by0, bx1 - bx0, by1 - by0);
    ctx.strokeRect(bx0, by0, bx1 - bx0, by1 - by0);
    ctx.restore();
    state.bandDraw = { rectPx: [bx0, by0, bx1, by1], startMm: band.startMm, endMm: band.endMm, active: true };
  } else {
    state.bandDraw = null;
  }
  // Bounds caption.
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  ctx.fillStyle = fg;
  ctx.save();
  ctx.globalAlpha = 0.7;
  ctx.fillText(`${pattern.name} · ${pattern.pieces.length} pieces · ${Math.round(spanX)} × ${Math.round(spanY)} mm`, 10 * dpr, h - 10 * dpr);
  ctx.restore();
}

function read2DPixels() {
  drawPattern();
  const ctx = state.ctx2d;
  if (!ctx) return null;
  const w = canvas2d.width;
  const h = canvas2d.height;
  const data = ctx.getImageData(0, 0, w, h).data;
  let sum = 0, bright = 0, drawn = 0;
  for (let i = 0; i < w * h; i++) {
    const a = data[i * 4 + 3];
    if (a > 12) {
      const lum = 0.2126 * data[i * 4] + 0.7152 * data[i * 4 + 1] + 0.0722 * data[i * 4 + 2];
      sum += lum;
      drawn++;
      if (lum > 80) bright++;
    }
  }
  return { mode: "2d", width: w, height: h, mean: drawn ? sum / drawn : 0, bright, drawn };
}

function draw() {
  if (state.view === "3d") draw3d();
  else drawPattern();
  updateDrag3dHandle();
  updateDrag3dItemHandles();
  drawPreviews();
}

// ---------------------------------------------------------------------------
// Orbit interaction on the 3D canvas.
// ---------------------------------------------------------------------------
canvas3d.addEventListener("pointerdown", (ev) => {
  canvas3d.setPointerCapture(ev.pointerId);
  if (state.view === "3d" && state.rigPaintMode && state.rig) {
    // Skin weight painting takes priority: the nearest cloth vertex is the brush centre.
    state.rigPaintStrokeId = (state.rigPaintStrokeId || 0) + 1;
    state.rigPaintStroke = { lastX: ev.clientX, lastY: ev.clientY, strokeId: state.rigPaintStrokeId };
    const painted = paintRigAt(ev.clientX, ev.clientY);
    if (painted) return;
    state.rigPaintStroke = null;
  }
  if (state.view === "3d") {
    // Item handles (points, trims, buttonholes) take priority over the piece ring and knob.
    for (const ih of drag3dItemHandles()) {
      if (Math.hypot(ev.clientX - ih.x, ev.clientY - ih.y) <= 14) {
        const basis = drag3dBasis(ih.world);
        if (basis) {
          state.drag3d = {
            kind: "item", key: ih.key, item: ih.item, piece: ih.piece,
            startX: ev.clientX, startY: ev.clientY, dx: 0, dy: 0, basis,
          };
          updateDrag3dHandle();
          updateDrag3dItemHandles();
          return;
        }
      }
    }
    const rh = drag3dRotateHandle();
    if (rh && Math.hypot(ev.clientX - rh.knobX, ev.clientY - rh.knobY) <= 14) {
      const basis = drag3dBasis(rh.world);
      const v = basis ? drag3dTranslation(basis, ev.clientX - rh.x, ev.clientY - rh.y) : null;
      if (basis && v) {
        state.drag3d = {
          kind: "rotate", piece: rh.piece, x: rh.x, y: rh.y, world: rh.world,
          startX: ev.clientX, startY: ev.clientY, dx: 0, dy: 0, basis,
          pivot: rh.pivot, startAngle: Math.atan2(v[1], v[0]), deg: 0,
        };
        updateDrag3dHandle();
        return;
      }
    }
    const h = drag3dHandle();
    if (h && Math.hypot(ev.clientX - h.x, ev.clientY - h.y) <= 14) {
      const basis = drag3dBasis(h.world);
      if (basis) {
        state.drag3d = { kind: "move", piece: h.piece, startX: ev.clientX, startY: ev.clientY, dx: 0, dy: 0, basis };
        updateDrag3dHandle();
        return;
      }
    }
  }
  const p = state.pointer;
  p.down = true;
  p.lastX = ev.clientX;
  p.lastY = ev.clientY;
});
canvas3d.addEventListener("pointermove", (ev) => {
  if (state.rigPaintStroke && state.rigPaintMode) {
    const dx = ev.clientX - state.rigPaintStroke.lastX;
    const dy = ev.clientY - state.rigPaintStroke.lastY;
    if (Math.hypot(dx, dy) < 8) return;
    state.rigPaintStroke.lastX = ev.clientX;
    state.rigPaintStroke.lastY = ev.clientY;
    paintRigAt(ev.clientX, ev.clientY);
    return;
  }
  if (state.drag3d) {
    const d = state.drag3d;
    if (d.kind === "rotate") d.deg = drag3dRotateDeg(d, ev.clientX, ev.clientY);
    else {
      d.dx = ev.clientX - d.startX;
      d.dy = ev.clientY - d.startY;
    }
    updateDrag3dHandle();
    updateDrag3dItemHandles();
    return;
  }
  const p = state.pointer;
  if (!p.down) return;
  const dx = ev.clientX - p.lastX;
  const dy = ev.clientY - p.lastY;
  state.camera.yaw -= dx * 0.008;
  state.camera.pitch = Math.min(1.4, Math.max(-1.2, state.camera.pitch + dy * 0.006));
  p.lastX = ev.clientX;
  p.lastY = ev.clientY;
  draw();
});
function endPointer(ev) {
  state.pointer.down = false;
  state.rigPaintStroke = null;
  try { canvas3d.releasePointerCapture(ev.pointerId); } catch (e) {}
  const d = state.drag3d;
  if (d) {
    state.drag3d = null;
    if (d.kind === "item") {
      const tr = drag3dTranslation(d.basis, d.dx, d.dy);
      if (tr && Math.hypot(d.dx, d.dy) >= 3) {
        const r2 = (v) => Math.round(v * 100) / 100;
        const tx = r2(tr[0]), ty = r2(tr[1]);
        editAction(
          { op: "transform_selection", items: [payloadItem(d.item)], pivot: [0, 0], translation: [tx, ty], rotationDeg: 0 },
          `Moved ${selectionLabel(d.item)} on the 3D cloth by (${tx.toFixed(2)}, ${ty.toFixed(2)}) mm in one edit`,
        );
      } else {
        updateDrag3dHandle();
        updateDrag3dItemHandles();
      }
      return;
    }
    if (d.kind === "rotate") {
      const r2d = Math.round(d.deg * 100) / 100;
      if (Math.abs(d.deg) >= 0.5) {
        editAction(
          { op: "transform_selection", items: [{ type: "piece", piece: d.piece }], pivot: d.pivot, translation: [0, 0], rotationDeg: r2d },
          `Rotated piece ${d.piece} on the 3D cloth by ${r2d.toFixed(2)} deg around (${d.pivot[0].toFixed(1)}, ${d.pivot[1].toFixed(1)}) mm in one edit`,
        );
      } else {
        updateDrag3dHandle();
      }
      return;
    }
    const tr = drag3dTranslation(d.basis, d.dx, d.dy);
    if (tr && Math.hypot(d.dx, d.dy) >= 3) {
      const r2 = (v) => Math.round(v * 100) / 100;
      editAction(
        { op: "transform_selection", items: [{ type: "piece", piece: d.piece }], pivot: [0, 0], translation: [tr[0], tr[1]], rotationDeg: 0 },
        `Moved piece ${d.piece} on the 3D cloth by (${r2(tr[0]).toFixed(2)}, ${r2(tr[1]).toFixed(2)}) mm in one edit`,
      );
    } else {
      updateDrag3dHandle();
    }
  }
}
canvas3d.addEventListener("pointerup", endPointer);
canvas3d.addEventListener("pointercancel", endPointer);
canvas3d.addEventListener("wheel", (ev) => {
  ev.preventDefault();
  const d = state.camera.dist * Math.exp(ev.deltaY * 0.0011);
  state.camera.dist = Math.min(7, Math.max(1.0, d));
  draw();
}, { passive: false });
canvas3d.addEventListener("dblclick", () => resetCamera());
function resetCamera() {
  state.camera.yaw = 0.72;
  state.camera.pitch = 0.34;
  state.camera.dist = 2.35;
}

// Drag a trim or buttonhole handle in the 2D pattern view. The handle is hit
// before outline points so a trim on an edge is not blocked by the edge point.
function startHandleDrag(ev, handle, t, dpr) {
  const rect = canvas2d.getBoundingClientRect();
  const mm = [((ev.clientX - rect.left) * dpr - t.ox) / t.scale, (t.oy - (ev.clientY - rect.top) * dpr) / t.scale];
  const drag = {
    kind: handle.kind, id: handle.id, piece: handle.piece, pointerId: ev.pointerId,
    startMm: mm, pointerMm: mm, dxMm: 0, dyMm: 0, moved: false, polyLenMm: 0,
  };
  if (handle.kind === "trim") {
    const trim = (state.pattern.trims || []).find((tr) => tr.id === handle.id);
    if (!trim) return false;
    const poly = trimEdgePolyline2d(state.pattern, trim);
    drag.trim = { ...trim };
    drag.polyLenMm = poly ? polylineLength2d(poly) : 0;
    // Grab anchor: where the handle centre sits on the trim's edge at grab time.
    drag.base = poly ? projectOnPolyline(poly, handle.x, handle.y) : null;
  } else {
    const hole = (state.pattern.buttonholes || []).find((bh) => bh.id === handle.id);
    if (!hole) return false;
    drag.hole = { ...hole };
  }
  state.drag = drag;
  state.editSel[handle.kind] = handle.id;
  if ((state.pattern.pieces || []).some((pc) => pc.id === handle.piece)) {
    state.edit = { piece: handle.piece, point: state.edit.point || "start" };
  }
  if (state.panel === "pattern" || state.panel === "views") renderPanel();
  try { canvas2d.setPointerCapture(ev.pointerId); } catch (e) {}
  ev.preventDefault();
  drawPattern();
  return true;
}

function pointerMmOnCanvas(ev, t) {
  const rect = canvas2d.getBoundingClientRect();
  const dpr = t.dpr || 1;
  return [((ev.clientX - rect.left) * dpr - t.ox) / t.scale, (t.oy - (ev.clientY - rect.top) * dpr) / t.scale];
}

function endHandleDrag(ev, cancelled) {
  const drag = state.drag;
  if (!drag) return;
  state.drag = null;
  try { canvas2d.releasePointerCapture(ev.pointerId); } catch (e) {}
  if (cancelled || !drag.moved) {
    drawPattern();
    return;
  }
  if (drag.kind === "buttonhole") {
    const hole = drag.hole;
    const at = [round1(xy(hole.at)[0] + drag.dxMm), round1(xy(hole.at)[1] + drag.dyMm)];
    const payload = {
      op: "set_buttonhole", buttonhole: drag.id, piece: hole.piece, at,
      angleDeg: hole.angle_deg, lengthMm: hole.length_mm, name: hole.name,
    };
    state.editSel.buttonhole = drag.id;
    editAction(payload, `Dragged buttonhole ${drag.id} to (${at[0].toFixed(1)}, ${at[1].toFixed(1)}) mm`);
    return;
  }
  const trim = drag.trim;
  let startMm = Number(trim.start_mm) || 0;
  let offsetMm = Number(trim.offset_mm) || 0;
  if (drag.polyLenMm > 0 && drag.base) {
    // Map the pointer onto the attachment edge: along-edge distance sets start,
    // signed distance from the edge sets offset (left normal is positive).
    const poly = trimEdgePolyline2d(state.pattern, trim);
    const proj = poly ? projectOnPolyline(poly, drag.pointerMm[0], drag.pointerMm[1]) : null;
    if (proj) {
      startMm = Math.min(Math.max(startMm + (proj.s - drag.base.s), 0), drag.polyLenMm);
      offsetMm = offsetMm + (proj.side - drag.base.side);
    }
  }
  startMm = round1(startMm);
  offsetMm = round1(offsetMm);
  const payload = {
    op: "set_trim", trim: trim.id, name: trim.name, kind: trim.kind,
    attach: trim.attachment === "internal_line" ? "line" : "seam",
    material: trim.material || "cotton_poplin",
    spacingMm: trim.spacing_mm, sizeMm: trim.size_mm, offsetMm, startMm,
  };
  if (payload.attach === "line") payload.line = trim.line; else payload.seam = trim.seam;
  if (trim.kind === "zipper") payload.openFraction = Number(trim.open_fraction) || 0;
  state.editSel.trim = drag.id;
  editAction(payload, `Dragged trim ${drag.id} to start ${startMm.toFixed(1)} mm, offset ${offsetMm.toFixed(1)} mm along its edge`);
}

// Pointer down: attachment handles first, then the nearest editable outline point.
canvas2d.addEventListener("pointerdown", (ev) => {
  if (state.view !== "2d" || !state.pattern) return;
  const t = state.view2d;
  if (!t) return;
  const rect = canvas2d.getBoundingClientRect();
  const dpr = t.dpr || 1;
  const px = (ev.clientX - rect.left) * dpr;
  const py = (ev.clientY - rect.top) * dpr;
  // Selection centre handle and rotation handle take priority over items.
  if (state.selection.length) {
    const frame = selectionFrame();
    if (frame) {
      const cxp = t.ox + frame.cx * t.scale, cyp = t.oy - frame.cy * t.scale;
      const knob = selectionKnobPx(t, frame, dpr);
      if (Math.hypot(px - knob[0], py - knob[1]) <= 14 * dpr) {
        const mm = pointerMmOnCanvas(ev, t);
        state.selDrag = {
          kind: "rotate", pointerId: ev.pointerId, pivot: [frame.cx, frame.cy],
          startAngle: Math.atan2(mm[1] - frame.cy, mm[0] - frame.cx), deg: 0, moved: false,
        };
        try { canvas2d.setPointerCapture(ev.pointerId); } catch (e) {}
        ev.preventDefault();
        drawPattern();
        return;
      }
      if (Math.hypot(px - cxp, py - cyp) <= 12 * dpr) {
        const mm = pointerMmOnCanvas(ev, t);
        state.selDrag = { kind: "move", pointerId: ev.pointerId, startMm: mm, dx: 0, dy: 0, moved: false };
        try { canvas2d.setPointerCapture(ev.pointerId); } catch (e) {}
        ev.preventDefault();
        drawPattern();
        return;
      }
    }
  }
  if (ev.shiftKey) {
    // Shift+click toggles the nearest marker, point, dart, trim, buttonhole or the piece under the pointer.
    let picked = null, pickedDist = (16 * dpr) * (16 * dpr);
    for (const m of markerEntries()) {
      const cx = t.ox + m.x * t.scale, cy = t.oy - m.y * t.scale;
      const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
      if (d2 < pickedDist) {
        pickedDist = d2;
        picked = selectionItemFromMarker(m);
      }
    }
    for (const h of attachmentHandles()) {
      const cx = t.ox + h.x * t.scale, cy = t.oy - h.y * t.scale;
      const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
      if (d2 < pickedDist) {
        pickedDist = d2;
        picked = h.kind === "trim" ? { type: "trim", trim: h.id, piece: h.piece } : { type: "buttonhole", buttonhole: h.id, piece: h.piece };
      }
    }
    for (const pt of editablePoints()) {
      const cx = t.ox + pt.x * t.scale, cy = t.oy - pt.y * t.scale;
      const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
      if (d2 < pickedDist) {
        pickedDist = d2;
        picked = { type: "point", piece: pt.piece, segment: pt.field === "start" ? null : pt.point, field: pt.field };
      }
    }
    for (const piece of state.pattern.pieces || []) {
      for (const line of piece.internal_lines || []) {
        if (line.kind !== "dart" || !line.dart) continue;
        const apex = xy(line.dart.apex), a = xy(line.dart.leg_a), b = xy(line.dart.leg_b);
        for (const q of [apex, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]]) {
          const cx = t.ox + q[0] * t.scale, cy = t.oy - q[1] * t.scale;
          const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
          if (d2 < pickedDist) {
            pickedDist = d2;
            picked = { type: "dart", piece: piece.id, line: line.id };
          }
        }
      }
    }
    if (!picked) {
      const mm = pointerMmOnCanvas(ev, t);
      for (const piece of state.pattern.pieces || []) {
        const poly = flattenOutline(piece);
        let inside = false;
        for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
          const xi = poly[i][0], yi = poly[i][1], xj = poly[j][0], yj = poly[j][1];
          if ((yi > mm[1]) !== (yj > mm[1]) && mm[0] < ((xj - xi) * (mm[1] - yi)) / (yj - yi) + xi) inside = !inside;
        }
        if (inside) picked = { type: "piece", piece: piece.id };
      }
    }
    if (picked) {
      toggleSelection(picked);
      if (picked.type === "point") {
        state.edit = { piece: picked.piece, point: picked.field === "start" ? "start" : picked.segment };
      } else if (picked.type === "trim") {
        state.editSel.trim = picked.trim;
      } else if (picked.type === "buttonhole") {
        state.editSel.buttonhole = picked.buttonhole;
      } else if (picked.type === "dart") {
        state.editSel.dart = picked.line;
      } else if (picked.type === "pin") {
        state.editSel.pin = picked.pin;
      } else if (picked.type === "tack") {
        state.editSel.tack = picked.tack;
      } else if (picked.type === "pleat") {
        state.editSel.pleat = picked.pleat;
      } else if (picked.type === "seam_allowance") {
        state.editSel.segment = state.editSel.segment || "";
      }
      if (picked.piece && state.pattern.pieces.some((pc) => pc.id === picked.piece)) {
        state.edit = { piece: picked.piece, point: state.edit.point || "start" };
      }
      if (state.panel === "pattern") renderPanel();
      ev.preventDefault();
      drawPattern();
    }
    return;
  }
  let handle = null;
  let handleDist = (16 * dpr) * (16 * dpr);
  for (const h of attachmentHandles()) {
    const cx = t.ox + h.x * t.scale;
    const cy = t.oy - h.y * t.scale;
    const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
    if (d2 < handleDist) { handleDist = d2; handle = h; }
  }
  if (handle && startHandleDrag(ev, handle, t, dpr)) return;
  let best = null;
  let bestDist = 16 * dpr * 16 * dpr;
  for (const pt of editablePoints()) {
    const cx = t.ox + pt.x * t.scale;
    const cy = t.oy - pt.y * t.scale;
    const d2 = (cx - px) * (cx - px) + (cy - py) * (cy - py);
    if (d2 < bestDist) { bestDist = d2; best = pt; }
  }
  if (best) {
    state.edit = { piece: best.piece, point: best.point };
    if (state.panel === "pattern") renderPanel();
    drawPattern();
  } else {
    // Empty canvas: start a rubber-band drag-select.
    const mm = pointerMmOnCanvas(ev, t);
    state.band = {
      pointerId: ev.pointerId, startMm: mm, endMm: mm, startCss: [ev.clientX, ev.clientY], active: false,
    };
    try { canvas2d.setPointerCapture(ev.pointerId); } catch (e) {}
    ev.preventDefault();
  }
});

function endBandDrag(ev, cancelled) {
  const band = state.band;
  if (!band) return;
  state.band = null;
  try { canvas2d.releasePointerCapture(ev.pointerId); } catch (e) {}
  if (cancelled || !band.active) { drawPattern(); return; }
  const x0 = Math.min(band.startMm[0], band.endMm[0]);
  const x1 = Math.max(band.startMm[0], band.endMm[0]);
  const y0 = Math.min(band.startMm[1], band.endMm[1]);
  const y1 = Math.max(band.startMm[1], band.endMm[1]);
  const inside = (p) => p && p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1;
  const picked = [];
  for (const m of markerEntries()) if (inside([m.x, m.y])) picked.push(selectionItemFromMarker(m));
  for (const pt of editablePoints()) if (inside([pt.x, pt.y])) picked.push({ type: "point", piece: pt.piece, segment: pt.field === "start" ? null : pt.point, field: pt.field });
  for (const h of attachmentHandles()) {
    if (!inside([h.x, h.y])) continue;
    picked.push(h.kind === "trim" ? { type: "trim", trim: h.id, piece: h.piece } : { type: "buttonhole", buttonhole: h.id, piece: h.piece });
  }
  for (const piece of state.pattern.pieces || []) {
    const b = pieceBounds(piece);
    if (inside([(b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2])) picked.push({ type: "piece", piece: piece.id });
  }
  const map = new Map();
  if (ev.shiftKey) for (const it of state.selection) map.set(selectionKey(it), it);
  for (const it of picked) if (!map.has(selectionKey(it))) map.set(selectionKey(it), it);
  state.selection = Array.from(map.values());
  state.bandLast = {
    rectMm: [x0, y0, x1, y1],
    picked: picked.map(selectionKey),
    keys: state.selection.map(selectionKey),
    shift: Boolean(ev.shiftKey),
  };
  if (state.panel === "pattern") renderPanel();
  drawPattern();
}

canvas2d.addEventListener("pointermove", (ev) => {
  const band = state.band;
  const tBand = state.view2d;
  if (band && tBand && state.view === "2d" && ev.pointerId === band.pointerId) {
    band.endMm = pointerMmOnCanvas(ev, tBand);
    band.active = Math.hypot(ev.clientX - band.startCss[0], ev.clientY - band.startCss[1]) > 6;
    drawPattern();
    return;
  }
  const sd = state.selDrag;
  const t = state.view2d;
  if (sd && t && state.view === "2d" && ev.pointerId === sd.pointerId) {
    const mm = pointerMmOnCanvas(ev, t);
    if (sd.kind === "move") {
      sd.dx = mm[0] - sd.startMm[0];
      sd.dy = mm[1] - sd.startMm[1];
      sd.moved = Math.hypot(sd.dx, sd.dy) > 0.2;
    } else {
      const ang = Math.atan2(mm[1] - sd.pivot[1], mm[0] - sd.pivot[0]);
      sd.deg = ((ang - sd.startAngle) * 180) / Math.PI;
      sd.moved = Math.abs(sd.deg) > 0.05;
    }
    drawPattern();
    return;
  }
  const drag = state.drag;
  if (!drag || !t || state.view !== "2d" || (drag.pointerId != null && ev.pointerId !== drag.pointerId)) return;
  const mm = pointerMmOnCanvas(ev, t);
  drag.pointerMm = mm;
  drag.dxMm = mm[0] - drag.startMm[0];
  drag.dyMm = mm[1] - drag.startMm[1];
  drag.moved = Math.hypot(drag.dxMm, drag.dyMm) > 0.2;
  drawPattern();
});

function endSelectionDrag(ev, cancelled) {
  const sd = state.selDrag;
  if (!sd) return;
  state.selDrag = null;
  try { canvas2d.releasePointerCapture(ev.pointerId); } catch (e) {}
  if (cancelled || !sd.moved) { drawPattern(); return; }
  const frame = selectionFrame();
  if (!frame || !state.selection.length) { drawPattern(); return; }
  const items = selectionPayload();
  const count = items.length;
  const r2 = (v) => Math.round(v * 100) / 100;
  if (sd.kind === "move") {
    const dx = r2(sd.dx), dy = r2(sd.dy);
    editAction({ op: "transform_selection", items, pivot: [frame.cx, frame.cy], translation: [dx, dy], rotationDeg: 0 },
      `Moved ${count} selected item${count === 1 ? "" : "s"} by (${dx.toFixed(2)}, ${dy.toFixed(2)}) mm around (${frame.cx.toFixed(1)}, ${frame.cy.toFixed(1)}) mm`);
  } else {
    const deg = r2(sd.deg);
    editAction({ op: "transform_selection", items, pivot: [frame.cx, frame.cy], translation: [0, 0], rotationDeg: deg },
      `Rotated ${count} selected item${count === 1 ? "" : "s"} by ${deg.toFixed(2)} deg around (${frame.cx.toFixed(1)}, ${frame.cy.toFixed(1)}) mm`);
  }
  if (state.panel === "pattern" || state.panel === "views") renderPanel();
  if (state.view === "2d") drawPattern();
}

canvas2d.addEventListener("pointerup", (ev) => {
  if (state.band && ev.pointerId === state.band.pointerId) { endBandDrag(ev, false); return; }
  if (state.selDrag && ev.pointerId === state.selDrag.pointerId) { endSelectionDrag(ev, false); return; }
  if (!state.drag || (state.drag.pointerId != null && ev.pointerId !== state.drag.pointerId)) return;
  endHandleDrag(ev, false);
});

canvas2d.addEventListener("pointercancel", (ev) => {
  if (state.band) { endBandDrag(ev, true); return; }
  if (state.selDrag) { endSelectionDrag(ev, true); return; }
  if (!state.drag) return;
  endHandleDrag(ev, true);
});

// ---------------------------------------------------------------------------
// Core calls
// ---------------------------------------------------------------------------
function setBusy(text) {
  state.busy = Boolean(text);
  const el = $("busy-msg");
  if (text) { el.textContent = text; el.hidden = false; } else { el.hidden = true; }
}
function setMessage(text, isError = false) {
  state.message = text;
  state.lastError = isError ? text : "";
  $("banner-text").textContent = text;
  $("banner-dot").parentElement.classList.toggle("is-error", isError);
}
function esc(text) {
  return String(text).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function currentTemplateInfo() {
  return state.templates.find((t) => t.id === state.template) || { id: state.template, name: state.template, avatar: false };
}

function editablePoints(pattern = state.pattern) {
  const points = [];
  if (!pattern) return points;
  for (const piece of pattern.pieces) {
    points.push({ piece: piece.id, point: "start", field: "start", label: `${piece.name}: start`, x: xy(piece.outline.start)[0], y: xy(piece.outline.start)[1] });
    (piece.outline.segments || []).forEach((seg, idx) => {
      points.push({
        piece: piece.id, point: seg.id, field: "to", index: idx + 1,
        label: `${piece.name}: ${seg.id} (${seg.kind})`, kind: seg.kind,
        x: xy(seg.to)[0], y: xy(seg.to)[1],
      });
    });
  }
  return points;
}

function selectedEditablePoint() {
  if (!state.pattern) return null;
  const found = editablePoints().find((pt) => pt.piece === state.edit.piece && pt.point === state.edit.point);
  return found || null;
}

function ensureEditSelection() {
  if (selectedEditablePoint()) return;
  const first = editablePoints()[0];
  if (first) state.edit = { piece: first.piece, point: first.point };
}

/** Applies a new pattern JSON returned by the core and refreshes the views. */
function applyPattern(pattern, message) {
  state.pattern = pattern;
  stopPlayback();
  state.result = null;
  state.frames = [];
  state.current_frame = 0;
  state.mapping = null;
  state.mappingError = null;
  state.viewMapping = false;
  state.collision = null;
  state.pieceRegions = [];
  state.drag3d = null;
  state.uv = null;
  state.uvIsland = 0;
  state.positions = null;
  state.triangles = null;
  state.patternPositions = null;
  state.trims = [];
  state.buttonholes = [];
  state.overlayDraw = null;
  state.drag3dItems = null;
  state.wallMs = 0;
  try { state.attachments = state.engine.attachments(); } catch (e) { state.attachments = null; }
  try { state.validation = state.engine.validation(); } catch (e) { state.validation = []; }
  pruneSelection();
  ensureEditSelection();
  try {
    const st = state.engine.stats();
    state.undoDepth = st.undoDepth || 0;
    state.redoDepth = st.redoDepth || 0;
  } catch (e) {}
  buildClothView();
  if (state.view === "2d") {
    $("canvas-msg").hidden = true;
    drawPattern();
  } else {
    draw3d();
    $("canvas-msg").textContent = "Pattern changed. Press Run simulation to drape the edited pattern.";
    $("canvas-msg").hidden = false;
  }
  updateStatus();
  updateReadout();
  if (state.panel === "pattern" || state.panel === "views" || state.panel === "results" || state.panel === "export" || state.panel === "share") renderPanel();
  if (message) setMessage(message);
}

/** Reads the X/Y fields, calls the core edit, and keeps the edit on error. */
function applyPointEdit() {
  const sel = selectedEditablePoint();
  if (!sel) { setMessage("Select a pattern point first.", true); return; }
  const x = Number($("edit-x").value);
  const y = Number($("edit-y").value);
  if (!Number.isFinite(x) || !Number.isFinite(y)) { setMessage("X and Y must be numbers in millimetres.", true); return; }
  try {
    const payload = { op: "set_point", piece: sel.piece, field: sel.field, x, y };
    if (sel.point !== "start") payload.segment = sel.point;
    const pattern = runEdit(payload);
    applyPattern(pattern, `Moved ${sel.label} to (${x.toFixed(1)}, ${y.toFixed(1)}) mm through muslin-core::edit::set_outline_point. Press Run simulation to drape the edited pattern.`);
  } catch (err) {
    setMessage(String(err.message || err), true);
    ensureEditSelection();
    if (state.panel === "pattern") renderPanel();
  }
}

function applyGrade() {
  const base = $("grade-base").value;
  const target = $("grade-target").value;
  if (base === target) { setMessage("Base and target size are the same; nothing to grade.", true); return; }
  try {
    const pattern = runEdit({ op: "grade", base, target });
    applyPattern(pattern, `Graded the pattern ${base.toUpperCase()} → ${target.toUpperCase()} through muslin-core::grading::grade_pattern. Press Run simulation to drape the graded pattern.`);
  } catch (err) {
    setMessage(String(err.message || err), true);
  }
}

function currentPiece(pattern = state.pattern) {
  if (!pattern || !pattern.pieces || !pattern.pieces.length) return null;
  return pattern.pieces.find((p) => p.id === state.edit.piece) || pattern.pieces[0];
}
function pieceSegments(piece) {
  return piece && piece.outline && piece.outline.segments ? piece.outline.segments : [];
}
function pieceDarts(piece) {
  return piece ? (piece.internal_lines || []).filter((l) => l.kind === "dart" && l.dart) : [];
}
function pickOption(list, wanted, field) {
  if (!list.length) return "";
  if (wanted && list.some((item) => String(item[field]) === String(wanted))) return String(wanted);
  return String(list[0][field]);
}
function dartIntake(dart) {
  const a = xy(dart.leg_a), b = xy(dart.leg_b);
  return Math.hypot(a[0] - b[0], a[1] - b[1]);
}
function pieceBounds(piece) {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  const add = (pt) => { const [x, y] = xy(pt); minX = Math.min(minX, x); minY = Math.min(minY, y); maxX = Math.max(maxX, x); maxY = Math.max(maxY, y); };
  if (piece && piece.outline) {
    add(piece.outline.start);
    for (const seg of piece.outline.segments || []) {
      add(seg.to);
      if (seg.c1) add(seg.c1);
      if (seg.c2) add(seg.c2);
    }
  }
  if (!Number.isFinite(minX)) return { minX: 0, minY: 0, maxX: 100, maxY: 100 };
  return { minX, minY, maxX, maxY };
}
/** Runs one core edit and records it for share links; a failed edit is not recorded. */
function runEdit(payload) {
  const pattern = state.engine.edit(payload);
  state.editLog.push(payload);
  state.redoLog = [];
  return pattern;
}
function editAction(payload, label) {
  try {
    const pattern = runEdit(payload);
    applyPattern(pattern, `${label} through muslin-core (${payload.op}). Press Run simulation to drape the edited pattern.`);
    return true;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return false;
  }
}
function applyPleatResize() {
  const id = $("edit-pleat").value;
  if (!id) { setMessage("This pattern has no pleat.", true); return; }
  const payload = { op: "resize_pleat", pleat: id };
  const widthText = $("pleat-width").value;
  const depthText = $("pleat-depth").value;
  if (widthText !== "") payload.widthMm = Number(widthText);
  if (depthText !== "") payload.depthMm = Number(depthText);
  editAction(payload, `Resized pleat ${id}`);
}
function applyDartIntake() {
  const piece = currentPiece();
  const line = $("edit-dart").value;
  if (!piece || !line) { setMessage("Select a dart first.", true); return; }
  editAction({ op: "set_dart_intake", piece: piece.id, line, intakeMm: Number($("dart-intake").value) }, `Set dart ${line} intake`);
}
function addDartAtCentre() {
  const piece = currentPiece();
  if (!piece) { setMessage("No piece.", true); return; }
  const intake = Number($("dart-intake").value) || 12;
  const b = pieceBounds(piece);
  const cx = (b.minX + b.maxX) / 2, cy = (b.minY + b.maxY) / 2;
  const length = Math.min(Number($("dart-length").value) || 80, Math.max(10, (b.maxY - b.minY) * 0.3));
  const used = new Set((piece.internal_lines || []).map((l) => l.id));
  let n = 1;
  while (used.has(`dart-${n}`)) n++;
  editAction({
    op: "add_dart", piece: piece.id, line: `dart-${n}`, name: `Dart ${n}`,
    apex: [cx, cy], legA: [cx - intake / 2, cy + length], legB: [cx + intake / 2, cy + length],
  }, `Added dart dart-${n} at the piece centre`);
}
function removeSelectedDart() {
  const piece = currentPiece();
  const line = $("edit-dart").value;
  if (!piece || !line) { setMessage("Select a dart first.", true); return; }
  editAction({ op: "remove_dart", piece: piece.id, line }, `Removed dart ${line}`);
}
function addNotchOnSegment() {
  const piece = currentPiece();
  const segment = $("edit-notch-segment").value;
  if (!piece || !segment) { setMessage("Select a piece segment first.", true); return; }
  editAction({
    op: "add_notch", piece: piece.id, segment, t: Number($("edit-notch-t").value),
    kind: $("edit-notch-kind").value, depthMm: Number($("edit-notch-depth").value),
  }, `Added ${$("edit-notch-kind").value} notch on ${piece.id}/${segment}`);
}
function removeSelectedNotch() {
  const notch = $("edit-notch").value;
  if (!notch) { setMessage("This pattern has no notch to remove.", true); return; }
  editAction({ op: "remove_notch", notch }, `Removed notch ${notch}`);
}
function addSeamLine() {
  const piece = currentPiece();
  const segment = $("edit-seam-segment").value;
  if (!piece || !segment) { setMessage("Select a piece segment first.", true); return; }
  const used = new Set((piece.seam_lines || []).map((s) => s.id));
  let n = 1;
  while (used.has(`seam-${n}`)) n++;
  editAction({ op: "add_seam", piece: piece.id, seam: `seam-${n}`, name: `Seam line ${n}`, segment }, `Added seam line seam-${n} on ${piece.id}/${segment}`);
}
function removeSelectedSeamLine() {
  const piece = currentPiece();
  const seam = $("edit-seam").value;
  if (!piece || !seam) { setMessage("Select a seam line first.", true); return; }
  editAction({ op: "remove_seam", piece: piece.id, seam }, `Removed seam line ${seam}`);
}
function splitSelectedPoint() {
  const piece = currentPiece();
  const segment = $("edit-point").value;
  if (!piece || segment === "start") { setMessage("Select an outline segment end point to split its segment.", true); return; }
  editAction({ op: "add_point", piece: piece.id, segment, t: Number($("edit-point-t").value) }, `Split segment ${segment}`);
}
function removeSelectedPoint() {
  const piece = currentPiece();
  const segment = $("edit-point").value;
  if (!piece || segment === "start") { setMessage("Select an outline segment end point to remove it.", true); return; }
  editAction({ op: "remove_point", piece: piece.id, segment }, `Removed outline point at the end of ${segment}`);
}
function renameSelectedPiece() {
  const piece = currentPiece();
  if (!piece) return;
  editAction({ op: "rename_piece", piece: piece.id, name: $("edit-piece-name").value }, `Renamed piece ${piece.id}`);
}
function duplicateSelectedPiece() {
  const piece = currentPiece();
  if (!piece || !state.pattern) return;
  const used = new Set(state.pattern.pieces.map((p) => p.id));
  let n = 2, id = `${piece.id}-2`;
  while (used.has(id)) { n++; id = `${piece.id}-${n}`; }
  // The new name comes from the name field when it differs from the source name,
  // otherwise it gets a numbered suffix. One duplicate_piece edit and one undo step.
  const typed = ($("edit-piece-name").value || "").trim();
  const name = typed && typed !== piece.name ? typed : `${piece.name} ${n}`;
  editAction({ op: "duplicate_piece", piece: piece.id, id, name }, `Duplicated piece ${piece.id} to ${id} ("${name}") in one edit`);
}
function mirrorSelectedPiece() {
  const piece = currentPiece();
  if (!piece) return;
  editAction({ op: "mirror_piece", piece: piece.id }, `Mirrored piece ${piece.id} about its own vertical centre line in one edit`);
}
function gradeAllSizes() {
  const base = $("grade-base").value;
  const spacingMm = Number(($("grade-spacing") || {}).value) || 40;
  editAction({ op: "grade_set", base, spacingMm }, `Graded all six sizes XS–XXL from ${base.toUpperCase()} as one graded nest in one edit`);
}
function removeSelectedPiece() {
  const piece = currentPiece();
  if (!piece) return;
  editAction({ op: "remove_piece", piece: piece.id }, `Removed piece ${piece.id}`);
}
function importPatternFile(file) {
  if (!file) return;
  setBusy("Importing SVG or DXF pattern…");
  return new Promise((resolve) => setTimeout(resolve, 20)).then(async () => {
    try {
      const text = await file.text();
      const t0 = performance.now();
      const res = state.engine.importPattern(text);
      state.patternImport = res.report;
      state.patternOrigin = "file";
      state.template = "imported";
      state.editLog = [];
      state.redoLog = [];
      state.edit = { piece: null, point: "start" };
      state.editSel = {};
      state.uv = null;
      state.uvIsland = 0;
      state.undoDepth = 0;
      state.redoDepth = 0;
      const report = res.report;
      const ignored = report.ignored_metadata && report.ignored_metadata.length ? report.ignored_metadata.join(", ") : "none";
      applyPattern(res.pattern, `Imported ${file.name} (${report.format}) through muslin-core in ${(performance.now() - t0).toFixed(1)} ms: ${report.piece_count} pieces, ${report.hole_count} holes, ${report.grainline_count} grain lines, ${report.notch_count} notches, ${report.seam_allowance_count} seam allowance rules; ignored metadata: ${ignored}.`);
    } catch (err) {
      state.patternImport = null;
      setMessage(String(err.message || err), true);
    } finally {
      setBusy(null);
    }
  });
}
function openMuslinFile(file) {
  if (!file) return;
  setBusy("Opening .muslin pattern…");
  return new Promise((resolve) => setTimeout(resolve, 20)).then(async () => {
    try {
      const text = await file.text();
      const t0 = performance.now();
      const pattern = state.engine.loadPattern(text);
      state.patternOrigin = "file";
      state.editLog = [];
      state.redoLog = [];
      state.edit = { piece: null, point: "start" };
      state.editSel = {};
      state.uv = null;
      state.uvIsland = 0;
      state.undoDepth = 0;
      state.redoDepth = 0;
      let openIssues = 0;
      try { openIssues = state.engine.validation().length; } catch (e) {}
      applyPattern(pattern, `Opened ${file.name} (${pattern.pieces.length} pieces, ${openIssues} validation error(s)) through muslin-core in ${(performance.now() - t0).toFixed(1)} ms. Press Run simulation to drape the loaded pattern.`);
    } catch (err) {
      setMessage(String(err.message || err), true);
    } finally {
      setBusy(null);
    }
  });
}
function saveMuslinFile() {
  if (!state.pattern) { setMessage("Build a pattern first.", true); return; }
  try {
    const bytes = state.engine.patternJson();
    const slug = (state.pattern.name || "pattern").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "") || "pattern";
    const blob = new Blob([bytes], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${slug}.muslin`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    setMessage(`Saved ${a.download} (${bytes.length.toLocaleString("en-US")} bytes) from the current edited pattern.`);
  } catch (err) {
    setMessage(String(err.message || err), true);
  }
}

function currentPieceAllowance() {
  const piece = currentPiece();
  const pattern = state.pattern;
  if (!piece || !pattern) return 0;
  const rule = (pattern.seam_allowances || []).find((r) => r.piece === piece.id && r.segment == null);
  return rule ? Number(rule.allow_mm) : 0;
}
function currentEdgeAllowance(pieceId, segmentId) {
  const rules = (state.pattern && state.pattern.seam_allowances) || [];
  const rule = rules.find((r) => r.piece === pieceId && r.segment === segmentId);
  return rule ? Number(rule.allow_mm) : 0;
}
function applySeamAllowance(edge) {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  if (edge) {
    const segment = $("sa-segment").value;
    if (!segment) { setMessage("Select an outline segment first.", true); return; }
    const mm = Number($("sa-edge-mm").value);
    editAction({ op: "set_seam_allowance", piece: piece.id, segment, mm }, `Set ${segment} seam allowance to ${mm} mm`);
  } else {
    const mm = Number($("sa-piece-mm").value);
    editAction({ op: "set_seam_allowance", piece: piece.id, mm }, `Set ${piece.id} seam allowance to ${mm} mm`);
  }
}
function easeLabel(ease) {
  return { a_ease: "A seam: ease", a_gather: "A seam: gathering", b_ease: "B seam: ease", b_gather: "B seam: gathering" }[ease] || "";
}
function seamPreviewInput() {
  const pieceA = currentPiece();
  const seamA = $("sew-seam-a") ? $("sew-seam-a").value : "";
  const other = $("sew-seam-b") ? $("sew-seam-b").value : "";
  if (!pieceA || !seamA || !other) return null;
  const [pieceB, seamB] = other.split("|");
  return { pieceA: pieceA.id, seamA, pieceB, seamB };
}
function updateSewPreview() {
  const box = $("sew-preview");
  const button = $("btn-sew-seams");
  if (!box) return null;
  const input = seamPreviewInput();
  if (!input) {
    box.textContent = "Pick a seam line on both pieces to see the lengths before sewing.";
    box.className = "tm-seam-preview";
    if (button) button.disabled = true;
    return null;
  }
  try {
    const preview = state.engine.seamPreview(input);
    const ease = $("sew-ease") ? $("sew-ease").value : "";
    const over = preview.over_tolerance;
    box.innerHTML = `<strong>Seam A ${preview.length_a_mm.toFixed(1)} mm · Seam B ${preview.length_b_mm.toFixed(1)} mm · difference ${preview.diff_mm >= 0 ? "+" : ""}${preview.diff_mm.toFixed(1)} mm (${preview.diff_percent >= 0 ? "+" : ""}${preview.diff_percent.toFixed(1)}%)</strong><br>${esc(preview.warning)}${over && !ease ? "<br>Pick a side and method before adding this relation." : ""}`;
    box.className = `tm-seam-preview${over ? (ease ? " is-acknowledged" : " is-warning") : " is-ok"}`;
    if (button) button.disabled = over && !ease;
    return preview;
  } catch (err) {
    box.textContent = `Check the seam references: ${err.message || err}`;
    box.className = "tm-seam-preview is-warning";
    if (button) button.disabled = true;
    return null;
  }
}
function sewSeamsAction() {
  const input = seamPreviewInput();
  if (!input) { setMessage("Add seam lines on both pieces before sewing.", true); return; }
  const preview = updateSewPreview();
  const ease = $("sew-ease") ? $("sew-ease").value : "";
  if (preview && preview.over_tolerance && !ease) {
    setMessage("Seams differ past the tolerance. Pick which side absorbs the difference (ease or gathering) before adding the relation.", true);
    return;
  }
  const reverseB = $("sew-reverse").checked;
  editAction({ op: "sew_seams", ...input, reverseB, ease: ease || undefined }, `Sewn ${input.pieceA}/${input.seamA} to ${input.pieceB}/${input.seamB}${reverseB ? " (reversed)" : ""}${ease ? ` · ${easeLabel(ease)}` : ""}`);
}
function removeSelectedSewing() {
  const id = $("edit-sewing").value;
  if (!id) { setMessage("This pattern has no sewing relation to remove.", true); return; }
  editAction({ op: "remove_sewing", sewing: id }, `Removed sewing relation ${id}`);
}
function addPleatAtCentre() {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  const b = pieceBounds(piece);
  const cx = (b.minX + b.maxX) / 2;
  const h = Math.max(20, b.maxY - b.minY);
  const width = Number($("pleat-width").value) || 20;
  const depth = Number($("pleat-depth").value) || 10;
  const kind = ($("pleat-kind") && $("pleat-kind").value) || "knife";
  editAction({
    op: "add_pleat", piece: piece.id,
    start: [cx, b.minY + h * 0.2], end: [cx, b.maxY - h * 0.2],
    widthMm: width, depthMm: depth, kind,
  }, `Added ${kind} pleat on ${piece.id}`);
}
function removeSelectedPleat() {
  const id = $("edit-pleat").value;
  if (!id) { setMessage("This pattern has no pleat to remove.", true); return; }
  editAction({ op: "remove_pleat", pleat: id }, `Removed pleat ${id}`);
}
function selectedDart() {
  const piece = currentPiece();
  if (!piece) return null;
  const darts = pieceDarts(piece);
  if (!darts.length) return null;
  const id = pickOption(darts, state.editSel.dart, "id");
  const line = darts.find((l) => l.id === id) || darts[0];
  return { piece, line };
}
function rotateSelectedDart() {
  const sel = selectedDart();
  if (!sel) { setMessage("Select a dart first.", true); return; }
  const degrees = Number($("dart-rotate-deg").value);
  editAction({ op: "rotate_dart", piece: sel.piece.id, line: sel.line.id, degrees }, `Rotated dart ${sel.line.id} by ${degrees} degrees`);
}
function moveSelectedDart() {
  const sel = selectedDart();
  if (!sel) { setMessage("Select a dart first.", true); return; }
  const dxMm = Number($("dart-move-dx").value), dyMm = Number($("dart-move-dy").value);
  editAction({ op: "move_dart", piece: sel.piece.id, line: sel.line.id, dxMm, dyMm }, `Moved dart ${sel.line.id} by (${dxMm}, ${dyMm}) mm`);
}
function transferSelectedDart() {
  const sel = selectedDart();
  if (!sel) { setMessage("Select a dart first.", true); return; }
  const apex = xy(sel.line.dart.apex);
  const la = xy(sel.line.dart.leg_a), lb = xy(sel.line.dart.leg_b);
  const mx = (la[0] + lb[0]) / 2, my = (la[1] + lb[1]) / 2;
  const dx = Number($("dart-transfer-dx").value), dy = Number($("dart-transfer-dy").value);
  editAction({
    op: "transfer_dart", piece: sel.piece.id, line: sel.line.id,
    apex: [apex[0] + dx, apex[1] + dy], mouthCenter: [mx + dx, my + dy],
  }, `Transferred dart ${sel.line.id} to a new apex and mouth (${dx}, ${dy}) mm`);
}
function addBlankPiece() {
  const id = ($("blank-id").value || "").trim();
  const name = ($("blank-name").value || "").trim();
  if (!id) { setMessage("Enter an id for the new piece.", true); return; }
  const w = Math.max(5, Number($("blank-w").value) || 120);
  const h = Math.max(5, Number($("blank-h").value) || 160);
  let maxX = 0, minY = 0;
  for (const pc of (state.pattern ? state.pattern.pieces : [])) {
    const b = pieceBounds(pc);
    maxX = Math.max(maxX, b.maxX);
    minY = Math.min(minY, b.minY);
  }
  const x0 = maxX + 20, y0 = minY;
  editAction({
    op: "add_blank_piece", id, name: name || id, layer: 0,
    points: [[x0, y0], [x0 + w, y0], [x0 + w, y0 + h], [x0, y0 + h]],
  }, `Drew blank piece ${id} (${w} × ${h} mm rectangle)`);
}

function trimAttachment(payload, trim) {
  if (trim.attachment === "line") payload.line = trim.line;
  else payload.seam = trim.seam;
  return payload;
}
function addTrimAction() {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  const kind = $("trim-kind").value;
  const attach = $("trim-attach").value;
  const payload = {
    op: "add_trim", piece: piece.id, kind, attach,
    material: $("trim-material").value,
    spacingMm: Number($("trim-spacing").value), sizeMm: Number($("trim-size").value),
    offsetMm: Number($("trim-offset").value), startMm: Number($("trim-start").value),
  };
  if (kind === "zipper" && $("trim-open")) payload.openFraction = Number($("trim-open").value);
  if (attach === "line") {
    const line = $("trim-line").value;
    if (!line) { setMessage("Select an internal line first.", true); return; }
    payload.line = line;
  } else {
    const seam = $("trim-seam").value;
    if (!seam) { setMessage("Select a seam line first.", true); return; }
    payload.seam = seam;
  }
  editAction(payload, `Added ${kind} trim on ${piece.id}`);
}
function syncTrimKindFields() {
  const kind = $("trim-kind").value;
  const openField = $("trim-open-field");
  if (openField) openField.hidden = kind !== "zipper";
}
function selectedTrim() {
  if (!state.pattern || !state.pattern.trims || !state.pattern.trims.length) return null;
  const id = pickOption(state.pattern.trims, state.editSel.trim, "id");
  return state.pattern.trims.find((t) => t.id === id) || state.pattern.trims[0];
}
function selectedButtonhole() {
  const list = (state.pattern && state.pattern.buttonholes) || [];
  if (!list.length) return null;
  const id = pickOption(list, state.editSel.buttonhole, "id");
  return list.find((h) => h.id === id) || list[0];
}
function selectedPin() {
  const list = (state.pattern && state.pattern.pins) || [];
  if (!list.length) return null;
  const id = pickOption(list, state.editSel.pin, "id");
  return list.find((p) => p.id === id) || list[0];
}
function selectedTack() {
  const list = (state.pattern && state.pattern.tacks) || [];
  if (!list.length) return null;
  const id = pickOption(list, state.editSel.tack, "id");
  return list.find((t) => t.id === id) || list[0];
}
function updateSelectedTrim() {
  const trim = selectedTrim();
  if (!trim) { setMessage("This pattern has no trim to edit.", true); return; }
  const attach = $("trim-edit-attach").value;
  const kind = $("trim-edit-kind").value;
  const payload = {
    op: "set_trim", trim: trim.id,
    name: $("trim-edit-name").value,
    kind,
    attach,
    material: $("trim-edit-material").value,
    spacingMm: Number($("trim-edit-spacing").value),
    sizeMm: Number($("trim-edit-size").value),
    offsetMm: Number($("trim-edit-offset").value),
    startMm: Number($("trim-edit-start").value),
  };
  if (kind === "zipper" && $("trim-edit-open")) payload.openFraction = Number($("trim-edit-open").value);
  if (attach === "line") payload.line = $("trim-edit-line").value;
  else payload.seam = $("trim-edit-seam").value;
  editAction(payload, `Updated trim ${trim.id}`);
}
function updateSelectedButtonhole() {
  const hole = selectedButtonhole();
  if (!hole) { setMessage("This pattern has no buttonhole to edit.", true); return; }
  editAction({
    op: "set_buttonhole", buttonhole: hole.id,
    piece: $("hole-edit-piece").value,
    at: [Number($("hole-edit-x").value), Number($("hole-edit-y").value)],
    angleDeg: Number($("hole-edit-angle").value),
    lengthMm: Number($("hole-edit-length").value),
    name: $("hole-edit-name").value,
  }, `Updated buttonhole ${hole.id}`);
}
function updateSelectedPin() {
  const pin = selectedPin();
  if (!pin) { setMessage("This pattern has no pin group to edit.", true); return; }
  const mode = $("pin-edit-target").value;
  const payload = { op: "set_pin", pin: pin.id, piece: pin.piece };
  if (mode === "seam") {
    const parts = ($("pin-edit-seam").value || "").split("|");
    if (parts.length !== 2 || !parts[1]) { setMessage("Select a seam line first.", true); return; }
    payload.piece = parts[0];
    payload.seam = parts[1];
  } else {
    payload.point = [Number($("pin-edit-x").value), Number($("pin-edit-y").value)];
  }
  const rel = ($("pin-edit-release").value || "").trim();
  payload.releaseStep = rel === "" ? null : Number(rel);
  editAction(payload, `Updated pin group ${pin.id}`);
}
function tackEdgeChoices(pieces, excludePiece) {
  const out = [];
  for (const pc of pieces || []) {
    if (excludePiece && pc.id === excludePiece) continue;
    for (const sg of pieceSegments(pc)) out.push([`segment|${pc.id}|${sg.id}`, `${pc.name} (${pc.id}) / edge ${sg.id}`]);
    for (const sm of pc.seam_lines || []) out.push([`seam|${pc.id}|${sm.id}`, `${pc.name} (${pc.id}) / seam ${sm.name} (${sm.id})`]);
  }
  return out;
}
function syncTackKindFields() {
  const kindEl = document.getElementById("tack-target-kind");
  if (!kindEl) return;
  const kind = kindEl.value;
  const point = document.getElementById("tack-point-fields");
  const line = document.getElementById("tack-line-fields");
  const edge = document.getElementById("tack-edge-fields");
  if (point) point.hidden = kind !== "point";
  if (line) line.hidden = kind !== "line";
  if (edge) edge.hidden = !(kind === "edge_segment" || kind === "edge_seam");
}
function syncTackEditKindFields() {
  const kindEl = document.getElementById("tack-edit-target-kind");
  if (!kindEl) return;
  const kind = kindEl.value;
  const point = document.getElementById("tack-edit-point-fields");
  const line = document.getElementById("tack-edit-line-fields");
  const edge = document.getElementById("tack-edit-edge-fields");
  if (point) point.hidden = kind !== "point";
  if (line) line.hidden = kind !== "line";
  if (edge) edge.hidden = !(kind === "edge_segment" || kind === "edge_seam");
}
function updateSelectedTack() {
  const tack = selectedTack();
  if (!tack) { setMessage("This pattern has no tack to edit.", true); return; }
  const kindEl = $("tack-edit-target-kind");
  const kind = kindEl ? kindEl.value : (tack.target.kind === "edge" ? (tack.target.seam ? "edge_seam" : "edge_segment") : tack.target.kind);
  const payload = {
    op: "set_tack", tack: tack.id,
    pieceA: $("tack-edit-piece-a").value,
    atA: [Number($("tack-edit-ax").value), Number($("tack-edit-ay").value)],
    targetPiece: $("tack-edit-piece-b").value,
  };
  let label = "point target";
  if (kind === "line") {
    payload.lineStart = [Number($("tack-edit-lx1").value), Number($("tack-edit-ly1").value)];
    payload.lineEnd = [Number($("tack-edit-lx2").value), Number($("tack-edit-ly2").value)];
    label = "line target";
  } else if (kind === "edge_segment" || kind === "edge_seam") {
    const parts = ($("tack-edit-edge-id").value || "").split("|");
    if (parts.length === 3) {
      payload.targetPiece = parts[1];
      if (parts[0] === "seam") { payload.targetSeam = parts[2]; payload.targetSegment = ""; label = `edge target on seam ${parts[2]} of ${parts[1]}`; }
      else { payload.targetSegment = parts[2]; payload.targetSeam = ""; label = `edge target on edge ${parts[2]} of ${parts[1]}`; }
    }
  } else {
    payload.targetAt = [Number($("tack-edit-x").value), Number($("tack-edit-y").value)];
  }
  const rel = ($("tack-edit-release").value || "").trim();
  payload.releaseStep = rel === "" ? null : Number(rel);
  editAction(payload, `Updated tack ${tack.id} as a ${label}`);
}
function removeSelectedTrim() {
  const trim = selectedTrim();
  if (!trim) { setMessage("This pattern has no trim to remove.", true); return; }
  editAction({ op: "remove_trim", trim: trim.id }, `Removed trim ${trim.id}`);
}
function fastenSelectedButton(fastened) {
  const trim = selectedTrim();
  if (!trim) { setMessage("Select a button trim first.", true); return; }
  const hole = $("trim-buttonhole") ? $("trim-buttonhole").value : "";
  const payload = { op: "fasten_button", trim: trim.id, fastened };
  if (hole) payload.buttonhole = hole;
  editAction(payload, `${fastened ? "Fastened" : "Unfastened"} button ${trim.id}${hole ? " through " + hole : ""}`);
}
function setSelectedZipper() {
  const trim = selectedTrim();
  if (!trim) { setMessage("Select a zipper trim first.", true); return; }
  const openField = $("trim-edit-open") || $("trim-open");
  const open = Number(openField.value);
  editAction({ op: "set_zipper_open", trim: trim.id, openFraction: open }, `Set zipper ${trim.id} open to ${open}`);
}
function addButtonholeAction() {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  editAction({
    op: "add_buttonhole", piece: piece.id, at: [Number($("btn-hole-x").value), Number($("btn-hole-y").value)],
    angleDeg: Number($("btn-hole-angle").value), lengthMm: Number($("btn-hole-length").value),
  }, `Added buttonhole on ${piece.id}`);
}
function removeSelectedButtonhole() {
  const id = $("edit-buttonhole").value;
  if (!id) { setMessage("This pattern has no buttonhole to remove.", true); return; }
  editAction({ op: "remove_buttonhole", buttonhole: id }, `Removed buttonhole ${id}`);
}
function addPinAction() {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  const mode = $("pin-target").value;
  const payload = { op: "add_pin", piece: piece.id };
  if (mode === "seam") {
    const seam = $("pin-seam").value;
    if (!seam) { setMessage("Select a seam line first.", true); return; }
    payload.seam = seam;
  } else {
    payload.point = [Number($("pin-x").value), Number($("pin-y").value)];
  }
  const rel = ($("pin-release").value || "").trim();
  if (rel !== "") payload.releaseStep = Number(rel);
  editAction(payload, `Added pin group on ${piece.id}`);
}
function removeSelectedPin() {
  const id = $("edit-pin").value;
  if (!id) { setMessage("This pattern has no pin group to remove.", true); return; }
  editAction({ op: "remove_pin", pin: id }, `Removed pin group ${id}`);
}
function addTackAction() {
  const piece = currentPiece();
  if (!piece) { setMessage("Select a piece first.", true); return; }
  const other = $("tack-piece").value;
  if (!other) { setMessage("Select a target piece first.", true); return; }
  const b = pieceBounds(piece);
  const kind = ($("tack-target-kind") && $("tack-target-kind").value) || "point";
  const payload = {
    op: "add_tack", pieceA: piece.id, atA: [(b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2],
    targetPiece: other,
  };
  let label = `point target on ${other}`;
  if (kind === "line") {
    payload.lineStart = [Number($("tack-line-x1").value), Number($("tack-line-y1").value)];
    payload.lineEnd = [Number($("tack-line-x2").value), Number($("tack-line-y2").value)];
    label = `line target on ${other}`;
  } else if (kind === "edge_segment" || kind === "edge_seam") {
    const parts = ($("tack-edge-id").value || "").split("|");
    if (parts.length === 3) {
      payload.targetPiece = parts[1];
      if (parts[0] === "seam") { payload.targetSeam = parts[2]; label = `seam ${parts[2]} on ${parts[1]}`; }
      else { payload.targetSegment = parts[2]; label = `edge ${parts[2]} on ${parts[1]}`; }
    }
  } else {
    payload.targetAt = [Number($("tack-x").value), Number($("tack-y").value)];
  }
  const rel = ($("tack-release").value || "").trim();
  if (rel !== "") payload.releaseStep = Number(rel);
  editAction(payload, `Added tack from ${piece.id} to ${label}`);
}
function removeSelectedTack() {
  const id = $("edit-tack").value;
  if (!id) { setMessage("This pattern has no tack to remove.", true); return; }
  editAction({ op: "remove_tack", tack: id }, `Removed tack ${id}`);
}

// ---------------------------------------------------------------------------
// UV seam and packing editor (muslin_core::uv_edit on the simulated mesh).
// ---------------------------------------------------------------------------
function uvAction(payload, label) {
  try {
    const res = state.engine.uv(payload);
    if (res.edge !== undefined && res.ok && res.uvs === undefined) return res;
    state.uv = res;
    if (res.pattern) state.pattern = res.pattern;
    if (state.uv) {
      const n = res.islands ? res.islands.length : 0;
      state.uvIsland = Math.min(Math.max(0, state.uvIsland), Math.max(0, n - 1));
    }
    updateStatus();
    if (state.panel === "pattern") { renderPanel(); drawUvCanvas(); }
    setMessage(`${label || "UV edit"}: ${res.message || "done"}`);
    return res;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return null;
  }
}
function uvNew() {
  return uvAction({ op: "new" }, "UV layout");
}
function uvRestore() {
  return uvAction({ op: "restore" }, "UV restore");
}
function uvIslandOp(op, extra, label) {
  if (!state.uv) { setMessage("Open the UV editor first (run a simulation and build the UV layout).", true); return null; }
  const island = Number($("uv-island").value);
  state.uvIsland = Number.isFinite(island) ? island : 0;
  return uvAction({ op, island: state.uvIsland, ...extra }, label);
}
function drawUvCanvas() {
  const cv = $("uv-canvas");
  if (!cv) return;
  const ctx = cv.getContext("2d");
  if (!ctx) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const cssW = cv.clientWidth || 320;
  const size = Math.max(120, Math.round(cssW * dpr));
  if (cv.width !== size || cv.height !== size) { cv.width = size; cv.height = size; }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, size, size);
  const fg = tok("--spectrum-neutral-content-color-default");
  ctx.fillStyle = tok("--spectrum-background-layer-1-color");
  ctx.fillRect(0, 0, size, size);
  ctx.strokeStyle = tokAlpha("--spectrum-gray-500", 0.18);
  ctx.lineWidth = 1;
  for (let i = 1; i < 4; i++) {
    ctx.beginPath(); ctx.moveTo((size * i) / 4, 0); ctx.lineTo((size * i) / 4, size); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(0, (size * i) / 4); ctx.lineTo(size, (size * i) / 4); ctx.stroke();
  }
  const uv = state.uv;
  if (!uv) {
    ctx.fillStyle = fg;
    ctx.font = `${Math.max(11, 12 * dpr)}px "Source Sans 3", "Inter", sans-serif`;
    ctx.textAlign = "center"; ctx.textBaseline = "middle";
    ctx.fillText("Run a simulation, then press Build UV layout", size / 2, size / 2);
    return;
  }
  const P = (u, v) => [u * size, (1 - v) * size];
  const uvs = uv.uvs || [];
  const corner = uv.cornerUvs || null;
  const tris = uv.triangles || [];
  ctx.strokeStyle = tokAlpha("--spectrum-gray-500", 0.42);
  ctx.lineWidth = Math.max(1, 0.7 * dpr);
  tris.forEach((tri, ti) => {
    const c = corner && corner[ti] ? corner[ti] : tri;
    ctx.beginPath();
    for (let k = 0; k < 3; k++) {
      const p = uvs[c[k]];
      if (!p) return;
      const [x, y] = P(p[0], p[1]);
      if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.stroke();
  });
  (uv.islandBoxes || []).forEach((box, idx) => {
    const col = PIECE_COLORS[idx % PIECE_COLORS.length];
    const [x0, y0] = P(box.minU, box.maxV);
    const [x1, y1] = P(box.maxU, box.minV);
    ctx.strokeStyle = pieceAlpha(idx, 0.95);
    ctx.lineWidth = Math.max(1.4, 1.4 * dpr);
    ctx.strokeRect(x0, y0, Math.max(1, x1 - x0), Math.max(1, y1 - y0));
    ctx.fillStyle = fg;
    ctx.font = `${Math.max(10, 11 * dpr)}px "Source Sans 3", "Inter", sans-serif`;
    ctx.textAlign = "left"; ctx.textBaseline = "top";
    ctx.fillText(`island ${idx}`, Math.min(size - 60 * dpr, x0 + 3 * dpr), Math.min(size - 14 * dpr, y0 + 3 * dpr));
  });
  ctx.strokeStyle = tok("--spectrum-notice-visual-color");
  ctx.lineWidth = Math.max(2, 2 * dpr);
  for (const e of uv.seamUvEdges || []) {
    const [x0, y0] = P(e[0], e[1]);
    const [x1, y1] = P(e[2], e[3]);
    ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke();
  }
}
document.addEventListener("pointerdown", (ev) => {
  const cv = $("uv-canvas");
  if (!cv || ev.target !== cv || !state.uv) return;
  const rect = cv.getBoundingClientRect();
  if (!rect.width || !rect.height) return;
  const u = (ev.clientX - rect.left) / rect.width;
  const v = 1 - (ev.clientY - rect.top) / rect.height;
  try {
    const picked = state.engine.uv({ op: "pick", u, v, maxDistance: 0.04 });
    if (picked && picked.edge) {
      uvAction({ op: "toggle_edge", a: picked.edge[0], b: picked.edge[1] }, "UV seam");
    } else {
      setMessage("No mesh edge near that UV point; click closer to a triangle edge.", true);
    }
  } catch (err) {
    setMessage(String(err.message || err), true);
  }
});

let simWorker = null;
let simWorkerId = 1;
const simPending = new Map();
function startSimWorker() {
  if (typeof Worker === "undefined") return false;
  if (simWorker) return true;
  try {
    simWorker = new Worker(new URL("./sim-worker.js", import.meta.url), { type: "module" });
    simWorker.onmessage = (ev) => {
      const msg = ev.data || {};
      if (msg.id === 0) return;
      const entry = simPending.get(msg.id);
      if (!entry) return;
      simPending.delete(msg.id);
      if (msg.ok) entry.resolve(msg);
      else entry.reject(new Error(msg.error || "simulation worker failed"));
    };
    simWorker.onerror = (ev) => {
      const err = new Error(ev.message || "simulation worker failed to start");
      for (const [, entry] of simPending) entry.reject(err);
      simPending.clear();
    };
    simWorker.postMessage({ id: 0, method: "init" });
    return true;
  } catch (err) {
    simWorker = null;
    return false;
  }
}
function simulateInWorker(params, patternText) {
  return new Promise((resolve, reject) => {
    const id = simWorkerId++;
    simPending.set(id, { resolve, reject });
    simWorker.postMessage({ id, params, patternText });
  });
}

function doUndoRedo(dir) {
  try {
    const pattern = dir === "undo" ? state.engine.undo() : state.engine.redo();
    if (dir === "undo") {
      const op = state.editLog.pop();
      if (op) state.redoLog.push(op);
    } else {
      const op = state.redoLog.pop();
      if (op) state.editLog.push(op);
    }
    applyPattern(pattern, dir === "undo" ? "Undid the last pattern edit (muslin-core). Press Run simulation to drape the restored pattern." : "Redid the pattern edit (muslin-core). Press Run simulation to drape the edited pattern.");
  } catch (err) {
    setMessage(String(err.message || err), true);
  }
}

async function loadPattern() {
  setBusy("Building pattern…");
  await new Promise((r) => setTimeout(r, 20));
  try {
    const t0 = performance.now();
    const pattern = state.engine.newPattern({ template: state.template });
    const ms = performance.now() - t0;
    state.patternOrigin = "template";
    state.editLog = [];
    state.redoLog = [];
    state.edit = { piece: null, point: "start" };
    state.undoDepth = 0;
    state.redoDepth = 0;
    applyPattern(pattern);
    if (state.view === "3d" && !state.view3d) {
      $("canvas-msg").textContent = `Pattern "${pattern.name}" built from the ${state.template} template in ${ms.toFixed(1)} ms. Press Run simulation to drape it.`;
      $("canvas-msg").hidden = false;
    }
    setMessage(`Pattern "${pattern.name}": ${pattern.pieces.length} pieces, ${pattern.sewing ? pattern.sewing.length : 0} sewing relations (built by muslin-core in ${ms.toFixed(1)} ms)`);
  } catch (err) {
    setMessage(String(err.message || err), true);
  } finally {
    setBusy(null);
  }
}

// Map the 2D pattern onto the avatar body through the core's avatar wrap placement
// (`muslin_core::avatar_wrap_map`, wasm `tm_avatar_wrap`), the same numbers and error
// wording as the desktop drape. Draws the wrapped pattern on the body in the 3D view.
function setAvatarMeshData(data) {
  state.avatarMesh = data ? {
    source: data.source,
    bodySize: data.bodySize,
    bodyPose: data.bodyPose,
    vertices: data.vertices,
    triangles: data.triangles,
    positions: new Float32Array(data.positions),
    normals: new Float32Array(data.normals),
    indices: new Uint32Array(data.indices),
  } : null;
}
async function mapPatternOnAvatar() {
  setBusy("Mapping the pattern onto the avatar…");
  await new Promise((r) => setTimeout(r, 20));
  try {
    const data = state.engine.avatarWrap({ bodySize: state.bodySize, bodyPose: state.bodyPose, avatarMeasurements: state.avatarMeasurements || undefined, poseBlend: state.poseBlend || undefined, importedAvatar: state.importedAvatar || undefined });
    if (data.avatarMesh) setAvatarMeshData(data.avatarMesh);
    state.mapping = {
      positions: new Float32Array(data.positions),
      triangles: new Uint32Array(data.triangleIndices),
      particles: data.particles,
      triangleCount: data.triangles,
      pieces: data.pieces || [],
      layerSpacingM: data.layerSpacingM,
      bodySize: data.bodySize,
      bodyPose: data.bodyPose,
      firstPosition: [data.positions[0], data.positions[1], data.positions[2]],
    };
    state.mappingError = null;
    state.viewMapping = true;
    buildClothView();
    draw();
    updateStatus();
    updateReadout();
    updateMappingStatus();
    setMessage(`Mapped the pattern onto the ${data.bodySize} ${data.bodyPose} avatar: ${data.particles} particles, ${data.triangles} triangles, layer spacing ${(data.layerSpacingM * 1000).toFixed(1)} mm (muslin-core avatar_wrap_map, same as desktop initial drape placement)`);
    return data;
  } catch (err) {
    state.mappingError = String(err.message || err);
    state.viewMapping = false;
    buildClothView();
    draw();
    updateStatus();
    updateMappingStatus();
    setMessage(`Avatar mapping refused: ${state.mappingError}`, true);
    return null;
  } finally {
    setBusy(null);
  }
}
function updateMappingStatus() {
  const el = $("map-status");
  if (!el) return;
  if (state.mappingError) {
    el.textContent = `Mapping refused: ${state.mappingError}`;
    el.className = "tm-section-note tm-share-warning";
  } else if (state.mapping) {
    const m = state.mapping;
    el.textContent = `${state.viewMapping ? "Showing mapped preview" : "Last mapping"}: ${m.particles} particles, ${m.triangleCount} triangles on the ${m.bodySize} ${m.bodyPose} avatar, layer spacing ${(m.layerSpacingM * 1000).toFixed(1)} mm.`;
    el.className = "tm-section-note";
  } else {
    el.textContent = "Map the current 2D pattern onto the avatar with the desktop wrap placement (no solver run).";
    el.className = "tm-section-note";
  }
}

async function runSimulation(overrides) {
  if (overrides) Object.assign(state, overrides);
  if (!state.pattern) {
    // make sure there is a pattern to drape
    try { state.pattern = state.engine.newPattern({ template: state.template }); } catch (e) {}
  }
  setBusy(`Running the muslin-core cloth solver: ${state.steps} steps…`);
  await new Promise((r) => setTimeout(r, 20));
  try {
    const params = {
      template: state.template || "drape",
      fabric: state.fabric,
      steps: state.steps,
      spacingMm: state.spacingMm,
      substeps: state.substeps,
      iterations: state.iterations,
      avatar: state.avatar || Boolean(state.importedAvatar),
      bodySize: state.bodySize,
      bodyPose: state.bodyPose,
      avatarMeasurements: state.avatarMeasurements || undefined,
      poseBlend: state.poseBlend || undefined,
      importedAvatar: state.importedAvatar || undefined,
      windSpeedMS: state.windSpeedMS,
      selfCollision: state.selfCollision,
      bodyMotion: state.bodyMotion,
      bodyMotionCycles: state.bodyMotionCycles,
      rigAnimation: state.rigAnimation,
      frames: true,
      frameStride: 10,
    };
    const t0 = performance.now();
    let data;
    let wall;
    if (simWorker) {
      const patternText = new TextDecoder().decode(state.engine.patternJson());
      const msg = await simulateInWorker(params, patternText);
      data = msg.data;
      state.engine.loadResult(msg.resultText);
      wall = performance.now() - t0;
      state.simPath = "worker";
      state.solverMode = msg.solverMode || "single-thread";
    } else {
      data = state.engine.simulate(params);
      wall = performance.now() - t0;
      state.simPath = "main";
    }
    state.wallMs = wall;
    stopPlayback();
    state.result = data;
    state.frames = (data.frames || []).map((frame) => ({
      step: frame.step,
      simulatedTimeS: frame.simulatedTimeS,
      positions: new Float32Array(frame.positions),
      bodyPositions: frame.bodyPositions ? new Float32Array(frame.bodyPositions) : null,
    }));
    state.current_frame = Math.max(0, state.frames.length - 1);
    if (state.rigPreviewRaf) cancelAnimationFrame(state.rigPreviewRaf);
    state.rigPreviewRaf = null;
    state.rigPreviewPlaying = false;
    state.rigPreview = null;
    state.rigPreviewClip = "";
    state.rigPreviewTime = 0;
    state.rigPreviewLast = null;
    state.rigPreviewClock = 0;
    state.rig = data.rig || null;
    state.rigPose = null;
    state.rigPaintReport = null;
    state.rigPaintMode = false;
    state.rigPaintStroke = null;
    state.rigAnimation = Boolean(data.rigAnimation);
    state.bodyMotion = data.bodyMotion || state.bodyMotion;
    state.bodyMotionCycles = data.bodyMotionCycles || state.bodyMotionCycles;
    state.bodyMotionPeakDisplacementM = Number(data.bodyMotionPeakDisplacementM || 0);
    state.frameIntervalS = frameIntervalSeconds();
    state.viewMapping = false;
    state.collision = null;
    if (state.showCollision) refreshCollisionOverlay();
    state.positions = new Float32Array(data.positions);
    setAvatarMeshData(data.avatarMesh);
    updateBodyForFrame(state.current_frame);
    state.patternPositions = data.patternPositions ? new Float32Array(data.patternPositions) : null;
    state.triangles = new Uint32Array(data.triangleIndices);
    state.trims = data.trims || [];
    state.buttonholes = data.buttonholes || [];
    state.pieceRegions = data.pieceRegions || [];
    state.drag3d = null;
    buildClothView();
    $("canvas-msg").hidden = true;
    draw();
    updateStatus();
    updateReadout();
    updateTimeline();
    if (state.panel === "results" || state.panel === "export" || state.panel === "views") renderPanel();
    if (state.panel === "pattern") { renderPanel(); drawUvCanvas(); }
    setMessage(`Simulation finished: ${data.steps} steps, ${data.particles.toLocaleString("en-US")} particles, ${data.triangles.toLocaleString("en-US")} triangles in ${wall.toFixed(0)} ms (${(wall / Math.max(1, data.steps)).toFixed(1)} ms per step, muslin-core ${data.coreVersion}, ${state.simPath === "worker" ? "Web Worker" : "main thread"})`);
    return data;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return null;
  } finally {
    setBusy(null);
  }
}

function updateReadout() {
  const s = state.summary;
  $("stat-steps").textContent = state.result ? state.steps : "–";
  $("stat-simtime").textContent = state.result ? Number(state.result.simulatedTimeS).toFixed(2) : "–";
  $("stat-wall").textContent = state.result ? state.wallMs.toFixed(0) : "–";
  $("stat-particles").textContent = state.result ? Number(state.result.particles).toLocaleString("en-US") : "–";
  $("stat-triangles").textContent = state.result ? Number(state.result.triangles).toLocaleString("en-US") : "–";
  $("stat-mesh").textContent = state.result
    ? `${state.result.particles} v · ${state.result.triangles} tri`
    : state.pattern ? `${state.pattern.pieces.length} pieces` : "—";
  updateChrome();
}

// Timeline playback: same state names and controls as the desktop timeline
// (frames, current_frame, playing, loop_playback, playback_speed; Play/Pause
// timeline, Previous frame, Next frame, Loop playback, speed 0.5x/1x/2x).
function stopPlayback() {
  state.playing = false;
  if (state.playRaf) {
    cancelAnimationFrame(state.playRaf);
    state.playRaf = null;
  }
}
function frameIntervalSeconds() {
  const n = state.frames.length;
  if (n > 1) {
    const span = state.frames[n - 1].simulatedTimeS - state.frames[0].simulatedTimeS;
    if (span > 0) return span / (n - 1);
  }
  return 1 / 12;
}
function updateBodyForFrame(index) {
  const frame = state.frames[index];
  if (!frame || !state.result) return;
  const animatedClip = state.importedAvatarSummary && state.importedAvatarSummary.animated;
  const moving = (state.bodyMotion && state.bodyMotion !== "none") || animatedClip;
  if (!moving) {
    state.bodyFrameInfo = null;
    return;
  }
  try {
    const m = state.engine.bodyFrame(index);
    if (!state.avatarMesh) {
      setAvatarMeshData(m);
    } else {
      state.avatarMesh.vertices = m.vertices;
      state.avatarMesh.triangles = m.triangles;
      state.avatarMesh.positions = new Float32Array(m.positions);
      state.avatarMesh.normals = new Float32Array(m.normals);
      state.avatarMesh.indices = new Uint32Array(m.indices);
    }
    state.bodyFrameInfo = {
      frame: index,
      step: m.step,
      simulatedTimeS: m.simulatedTimeS,
      bodyMotion: m.bodyMotion,
      phase: m.phase,
      vertices: m.vertices,
      triangles: m.triangles,
    };
  } catch (err) {
    state.bodyFrameInfo = { frame: index, error: String(err.message || err) };
  }
}
function applyFrame(index, keepPlaying = false) {
  if (!state.frames.length) return;
  if (state.rigPreview || state.rigPreviewPlaying || state.rigPreviewRaf) {
    state.rigPreview = null;
    state.rigPreviewPlaying = false;
    if (state.rigPreviewRaf) cancelAnimationFrame(state.rigPreviewRaf);
    state.rigPreviewRaf = null;
    state.rigPreviewLast = null;
  }
  const i = Math.max(0, Math.min(state.frames.length - 1, index));
  state.current_frame = i;
  state.positions = state.frames[i].positions;
  updateBodyForFrame(i);
  state.drag3d = null;
  buildClothView();
  draw();
  updateReadout();
  updateTimeline();
  if (!keepPlaying) stopPlayback();
}
function tickPlayback(ts) {
  if (!state.playing || !state.frames.length) { state.playRaf = null; return; }
  if (!state.playLast) state.playLast = ts;
  const dt = Math.min(0.25, Math.max(0, (ts - state.playLast) / 1000));
  state.playLast = ts;
  state.playAccum += dt;
  const interval = frameIntervalSeconds() / Math.max(0.25, state.playback_speed);
  const advance = Math.floor(state.playAccum / interval);
  if (advance > 0) {
    state.playAccum -= advance * interval;
    let next = state.current_frame + advance;
    if (next >= state.frames.length) {
      if (state.loop_playback) next %= state.frames.length;
      else {
        next = state.frames.length - 1;
        state.playing = false;
      }
    }
    applyFrame(next, state.playing);
  }
  if (state.playing) state.playRaf = requestAnimationFrame(tickPlayback);
  else state.playRaf = null;
}
function togglePlayback() {
  if (state.frames.length < 2) return;
  if (state.playing) {
    stopPlayback();
    updateTimeline();
    return;
  }
  if (!state.loop_playback && state.current_frame >= state.frames.length - 1) applyFrame(0, true);
  state.playing = true;
  state.playAccum = 0;
  state.playLast = 0;
  state.playRaf = requestAnimationFrame(tickPlayback);
  updateTimeline();
}
function stepFrame(delta) {
  if (!state.frames.length) return;
  stopPlayback();
  applyFrame(state.current_frame + delta);
}
function updateTimeline() {
  const play = $("tl-play"), prev = $("tl-prev"), next = $("tl-next"), loop = $("tl-loop");
  const speed = $("tl-speed"), track = $("tl-track"), label = $("tl-label");
  if (!play || !prev || !next || !loop || !speed || !track || !label) return;
  const count = state.frames.length;
  const hasFrames = count > 0;
  play.disabled = count < 2;
  prev.disabled = count < 2 || state.current_frame <= 0;
  next.disabled = count < 2 || state.current_frame >= count - 1;
  play.innerHTML = icon(state.playing ? "pause" : "play", 16);
  play.setAttribute("aria-label", state.playing ? "Pause timeline" : "Play timeline");
  play.title = state.playing ? "Pause timeline" : "Play timeline";
  loop.setAttribute("aria-pressed", state.loop_playback ? "true" : "false");
  loop.classList.toggle("is-selected", state.loop_playback);
  speed.textContent = `${state.playback_speed.toFixed(1)}x`;
  track.disabled = count < 2;
  track.max = String(Math.max(0, count - 1));
  track.value = String(state.current_frame);
  track.style.setProperty("--tm-fill", count > 1 ? `${(state.current_frame / (count - 1)) * 100}%` : "0%");
  if (hasFrames) {
    const frame = state.frames[Math.min(state.current_frame, count - 1)];
    label.textContent = `Frame ${state.current_frame + 1} / ${count} | ${frame.simulatedTimeS.toFixed(2)} s`;
  } else if (state.result) {
    label.textContent = "No simulation frames";
  } else {
    label.textContent = "No simulation";
  }
}

// Top toolbar title, pattern chips, inspector header and the three preview
// cards (Pattern, UV atlas, Texture) stay in step with the document state.
function updateChrome() {
  updateDrag3dHandle();
  updateDrag3dItemHandles();
  const info = currentTemplateInfo();
  const fabric = fabricLabel(state.fabric);
  const setText = (id, text) => { const el = $(id); if (el) el.textContent = text; };
  setText("chip-template", `template ${state.template}`);
  setText("chip-fabric", `fabric ${fabric}`);
  setText("chip-pieces", `pieces ${state.pattern ? state.pattern.pieces.length : "—"}`);
  setText("chip-state", state.result ? "simulated" : "not simulated");
  setText("chip-steps", `steps ${state.result ? state.result.steps : "—"}`);
  setText("chip-particles", `particles ${state.result ? Number(state.result.particles).toLocaleString("en-US") : "—"}`);
  setText("chip-triangles", `triangles ${state.result ? Number(state.result.triangles).toLocaleString("en-US") : "—"}`);
  setText("doc-title", info.name || state.template);
  setText("doc-sub", `${info.name || state.template} · ${fabric}`);
  setText("card-title", `${state.pattern ? state.pattern.name : state.template} · ${state.view === "2d" ? "2D Pattern" : "3D Drape"}`);
  setText("panel-sub", `${info.name || state.template} · ${fabric}`);
  const undo = $("insp-undo"), redo = $("insp-redo");
  if (undo) undo.disabled = !(state.undoDepth > 0);
  if (redo) redo.disabled = !(state.redoDepth > 0);
  drawPreviews();
}

function prepPreview(id) {
  const cv = $(id);
  if (!cv) return null;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(40, cv.clientWidth || 120);
  const h = Math.max(30, cv.clientHeight || 56);
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
  }
  const ctx = cv.getContext("2d");
  if (!ctx) return null;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return { ctx, w, h };
}

function drawPreviews() {
  if (!state.pattern) return;
  // Pattern card: the piece outlines and fills, fitted to the thumbnail.
  let p = prepPreview("preview-pattern");
  if (p) {
    const { ctx, w, h } = p;
    ctx.fillStyle = tok("--spectrum-background-layer-2-color");
    ctx.fillRect(0, 0, w, h);
    const polys = state.pattern.pieces.map((pc) => flattenOutline(pc));
    let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (const pts of polys) for (const [x, y] of pts) {
      if (x < minX) minX = x; if (x > maxX) maxX = x;
      if (y < minY) minY = y; if (y > maxY) maxY = y;
    }
    const spanX = Math.max(maxX - minX, 1), spanY = Math.max(maxY - minY, 1);
    const pad = Math.min(w, h) * 0.1;
    const scale = Math.min((w - pad * 2) / spanX, (h - pad * 2) / spanY);
    const ox = (w - spanX * scale) / 2 - minX * scale;
    const oy = (h - spanY * scale) / 2 + maxY * scale;
    ctx.lineWidth = 1;
    ctx.strokeStyle = tok("--spectrum-neutral-content-color-default");
    polys.forEach((pts, idx) => {
      if (pts.length < 3) return;
      ctx.beginPath();
      ctx.moveTo(ox + pts[0][0] * scale, oy - pts[0][1] * scale);
      for (let i = 1; i < pts.length; i++) ctx.lineTo(ox + pts[i][0] * scale, oy - pts[i][1] * scale);
      ctx.closePath();
      ctx.fillStyle = pieceAlpha(idx, 0.42);
      ctx.fill();
      ctx.stroke();
    });
  }
  // UV atlas card: the packed islands, or a quiet grid before a simulation.
  p = prepPreview("preview-uv");
  if (p) {
    const { ctx, w, h } = p;
    ctx.fillStyle = tok("--spectrum-background-layer-2-color");
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = tokAlpha("--spectrum-gray-500", 0.3);
    ctx.lineWidth = 1;
    ctx.strokeRect(0.5, 0.5, w - 1, h - 1);
    const uv = state.uv;
    if (uv && uv.uvs && uv.triangles && uv.uvs.length) {
      const uvs = uv.uvs;
      const corner = uv.cornerUvs || null;
      ctx.strokeStyle = tokAlpha("--spectrum-gray-500", 0.55);
      ctx.beginPath();
      uv.triangles.forEach((tri, ti) => {
        const c = corner && corner[ti] ? corner[ti] : tri;
        for (let k = 0; k < 3; k++) {
          const q = uvs[c[k]];
          if (!q) return;
          const x = q[0] * w, y = (1 - q[1]) * h;
          if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
        }
        ctx.closePath();
      });
      ctx.stroke();
    } else {
      for (let i = 1; i < 4; i++) {
        ctx.beginPath(); ctx.moveTo((w * i) / 4, 0); ctx.lineTo((w * i) / 4, h); ctx.stroke();
        ctx.beginPath(); ctx.moveTo(0, (h * i) / 4); ctx.lineTo(w, (h * i) / 4); ctx.stroke();
      }
    }
  }
  // Texture card: the current fabric pattern baked by muslin_core::solid_fabric_texture.
  p = prepPreview("preview-texture");
  if (p) {
    const { ctx, w, h } = p;
    ctx.fillStyle = tok("--spectrum-gray-200");
    ctx.fillRect(0, 0, w, h);
    if (state.fabricPreviewImg && state.fabricPreviewImg.complete && state.fabricPreviewImg.naturalWidth > 0) {
      ctx.drawImage(state.fabricPreviewImg, 0, 0, w, h);
    } else {
      ctx.strokeStyle = tokAlpha("--spectrum-gray-500", 0.45);
      ctx.lineWidth = 1;
      for (let x = 3; x < w; x += 6) { ctx.beginPath(); ctx.moveTo(x + 0.5, 0); ctx.lineTo(x + 0.5, h); ctx.stroke(); }
      for (let y = 3; y < h; y += 6) { ctx.beginPath(); ctx.moveTo(0, y + 0.5); ctx.lineTo(w, y + 0.5); ctx.stroke(); }
    }
    const info = fabricInfo(state.fabric);
    const material = info ? linearBaseToSrgb(info) : [0.87, 0.82, 0.74];
    ctx.fillStyle = tokAlpha("--spectrum-background-layer-1-color", 0.82);
    ctx.fillRect(0, h - 16, w, 16);
    ctx.fillStyle = tok("--spectrum-neutral-content-color-default");
    ctx.font = `600 ${tok("--spectrum-font-size-50")} "Source Sans 3", "Inter", sans-serif`;
    ctx.textAlign = "right"; ctx.textBaseline = "bottom";
    ctx.fillText(`${fabricLabel(state.fabric)} · ${state.fabricPattern}`, w - 6, h - 5);
    void material;
  }
}

// Bakes the selected fabric's preview texture through the core and redraws the thumbnails.
function refreshFabricPreview() {
  if (!state.engine) return;
  try {
    const png = state.engine.fabricPreviewPng({ fabric: state.fabric, pattern: state.fabricPattern, size: 256 });
    if (!png || !png.length) return;
    if (state.fabricPreviewUrl) URL.revokeObjectURL(state.fabricPreviewUrl);
    state.fabricPreviewUrl = URL.createObjectURL(new Blob([png], { type: "image/png" }));
    const token = ++state.fabricPreviewToken;
    const img = new Image();
    img.onload = () => {
      // Drop a load that finished after a newer fabric or pattern was chosen.
      if (token !== state.fabricPreviewToken) return;
      state.fabricPreviewImg = img;
      state.fabricPreviewImgToken = token;
      drawPreviews();
      if (state.gl && state.view3d) draw3d();
    };
    img.src = state.fabricPreviewUrl;
  } catch (err) {
    state.fabricPreviewToken++;
    state.fabricPreviewImg = null;
    drawPreviews();
  }
}

function updateStatus() {
  const ver = state.engine ? state.engine.version : "?";
  $("status-solver").innerHTML = `Muslin core <b>${esc(ver)}</b> (wasm32)`;
  $("status-backend").innerHTML = `renderer <b>${esc(state.backend)}</b>`;
  const info = currentTemplateInfo();
  if (state.result) {
    $("status-pattern").innerHTML = `pattern <b>${esc(state.template)}</b> (${state.pattern ? state.pattern.pieces.length : 0} pieces)`;
    $("status-sim").innerHTML = `simulation <b>${state.result.steps}</b> steps in <b>${state.wallMs.toFixed(0)}</b> ms · <b>${Number(state.result.particles).toLocaleString("en-US")}</b> particles / <b>${Number(state.result.triangles).toLocaleString("en-US")}</b> triangles`;
  } else {
    $("status-pattern").innerHTML = `pattern <b>${esc(state.template)}</b> (${state.pattern ? state.pattern.pieces.length : 0} pieces)`;
    $("status-sim").textContent = "simulation not run yet";
  }
  const validation = state.validation || [];
  const valEl = $("status-validation");
  if (valEl) {
    valEl.textContent = `${validation.length} validation error(s)`;
    valEl.classList.toggle("is-error", validation.length > 0);
    valEl.title = validation.length
      ? validation.map((issue) => validationIssueText(issue)).join("\n")
      : "muslin-core validator: no pattern issues";
  }
  updateChrome();
  const fullLimits = `limits: 6 built-in templates · pattern editor (points, grading, pieces incl. blank pieces, darts, pleats, notches, seam lines, seam allowance, sewing, trims with a material from 20 presets and kind-specific controls, buttonholes, pins, tacks; edit and remove existing ones; drag trim/buttonhole handles in the 2D view — trim: start along its edge + offset; buttonhole: centre; shift+click and rubber-band multi-select of points, pieces, darts, trims, buttonholes, pins, tacks, pleats and seam allowances with a centre handle (move), a rotation handle 44 px above it and Delete/Backspace, one core edit and one undo step per action; spacing/size/angle/length stay numeric; 3D handles: a drag ring and rotation knob on the selected piece and one handle per selected point/trim/buttonhole (all move in the pattern X/Y plane only); 2D/3D trim and buttonhole geometry; trims painted in the base colour of their 20 fabric presets — 2D sRGB, 3D linear RGB lit with the cloth shader; no texture, sheen or roughness; very light presets (chiffon, organza, tulle, linen, canvas, fleece, cotton poplin) can look near-white, and organza and tulle are close) · UV seam/packing editor on the simulated mesh · manual UV edit used by OBJ (incl. animation frames)/glTF/GLB/FBX/textured exports; manual UV is kept through decimation and remesh; FBX, textured OBJ/MTL/PNG, textured glTF/GLB exports; QEM decimation + uniform remesh with a UV distortion report · .muslin open/save · share links (URL fragment: pattern, or pattern + run settings — steps, fabric, spacing, substeps, iterations, wind, avatar, self-collision; max 8,000 characters; mesh computed, not carried; not manual UV) · simulation in a Web Worker · steps 10–300 in the UI (core allows 1,000) · avatar import (OBJ/glTF/GLB) for body collision, avatar S/M/L sizes and 4 poses, 20 core fabric swatches and core-baked 2D texture preview, validation list with 2D highlight, seam length preview with ease/gathering choice, collision overlay (final frame) · 3D avatar mesh drawing from the core mannequin or imported avatar (same vertices, normals, triangles and centre/scale as the cloth view) · timeline playback from core frames (play/pause, previous/next frame, loop, 0.5x/1x/2x speed, scrub; desktop state names frames, current_frame, playing, loop_playback, playback_speed) · 3D avatar mapping preview from core avatar_wrap_map with the same numbers and error wording as the desktop initial drape placement · animation clips (glTF/GLB import, clip picker, playback posed by the core at the simulated frame times), built-in Walk/Turn body motion that moves the jointed mannequin collision body and the cloth, rig animation (13 joints, walk/turn clips on the frame times), browser rig editor (joints, bind pose, clips, IK handles, skin weight painting with a smooth/linear/constant falloff brush on the 3D cloth and deformed pose preview, Undo stroke and Reset weights; weights kept in rig JSON and glTF/GLB skin JOINTS_0/WEIGHTS_0), 3D cloth texture mapping · renderer ${esc(state.backend)}`;
  $("status-limits").textContent = "limits: full list in Status (hover)";
  $("status-limits").title = fullLimits;
}

// ---------------------------------------------------------------------------
// Share link (URL fragment, no backend): template id + edit ops only.
// ---------------------------------------------------------------------------
function restoreEngineFromJson(json) {
  try { state.engine.loadPattern(json); } catch (e) {}
  try {
    const st = state.engine.stats();
    state.undoDepth = st.undoDepth || 0;
    state.redoDepth = st.redoDepth || 0;
  } catch (e) {}
}

/** Every page setting passed to the solver for a run (kept in run links). */
function currentRunSettings() {
  return {
    steps: state.steps,
    fabric: state.fabric,
    spacingMm: state.spacingMm,
    substeps: state.substeps,
    iterations: state.iterations,
    windSpeedMS: state.windSpeedMS,
    avatar: state.avatar,
    selfCollision: state.selfCollision,
    bodySize: state.bodySize,
    bodyPose: state.bodyPose,
    avatarMeasurements: state.avatarMeasurements || null,
    poseBlend: state.poseBlend || null,
    importedAvatar: state.importedAvatar || null,
  };
}
function importedAvatarSummaryFrom(av) {
  if (!av || typeof av !== "object") return null;
  const vertices = Array.isArray(av.vertices_m) ? av.vertices_m.length : 0;
  const triangles = Array.isArray(av.triangles) ? av.triangles.length : 0;
  return {
    name: String(av.name || "imported avatar"),
    sourceFormat: String(av.source_format || "obj"),
    vertices,
    triangles,
    animated: Boolean(av.animation),
    clip: av.animation && av.animation.name ? String(av.animation.name) : null,
    durationS: av.animation && Number.isFinite(Number(av.animation.duration_s)) ? Number(av.animation.duration_s) : 0,
    clips: av.animation && av.animation.name ? [String(av.animation.name)] : [],
  };
}
function bodyFrameStatus() {
  const m = state.avatarMesh;
  const p = m && m.positions;
  const mid = p ? Math.floor(p.length / 6) * 3 : 0;
  let checksum = 0;
  if (p) {
    for (let i = 0; i < p.length; i++) checksum += (i + 1) * p[i];
  }
  return {
    ...(state.bodyFrameInfo || {}),
    checksum,
    sample: p && p.length >= 3 ? [p[0], p[1], p[2], p[mid], p[mid + 1], p[mid + 2], p[p.length - 3], p[p.length - 2], p[p.length - 1]] : null,
  };
}

function describeRunSettings(run) {
  const size = run.bodySize || "m";
  const pose = run.bodyPose || "a_pose";
  const extras = [];
  if (run.avatarMeasurements) extras.push("custom measurements");
  if (run.poseBlend) extras.push("pose blend");
  if (run.importedAvatar) extras.push(`imported avatar ${run.importedAvatar.name || "avatar"}`);
  const body = `body ${size} ${pose}${extras.length ? ` (${extras.join(", ")})` : ""}`;
  return `${run.steps} steps, ${run.fabric} fabric, ${run.spacingMm} mm spacing, ${run.substeps} substep${run.substeps === 1 ? "" : "s"}, ${run.iterations} iteration${run.iterations === 1 ? "" : "s"}, ${run.windSpeedMS} m/s wind, avatar ${run.avatar ? "on" : "off"}, self-collision ${run.selfCollision ? "on" : "off"}, ${body}`;
}

const FABRIC_IDS = FABRICS.map(([id]) => id);
const DEFAULT_CAMERA = { yaw: 0.72, pitch: 0.34, dist: 2.35 };

function cameraChanged() {
  const c = state.camera;
  return Math.abs(c.yaw - DEFAULT_CAMERA.yaw) > 1e-6 || Math.abs(c.pitch - DEFAULT_CAMERA.pitch) > 1e-6 || Math.abs(c.dist - DEFAULT_CAMERA.dist) > 1e-6;
}

function uvEditSummary() {
  const uv = state.uv || {};
  const pe = (state.pattern && state.pattern.uv_edit) || null;
  const seams = Math.max(
    Array.isArray(uv.manualSeams) ? uv.manualSeams.length : 0,
    pe && Array.isArray(pe.manual_seams) ? pe.manual_seams.length : 0,
  );
  const transforms = Math.max(
    Array.isArray(uv.transforms) ? uv.transforms.length : 0,
    pe && Array.isArray(pe.transforms) ? pe.transforms.length : 0,
  );
  return {
    present: seams > 0 || transforms > 0,
    seams,
    transforms,
    saved: Boolean(pe),
    detail: `${seams} manual seam${seams === 1 ? "" : "s"}, ${transforms} island transform${transforms === 1 ? "" : "s"}`,
  };
}

/** Parts of the current document/UI state that a link cannot carry, by name. */
function shareNotCarriedItems() {
  const items = [];
  const uv = uvEditSummary();
  if (state.result) {
    items.push({
      name: "simulated mesh/drape",
      detail: `${state.result.steps} steps, ${Number(state.result.particles).toLocaleString("en-US")} particles, ${Number(state.result.triangles).toLocaleString("en-US")} triangles`,
    });
  }
  if (uv.present) items.push({ name: "manual UV edits", detail: uv.detail });
  if (state.redoLog.length) items.push({ name: "redo history", detail: `${state.redoLog.length} undone edit${state.redoLog.length === 1 ? "" : "s"}` });
  if (state.patternOrigin === "file") items.push({ name: "opened .muslin file pattern", detail: "a link rebuilds from a template and edits only" });
  if (state.view !== "3d" || state.wireframe) items.push({ name: "view state", detail: `${state.view === "2d" ? "2D Pattern" : "3D Drape"} view${state.wireframe ? ", wireframe on" : ""}` });
  if (cameraChanged()) items.push({ name: "camera state", detail: `yaw ${state.camera.yaw.toFixed(2)}, pitch ${state.camera.pitch.toFixed(2)}, distance ${state.camera.dist.toFixed(2)}` });
  const theme = currentTheme();
  if (theme !== "dark") items.push({ name: "theme state", detail: `colour mode ${theme}` });
  if (state.panel !== "pattern") items.push({ name: "panel state", detail: `current panel: ${state.panel}` });
  return items;
}

function shareNotCarriedText(items) {
  if (!items.length) return "Not carried from the current document: nothing else (no simulated mesh/drape, manual UV edits, redo history, view, camera, theme or panel state to leave out).";
  return `Not carried from the current document: ${items.map((i) => `${i.name} (${i.detail})`).join("; ")}.`;
}

function overCapText(a, label) {
  const contributors = (a && a.contributors) || [];
  let contrib;
  if (contributors.length) {
    contrib = ` Contributors: ${contributors.map((c) => `${c.name} adds ${c.chars.toLocaleString("en-US")} char${c.chars === 1 ? "" : "s"}`).join("; ")}.`;
    const bits = [];
    if (a && a.kind === "run" && a.settings) {
      const total = RUN_SETTING_ORDER.length;
      const nonzero = RUN_SETTING_ORDER.filter((k) => a.settings[k] && a.settings[k].contribution > 0).length;
      const zero = total - nonzero;
      if (zero > 0) bits.push(`${zero} setting${zero === 1 ? "" : "s"} add${zero === 1 ? "s" : ""} 0 chars`);
    }
    if (bits.length) contrib += ` ${bits.join(", ")}.`;
    contrib += " Setting costs are measured against that setting's cheapest tested value with the other settings as they are; the edit cost is measured against no edits.";
  } else {
    contrib = " No single contributor adds measured length.";
  }
  return `${label} is ${a.length.toLocaleString("en-US")} characters, ${a.overBy.toLocaleString("en-US")} over the ${a.cap.toLocaleString("en-US")}-character cap.${contrib} Copy is blocked; shorten the top contributor or save a .muslin file instead.`;
}

/** Panel warning before a setting is changed, or the measured no-risk statement. */
function singleSettingAdvice(a) {
  if (!a) return "";
  if (a.overCap) return overCapText(a, "Run link");
  if (a.singleSetting) {
    return `Warning: with the current pattern edits and the other settings as they are, ${a.singleSetting.label} = ${describeRunSettingValue(a.singleSetting.key, a.singleSetting.value)} alone pushes the run link to ${a.singleSetting.length.toLocaleString("en-US")} characters, ${a.singleSetting.overBy.toLocaleString("en-US")} over the ${a.cap.toLocaleString("en-US")}-character cap. The link fits now at ${a.length.toLocaleString("en-US")} / ${a.cap.toLocaleString("en-US")} characters; shorten the pattern edits before raising that setting.`;
  }
  return `Cap check: run link is ${a.length.toLocaleString("en-US")} / ${a.cap.toLocaleString("en-US")} characters (headroom ${a.headroom.toLocaleString("en-US")}). No single setting alone can break the cap: the most any one setting adds is ${a.maxSingleSettingAdd.toLocaleString("en-US")} character${a.maxSingleSettingAdd === 1 ? "" : "s"} (measured over the page's allowed values); the pattern edits decide the length.`;
}

function summarizeAnalysis(a) {
  if (!a) return null;
  const out = {
    kind: a.kind, length: a.length, cap: a.cap, overCap: a.overCap, overBy: a.overBy, headroom: a.headroom,
    payloadBytes: a.payloadBytes, encodedBytes: a.encodedBytes, mode: a.mode, edits: a.edits,
    editsContribution: a.editsContribution,
    largestEdit: a.largestEdit ? { ...a.largestEdit } : null,
    contributors: (a.contributors || []).map((c) => ({ ...c })),
    singleSetting: a.singleSetting ? { ...a.singleSetting } : null,
    maxSingleSettingAdd: a.maxSingleSettingAdd ?? null,
  };
  if (a.settings) {
    out.settings = Object.fromEntries(Object.entries(a.settings).map(([k, v]) => [k, {
      value: v.value, contribution: v.contribution, cheapestValue: v.cheapestValue,
      currentLength: v.currentLength, maxValue: v.maxValue, maxLength: v.maxLength, maxAdd: v.maxAdd,
    }]));
  }
  return out;
}

/** Recomputes the cap warning shown in the Solver settings panel and the Share panel. */
let capWarningTimer = 0;
function scheduleCapWarning() {
  clearTimeout(capWarningTimer);
  capWarningTimer = setTimeout(async () => {
    const el = $("sim-cap-warning");
    if (!el) return;
    if (state.patternOrigin !== "template" || !state.pattern) {
      el.hidden = true;
      el.textContent = "";
      state.simCapWarning = "";
      return;
    }
    const a = await analyzeRunLink(location.href.split("#")[0], state.template, state.editLog, currentRunSettings(), { fabrics: FABRIC_IDS });
    state.shareAnalysis = a;
    const text = singleSettingAdvice(a);
    state.simCapWarning = text;
    el.hidden = !text;
    el.textContent = text;
    el.classList.toggle("tm-share-warning", Boolean(a.overCap || a.singleSetting));
    const shareEl = $("share-run-single-warning");
    if (shareEl) {
      shareEl.hidden = !text;
      shareEl.textContent = text;
      shareEl.classList.toggle("tm-share-warning", Boolean(a.overCap || a.singleSetting));
    }
  }, 100);
}

/** Restores the run-settings controls in the panel from state. */
function syncRunInputs() {
  const fab = $("sim-fabric");
  if (fab && Array.from(fab.options).some((o) => o.value === state.fabric)) fab.value = state.fabric;
  const numbers = [
    ["sim-steps", "steps"],
    ["sim-spacing", "spacingMm"],
    ["sim-substeps", "substeps"],
    ["sim-iterations", "iterations"],
    ["sim-wind", "windSpeedMS"],
  ];
  for (const [id, key] of numbers) {
    for (const elId of [id, id + "-n"]) {
      const el = $(elId);
      if (el) el.value = String(state[key]);
    }
  }
  const self = $("sim-self");
  if (self) self.checked = Boolean(state.selfCollision);
  const av = $("sim-avatar");
  if (av) av.checked = Boolean(state.avatar);
  const size = $("sim-body-size");
  if (size && Array.from(size.options).some((o) => o.value === state.bodySize)) size.value = state.bodySize;
  const pose = $("sim-body-pose");
  if (pose && Array.from(pose.options).some((o) => o.value === state.bodyPose)) pose.value = state.bodyPose;
}

/**
 * Rebuilds the pattern from a shared link (template + replayed edits). A run
 * link also restores its run settings (steps, fabric preset) and, unless
 * `options.autoRun` is false (the opening drape runs on boot), starts the
 * drape. Keeps the page state on error.
 */
/** Installs data returned by the core (simulate or shared drape) into the page. */
function applyLoadedDrape(data, wall, note) {
  state.wallMs = wall;
  stopPlayback();
  state.result = data;
  state.frames = (data.frames || []).map((frame) => ({
    step: frame.step,
    simulatedTimeS: frame.simulatedTimeS,
    positions: new Float32Array(frame.positions),
    bodyPositions: frame.bodyPositions ? new Float32Array(frame.bodyPositions) : null,
  }));
  state.current_frame = Math.max(0, state.frames.length - 1);
  state.rig = data.rig || null;
  state.rigPose = null;
  state.rigPaintReport = null;
  state.rigPaintMode = false;
  state.rigPaintStroke = null;
  state.rigAnimation = Boolean(data.rigAnimation);
  state.bodyMotion = data.bodyMotion || "none";
  state.bodyMotionCycles = data.bodyMotionCycles || 1;
  state.bodyMotionPeakDisplacementM = Number(data.bodyMotionPeakDisplacementM || 0);
  state.frameIntervalS = frameIntervalSeconds();
  state.viewMapping = false;
  state.collision = null;
  if (state.showCollision) refreshCollisionOverlay();
  state.positions = new Float32Array(data.positions);
  setAvatarMeshData(data.avatarMesh);
  state.bodyFrameInfo = null;
  state.patternPositions = data.patternPositions ? new Float32Array(data.patternPositions) : null;
  state.triangles = new Uint32Array(data.triangleIndices);
  state.trims = data.trims || [];
  state.buttonholes = data.buttonholes || [];
  state.pieceRegions = data.pieceRegions || [];
  state.drag3d = null;
  buildClothView();
  $("canvas-msg").hidden = true;
  draw();
  updateStatus();
  updateReadout();
  updateTimeline();
  if (state.panel === "results" || state.panel === "export" || state.panel === "views") renderPanel();
  if (state.panel === "pattern") { renderPanel(); drawUvCanvas(); }
  setMessage(note);
  return data;
}

/** Full pattern object (with uv_edit) for v4 links, read from the wasm core. */
function fullSharePattern() {
  return JSON.parse(new TextDecoder().decode(state.engine.patternJson()));
}

/** Carried final drape for v4 links: quantized positions and the core summary. */
function fullShareDrape() {
  if (!state.result || !state.positions || !state.result.summary) return null;
  return { positions: Array.from(state.positions), summary: state.result.summary };
}

/** Full core RigData (joints + clips with rotations/translations) for v5 links. */
function fullShareRig() {
  if (!state.engine || !state.result) return null;
  try {
    const rig = state.engine.rigJson();
    return rig && Array.isArray(rig.joints) && Array.isArray(rig.clips) ? rig : null;
  } catch (e) { return null; }
}

/** All timeline frames for v5 links, quantized to 0.1 mm by share.js. */
function fullShareTimeline() {
  if (!Array.isArray(state.frames) || !state.frames.length) return null;
  return state.frames.map((f) => ({ step: f.step, simulatedTimeS: f.simulatedTimeS, positions: Array.from(f.positions) }));
}

/** View, camera, theme, panel and playback state for v5 links. */
function fullShareViewState() {
  return {
    view: state.view,
    camera: { yaw: Number(state.camera.yaw), pitch: Number(state.camera.pitch), dist: Number(state.camera.dist) },
    theme: typeof currentTheme === "function" ? currentTheme() : "dark",
    panel: state.panel,
    currentFrame: Number(state.current_frame) || 0,
    loopPlayback: Boolean(state.loop_playback),
    playbackSpeed: Number(state.playback_speed) || 1,
    wireframe: Boolean(state.wireframe),
  };
}

const V5_NOT_CARRIED = "v5 link carries the full pattern (including manual UV edits), run settings, final drape, animation timeline frames (0.1 mm quantized, up to 120 frames), rig joints and clips (names, key times, rotations, translations) and view, camera, theme and panel state. Still cannot travel: resolved trim/buttonhole/tack overlays, undo/redo history, library items and a hosted short link (the optional short-link server stores a payload behind a short id; with no server configured the long link is used). Links over the 64,000-character cap are refused with the named contributors, not cut down.";

function rigSummaryFromFull(rig) {
  if (!rig || !Array.isArray(rig.joints) || !Array.isArray(rig.clips)) return null;
  return {
    jointCount: rig.joints.length,
    joints: rig.joints.map((j) => ({
      name: j.name,
      parent: j.parent === undefined ? null : j.parent,
      restPositionM: j.rest_position_m || j.restPositionM || [0, 0, 0],
      localTranslationM: j.local_translation_m || j.localTranslationM || [0, 0, 0],
    })),
    clips: rig.clips.map((c) => ({
      name: c.name,
      timesS: c.times_s || c.timesS || [],
      trackCount: Array.isArray(c.tracks) ? c.tracks.length : 0,
      tracks: Array.isArray(c.tracks) ? c.tracks.map((t) => ({ joint: t.joint, keys: (t.rotations || []).length })) : [],
    })),
  };
}

const FULL_NOT_CARRIED = "Full link carries the full pattern (including manual UV edits), run settings and the last final drape (positions quantized to 0.1 mm and checked against the rebuilt core mesh). Still cannot travel: animation timeline frames, rig clips, resolved trim/buttonhole/tack overlays, undo/redo history, view, camera, theme and panel state. Patterns or drapes that do not fit under the 8,000-character cap are refused, not cut down.";

async function analyzeFullLinks(base, run) {
  const { fullPattern, drape } = fullSharePartsSafe();
  const build = (withRun, withDrape) => buildShareLink(base, "", [], { run: withRun ? run : undefined, fullPattern, drape: withDrape ? drape : undefined });
  let res, runRes, patNoDrape, runNoDrape;
  try {
    [res, runRes, patNoDrape, runNoDrape] = await Promise.all([build(false, true), build(true, true), build(false, false), build(true, false)]);
  } catch (e) {
    return { error: String((e && e.message) || e) };
  }
  const mk = (r, noDrape, kind) => ({
    kind, length: r.length, cap: r.cap, overCap: r.overCap, overBy: r.overBy, headroom: r.cap - r.length,
    payloadBytes: r.payloadBytes, encodedBytes: r.encodedBytes, mode: r.mode, edits: 0, editsContribution: 0,
    largestEdit: null, contributors: [
      { name: "full pattern + run settings", chars: noDrape.length },
      { name: "final drape mesh", chars: Math.max(0, r.length - noDrape.length) },
    ],
    settings: null, singleSetting: null, maxSingleSettingAdd: 0,
  });
  return { res, runRes, patAnalysis: mk(res, patNoDrape, "pattern"), runAnalysis: mk(runRes, runNoDrape, "run") };
}

async function analyzeV5Links(base, run) {
  const { fullPattern, drape } = fullSharePartsSafe();
  const timeline = fullShareTimeline();
  const rig = fullShareRig();
  const view = fullShareViewState();
  const mk = (withRun) => buildShareLink(base, "", [], { v5: true, run: withRun ? run : undefined, fullPattern, drape, timeline, rig, view });
  let baseRes, baseRun, noDrape, noTimeline, noRig, noView;
  const bare = (extra) => buildShareLink(base, "", [], { v5: true, fullPattern, ...extra });
  try {
    [baseRes, baseRun, noDrape, noTimeline, noRig, noView] = await Promise.all([
      mk(false), mk(true),
      bare({ timeline, rig, view }),
      bare({ drape, rig, view }),
      bare({ drape, timeline, view }),
      bare({ drape, timeline, rig }),
    ]);
  } catch (e) {
    return { error: String((e && e.message) || e) };
  }
  const mkAnalysis = (r, fullRes, kind) => ({
    kind, length: r.length, cap: r.cap, overCap: r.overCap, overBy: r.overBy, headroom: r.cap - r.length,
    payloadBytes: r.payloadBytes, encodedBytes: r.encodedBytes, mode: r.mode, edits: 0, editsContribution: 0,
    largestEdit: null,
    contributors: [
      { name: "full pattern + run settings", chars: fullRes.length, kind: "pattern" },
      { name: `final drape mesh (${Number(r.drape ? 1 : 0)} drape)`, chars: Math.max(0, r.length - (kind === "pattern" ? noDrape.length : noDrape.length)), kind: "drape" },
      { name: `timeline frames (${timeline ? timeline.length : 0} frames, 0.1 mm)`, chars: Math.max(0, r.length - noTimeline.length), kind: "timeline" },
      { name: `rig clips (${rig ? rig.clips.length : 0} clips, ${rig ? rig.joints.length : 0} joints)`, chars: Math.max(0, r.length - noRig.length), kind: "rig" },
      { name: "view, camera, theme and panel state", chars: Math.max(0, r.length - noView.length), kind: "view" },
    ].sort((a, b) => b.chars - a.chars),
    settings: null, singleSetting: null, maxSingleSettingAdd: 0,
  });
  return {
    res: baseRes,
    runRes: baseRun,
    patAnalysis: mkAnalysis(baseRes, baseRes, "pattern"),
    runAnalysis: mkAnalysis(baseRun, baseRun, "run"),
    timelineFrames: timeline ? timeline.length : 0,
    rigClips: rig ? rig.clips.length : 0,
    rigJoints: rig ? rig.joints.length : 0,
    viewState: view,
  };
}

function fullSharePartsSafe() {
  let fullPattern = null;
  try { fullPattern = fullSharePattern(); } catch (e) { fullPattern = null; }
  let drape = null;
  try { drape = fullShareDrape(); } catch (e) { drape = null; }
  return { fullPattern, drape };
}

/** Restores the v5 extras (timeline frames, rig clips, view/camera/theme/panel) after a link opens. */
function restoreSharedV5(parsed) {
  if (!parsed || parsed.version !== 5) return;
  const c = parsed.viewState || {};
  if (Array.isArray(parsed.timeline) && parsed.timeline.length) {
    state.frames = parsed.timeline.map((f) => ({
      step: f.step,
      simulatedTimeS: f.simulatedTimeS,
      positions: new Float32Array(f.positions),
      bodyPositions: null,
    }));
    state.frameIntervalS = frameIntervalSeconds();
    const cur = Number.isInteger(c.currentFrame) ? Math.max(0, Math.min(state.frames.length - 1, c.currentFrame)) : state.frames.length - 1;
    state.current_frame = cur;
    state.positions = state.frames[cur].positions;
  }
  if (parsed.rig) {
    state.rigFull = parsed.rig;
    state.rig = rigSummaryFromFull(parsed.rig);
    state.rigAnimation = true;
  }
  if (Number.isFinite(c.playbackSpeed)) state.playback_speed = Math.max(0.25, Math.min(4, c.playbackSpeed));
  if (typeof c.loopPlayback === "boolean") state.loop_playback = c.loopPlayback;
  if (typeof c.wireframe === "boolean") {
    state.wireframe = c.wireframe;
    const w = $("view-wire");
    if (w) w.checked = c.wireframe;
  }
  if (c.camera && Number.isFinite(Number(c.camera.yaw)) && Number.isFinite(Number(c.camera.pitch)) && Number.isFinite(Number(c.camera.dist))) {
    state.camera = { yaw: Number(c.camera.yaw), pitch: Number(c.camera.pitch), dist: Math.max(1, Math.min(7, Number(c.camera.dist))) };
  }
  if (typeof c.theme === "string" && ["auto", "light", "dark"].includes(c.theme)) applyTheme(c.theme);
  if (typeof c.panel === "string" && PANEL_META[c.panel]) selectPanel(c.panel);
  if (typeof c.view === "string" && ["2d", "3d"].includes(c.view)) switchView(c.view);
  state.drag3d = null;
  if (state.result) buildClothView();
  draw();
  updateReadout();
  updateTimeline();
  updateStatus();
}

async function applyShareLink(raw, options = {}) {
  const autoRun = options.autoRun !== false;
  const t0 = performance.now();
  let linkText = String(raw === undefined || raw === null ? "" : raw).trim();
  // A short link (http://host:port/<id>) is fetched from the short-link server first.
  if (linkText && !linkText.includes("#") && parseShortLink(linkText)) {
    const parsedShort = parseShortLink(linkText);
    const got = await fetchShortPayload(parsedShort.base, parsedShort.id);
    if (!got.ok) {
      const record = { ok: false, kind: null, error: `short link not opened: ${got.error}`, ms: performance.now() - t0 };
      state.shareLast = record;
      if (state.panel === "share" && $("share-open-msg")) $("share-open-msg").textContent = `Not opened: ${record.error}`;
      setMessage(`Short link not opened: ${got.error}. The long links above still work offline.`, true);
      return record;
    }
    linkText = got.payload;
  }
  try {
    const parsed = await decodeShareLink(linkText);
    const isV3 = parsed.kind === "run" && parsed.version === 3;
    const isFull = parsed.version === 4 || parsed.version === 5;
    const isV5 = parsed.version === 5;
    const fromData = isV3 || isFull;
    if (!fromData && !state.templates.some((t) => t.id === parsed.template)) {
      throw new Error(`unsupported template "${parsed.template}" in share link`);
    }
    if (parsed.kind === "run" && !FABRICS.some(([id]) => id === parsed.run.fabric)) {
      throw new Error(`unsupported fabric "${parsed.run.fabric}" in run link`);
    }
    const oldJson = new TextDecoder().decode(state.engine.patternJson());
    let pattern;
    if (fromData) {
      try {
        pattern = state.engine.loadPattern(JSON.stringify(parsed.pattern));
      } catch (e) {
        restoreEngineFromJson(oldJson);
        throw new Error(`could not load the link's full pattern (${String((e && e.message) || e)}); the current pattern was kept`);
      }
    } else {
      try {
        pattern = state.engine.newPattern({ template: parsed.template });
        for (const op of parsed.ops) pattern = state.engine.edit(op);
      } catch (e) {
        restoreEngineFromJson(oldJson);
        throw new Error(`could not replay the link's edits (${String((e && e.message) || e)}); the current pattern was kept`);
      }
    }
    const ms = performance.now() - t0;
    if (fromData) {
      state.template = "";
      if (parsed.kind === "run") state.avatar = parsed.run.avatar;
      state.patternOrigin = "file";
    } else {
      state.template = parsed.template;
      state.avatar = currentTemplateInfo().avatar;
      state.patternOrigin = "template";
    }
    state.editLog = parsed.ops.slice();
    state.redoLog = [];
    state.edit = { piece: null, point: "start" };
    state.editSel = {};
    state.uv = null;
    state.uvIsland = 0;
    if (parsed.kind === "run") {
      state.steps = parsed.run.steps;
      state.fabric = parsed.run.fabric;
      state.spacingMm = parsed.run.spacingMm;
      state.substeps = parsed.run.substeps;
      state.iterations = parsed.run.iterations;
      state.windSpeedMS = parsed.run.windSpeedMS;
      state.selfCollision = parsed.run.selfCollision;
      if (parsed.run.avatar !== null && parsed.run.avatar !== undefined) state.avatar = parsed.run.avatar;
      state.bodySize = parsed.run.bodySize || "m";
      state.bodyPose = parsed.run.bodyPose || "a_pose";
      state.avatarMeasurements = parsed.run.avatarMeasurements || null;
      state.poseBlend = parsed.run.poseBlend || null;
      state.importedAvatar = parsed.run.importedAvatar || null;
      state.importedAvatarSummary = importedAvatarSummaryFrom(state.importedAvatar);
      syncRunInputs();
    }
    const modeWord = parsed.mode === "z" ? "deflate-raw" : "plain";
    const editsWord = `${parsed.ops.length} edit${parsed.ops.length === 1 ? "" : "s"}`;
    const originWord = isV3 ? "full desktop" : isFull ? "full carried" : `the ${parsed.template}`;
    const dataWord = fromData ? "the link's full pattern data (including manual UV edits)" : editsWord;
    const msg = parsed.kind === "run"
      ? `Opened shared #run link: rebuilt ${originWord} pattern with ${dataWord} in ${ms.toFixed(1)} ms (v${parsed.version}, ${modeWord} payload) and restored the run settings (${describeRunSettings(state)}).${parsed.drape ? " The link also carries the final drape." : isV3 ? " The mesh is computed here, not carried." : " The mesh is computed here, not carried; a link without a drape does not carry the simulated mesh."}`
      : `Opened shared link: rebuilt ${originWord} pattern with ${dataWord} in ${ms.toFixed(1)} ms (v${parsed.version}, ${modeWord} payload).${parsed.drape ? " The link also carries the final drape." : fromData ? " The link carries the full pattern and manual UV edits, but no drape. Press Run simulation to drape it." : " The simulated mesh and manual UV edits are not in a legacy link. Press Run simulation to drape it."}`;
    applyPattern(pattern, msg);
    const record = {
      ok: true, kind: parsed.kind, template: parsed.template, edits: parsed.ops.length, ms,
      version: parsed.version, mode: parsed.mode, payloadBytes: parsed.payloadBytes, linkLength: parsed.linkLength,
      full: isFull, v5: isV5, drapeCarried: Boolean(parsed.drape), drapeLoaded: false,
      timelineFramesCarried: parsed.timeline ? parsed.timeline.length : 0,
      rigClipsCarried: parsed.rig ? parsed.rig.clips.length : 0,
      rigJointsCarried: parsed.rig ? parsed.rig.joints.length : 0,
      viewStateCarried: parsed.viewState ? { ...parsed.viewState } : null,
      run: parsed.run ? { ...parsed.run } : null, ran: false,
    };
    if (isFull && parsed.drape) {
      try {
        const r = parsed.run || {};
        const d0 = performance.now();
        const data = state.engine.loadSharedDrape({
          pattern: parsed.pattern,
          positions: parsed.drape.positions,
          summary: parsed.drape.summary,
          steps: r.steps || parsed.drape.summary.step_count || 80,
          fabric: r.fabric || "cotton_poplin",
          spacingMm: r.spacingMm === undefined ? 45 : r.spacingMm,
          substeps: r.substeps === undefined ? 1 : r.substeps,
          iterations: r.iterations === undefined ? 4 : r.iterations,
          avatar: r.avatar === undefined ? false : r.avatar,
          windSpeedMS: r.windSpeedMS === undefined ? 0 : r.windSpeedMS,
          selfCollision: Boolean(r.selfCollision),
          bodySize: r.bodySize || "m",
          bodyPose: r.bodyPose || "a_pose",
          rig: parsed.rig || null,
        });
        const wall = performance.now() - d0;
        if (state.pattern && state.pattern.uv_edit) {
          try { state.uv = state.engine.uv({ op: "restore" }); state.uvIsland = 0; } catch (e) {}
        }
        const restored = applyLoadedDrape(data, wall, `Opened shared link: restored the carried full pattern (including manual UV edits) and final drape in ${ms.toFixed(1)} ms setup + ${wall.toFixed(1)} ms validation (v${parsed.version}, ${modeWord} payload): ${Number(data.particles).toLocaleString("en-US")} particles, ${Number(data.triangles).toLocaleString("en-US")} triangles, ${data.steps} steps, ${Number(data.simulatedTimeS).toFixed(2)} s. Core quantization: 0.1 mm. ${isV5 ? `Carried timeline frames: ${parsed.timeline ? parsed.timeline.length : 0}; rig clips: ${parsed.rig ? parsed.rig.clips.length : 0}. ${V5_NOT_CARRIED}` : FULL_NOT_CARRIED}`);
        if (isV5) restoreSharedV5(parsed);
        if (isV5) setMessage(`Opened shared v${parsed.version} link: restored the full pattern, final drape, ${parsed.timeline ? parsed.timeline.length : 0} timeline frames, ${parsed.rig ? parsed.rig.clips.length : 0} rig clips and the view/camera/theme/panel state. ${V5_NOT_CARRIED}`);
        record.ran = true;
        record.drapeLoaded = true;
        record.runResult = { steps: data.steps, particles: data.particles, triangles: data.triangles, wallMs: state.wallMs, simulatedTimeS: data.simulatedTimeS };
        record.drape = { particles: data.particles, triangles: data.triangles, quantScale: parsed.drape.scale, maxDeltaM: 0.00005, source: "carried" };
        state.shareLast = record;
        if (state.panel === "share") renderPanel();
        return record;
      } catch (e) {
        setMessage(`Share link not opened: the carried drape could not be restored (${String((e && e.message) || e)}); the current pattern was kept`, true);
        restoreEngineFromJson(oldJson);
        state.shareLast = { ok: false, kind: parsed.kind, error: String((e && e.message) || e), ms: performance.now() - t0 };
        return state.shareLast;
      }
    }
    if (parsed.kind === "run" && autoRun) {
      const data = await runSimulation(currentRunSettings());
      if (data) {
        record.ran = true;
        record.runResult = { steps: data.steps, particles: data.particles, triangles: data.triangles, wallMs: state.wallMs, simulatedTimeS: data.simulatedTimeS };
        setMessage(`Opened shared #run link: rebuilt ${originWord} pattern with ${dataWord} and ran the drape (${describeRunSettings(state)}): ${Number(data.particles).toLocaleString("en-US")} particles, ${Number(data.triangles).toLocaleString("en-US")} triangles in ${state.wallMs.toFixed(0)} ms. The mesh is computed here, not carried.`);
      } else {
        record.ok = false;
        record.error = "the drape run failed";
        setMessage(`Opened shared #run link, but the drape run failed: ${state.lastError || "see the message above"}`, true);
      }
    }
    if (isV5) restoreSharedV5(parsed);
    state.shareLast = record;
    if (state.panel === "share") {
      const m = $("share-open-msg");
      if (m) m.textContent = isFull ? `Opened v${parsed.version} full link: full pattern${parsed.drape ? ", final drape" : ""}${parsed.kind === "run" && !parsed.drape ? ", run settings" : ""} restored. ${FULL_NOT_CARRIED}` : "";
    }
    return record;
  } catch (err) {
    const error = String((err && err.message) || err);
    setMessage(`Share link not opened: ${error}`, true);
    if (state.panel === "share") {
      const m = $("share-open-msg");
      if (m) m.textContent = `Not opened: ${error}`;
      if (/^Opened shared #run link, but the drape run failed/.test(state.message)) {
        if (m) m.textContent = `Opened link, run failed: ${state.lastError || error}`;
      }
    }
    state.shareLast = { ok: false, kind: null, error, ms: performance.now() - t0 };
    return state.shareLast;
  }
}

/** Builds the current pattern and run share links and updates the Share panel if it is open. */
async function refreshShareLink() {
  const ids = {
    link: "share-link", state: "share-state", warning: "share-warning", copy: "btn-share-copy",
    runLink: "share-run-link", runState: "share-run-state", runWarning: "share-run-warning", runCopy: "btn-share-run-copy",
    fullLink: "share-full-link", fullState: "share-full-state", fullWarning: "share-full-warning", fullCopy: "btn-share-full-copy",
    fullRunLink: "share-full-run-link", fullRunState: "share-full-run-state", fullRunWarning: "share-full-run-warning", fullRunCopy: "btn-share-full-run-copy",
    v5Link: "share-v5-link", v5State: "share-v5-state", v5Warning: "share-v5-warning", v5Copy: "btn-share-v5-copy",
    v5RunLink: "share-v5-run-link", v5RunState: "share-v5-run-state", v5RunWarning: "share-v5-run-warning", v5RunCopy: "btn-share-v5-run-copy",
  };
  const el = (k) => $(ids[k]);
  if (!state.pattern) return null;
  const base = location.href.split("#")[0];
  const run = currentRunSettings();
  const isTemplate = state.patternOrigin === "template";
  const showLink = (r, textEl, warnEl, boxEl, btn, label, overText) => {
    if (!boxEl || !r) return;
    boxEl.value = r.link;
    const what = r.full
      ? `full pattern${r.drape ? " + final drape (0.1 mm quantized)" : ""}${r.version === 5 ? ` + ${r.timelineFrames} timeline frames + ${r.rigClips} rig clips${r.viewState ? " + view/camera/theme/panel state" : ""}` : ""}${r.kind === "run" ? `, run ${describeRunSettings(r.run)}` : ""}`
      : `${r.edits} edit${r.edits === 1 ? "" : "s"}${r.kind === "run" ? `, run ${describeRunSettings(r.run)}` : ""}`;
    if (textEl) textEl.textContent = `Format v${r.version} (${r.compressed ? "deflate-raw" : "plain"} + base64url): ${what}, ${r.payloadBytes.toLocaleString("en-US")} payload bytes, link ${r.length.toLocaleString("en-US")} / ${r.cap.toLocaleString("en-US")} characters — ${r.overCap ? "over the cap" : "fits"}.`;
    if (warnEl) {
      if (r.overCap) {
        warnEl.hidden = false;
        warnEl.textContent = overText;
      } else {
        warnEl.hidden = true;
        warnEl.textContent = "";
      }
    }
    if (btn) btn.disabled = r.overCap;
  };
  const clearLink = (textEl, warnEl, boxEl, btn) => {
    if (boxEl) boxEl.value = "";
    if (textEl) textEl.textContent = "";
    if (warnEl) { warnEl.hidden = true; warnEl.textContent = ""; }
    if (btn) btn.disabled = true;
  };
  const renderV5 = (v5) => {
    state.shareV5 = v5 && !v5.error ? v5.res : null;
    state.shareV5Run = v5 && !v5.error ? v5.runRes : null;
    state.shareV5PatAnalysis = v5 && !v5.error ? v5.patAnalysis : null;
    state.shareV5Analysis = v5 && !v5.error ? v5.runAnalysis : null;
    if (state.panel !== "share") return;
    if (v5 && !v5.error) {
      showLink(v5.res, el("v5State"), el("v5Warning"), el("v5Link"), el("v5Copy"), "V5 link", overCapText(v5.patAnalysis, "V5 link"));
      showLink(v5.runRes, el("v5RunState"), el("v5RunWarning"), el("v5RunLink"), el("v5RunCopy"), "V5 run link", overCapText(v5.runAnalysis, "V5 run link"));
      for (const id of ["share-v5-not-carried", "share-v5-run-not-carried"]) if ($(id)) $(id).textContent = V5_NOT_CARRIED;
    } else {
      for (const k of ["v5Link", "v5RunLink"]) clearLink(el(k === "v5Link" ? "v5State" : "v5RunState"), el(k === "v5Link" ? "v5Warning" : "v5RunWarning"), el(k), el(k === "v5Link" ? "v5Copy" : "v5RunCopy"));
      for (const id of ["share-v5-state", "share-v5-run-state"]) if ($(id)) $(id).textContent = `V5 link unavailable: ${v5 && v5.error ? v5.error : "unknown error"}`;
      for (const id of ["share-v5-not-carried", "share-v5-run-not-carried"]) if ($(id)) $(id).textContent = V5_NOT_CARRIED;
    }
  };
  if (!isTemplate) {
    // Pattern opened from a .muslin file (or loaded from a v3/v4 link): the
    // legacy template+edits format cannot rebuild it, so the main boxes hold
    // v4 full links carrying the full pattern, manual UV edits and final drape.
    let full;
    try {
      full = await analyzeFullLinks(base, run);
    } catch (e) {
      full = { error: String((e && e.message) || e) };
    }
    let v5 = null;
    try { v5 = await analyzeV5Links(base, run); } catch (e) { v5 = { error: String((e && e.message) || e) }; }
    if (!full || full.error) {
      state.share = null; state.shareRun = null; state.shareFull = null; state.shareFullRun = null;
      state.sharePatAnalysis = null; state.shareAnalysis = null;
      renderV5(v5);
      const why = `Cannot build a full link: ${full && full.error ? full.error : "unknown error"}`;
      clearLink(el("state"), el("warning"), el("link"), el("copy"));
      clearLink(el("runState"), el("runWarning"), el("runLink"), el("runCopy"));
      clearLink(el("fullState"), el("fullWarning"), el("fullLink"), el("fullCopy"));
      clearLink(el("fullRunState"), el("fullRunWarning"), el("fullRunLink"), el("fullRunCopy"));
      for (const id of ["share-state", "share-run-state", "share-full-state", "share-full-run-state"]) if ($(id)) $(id).textContent = why;
      for (const id of ["share-not-carried", "share-run-not-carried", "share-full-not-carried", "share-full-run-not-carried"]) if ($(id)) $(id).textContent = FULL_NOT_CARRIED;
      return null;
    }
    state.share = full.res;
    state.shareRun = full.runRes;
    state.shareFull = full.res;
    state.shareFullRun = full.runRes;
    state.sharePatAnalysis = full.patAnalysis;
    state.shareAnalysis = full.runAnalysis;
    state.shareNotCarried = [];
    state.simCapWarning = singleSettingAdvice(full.runAnalysis);
    if (state.panel === "share") {
      showLink(full.res, el("state"), el("warning"), el("link"), el("copy"), "Link", overCapText(full.patAnalysis, "Link"));
      showLink(full.runRes, el("runState"), el("runWarning"), el("runLink"), el("runCopy"), "Run link", overCapText(full.runAnalysis, "Run link"));
      showLink(full.res, el("fullState"), el("fullWarning"), el("fullLink"), el("fullCopy"), "Full link", overCapText(full.patAnalysis, "Full link"));
      showLink(full.runRes, el("fullRunState"), el("fullRunWarning"), el("fullRunLink"), el("fullRunCopy"), "Full run link", overCapText(full.runAnalysis, "Full run link"));
      for (const id of ["share-not-carried", "share-run-not-carried", "share-full-not-carried", "share-full-run-not-carried"]) if ($(id)) $(id).textContent = FULL_NOT_CARRIED;
      renderV5(v5);
    }
    return full.res;
  }
  const [res, runRes, patAnalysis, runAnalysis] = await Promise.all([
    buildShareLink(base, state.template, state.editLog),
    buildShareLink(base, state.template, state.editLog, { run }),
    analyzePatternLink(base, state.template, state.editLog),
    analyzeRunLink(base, state.template, state.editLog, run, { fabrics: FABRIC_IDS }),
  ]);
  let full = null;
  try { full = await analyzeFullLinks(base, run); } catch (e) { full = { error: String((e && e.message) || e) }; }
  let v5 = null;
  try { v5 = await analyzeV5Links(base, run); } catch (e) { v5 = { error: String((e && e.message) || e) }; }
  state.share = res;
  state.shareRun = runRes;
  state.sharePatAnalysis = patAnalysis;
  state.shareAnalysis = runAnalysis;
  state.shareFull = full && !full.error ? full.res : null;
  state.shareFullRun = full && !full.error ? full.runRes : null;
  state.shareFullPatAnalysis = full && !full.error ? full.patAnalysis : null;
  state.shareFullAnalysis = full && !full.error ? full.runAnalysis : null;
  state.shareNotCarried = shareNotCarriedItems();
  const ncText = shareNotCarriedText(state.shareNotCarried);
  state.simCapWarning = singleSettingAdvice(runAnalysis);
  if (state.panel === "share") {
    showLink(res, el("state"), el("warning"), el("link"), el("copy"), "Link", overCapText(patAnalysis, "Link"));
    showLink(runRes, el("runState"), el("runWarning"), el("runLink"), el("runCopy"), "Run link", overCapText(runAnalysis, "Run link"));
    for (const id of ["share-not-carried", "share-run-not-carried"]) {
      const n = $(id);
      if (n) n.textContent = ncText;
    }
    if (full && !full.error) {
      showLink(full.res, el("fullState"), el("fullWarning"), el("fullLink"), el("fullCopy"), "Full link", overCapText(full.patAnalysis, "Full link"));
      showLink(full.runRes, el("fullRunState"), el("fullRunWarning"), el("fullRunLink"), el("fullRunCopy"), "Full run link", overCapText(full.runAnalysis, "Full run link"));
      for (const id of ["share-full-not-carried", "share-full-run-not-carried"]) if ($(id)) $(id).textContent = FULL_NOT_CARRIED;
    } else {
      for (const k of ["fullLink", "fullRunLink"]) clearLink(el(k === "fullLink" ? "fullState" : "fullRunState"), el(k === "fullLink" ? "fullWarning" : "fullRunWarning"), el(k), el(k === "fullLink" ? "fullCopy" : "fullRunCopy"));
      for (const id of ["share-full-state", "share-full-run-state"]) if ($(id)) $(id).textContent = `Full link unavailable: ${full && full.error ? full.error : "unknown error"}`;
    }
    renderV5(v5);
    const singleEl = $("share-run-single-warning");
    if (singleEl) {
      const text = singleSettingAdvice(runAnalysis);
      singleEl.hidden = !text;
      singleEl.textContent = text;
      singleEl.classList.toggle("tm-share-warning", Boolean(runAnalysis.overCap || runAnalysis.singleSetting));
    }
  }
  return res;
}

async function copyShareLink(which = "pattern") {
  const map = {
    pattern: { box: "share-link", msg: "share-copy-msg", nc: "share-not-carried", label: "share link", res: () => state.share, analysis: () => state.sharePatAnalysis },
    run: { box: "share-run-link", msg: "share-run-copy-msg", nc: "share-run-not-carried", label: "run link", res: () => state.shareRun, analysis: () => state.shareAnalysis },
    full: { box: "share-full-link", msg: "share-full-copy-msg", nc: "share-full-not-carried", label: "full link", res: () => state.shareFull, analysis: () => state.shareFullPatAnalysis },
    fullRun: { box: "share-full-run-link", msg: "share-full-run-copy-msg", nc: "share-full-run-not-carried", label: "full run link", res: () => state.shareFullRun, analysis: () => state.shareFullAnalysis },
    v5: { box: "share-v5-link", msg: "share-v5-copy-msg", nc: "share-v5-not-carried", label: "v5 link", res: () => state.shareV5, analysis: () => state.shareV5PatAnalysis },
    v5Run: { box: "share-v5-run-link", msg: "share-v5-run-copy-msg", nc: "share-v5-run-not-carried", label: "v5 run link", res: () => state.shareV5Run, analysis: () => state.shareV5Analysis },
  };
  const m = map[which] || map.pattern;
  const isRun = which === "run" || which === "fullRun" || which === "v5Run";
  const msg = $(m.msg);
  const box = $(m.box);
  const label = m.label;
  const res = m.res();
  let items;
  let ncText;
  if (res && res.full) {
    items = [];
    ncText = res.version === 5 ? V5_NOT_CARRIED : FULL_NOT_CARRIED;
    state.notCarriedAtCopy = { which: label, items: [], text: ncText };
  } else {
    items = shareNotCarriedItems();
    ncText = shareNotCarriedText(items);
    state.shareNotCarried = items;
    state.notCarriedAtCopy = { which: label, items: items.map((i) => ({ ...i })), text: ncText };
  }
  const ncEl = $(m.nc);
  if (ncEl) ncEl.textContent = ncText;
  if (!res || res.overCap || (!res.full && state.patternOrigin !== "template")) {
    const why = res && res.overCap ? `link is ${res.length} characters, above the ${res.cap}-character cap` : "no share link for this pattern";
    let detail = "";
    if (res && res.overCap) {
      const a = m.analysis();
      detail = a ? ` ${overCapText(a, label[0].toUpperCase() + label.slice(1))}` : "";
    }
    if (msg) msg.textContent = `Copy blocked: ${why}.${detail}`;
    setMessage(`${label[0].toUpperCase() + label.slice(1)} copy blocked: ${why}.${detail}`, true);
    return false;
  }
  const copyCap = res.cap || SHARE_LINK_MAX;
  if (res.link.length > copyCap) {
    if (msg) msg.textContent = `Copy blocked: link is ${res.link.length} characters, above the ${copyCap}-character cap.`;
    return false;
  }
  let copied = false;
  try {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(res.link);
      copied = true;
    }
  } catch (e) {}
  if (!copied) {
    try {
      if (box) {
        box.focus();
        box.select();
      }
      copied = document.execCommand("copy");
    } catch (e) {}
  }
  if (msg) msg.textContent = copied ? `Copied ${res.length.toLocaleString("en-US")} characters. ${ncText}` : `Clipboard is not available; the link is selected in the box above. ${ncText}`;
  const what = res.full ? `${res.drape ? "full pattern and final drape" : "full pattern"}${isRun ? `, ${describeRunSettings(res.run)}` : ""}` : `${res.edits} edits${isRun ? `, ${describeRunSettings(res.run)}` : ""}`;
  {
    // The link was made whether or not the clipboard call succeeded.
    try {
      addShareHistoryEntry({ kind: res.kind === "run" ? "run" : "pattern", url: res.link, short: false, id: "", base: "", template: res.template || state.template || "", chars: res.link.length, payloadChars: res.payloadBytes || res.link.length, label: what.slice(0, 90) }, state.engine);
      renderShareHistory();
    } catch (e) {}
  }
  setMessage(copied ? `Copied the ${label} (${what}, ${res.length} characters) to the clipboard.` : "Clipboard is not available; select the link box and copy it.", !copied);
  showToast(copied ? `Copied the ${label} (${res.length} characters).` : "Clipboard is not available; select the link and copy it.", copied ? "positive" : "negative");
  return copied;
}


/** Rebuilds the link history list in the Share panel from localStorage. */
function renderShareHistory() {
  const list = $("share-history-list");
  if (!list) return;
  const history = readShareHistory();
  state.shareHistory = history;
  list.textContent = "";
  if (!history.length) {
    const empty = document.createElement("p");
    empty.className = "tm-section-note";
    empty.textContent = "No links in history yet. Copy a long link or create a short link and it appears here.";
    list.appendChild(empty);
    return;
  }
  history.forEach((entry, index) => {
    const row = document.createElement("div");
    row.className = "tm-history-row";
    const text = document.createElement("span");
    text.className = "tm-history-text";
    const when = new Date(Number(entry.created_at_ms) || 0).toISOString().replace("T", " ").slice(0, 19);
    const shown = entry.url.length > 100 ? `${entry.url.slice(0, 97)}...` : entry.url;
    text.textContent = `${entry.short ? "short" : "long"} ${entry.kind || "link"} · ${entry.chars} chars · ${when} UTC · ${shown}`;
    const reopen = document.createElement("button");
    reopen.type = "button";
    reopen.className = "spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS tm-history-reopen";
    reopen.dataset.index = String(index);
    reopen.textContent = "Reopen";
    row.appendChild(text);
    row.appendChild(reopen);
    list.appendChild(row);
  });
}

function updateShareBaseState() {
  const el = $("share-base-state");
  if (!el) return;
  const base = readShareBase();
  el.textContent = base
    ? `Short-link server base: ${base}. Create short link stores the current v5 run link (or the run link when v5 is unavailable) with POST ${base}/api/share and shows ${base}/<id>.`
    : "No short-link server base URL configured: links stay long URL fragments in the address bar and nothing is sent to a server.";
}

function saveShareBaseFromPanel() {
  const input = $("share-base-input");
  const trimmed = String((input && input.value) || "").trim();
  if (trimmed && !normalizeShareBase(trimmed)) {
    if ($("share-base-state")) $("share-base-state").textContent = `Not saved: '${trimmed}' is not http://host[:port] (or https://host[:port]) with no query or fragment. The long link is still used.`;
    return "";
  }
  const saved = writeShareBase(trimmed);
  if (input) input.value = saved;
  updateShareBaseState();
  setMessage(saved ? `Short-link server base URL saved: ${saved}` : "Short-link server base URL cleared: links stay long URL fragments.", false);
  return saved;
}

async function createShortLinkFromPanel() {
  const stateEl = $("share-short-state");
  const box = $("share-short-box");
  const copyBtn = $("btn-share-short-copy");
  if ($("share-base-input")) {
    const typed = normalizeShareBase($("share-base-input").value || "");
    const stored = readShareBase();
    if (typed && typed !== stored) writeShareBase(typed);
    else if (!String($("share-base-input").value || "").trim() && stored) writeShareBase("");
  }
  const configured = readShareBase();
  if (!configured) {
    state.shareShort = null;
    if (box) box.value = "";
    if (copyBtn) copyBtn.disabled = true;
    if (stateEl) stateEl.textContent = "No short-link server base URL configured: the long link is used (offline fallback). Nothing was sent.";
    setMessage("No short-link server base URL configured: the long link is used.", false);
    return { ok: false, skipped: true, error: "no short-link server base URL configured" };
  }
  const source = state.shareV5Run && !state.shareV5Run.overCap ? state.shareV5Run : state.shareRun && !state.shareRun.overCap ? state.shareRun : state.share && !state.share.overCap ? state.share : null;
  if (!source) {
    if (stateEl) stateEl.textContent = "No share link to store: build a link first or run a simulation.";
    return { ok: false, error: "no share link to store" };
  }
  if (source.overCap) {
    const why = `share payload is ${source.length} characters, above the ${source.cap}-character cap`;
    if (stateEl) stateEl.textContent = `Refused: ${why}. Nothing was stored.`;
    return { ok: false, error: why };
  }
  if (stateEl) stateEl.textContent = `Storing the ${source.length}-character ${source.kind || "pattern"} link on ${configured}…`;
  const res = await createShortShare(configured, source.link);
  if (!res.ok) {
    state.shareShort = null;
    if (box) box.value = "";
    if (copyBtn) copyBtn.disabled = true;
    const why = res.skipped ? res.error : `server unavailable (${res.error}); the long link is used`;
    if (stateEl) stateEl.textContent = `Short link not created: ${why}. Fallback: the long link (${source.length} characters) still works offline.`;
    setMessage(`Short link not created: ${why}`, false);
    return res;
  }
  state.shareShort = { ...res, payloadChars: source.length, kind: source.kind || "pattern" };
  if (box) box.value = res.url;
  if (copyBtn) copyBtn.disabled = false;
  if (stateEl) stateEl.textContent = `Short link created: ${res.url} (${res.url.length} characters) stores the ${source.length}-character ${source.kind || "pattern"} link (id ${res.id}); the long link above is unchanged.`;
  addShareHistoryEntry({ kind: source.kind === "run" ? "run" : "pattern", url: res.url, short: true, id: res.id, base: res.base, template: state.template || "", chars: res.url.length, payloadChars: source.length, label: `${source.length}-char payload` }, state.engine);
  renderShareHistory();
  setMessage(`Created short link ${res.url} (${res.url.length} characters) for the ${source.length}-character link.`, false);
  return res;
}

async function reopenShareHistory(index) {
  const history = readShareHistory();
  const entry = history[index];
  const msg = $("share-history-state");
  if (!entry) {
    if (msg) msg.textContent = "That history entry is gone (history changed or was cleared).";
    return { ok: false, error: "no entry" };
  }
  if ($("share-open-input")) $("share-open-input").value = entry.url;
  if (msg) msg.textContent = `Reopening ${entry.short ? "short" : "long"} ${entry.kind || "link"} (${entry.url.length} characters)…`;
  const res = await applyShareLink(entry.url);
  // The Share panel re-renders after a link is opened, so look the status line up again.
  const after = $("share-history-state");
  if (after) after.textContent = res.ok ? `Reopened ${entry.short ? "short" : "long"} ${entry.kind || "link"} from history (${entry.url.length} characters).` : `Not reopened: ${res.error}`;
  return res;
}

async function openShareFromInput() {
  const raw = ($("share-open-input").value || "").trim();
  const msg = $("share-open-msg");
  if (!raw) {
    if (msg) msg.textContent = "Paste a share link or #pattern=... fragment first.";
    return { ok: false, error: "no input" };
  }
  const res = await applyShareLink(raw);
  if (!res.ok && state.panel === "share" && $("share-open-msg")) $("share-open-msg").textContent = `Not opened: ${res.error}`;
  return res;
}

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------
const PANEL_META = {
  pattern: { title: "Pattern and run", icon: "image", chip: "muslin-core solver" },
  results: { title: "Results", icon: "table", chip: "core summary" },
  views: { title: "Views", icon: "gear", chip: "3D + 2D" },
  export: { title: "Export", icon: "download", chip: "OBJ · glTF · GLB · SVG · JSON" },
  share: { title: "Share link", icon: "link", chip: "URL fragment · optional short-link server" },
};

function rowRange(id, label, value, min, max, step, hint = "") {
  return `<div class="tm-row">
    <div class="tm-row-head"><label for="${id}">${label}</label><span class="tm-row-hint">${hint}</span></div>
    <div class="tm-row-inputs">
      <input class="spectrum-Slider-input tm-range" type="range" id="${id}" min="${min}" max="${max}" step="${step}" value="${value}">
      <input class="spectrum-NumberField-input tm-num" type="number" id="${id}-n" aria-label="${label} value" min="${min}" max="${max}" step="${step}" value="${value}">
    </div>
  </div>`;
}
function rowSelect(id, label, value, options, hint = "") {
  return `<div class="tm-row">
    <div class="tm-row-head"><label for="${id}">${label}</label><span class="tm-row-hint">${hint}</span></div>
    <div class="tm-row-inputs single"><select class="spectrum-Picker-input tm-select" id="${id}">${options
      .map(([v, l]) => `<option value="${v}"${v === value ? " selected" : ""}>${l}</option>`)
      .join("")}</select></div>
  </div>`;
}
function bindRange(id, obj, key, onChange) {
  const range = $(id);
  const num = $(id + "-n");
  if (!range || !num) return;
  const set = (v) => {
    const n = Number(v);
    if (!Number.isFinite(n)) return;
    obj[key] = n;
    range.value = String(n);
    num.value = String(n);
    syncSliderFill(range);
    if (onChange) onChange();
  };
  range.addEventListener("input", () => set(range.value));
  num.addEventListener("change", () => set(num.value));
}

function syncSwatchActive() {
  for (const sw of document.querySelectorAll(".tm-swatch")) {
    const active = sw.dataset.fabric === state.fabric;
    sw.classList.toggle("is-active", active);
    sw.setAttribute("aria-pressed", active ? "true" : "false");
  }
}

function rigPaintJointName() {
  const joints = (state.rig && state.rig.joints) || [];
  if (!joints.length) return "";
  if (state.rigPaintJoint && joints.some((j) => j.name === state.rigPaintJoint)) return state.rigPaintJoint;
  const j = joints[Math.max(0, Math.min(Number(state.rigJoint) || 0, joints.length - 1))];
  return j ? j.name : "";
}

function rigPaintSettings() {
  const num = (id, fallback) => {
    const el = $(id);
    const v = el ? Number(el.value) : Number.NaN;
    return Number.isFinite(v) ? v : fallback;
  };
  const sel = $("rig-paint-falloff");
  return {
    radius: Math.max(0.001, num("rig-paint-radius", Number(state.rigPaintRadius) || 0.12)),
    strength: Math.max(0, Math.min(1, num("rig-paint-strength", Number(state.rigPaintStrength)))),
    falloff: (sel && sel.value) || state.rigPaintFalloff || "smooth",
  };
}

function rigSkinStatusText() {
  const parts = [];
  const p = state.rigPaintReport;
  if (p) {
    if (p.restored) parts.push(`Undo restored the skin weights of ${p.vertexCount} vertices.`);
    else if (p.reset) parts.push(`Reset to generated weights: ${p.affectedVertices} vertex(es) changed, max delta ${Number(p.maxWeightDelta).toFixed(4)}.`);
    else parts.push(`Painted joint '${p.jointName}' on ${p.affectedVertices} vertex(es) (${p.falloff} falloff, radius ${Number(p.radiusM).toFixed(3)} m, strength ${Number(p.strength).toFixed(2)}): max weight delta ${Number(p.maxWeightDelta).toFixed(4)}, mean ${Number(p.meanWeightDelta).toFixed(4)}, weight sum ${Number(p.weightSumMin).toFixed(4)}..${Number(p.weightSumMax).toFixed(4)}.`);
  }
  const pr = state.rigPose && state.rigPose.report;
  if (state.rigPoseEnabled && pr) {
    parts.push(`Pose preview: joint '${pr.jointName}' rotated ${Number(pr.angleDeg).toFixed(1)} deg about ${Array.isArray(pr.axis) ? pr.axis.map((v) => Math.round(v)).join("/") : pr.axis}, ${pr.movedVertices} vertices moved, max displacement ${(Number(pr.maxDisplacementM) * 1000).toFixed(2)} mm.`);
  }
  if (!parts.length) parts.push("Skin weight painting: pick a joint, set radius, strength and falloff, turn on Paint mode, then drag on the 3D cloth view.");
  return parts.join(" ");
}

function updateRigSkinStatus() {
  const el = $("rig-paint-status");
  if (el) el.textContent = rigSkinStatusText();
}

/** Deformed view preview: pos e.g. the paint joint with muslin_core::skin_pose_positions. */
function applyRigPosePreview(show) {
  if (!state.rig || !state.result || !state.positions) {
    state.rigPose = null;
    if (state.rigPoseEnabled) state.rigPoseEnabled = false;
    updateRigSkinStatus();
    return false;
  }
  if (!show) {
    state.rigPose = null;
    if (state.view === "3d") { buildClothView(); draw(); } else draw();
    updateRigSkinStatus();
    return true;
  }
  const joint = rigPaintJointName();
  if (!joint) return false;
  try {
    const res = state.engine.rigApply({ action: "skin_preview", joint, axis: state.rigPoseAxis || "z", angleDeg: Number(state.rigPoseAngle) || 0 });
    if (!res.skinPreview) return false;
    state.rigPose = { active: true, positions: new Float32Array(res.skinPreview.positions), report: res.skinPreview };
    if (state.view === "3d") { buildClothView(); draw(); } else draw();
    updateRigSkinStatus();
    return true;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return false;
  }
}

/** Cloth vertex nearest the pointer on the 3D view (screen-space picking, 60 px radius). */
function nearestClothVertexCss(clientX, clientY) {
  if (!state.positions || state.view !== "3d" || !state.view3d) return null;
  const n = Math.floor(state.positions.length / 3);
  let best = -1;
  let bestD = Infinity;
  for (let i = 0; i < n; i++) {
    const css = projectWorldCss([state.positions[i * 3], state.positions[i * 3 + 1], state.positions[i * 3 + 2]]);
    if (!css) continue;
    const d = (css.x - clientX) * (css.x - clientX) + (css.y - clientY) * (css.y - clientY);
    if (d < bestD) { bestD = d; best = i; }
  }
  if (best < 0 || bestD > 60 * 60) return null;
  return { vertex: best, world: [state.positions[best * 3], state.positions[best * 3 + 1], state.positions[best * 3 + 2]], css: { x: clientX, y: clientY } };
}

/** Paint one brush dab at pointer position through muslin_core::paint_skin_weights. */
function paintRigAt(clientX, clientY) {
  if (!state.rig || !state.rigPaintMode) return null;
  const joint = rigPaintJointName();
  if (!joint) return null;
  const hit = nearestClothVertexCss(clientX, clientY);
  if (!hit) return null;
  const settings = rigPaintSettings();
  try {
    const res = state.engine.rigApply({
      action: "paint_weights", joint, center: hit.world,
      radius: settings.radius, strength: settings.strength, falloff: settings.falloff,
      stroke: state.rigPaintStroke ? state.rigPaintStroke.strokeId : undefined,
    });
    state.rig = res.rig;
    state.rigPaintReport = res.skinPaint || null;
    state.rigEditMessage = res.message || "";
    state.rigStrokes = (state.rigStrokes || 0) + 1;
    setMessage(res.message || "Painted skin weights");
    if (state.rigPoseEnabled) applyRigPosePreview(true);
    else updateRigSkinStatus();
    return res;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return null;
  }
}

function rigEditorHtml() {
  const rig = state.rig;
  if (!rig || !rig.joints || !rig.joints.length) {
    return `<p class="tm-section-note" id="rig-editor-status">No rig yet. Enable Rig animation, run a simulation, then edit joints, the bind pose and clips here; the editor calls the same core rig functions as the desktop Rig panel.</p>`;
  }
  const joints = rig.joints || [];
  const clips = rig.clips || [];
  const ji = Math.max(0, Math.min(Number(state.rigJoint) || 0, joints.length - 1));
  const j = joints[ji];
  const clipNames = clips.map((c) => c.name);
  const clipName = clipNames.includes(state.rigClip) ? state.rigClip : (clipNames[0] || "");
  const parentOpts = `<option value=""${j.parent === null || j.parent === undefined ? " selected" : ""}>Root</option>` +
    joints.map((c, i) => `<option value="${i}"${j.parent === i ? " selected" : ""}>${i}: ${esc(c.name)}</option>`).join("");
  const jointOpts = joints.map((c, i) => `<option value="${i}"${i === ji ? " selected" : ""}>${i}: ${esc(c.name)}</option>`).join("");
  const clipOpts = clips.map((c) => `<option value="${esc(c.name)}"${c.name === clipName ? " selected" : ""}>${esc(c.name)} (${(c.timesS || []).length} keys, ${(c.tracks || []).length} tracks)</option>`).join("");
  const keyJointOpts = joints.map((c, i) => `<option value="${esc(c.name)}"${i === ji ? " selected" : ""}>${i}: ${esc(c.name)}</option>`).join("");
  const paintName = rigPaintJointName();
  const paintJointOpts = joints.map((c, i) => `<option value="${esc(c.name)}"${c.name === paintName ? " selected" : ""}>${i}: ${esc(c.name)}</option>`).join("");
  const falloffOpts = [["smooth", "Smooth"], ["linear", "Linear"], ["constant", "Constant"]].map(([id, label]) => `<option value="${id}"${id === state.rigPaintFalloff ? " selected" : ""}>${label}</option>`).join("");
  const axisOpts = [["x", "X"], ["y", "Y"], ["z", "Z"]].map(([id, label]) => `<option value="${id}"${id === state.rigPoseAxis ? " selected" : ""}>${label}</option>`).join("");
  return `<div class="tm-subhead" id="rig-editor">Rig editor (shared core rig functions)</div>
    <p class="tm-section-note" id="rig-editor-status">${rig.joints.length} joints · ${rig.clips.length} clips · ${(rig.ikHandles || []).length} IK handles${state.rigEditMessage ? ` · ${esc(state.rigEditMessage)}` : ""}. Bind pose = rest joint positions; edits call <code>muslin_core::rig</code> and the glTF/GLB export writes the binding skin and every clip.</p>
    <label class="tm-edit-field"><span>Joint</span><select class="spectrum-Picker-input" id="rig-joint">${jointOpts}</select></label>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Name</span><input class="spectrum-TextField-input" id="rig-joint-name" type="text" value="${esc(j.name)}"></label>
      <label class="tm-edit-field"><span>Parent</span><select class="spectrum-Picker-input" id="rig-joint-parent">${parentOpts}</select></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Bind X (m)</span><input class="spectrum-NumberField-input" id="rig-joint-x" type="number" step="0.005" value="${Number(j.restPositionM[0]).toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Bind Y (m)</span><input class="spectrum-NumberField-input" id="rig-joint-y" type="number" step="0.005" value="${Number(j.restPositionM[1]).toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Bind Z (m)</span><input class="spectrum-NumberField-input" id="rig-joint-z" type="number" step="0.005" value="${Number(j.restPositionM[2]).toFixed(4)}"></label>
    </div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-update" type="button">Update joint</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-add" type="button">Add joint</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-remove" type="button">Remove joint</button>
    </div>
    <div class="tm-subhead">Clip authoring</div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Clip</span><select class="spectrum-Picker-input" id="rig-clip">${clipOpts}</select></label>
      <label class="tm-edit-field"><span>New clip name</span><input class="spectrum-TextField-input" id="rig-new-clip" type="text" placeholder="authored"></label>
    </div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-create-clip" type="button">Create clip</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-delete-clip" type="button">Delete clip</button>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Key time (s)</span><input class="spectrum-NumberField-input" id="rig-key-time" type="number" min="0" max="600" step="0.05" value="0"></label>
      <label class="tm-edit-field"><span>Key joint</span><select class="spectrum-Picker-input" id="rig-key-joint">${keyJointOpts}</select></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Quat X</span><input class="spectrum-NumberField-input" id="rig-key-qx" type="number" step="0.05" value="0"></label>
      <label class="tm-edit-field"><span>Quat Y</span><input class="spectrum-NumberField-input" id="rig-key-qy" type="number" step="0.05" value="0"></label>
      <label class="tm-edit-field"><span>Quat Z</span><input class="spectrum-NumberField-input" id="rig-key-qz" type="number" step="0.05" value="0"></label>
      <label class="tm-edit-field"><span>Quat W</span><input class="spectrum-NumberField-input" id="rig-key-qw" type="number" step="0.05" value="1"></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Translation X (m)</span><input class="spectrum-NumberField-input" id="rig-key-tx" type="number" step="0.01" value="${Number(j.localTranslationM ? j.localTranslationM[0] : 0).toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Translation Y (m)</span><input class="spectrum-NumberField-input" id="rig-key-ty" type="number" step="0.01" value="${Number(j.localTranslationM ? j.localTranslationM[1] : 0).toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Translation Z (m)</span><input class="spectrum-NumberField-input" id="rig-key-tz" type="number" step="0.01" value="${Number(j.localTranslationM ? j.localTranslationM[2] : 0).toFixed(4)}"></label>
    </div>
    <div class="tm-row-toggle"><label for="rig-key-use-translation">Also key the local translation</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="rig-key-use-translation"></div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-rig-set-key" type="button">Set key</button>
    </div>
    ${(() => {
      const previewClips = clips.map((c) => c.name);
      const previewClip = previewClips.includes(state.rigPreviewClip) ? state.rigPreviewClip : clipName;
      const previewDuration = rigPreviewClipDuration(previewClip);
      const previewTime = Math.max(0, Math.min(Number(state.rigPreviewTime) || 0, previewDuration || 0));
      const previewOpts = clips.map((c) => `<option value="${esc(c.name)}"${c.name === previewClip ? " selected" : ""}>${esc(c.name)} (${rigPreviewClipDuration(c.name).toFixed(2)} s)</option>`).join("");
      const speedOpts = [[0.5, "0.5x"], [1, "1x"], [2, "2x"]].map(([v, label]) => `<option value="${v}"${Number(state.rigPreviewSpeed) === v ? " selected" : ""}>${label}</option>`).join("");
      const previewHtml = `<div class="tm-subhead">Live clip preview (before export)</div>
    <p class="tm-section-note" id="rig-preview-status">${esc(rigPreviewStatusText())}</p>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Preview clip</span><select class="spectrum-Picker-input" id="rig-preview-clip">${previewOpts}</select></label>
      <label class="tm-edit-field"><span>Speed</span><select class="spectrum-Picker-input" id="rig-preview-speed">${speedOpts}</select></label>
    </div>
    <label class="tm-edit-field"><span>Time (s) · ${previewDuration.toFixed(2)} s clip</span>
      <div class="tm-row-inputs">
        <input class="spectrum-Slider-input tm-range" type="range" id="rig-preview-time" min="0" max="${previewDuration || 0}" step="0.01" value="${previewTime}" aria-label="Preview clip time">
        <input class="spectrum-NumberField-input tm-num" type="number" id="rig-preview-time-n" min="0" max="${previewDuration || 0}" step="0.01" value="${previewTime.toFixed(2)}" aria-label="Preview clip time value">
      </div>
    </label>
    <div class="tm-row-toggle"><label for="rig-preview-skeleton">Show skeleton overlay</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="rig-preview-skeleton"${state.rigPreviewShowSkeleton ? " checked" : ""}></div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-rig-preview-play" type="button">${state.rigPreviewPlaying ? "Pause preview" : "Play preview"}</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-preview-exit" type="button">Exit preview</button>
    </div>`;
      const clip = clips.find((c) => c.name === clipName) || null;
      const times = clip && Array.isArray(clip.timesS) ? clip.timesS : [];
      const easings = clip && Array.isArray(clip.easings) ? clip.easings : [];
      const keyTime = times.includes(Number(state.rigKeyTime)) ? Number(state.rigKeyTime) : (times[0] ?? 0);
      const easingTime = times.includes(Number(state.rigEasingTime)) ? Number(state.rigEasingTime) : (times[0] ?? 0);
      const timeOpts = (selected) => times.map((t) => `<option value="${t}"${Math.abs(t - selected) < 1e-9 ? " selected" : ""}>t=${Number(t).toFixed(3)} s</option>`).join("");
      const easingLabels = [["linear", "Linear"], ["step", "Step"], ["ease_in", "Ease in"], ["ease_out", "Ease out"], ["ease_in_out", "Ease in-out"]];
      const currentEasing = easings[Math.max(0, times.indexOf(easingTime))] || "linear";
      const easingOpts = easingLabels.map(([id, label]) => `<option value="${id}"${id === (state.rigKeyEasing || currentEasing) ? " selected" : ""}>${label}</option>`).join("");
      const summary = times.length ? `Keys [${times.map((t) => Number(t).toFixed(3)).join(", ")}] s · easings [${times.slice(0, -1).map((_, i) => (easings[i] || "linear")).join(", ")}] · translation keys on ${(clip.tracks || []).filter((t) => (t.translations || []).length > 0).length} track(s)` : "No keys in this clip yet.";
      const secondary = rig.secondaryRig || null;
      const secondaryClips = secondary ? (secondary.clips || []).map((c) => `${c.name} (${(c.timesS || []).length} keys)`).join(", ") : "none";
      const retargetOpts = clips.map((c) => `<option value="${esc(c.name)}"${c.name === clipName ? " selected" : ""}>${esc(c.name)}</option>`).join("");
      return previewHtml + `<div class="tm-subhead">Key deletion and easing</div>
    <p class="tm-section-note" id="rig-clip-summary">${esc(summary)}${secondary ? ` · Secondary rig (${(secondary.joints || []).length} joints): clips ${esc(secondaryClips || "none")}` : ""}</p>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Delete key at (s)</span><select class="spectrum-Picker-input" id="rig-delete-key-time">${timeOpts(keyTime)}</select></label>
      <label class="tm-edit-field"><span>Easing key at (s)</span><select class="spectrum-Picker-input" id="rig-easing-time">${timeOpts(easingTime)}</select></label>
      <label class="tm-edit-field"><span>Easing to next key</span><select class="spectrum-Picker-input" id="rig-key-easing">${easingOpts}</select></label>
    </div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-delete-key" type="button">Delete key</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-apply-easing" type="button">Set easing</button>
    </div>
    <div class="tm-subhead">Retarget clip onto a second rig</div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Source clip</span><select class="spectrum-Picker-input" id="rig-retarget-clip">${retargetOpts}</select></label>
      <label class="tm-edit-field"><span>New clip name</span><input class="spectrum-TextField-input" id="rig-retarget-name" type="text" placeholder="walk_short"></label>
    </div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-retarget" type="button">Retarget clip</button>
    </div>
    <p class="tm-section-note" id="rig-secondary-status">Second rig: ${secondary ? `${(secondary.joints || []).length} joints (92% height, 94% width/depth), ${(secondary.clips || []).length} clip(s): ${esc(secondaryClips || "none")}` : "not built yet; Retarget builds it with the shared core second_rig() helper."}</p>`;
    })()}
    ${(() => {
      const handles = rig.ikHandles || [];
      const selectedId = handles.some((h) => h.id === state.rigHandle) ? state.rigHandle : (handles[0] ? handles[0].id : "");
      const handle = handles.find((h) => h.id === selectedId) || null;
      const handleOpts = handles.length
        ? handles.map((h) => `<option value="${esc(h.id)}"${h.id === selectedId ? " selected" : ""}>${esc(h.id)} · ${esc(joints[h.joint] ? joints[h.joint].name : "?")} → chain root ${esc(joints[h.chainRoot] ? joints[h.chainRoot].name : "?")}</option>`).join("")
        : `<option value="">No IK handles yet</option>`;
      const tx = handle ? Number(handle.targetPositionM[0]) : Number(j.restPositionM[0]) + 0.08;
      const ty = handle ? Number(handle.targetPositionM[1]) : Number(j.restPositionM[1]) + 0.05;
      const tz = handle ? Number(handle.targetPositionM[2]) : Number(j.restPositionM[2]) + 0.02;
      const iterations = handle ? Number(handle.iterations || 16) : 16;
      const padX = Math.max(0, Math.min(1, (tx + 0.6) / 1.2)) * 100;
      const padY = Math.max(0, Math.min(1, (1.8 - ty) / 1.8)) * 100;
      const report = state.rigIkReport;
      const reportText = report
        ? `IK report: ${report.handleId} on ${report.joint} (chain root ${report.chainRoot}, ${report.chainJoints} joints, ${report.iterations} iterations): end effector error ${Number(report.beforeErrorM).toFixed(6)} m before → ${Number(report.afterErrorM).toFixed(6)} m after solving.`
        : "No IK solve yet. Add a handle on the selected joint, drag the pad or edit the target, then Solve IK.";
      return `<div class="tm-subhead">IK handles</div>
    <p class="tm-section-note" id="rig-ik-status">${handles.length} IK handle(s) on this rig. Add IK creates a handle on the selected joint (${ji}: ${esc(j.name)}) with the chain root taken from its grandparent, the same core add_ik_handle() the desktop uses.</p>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Handle</span><select class="spectrum-Picker-input" id="rig-ik-handle">${handleOpts}</select></label>
      <label class="tm-edit-field"><span>New handle id</span><input class="spectrum-TextField-input" id="rig-ik-id" type="text" placeholder="ik_arm"></label>
      <label class="tm-edit-field"><span>Iterations</span><input class="spectrum-NumberField-input" id="rig-ik-iterations" type="number" min="1" max="256" step="1" value="${iterations}"></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Target X (m)</span><input class="spectrum-NumberField-input" id="rig-ik-x" type="number" step="0.005" value="${tx.toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Target Y (m)</span><input class="spectrum-NumberField-input" id="rig-ik-y" type="number" step="0.005" value="${ty.toFixed(4)}"></label>
      <label class="tm-edit-field"><span>Target Z (m)</span><input class="spectrum-NumberField-input" id="rig-ik-z" type="number" step="0.005" value="${tz.toFixed(4)}"></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Solve into clip (new or existing)</span><input class="spectrum-TextField-input" id="rig-ik-clip-name" type="text" placeholder="ik (blank = selected clip)"></label>
    </div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-add-ik" type="button">Add IK</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-update-ik" type="button">Update IK</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-remove-ik" type="button">Remove IK</button>
      <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-rig-solve-ik" type="button">Solve IK</button>
    </div>
    <label class="tm-edit-field"><span>Drag target in the panel (horizontal = X, vertical = Y)</span><div class="tm-ik-pad" id="rig-ik-pad" role="slider" tabindex="0" aria-label="Drag IK target X and Y" aria-valuetext="X ${tx.toFixed(3)} m, Y ${ty.toFixed(3)} m"><span class="tm-ik-pad-dot" id="rig-ik-pad-dot" style="left:${padX.toFixed(2)}%;top:${padY.toFixed(2)}%"></span></div></label>
    <p class="tm-section-note" id="rig-ik-report">${esc(reportText)}</p>
    <div class="tm-subhead">Skin weight painting</div>
    <p class="tm-section-note">Paint one joint's skin weight with a sphere brush through <code>muslin_core::paint_skin_weights</code>. Turn on Paint mode and drag on the 3D cloth view: the cloth vertex nearest the pointer becomes the brush centre. Weights stay normalized (sum 1) and are written to the rig JSON and the glTF/GLB skin JOINTS_0 and WEIGHTS_0.</p>
    <label class="tm-edit-field"><span>Paint joint</span><select class="spectrum-Picker-input" id="rig-paint-joint">${paintJointOpts}</select></label>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Radius (m)</span><input class="spectrum-NumberField-input" id="rig-paint-radius" type="number" min="0.01" max="1" step="0.01" value="${Number(state.rigPaintRadius).toFixed(2)}"></label>
      <label class="tm-edit-field"><span>Strength</span><input class="spectrum-NumberField-input" id="rig-paint-strength" type="number" min="0" max="1" step="0.05" value="${Number(state.rigPaintStrength).toFixed(2)}"></label>
      <label class="tm-edit-field"><span>Falloff</span><select class="spectrum-Picker-input" id="rig-paint-falloff">${falloffOpts}</select></label>
    </div>
    <div class="tm-edit-row3">
      <label class="tm-edit-field"><span>Pose axis</span><select class="spectrum-Picker-input" id="rig-pose-axis">${axisOpts}</select></label>
      <label class="tm-edit-field"><span>Pose angle (deg)</span><input class="spectrum-NumberField-input" id="rig-pose-angle" type="number" min="-180" max="180" step="5" value="${Number(state.rigPoseAngle).toFixed(0)}"></label>
    </div>
    <div class="tm-row-toggle"><label for="rig-paint-mode">Paint weights on the 3D cloth view</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="rig-paint-mode"${state.rigPaintMode ? " checked" : ""}></div>
    <div class="tm-row-toggle"><label for="rig-pose-enabled">Show deformed pose preview (rotate paint joint)</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="rig-pose-enabled"${state.rigPoseEnabled ? " checked" : ""}></div>
    <div class="tm-btn-row">
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-reset-weights" type="button">Reset weights</button>
      <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rig-undo-weights" type="button">Undo stroke</button>
    </div>
    <p class="tm-section-note" id="rig-paint-status">${rigSkinStatusText()}</p>`;
    })()}`;
}

function renderPanelBody() {
  const panel = state.panel;
  const meta = PANEL_META[panel];
  $("panel-title").textContent = meta.title;
  $("panel-icon").innerHTML = icon(meta.icon, 16);
  $("panel-chip").textContent = meta.chip;
  const body = $("panel-body");
  const info = currentTemplateInfo();

  if (panel === "pattern") {
    const piece = currentPiece();
    const pleatSel = state.pattern && state.pattern.pleats ? state.pattern.pleats.find((pl) => pl.id === pickOption(state.pattern.pleats, state.editSel.pleat, "id")) : null;
    const selTrim = selectedTrim();
    const selHole = selectedButtonhole();
    const selPin = selectedPin();
    const selTack = selectedTack();
    const pieces = state.pattern ? state.pattern.pieces : [];
    const opt = (value, current, label) => `<option value="${esc(value)}"${String(value) === String(current) ? " selected" : ""}>${esc(label)}</option>`;
    const pieceById = (id) => pieces.find((pc) => pc.id === id) || null;
    const pinTargetAt = selPin && selPin.target.kind === "point" ? xy(selPin.target.at) : [0, 0];
    const tackTargetAt = selTack && selTack.target.kind === "point" ? xy(selTack.target.at) : selTack && selTack.target.kind === "line" ? xy(selTack.target.start) : [0, 0];
    const tackEditKind = selTack ? (selTack.target.kind === "edge" ? (selTack.target.seam ? "edge_seam" : "edge_segment") : selTack.target.kind) : "point";
    const tackEditEdgeKey = selTack && selTack.target.kind === "edge" ? `${selTack.target.seam ? "seam" : "segment"}|${selTack.target.piece}|${selTack.target.seam || selTack.target.segment}` : "";
    const tackEditLine = selTack && selTack.target.kind === "line" ? [xy(selTack.target.start), xy(selTack.target.end)] : [[0, 0], [0, 0]];
    const templateOptions = state.templates.map((t) => [t.id, `${t.name} (${t.id})${t.avatar ? " · avatar" : ""}`]);
    body.innerHTML = `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="image"></span> Pattern</button>
        <p class="tm-section-note">Templates come from <code>muslin_core::templates::create_pattern</code> in WebAssembly. Changing the template rebuilds the pattern; press Run simulation to drape it.</p>
        ${rowSelect("sim-template", "Template", state.template, templateOptions)}
        ${rowSelect("sim-fabric", "Fabric", state.fabric, fabricList(), `${state.fabrics.length || FABRICS.length} core presets`)}
        <div class="tm-fabric-block">
          <div class="tm-row-head"><span>Fabric swatches</span><span class="tm-row-hint">click to choose · colours from muslin-core</span></div>
          <div class="tm-swatches" id="fabric-swatches" role="group" aria-label="Fabric swatches">
            ${fabricList().map(([id, name]) => {
              const info = fabricInfo(id);
              const color = rgbAlpha(linearBaseToSrgb(info), 1);
              return `<button type="button" class="spectrum-ActionButton tm-swatch${id === state.fabric ? " is-active" : ""}" data-fabric="${esc(id)}" aria-pressed="${id === state.fabric}" title="${esc(info ? `${name} — ${info.category}: ${info.description}` : name)}"><span class="tm-swatch-chip" style="background:${color}"></span><span class="tm-swatch-name">${esc(name)}</span></button>`;
            }).join("")}
          </div>
          <label class="tm-edit-field"><span>Texture preview pattern</span><select class="spectrum-Picker-input" id="fabric-preview-pattern">
            ${[["plain", "Plain weave"], ["stripes", "Stripes"], ["checks", "Checks"], ["denim_twill", "Denim twill"]].map(([id, label]) => `<option value="${id}"${id === state.fabricPattern ? " selected" : ""}>${label}</option>`).join("")}
          </select></label>
          <p class="tm-section-note" id="fabric-preview-note">The texture is baked by <code>muslin_core::solid_fabric_texture</code> from the preset's material colour and the chosen paint pattern. The 3D cloth samples the same texture through pattern-position UVs at a 160 mm repeat.</p>
        </div>
        <div class="tm-row-toggle"><label for="sim-avatar">Avatar placement and body collision</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="sim-avatar"${state.avatar ? " checked" : ""}></div>
        <p class="tm-section-note">${info.name}: ${info.avatar ? "built for avatar placement; the mannequin collides with the cloth." : "built for flat simulation on the ground."}</p>
        <div class="tm-avatar-block">
          ${rowSelect("sim-body-size", "Avatar size", state.bodySize, avatarSizes(), "desktop sizes")}
          ${rowSelect("sim-body-pose", "Avatar pose", state.bodyPose, avatarPoses(), "desktop poses")}
          ${rowSelect("sim-body-motion", "Body motion", state.bodyMotion, [["none", "None"], ["walk", "Walk cycle"], ["turn", "Turn cycle"]], "desktop body motion")}
          <label class="tm-edit-field"><span>Motion cycles</span><input class="spectrum-NumberField-input" type="number" id="sim-motion-cycles" min="1" max="100" step="1" value="${state.bodyMotionCycles}"></label>
          <div class="tm-row-toggle"><label for="sim-rig">Rig animation (13-joint skeleton and walk/turn clips)</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="sim-rig"${state.rigAnimation ? " checked" : ""}></div>
          <label class="tm-edit-field"><span>Import avatar (OBJ, glTF or GLB)</span><input class="spectrum-TextField-input" type="file" id="avatar-file" accept=".obj,.gltf,.glb"></label>
          <p class="tm-section-note" id="avatar-import-status">${state.importedAvatarSummary ? `Imported ${esc(state.importedAvatarSummary.name)} (${esc(state.importedAvatarSummary.sourceFormat)}): ${state.importedAvatarSummary.vertices.toLocaleString("en-US")} vertices, ${state.importedAvatarSummary.triangles.toLocaleString("en-US")} triangles. Used for body collision in the next run.${state.importedAvatarSummary.animated ? ` Animated glTF clip "${esc(state.importedAvatarSummary.clip || "")}" (${Number(state.importedAvatarSummary.durationS || 0).toFixed(2)} s) is played in the timeline.` : ""}` : "No avatar file imported. Import uses the core OBJ/glTF/GLB reader; the imported mesh is used for body collision in the drape. The browser draws the imported mesh in the 3D view and plays glTF animation clips in the timeline."}</p>
          ${state.importedAvatarSummary && state.importedAvatarSummary.clips && state.importedAvatarSummary.clips.length > 0 ? rowSelect("avatar-clip", "Animation clip", state.importedAvatarSummary.clip || state.importedAvatarSummary.clips[0], state.importedAvatarSummary.clips.map((c) => [c, c]), "glTF clips in the file") : ""}
          <p class="tm-section-note" id="motion-status">${state.bodyMotion !== "none" ? `Body motion ${esc(state.bodyMotion)} × ${state.bodyMotionCycles} cycles; peak cloth centroid displacement ${(Number(state.bodyMotionPeakDisplacementM || 0) * 1000).toFixed(1)} mm.` : "Body motion off."}${state.rig ? ` Rig: ${state.rig.jointCount} joints, clips ${state.rig.clips.map((c) => c.name).join("/")} (${state.rig.clips.length ? state.rig.clips[0].timesS.length : 0} keys).` : ""}${state.frameIntervalS ? ` Timeline frame interval ${state.frameIntervalS.toFixed(5)} s (${(1 / state.frameIntervalS).toFixed(2)} fps at 1x).` : ""}</p>
          ${rigEditorHtml()}
          <div class="tm-btn-row"><button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-avatar-clear" type="button"${state.importedAvatar ? "" : " disabled"}>Remove imported avatar</button></div>
        </div>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="zap"></span> Edit pattern</button>
        <p class="tm-section-note">Edits go through the core's own <code>muslin_core::edit</code> and <code>grading</code> code: each accepted edit is validated, can be undone (8 steps), and the next simulation runs on the edited pattern. Click a point in the 2D Pattern view to select it.</p>
        ${rowSelect("edit-piece", "Piece", state.edit.piece || (state.pattern && state.pattern.pieces[0] ? state.pattern.pieces[0].id : ""), (state.pattern ? state.pattern.pieces : []).map((pc) => [pc.id, `${pc.name} (${pc.id})`]))}
        ${rowSelect("edit-point", "Outline point", state.edit.point || "start", editablePoints().filter((pt) => pt.piece === (state.edit.piece || (state.pattern && state.pattern.pieces[0] ? state.pattern.pieces[0].id : ""))).map((pt) => [pt.point, `${pt.point}${pt.kind ? " (" + pt.kind + ")" : ""} · ${pt.x.toFixed(0)}, ${pt.y.toFixed(0)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>X (mm)</span><input class="spectrum-NumberField-input" type="number" id="edit-x" step="1" value="${selectedEditablePoint() ? selectedEditablePoint().x.toFixed(1) : "0"}"></label>
          <label class="tm-edit-field"><span>Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="edit-y" step="1" value="${selectedEditablePoint() ? selectedEditablePoint().y.toFixed(1) : "0"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-apply-point" type="button">Apply point</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-undo-edit" type="button"${state.undoDepth ? "" : " disabled"}>Undo (${state.undoDepth})</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-redo-edit" type="button"${state.redoDepth ? "" : " disabled"}>Redo (${state.redoDepth})</button>
        </div>
        <div class="tm-grade-row">
          <label class="tm-edit-field"><span>Grade from</span><select class="spectrum-Picker-input" id="grade-base">${["xs", "s", "m", "l", "xl", "xxl"].map((v) => `<option value="${v}"${v === "m" ? " selected" : ""}>${v.toUpperCase()}</option>`).join("")}</select></label>
          <label class="tm-edit-field"><span>to size</span><select class="spectrum-Picker-input" id="grade-target">${["xs", "s", "m", "l", "xl", "xxl"].map((v) => `<option value="${v}"${v === "l" ? " selected" : ""}>${v.toUpperCase()}</option>`).join("")}</select></label>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-grade" type="button">Grade</button>
        </div>
        <div class="tm-grade-row">
          <label class="tm-edit-field"><span>Nest gap (mm)</span><input class="spectrum-NumberField-input" type="number" id="grade-spacing" step="1" min="0" max="200" value="40"></label>
          <span></span>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-grade-set" type="button">Grade all six sizes</button>
        </div>
        <p class="tm-section-note">Grading uses the core's size table (bust, waist, hip, shoulder, back length). Grade all six sizes replaces the pattern with the XS–XXL graded nest through <code>edit::grade_set</code>, one edit and one undo step. Changing the template resets edits.</p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="mouse-pointer"></span> Multi-select and rotation</button>
        <p class="tm-section-note">Shift+click points, pieces, darts, trims or buttonholes in the 2D Pattern view to add or remove them from the selection. Drag the centre handle to move the selection. Drag the round handle above it to rotate around the selection centre. Delete removes the selection. Each move, rotation or delete is one <code>transform_selection</code> or <code>delete_selection</code> core edit and one undo step. A trim on a selected piece follows the piece; a trim selected alone moves along its edge because the pattern model stores no free trim angle.</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-sel-clear" type="button"${state.selection.length ? "" : " disabled"}>Clear selection (${state.selection.length})</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-sel-delete" type="button"${state.selection.length ? "" : " disabled"}>Delete selection</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-sel-rotate" type="button"${state.selection.length ? "" : " disabled"}>Rotate 90 deg</button>
        </div>
        <p class="tm-section-note" id="sel-note">${state.selection.length ? `Selected: ${state.selection.map(selectionLabel).map(esc).join(", ")}` : "Nothing selected. Shift+click in the 2D view."}</p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="file-binary"></span> Project (.muslin)</button>
        <p class="tm-section-note">Open a <code>.muslin</code> pattern file through the core reader (<code>Pattern::from_json</code>, validated) and save the current edited pattern as a <code>.muslin</code> file. The file holds the pattern document; open it again after a reload to continue editing.</p>
        <label class="tm-edit-field"><span>Open .muslin file</span><input class="spectrum-TextField-input" type="file" id="file-muslin" accept=".muslin,.json"></label>
        <label class="tm-edit-field"><span>Import SVG or DXF pattern</span><input class="spectrum-TextField-input" type="file" id="file-pattern" accept=".svg,.dxf"></label>
        <p class="tm-section-note" id="pattern-import-note">${state.patternImport ? `Imported ${esc(state.patternImport.format)}: ${state.patternImport.piece_count} pieces, ${state.patternImport.grainline_count} grain lines, ${state.patternImport.notch_count} notches, ${state.patternImport.seam_allowance_count} seam allowance rules, ${state.patternImport.annotation_count || 0} annotations. Approximations: ${state.patternImport.approximations && state.patternImport.approximations.length ? state.patternImport.approximations.map(esc).join(" | ") : "none"}. Refusals: ${state.patternImport.refusals && state.patternImport.refusals.length ? state.patternImport.refusals.map(esc).join(" | ") : "none"}. Ignored metadata: ${state.patternImport.ignored_metadata && state.patternImport.ignored_metadata.length ? state.patternImport.ignored_metadata.map(esc).join(", ") : "none"}.` : "Reads SVG or DXF outlines, holes, grain lines, notches, piece and per-edge seam allowances, matching-edge seams, DXF bulge arcs, SPLINE approximations, nested INSERT blocks, INSERT/MINSERT arrays (up to 64 instances), TEXT annotations, ATTRIB attributes attached to INSERT entities, associative arrays (anonymous block INSERT and the legacy rectangular ARRAY entity), DIMENSION, LEADER and MLEADER annotations through muslin_core::import_pattern_str (the same parser the desktop dialog and CLI use), each unreadable construct listed by name in the refusal list; the report lists every approximation, refusal and ignored metadata item. Associative ARRAY entities, orphan or invisible ATTRIB, and over-limit arrays are refused by name."}</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-save-muslin" type="button">Save .muslin</button>
          <span class="tm-section-note" id="muslin-doc-note">${state.undoDepth ? `Edited, ${state.undoDepth} undo step${state.undoDepth === 1 ? "" : "s"}` : "No edits in history"}</span>
        </div>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="zap"></span> Pieces, points, seams, darts, notches and pleats</button>
        <p class="tm-section-note">Each control calls <code>muslin_core::edit</code> or <code>muslin_core::markings</code> in WebAssembly, validates the change and adds one undo step.</p>
        <div class="tm-subhead">Piece</div>
        <label class="tm-edit-field"><span>Piece name</span><input class="spectrum-TextField-input" type="text" id="edit-piece-name" value="${piece ? esc(piece.name) : ""}"></label>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rename-piece" type="button">Rename piece</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-duplicate-piece" type="button">Duplicate piece</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-mirror-piece" type="button">Mirror piece</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-piece" type="button">Remove piece</button>
        </div>
        <p class="tm-section-note">Duplicate creates a copy with a new id and name (the name field value when it differs from the current piece, else a numbered name); it does not copy trims, buttonholes, pins, tacks, pleats or sewing. Mirror reflects the piece about its own vertical centre line. Each is one core edit and one undo step.</p>
        <div class="tm-subhead">Outline point</div>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Split segment at t (0–1)</span><input class="spectrum-NumberField-input" type="number" id="edit-point-t" step="0.05" min="0.05" max="0.95" value="0.5"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-split-point" type="button">Add point (split segment)</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-point" type="button">Remove point</button>
        </div>
        <div class="tm-subhead">Seam line</div>
        ${rowSelect("edit-seam", "Seam line", pickOption(piece ? (piece.seam_lines || []) : [], state.editSel.seam, "id"), (piece ? (piece.seam_lines || []) : []).map((sm) => [sm.id, `${sm.name} (${sm.id}) · ${(sm.segment_ids || []).join("+")}`]))}
        ${rowSelect("edit-seam-segment", "Outline segment", pickOption(pieceSegments(piece), state.editSel.segment, "id"), pieceSegments(piece).map((sg) => [sg.id, `${sg.id} (${sg.kind})`]))}
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-seam" type="button">Add seam line</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-seam" type="button">Remove seam line</button>
        </div>
        <div class="tm-subhead">Dart</div>
        ${rowSelect("edit-dart", "Full dart", pickOption(pieceDarts(piece), state.editSel.dart, "id"), pieceDarts(piece).map((ln) => [ln.id, `${ln.name} (${ln.id}) · intake ${dartIntake(ln.dart).toFixed(1)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Intake (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-intake" step="0.5" min="1" value="${pieceDarts(piece).length ? dartIntake(pieceDarts(piece).find((l) => l.id === pickOption(pieceDarts(piece), state.editSel.dart, "id")).dart).toFixed(1) : "12"}"></label>
          <label class="tm-edit-field"><span>New dart length (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-length" step="5" min="10" value="80"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-dart-intake" type="button">Set intake</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-dart" type="button">Add dart</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-dart" type="button">Remove dart</button>
        </div>
        <div class="tm-subhead">Notch</div>
        ${rowSelect("edit-notch", "Notch", pickOption(state.pattern ? (state.pattern.notches || []) : [], state.editSel.notch, "id"), (state.pattern ? (state.pattern.notches || []) : []).map((nt) => [nt.id, `${nt.id} · ${nt.piece}/${nt.segment} t=${nt.t} (${nt.kind})`]))}
        <div class="tm-edit-row3">
          ${rowSelect("edit-notch-segment", "Segment", pickOption(pieceSegments(piece), state.editSel.segment, "id"), pieceSegments(piece).map((sg) => [sg.id, sg.id]))}
          <label class="tm-edit-field"><span>At t</span><input class="spectrum-NumberField-input" type="number" id="edit-notch-t" step="0.05" min="0" max="1" value="0.5"></label>
          <label class="tm-edit-field"><span>Depth mm</span><input class="spectrum-NumberField-input" type="number" id="edit-notch-depth" step="1" min="1" value="8"></label>
        </div>
        <label class="tm-edit-field"><span>Kind</span><select class="spectrum-Picker-input" id="edit-notch-kind">${["single", "double", "v"].map((k) => `<option value="${k}">${k}</option>`).join("")}</select></label>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-notch" type="button">Add notch</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-notch" type="button">Remove notch</button>
        </div>
        <div class="tm-subhead">Pleat</div>
        ${rowSelect("edit-pleat", "Pleat", pickOption(state.pattern ? (state.pattern.pleats || []) : [], state.editSel.pleat, "id"), (state.pattern ? (state.pattern.pleats || []) : []).map((pl) => [pl.id, `${pl.id} · ${Number(pl.width_mm).toFixed(1)} × ${Number(pl.depth_mm).toFixed(1)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Width (mm)</span><input class="spectrum-NumberField-input" type="number" id="pleat-width" step="0.5" min="1" value="${pleatSel ? Number(pleatSel.width_mm).toFixed(1) : "10"}"></label>
          <label class="tm-edit-field"><span>Depth (mm)</span><input class="spectrum-NumberField-input" type="number" id="pleat-depth" step="0.5" min="0" value="${pleatSel ? Number(pleatSel.depth_mm).toFixed(1) : "5"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-resize-pleat" type="button">Resize pleat</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-pleat" type="button">Add pleat</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-pleat" type="button">Remove pleat</button>
        </div>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>New pleat kind</span><select class="spectrum-Picker-input" id="pleat-kind"><option value="knife">knife</option><option value="box">box</option></select></label>
          <span class="tm-section-note">Add places a fold line at the piece centre with the width and depth above.</span>
        </div>
        <div class="tm-subhead">Dart rotate, move and transfer</div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Rotate (deg)</span><input class="spectrum-NumberField-input" type="number" id="dart-rotate-deg" step="5" value="15"></label>
          <label class="tm-edit-field"><span>Move dx (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-move-dx" step="5" value="10"></label>
          <label class="tm-edit-field"><span>Move dy (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-move-dy" step="5" value="0"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-rotate-dart" type="button">Rotate dart</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-move-dart" type="button">Move dart</button>
        </div>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Transfer dx (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-transfer-dx" step="5" value="15"></label>
          <label class="tm-edit-field"><span>Transfer dy (mm)</span><input class="spectrum-NumberField-input" type="number" id="dart-transfer-dy" step="5" value="-10"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-transfer-dart" type="button">Transfer dart</button>
        </div>
        <div class="tm-subhead">Seam allowance</div>
        <p class="tm-section-note">Piece default and per-edge allowance in millimetres through <code>muslin_core::markings::set_piece_seam_allowance</code> and <code>set_edge_seam_allowance</code>; 0 removes the rule.</p>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>${piece ? esc(piece.name) : "Piece"} default (mm)</span><input class="spectrum-NumberField-input" type="number" id="sa-piece-mm" min="0" step="0.5" value="${currentPieceAllowance().toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Edge override (mm)</span><input class="spectrum-NumberField-input" type="number" id="sa-edge-mm" min="0" step="0.5" value="${piece ? currentEdgeAllowance(piece.id, pickOption(pieceSegments(piece), state.editSel.segment, "id")).toFixed(1) : "0"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-set-piece-allowance" type="button">Set piece allowance</button>
          ${rowSelect("sa-segment", "Outline edge", pickOption(pieceSegments(piece), state.editSel.segment, "id"), pieceSegments(piece).map((sg) => [sg.id, sg.id]))}
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-set-edge-allowance" type="button">Set edge allowance</button>
        </div>
        <p class="tm-section-note" id="sa-note">${
          (() => {
            const rules = (state.pattern && state.pattern.seam_allowances) || [];
            if (!rules.length) return "No seam allowance rules yet (outline offset 0 mm).";
            return `Rules: ${rules.map((r) => `${r.piece}${r.segment ? "/" + r.segment : ""} ${Number(r.allow_mm).toFixed(1)} mm`).join(", ")}`;
          })()
        }</p>
        <div class="tm-subhead">Sewing relations</div>
        <p class="tm-section-note">Sew one seam line to another through <code>muslin_core::edit::sew_seams</code>; each relation can be removed again.</p>
        ${rowSelect("edit-sewing", "Sewing relation", pickOption(state.pattern ? (state.pattern.sewing || []) : [], state.editSel.sewing, "id"), (state.pattern ? (state.pattern.sewing || []) : []).map((sw) => [sw.id, `${sw.name || sw.id} (${sw.id}) · ${sw.a.piece}/${sw.a.seam} ↔ ${sw.b.piece}/${sw.b.seam}${sw.reverse_b ? " reversed" : ""}${sw.ease ? " · " + easeLabel(sw.ease) : ""}`]))}
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-sewing" type="button">Remove sewing relation</button>
        </div>
        <label class="tm-edit-field"><span>Seam A (current piece)</span><select class="spectrum-Picker-input" id="sew-seam-a">${(piece ? (piece.seam_lines || []) : []).map((sm) => `<option value="${esc(sm.id)}">${esc(sm.name)} (${esc(sm.id)})</option>`).join("")}</select></label>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Seam B (any piece)</span><select class="spectrum-Picker-input" id="sew-seam-b">${(state.pattern ? state.pattern.pieces : []).flatMap((pc) => (pc.seam_lines || []).map((sm) => `<option value="${esc(pc.id)}|${esc(sm.id)}">${esc(pc.name)} / ${esc(sm.name)} (${esc(sm.id)})</option>`)).join("")}</select></label>
          <div class="tm-row-toggle"><label for="sew-reverse">Reverse seam B</label><input class="spectrum-Checkbox-input tm-checkbox-input" type="checkbox" id="sew-reverse"></div>
        </div>
        <div class="tm-seam-preview" id="sew-preview" role="status">Pick a seam line on both pieces to see the lengths before sewing.</div>
        <label class="tm-edit-field"><span>Who absorbs the difference?</span><select class="spectrum-Picker-input" id="sew-ease">
          <option value="">Not chosen</option>
          <option value="a_ease">A seam: ease</option>
          <option value="a_gather">A seam: gathering</option>
          <option value="b_ease">B seam: ease</option>
          <option value="b_gather">B seam: gathering</option>
        </select></label>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-sew-seams" type="button">Sew seams</button>
        </div>
        <div class="tm-subhead">Blank piece</div>
        <p class="tm-section-note">Draw a plain rectangular piece from scratch through <code>muslin_core::edit::add_blank_piece</code>. It becomes a normal four-segment piece you can edit, name and save.</p>
        <div class="tm-blank-grid">
          <label class="tm-edit-field"><span>Piece id</span><input class="spectrum-TextField-input" type="text" id="blank-id" value="pocket"></label>
          <label class="tm-edit-field"><span>Name</span><input class="spectrum-TextField-input" type="text" id="blank-name" value="Pocket"></label>
          <label class="tm-edit-field"><span>Width (mm)</span><input class="spectrum-NumberField-input" type="number" id="blank-w" min="5" step="5" value="120"></label>
          <label class="tm-edit-field"><span>Height (mm)</span><input class="spectrum-NumberField-input" type="number" id="blank-h" min="5" step="5" value="160"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-blank-piece" type="button">Add blank piece</button>
        </div>
        <div class="tm-subhead">Trims (button, zipper, piping)</div>
        <p class="tm-section-note">Place a trim on a seam line or internal line through <code>muslin_core::edit::add_trim</code>; remove it, fasten a button through a buttonhole, or open a zipper. The material is any of the 20 <code>muslin_core</code> fabric presets; the controls for a kind appear only when it applies.</p>
        ${rowSelect("edit-trim", "Trim", pickOption(piece ? (state.pattern.trims || []).filter((tr) => tr.piece === piece.id) : [], state.editSel.trim, "id"), (piece ? (state.pattern.trims || []).filter((tr) => tr.piece === piece.id) : []).map((tr) => [tr.id, `${tr.name} (${tr.id}) · ${tr.kind}${tr.material ? " · " + tr.material : ""} on ${tr.line ? "line " + tr.line : "seam " + tr.seam}${tr.buttonhole ? " · " + tr.buttonhole + (tr.fastened ? " fastened" : " unfastened") : ""}${tr.kind === "zipper" ? " · open " + Number(tr.open_fraction || 0).toFixed(2) : ""}`]))}
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Kind</span><select class="spectrum-Picker-input" id="trim-kind"><option value="button">button</option><option value="zipper">zipper</option><option value="piping">piping</option></select></label>
          <label class="tm-edit-field"><span>Attach to</span><select class="spectrum-Picker-input" id="trim-attach"><option value="seam">seam line</option><option value="line">internal line</option></select></label>
          <label class="tm-edit-field"><span>Seam line</span><select class="spectrum-Picker-input" id="trim-seam">${(piece ? (piece.seam_lines || []) : []).map((sm) => `<option value="${esc(sm.id)}">${esc(sm.name)} (${esc(sm.id)})</option>`).join("")}</select></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Internal line</span><select class="spectrum-Picker-input" id="trim-line">${(piece ? (piece.internal_lines || []) : []).map((ln) => `<option value="${esc(ln.id)}">${esc(ln.name || ln.id)} (${esc(ln.id)})</option>`).join("")}</select></label>
          <label class="tm-edit-field"><span>Spacing (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-spacing" step="1" min="0.5" value="60"></label>
          <label class="tm-edit-field"><span>Size (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-size" step="1" min="0.5" value="18"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Offset (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-offset" step="0.5" value="0"></label>
          <label class="tm-edit-field"><span>Start (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-start" step="1" min="0" value="0"></label>
          <label class="tm-edit-field" id="trim-material-field"><span>Material</span><select class="spectrum-Picker-input" id="trim-material">${FABRICS.map(([id, label]) => `<option value="${esc(id)}">${esc(label)}</option>`).join("")}</select></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field" id="trim-open-field" hidden><span>Zipper open (0–1)</span><input class="spectrum-NumberField-input" type="number" id="trim-open" step="0.05" min="0" max="1" value="0.35"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-trim" type="button">Add trim</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-trim" type="button">Remove trim</button>
        </div>
        ${selTrim ? `
        <div class="tm-subhead">Edit selected trim</div>
        <p class="tm-section-note">Update <code>${esc(selTrim.id)}</code> in place through <code>muslin_core::edit::set_trim</code>; the core validates spacing, size, material, placement and the buttonhole link. The material is stored in the pattern, saved in <code>.muslin</code> and used for the trim material and its base colour in glTF/GLB export; the 2D and 3D views paint each trim in that base colour (2D sRGB, 3D lit with the cloth shader; no texture or sheen; very light presets can look near-white). In the 2D view, drag the trim's ring handle to move its start along the attached edge and its offset from the edge; drag a buttonhole's ring handle to move its centre.</p>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Name</span><input class="spectrum-TextField-input" type="text" id="trim-edit-name" value="${esc(selTrim.name)}"></label>
          <label class="tm-edit-field"><span>Kind</span><select class="spectrum-Picker-input" id="trim-edit-kind">${opt("button", selTrim.kind, "button")}${opt("zipper", selTrim.kind, "zipper")}${opt("piping", selTrim.kind, "piping")}</select></label>
          <label class="tm-edit-field"><span>Attach to</span><select class="spectrum-Picker-input" id="trim-edit-attach">${opt("seam", selTrim.attachment === "seam" ? "seam" : "line", "seam line")}${opt("line", selTrim.attachment === "internal_line" ? "line" : "seam", "internal line")}</select></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Seam line</span><select class="spectrum-Picker-input" id="trim-edit-seam">${((pieceById(selTrim.piece) || {}).seam_lines || []).map((sm) => opt(sm.id, selTrim.seam || "", sm.name + " (" + sm.id + ")")).join("")}</select></label>
          <label class="tm-edit-field"><span>Internal line</span><select class="spectrum-Picker-input" id="trim-edit-line">${((pieceById(selTrim.piece) || {}).internal_lines || []).map((ln) => opt(ln.id, selTrim.line || "", (ln.name || ln.id) + " (" + ln.id + ")")).join("")}</select></label>
          <label class="tm-edit-field"><span>Spacing (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-edit-spacing" step="1" min="0.5" value="${Number(selTrim.spacing_mm)}"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Size (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-edit-size" step="1" min="0.5" value="${Number(selTrim.size_mm)}"></label>
          <label class="tm-edit-field"><span>Offset (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-edit-offset" step="0.5" value="${Number(selTrim.offset_mm)}"></label>
          <label class="tm-edit-field"><span>Start (mm)</span><input class="spectrum-NumberField-input" type="number" id="trim-edit-start" step="1" min="0" value="${Number(selTrim.start_mm)}"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Material</span><select class="spectrum-Picker-input" id="trim-edit-material">${FABRICS.map(([id, label]) => opt(id, selTrim.material || "cotton_poplin", label)).join("")}</select></label>
          ${selTrim.kind === "button" ? `<label class="tm-edit-field"><span>Buttonhole</span><select class="spectrum-Picker-input" id="trim-buttonhole"><option value="">(none)</option>${(state.pattern ? (state.pattern.buttonholes || []) : []).map((h) => opt(h.id, selTrim.buttonhole || "", h.id + " · " + h.piece)).join("")}</select></label>` : ""}
          ${selTrim.kind === "zipper" ? `<label class="tm-edit-field"><span>Zipper open (0–1)</span><input class="spectrum-NumberField-input" type="number" id="trim-edit-open" step="0.05" min="0" max="1" value="${Number(selTrim.open_fraction || 0)}"></label>` : ""}
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-update-trim" type="button">Update trim</button>
          ${selTrim.kind === "button" ? `<button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-fasten-button" type="button">Fasten button</button><button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-unfasten-button" type="button">Unfasten button</button>` : ""}
          ${selTrim.kind === "zipper" ? `<button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-set-zipper" type="button">Set zipper open</button>` : ""}
        </div>` : ""}
        <div class="tm-subhead">Buttonholes</div>
        ${rowSelect("edit-buttonhole", "Buttonhole", pickOption(state.pattern ? (state.pattern.buttonholes || []) : [], state.editSel.buttonhole, "id"), (state.pattern ? (state.pattern.buttonholes || []) : []).map((h) => [h.id, `${h.id} · ${h.piece} at ${xy(h.at).map((v) => v.toFixed(0)).join(", ")} mm · ${Number(h.length_mm).toFixed(0)} mm @ ${Number(h.angle_deg).toFixed(0)}°`]))}
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>X (mm)</span><input class="spectrum-NumberField-input" type="number" id="btn-hole-x" step="1" value="${piece ? ((pieceBounds(piece).minX + pieceBounds(piece).maxX) / 2).toFixed(1) : "0"}"></label>
          <label class="tm-edit-field"><span>Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="btn-hole-y" step="1" value="${piece ? ((pieceBounds(piece).minY + pieceBounds(piece).maxY) / 2).toFixed(1) : "0"}"></label>
          <label class="tm-edit-field"><span>Angle (deg)</span><input class="spectrum-NumberField-input" type="number" id="btn-hole-angle" step="5" value="0"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Length (mm)</span><input class="spectrum-NumberField-input" type="number" id="btn-hole-length" step="1" min="1" value="18"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-buttonhole" type="button">Add buttonhole</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-buttonhole" type="button">Remove buttonhole</button>
        </div>
        ${selHole ? `
        <div class="tm-subhead">Edit selected buttonhole</div>
        <p class="tm-section-note">Update <code>${esc(selHole.id)}</code> through <code>muslin_core::edit::set_buttonhole</code>; the core validates the piece, centre, angle and length.</p>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Piece</span><select class="spectrum-Picker-input" id="hole-edit-piece">${pieces.map((pc) => opt(pc.id, selHole.piece, pc.name + " (" + pc.id + ")")).join("")}</select></label>
          <label class="tm-edit-field"><span>X (mm)</span><input class="spectrum-NumberField-input" type="number" id="hole-edit-x" step="1" value="${xy(selHole.at)[0].toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="hole-edit-y" step="1" value="${xy(selHole.at)[1].toFixed(1)}"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Angle (deg)</span><input class="spectrum-NumberField-input" type="number" id="hole-edit-angle" step="5" value="${Number(selHole.angle_deg)}"></label>
          <label class="tm-edit-field"><span>Length (mm)</span><input class="spectrum-NumberField-input" type="number" id="hole-edit-length" step="1" min="1" value="${Number(selHole.length_mm)}"></label>
          <label class="tm-edit-field"><span>Name</span><input class="spectrum-TextField-input" type="text" id="hole-edit-name" value="${esc(selHole.name)}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-update-buttonhole" type="button">Update buttonhole</button>
        </div>` : ""}
        <div class="tm-subhead">Pins</div>
        <p class="tm-section-note">Pin a seam line or a point on the current piece through <code>muslin_core::edit::add_pin</code>; remove a pin group again. Pinned particles hold the cloth from the first simulation step.</p>
        ${rowSelect("edit-pin", "Pin group", pickOption(state.pattern ? (state.pattern.pins || []) : [], state.editSel.pin, "id"), (state.pattern ? (state.pattern.pins || []) : []).map((pin) => [pin.id, `${pin.id} · ${pin.piece} · ${pin.target.kind === "seam" ? "seam " + pin.target.seam : "point " + xy(pin.target.at).map((v) => v.toFixed(0)).join(", ") + " mm"}${pin.release_step != null ? " · release " + pin.release_step : ""}`]))}
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Target</span><select class="spectrum-Picker-input" id="pin-target"><option value="seam">seam line</option><option value="point">point</option></select></label>
          <label class="tm-edit-field"><span>Seam line</span><select class="spectrum-Picker-input" id="pin-seam">${(piece ? (piece.seam_lines || []) : []).map((sm) => `<option value="${esc(sm.id)}">${esc(sm.name)} (${esc(sm.id)})</option>`).join("")}</select></label>
          <label class="tm-edit-field"><span>Release step</span><input class="spectrum-NumberField-input" type="number" id="pin-release" step="1" min="1" placeholder="never"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Point X (mm)</span><input class="spectrum-NumberField-input" type="number" id="pin-x" step="1" value="${piece ? ((pieceBounds(piece).minX + pieceBounds(piece).maxX) / 2).toFixed(1) : "0"}"></label>
          <label class="tm-edit-field"><span>Point Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="pin-y" step="1" value="${piece ? ((pieceBounds(piece).minY + pieceBounds(piece).maxY) / 2).toFixed(1) : "0"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-pin" type="button">Add pin group</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-pin" type="button">Remove pin group</button>
        </div>
        ${selPin ? `
        <div class="tm-subhead">Edit selected pin group</div>
        <p class="tm-section-note">Change <code>${esc(selPin.id)}</code> through <code>muslin_core::edit::set_pin</code>; the core validates the piece, seam or point target and the release step.</p>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Target</span><select class="spectrum-Picker-input" id="pin-edit-target">${opt("seam", selPin.target.kind, "seam line")}${opt("point", selPin.target.kind, "point")}</select></label>
          <label class="tm-edit-field"><span>Seam line</span><select class="spectrum-Picker-input" id="pin-edit-seam">${pieces.flatMap((pc) => (pc.seam_lines || []).map((sm) => opt(pc.id + "|" + sm.id, selPin.target.kind === "seam" ? selPin.piece + "|" + selPin.target.seam : "", pc.id + " / " + sm.name + " (" + sm.id + ")"))).join("")}</select></label>
          <label class="tm-edit-field"><span>Release step</span><input class="spectrum-NumberField-input" type="number" id="pin-edit-release" step="1" min="1" placeholder="never" value="${selPin.release_step != null ? selPin.release_step : ""}"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Point X (mm)</span><input class="spectrum-NumberField-input" type="number" id="pin-edit-x" step="1" value="${Number(pinTargetAt[0]).toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Point Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="pin-edit-y" step="1" value="${Number(pinTargetAt[1]).toFixed(1)}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-update-pin" type="button">Update pin group</button>
        </div>` : ""}
        <div class="tm-subhead">Tacks</div>
        <p class="tm-section-note">Tack the centre of the current piece to a point, a line, or a whole outline edge or seam line on another piece through <code>muslin_core::edit::add_tack</code>; remove a tack again. A line-target tack stays a line when you edit it.</p>
        ${rowSelect("edit-tack", "Tack", pickOption(state.pattern ? (state.pattern.tacks || []) : [], state.editSel.tack, "id"), (state.pattern ? (state.pattern.tacks || []) : []).map((tk) => [tk.id, `${tk.name} (${tk.id}) · ${tk.piece_a} → ${tk.target.kind === "point" ? "point on " + tk.target.piece : tk.target.kind === "line" ? "line on " + tk.target.piece : "edge " + (tk.target.seam ? "seam " + tk.target.seam : "segment " + tk.target.segment) + " on " + tk.target.piece}${tk.release_step != null ? " · release " + tk.release_step : ""}`]))}
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Target kind</span><select class="spectrum-Picker-input" id="tack-target-kind"><option value="point">point</option><option value="line">line (start + end)</option><option value="edge_segment">edge (outline segment)</option><option value="edge_seam">whole seam line</option></select></label>
          <label class="tm-edit-field"><span>Target piece</span><select class="spectrum-Picker-input" id="tack-piece">${(state.pattern ? state.pattern.pieces : []).filter((pc) => !piece || pc.id !== piece.id).map((pc) => `<option value="${esc(pc.id)}">${esc(pc.name)} (${esc(pc.id)})</option>`).join("")}</select></label>
          <label class="tm-edit-field"><span>Release step</span><input class="spectrum-NumberField-input" type="number" id="tack-release" step="1" min="1" placeholder="never"></label>
        </div>
        <div class="tm-edit-row3" id="tack-point-fields">
          <label class="tm-edit-field"><span>Target X (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-x" step="1" value="0"></label>
          <label class="tm-edit-field"><span>Target Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-y" step="1" value="0"></label>
        </div>
        <div class="tm-edit-row3" id="tack-line-fields" hidden>
          <label class="tm-edit-field"><span>Line X1 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-line-x1" step="1" value="0"></label>
          <label class="tm-edit-field"><span>Line Y1 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-line-y1" step="1" value="0"></label>
          <label class="tm-edit-field"><span>Line X2 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-line-x2" step="1" value="0"></label>
          <label class="tm-edit-field"><span>Line Y2 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-line-y2" step="1" value="0"></label>
        </div>
        <div class="tm-edit-row3" id="tack-edge-fields" hidden>
          <label class="tm-edit-field"><span>Outline edge / seam line</span><select class="spectrum-Picker-input" id="tack-edge-id">${tackEdgeChoices(pieces, piece ? piece.id : null).map(([v, l]) => `<option value="${esc(v)}">${esc(l)}</option>`).join("")}</select></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-add-tack" type="button">Add tack</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-remove-tack" type="button">Remove tack</button>
        </div>
        ${selTack ? `
        <div class="tm-subhead">Edit selected tack</div>
        <p class="tm-section-note">Update <code>${esc(selTack.id)}</code> through <code>muslin_core::edit::set_tack</code>. A line-target tack stays a line (start and end fields); an edge target follows a whole outline segment or seam line of the target piece through <code>TackTarget::Edge</code>.</p>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>From piece</span><select class="spectrum-Picker-input" id="tack-edit-piece-a">${pieces.map((pc) => opt(pc.id, selTack.piece_a, pc.name + " (" + pc.id + ")")).join("")}</select></label>
          <label class="tm-edit-field"><span>From X (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-ax" step="1" value="${xy(selTack.at_a)[0].toFixed(1)}"></label>
          <label class="tm-edit-field"><span>From Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-ay" step="1" value="${xy(selTack.at_a)[1].toFixed(1)}"></label>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Target kind</span><select class="spectrum-Picker-input" id="tack-edit-target-kind">${opt("point", tackEditKind, "point")}${opt("line", tackEditKind, "line (start + end)")}${opt("edge_segment", tackEditKind, "edge (outline segment)")}${opt("edge_seam", tackEditKind, "whole seam line")}</select></label>
          <label class="tm-edit-field"><span>Target piece</span><select class="spectrum-Picker-input" id="tack-edit-piece-b">${pieces.map((pc) => opt(pc.id, selTack.target.piece, pc.name + " (" + pc.id + ")")).join("")}</select></label>
          <label class="tm-edit-field"><span>Release step</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-release" step="1" min="1" placeholder="never" value="${selTack.release_step != null ? selTack.release_step : ""}"></label>
        </div>
        <div class="tm-edit-row3" id="tack-edit-point-fields"${tackEditKind === "point" ? "" : " hidden"}>
          <label class="tm-edit-field"><span>Target X (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-x" step="1" value="${Number(tackTargetAt[0]).toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Target Y (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-y" step="1" value="${Number(tackTargetAt[1]).toFixed(1)}"></label>
        </div>
        <div class="tm-edit-row3" id="tack-edit-line-fields"${tackEditKind === "line" ? "" : " hidden"}>
          <label class="tm-edit-field"><span>Line X1 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-lx1" step="1" value="${Number(tackEditLine[0][0]).toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Line Y1 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-ly1" step="1" value="${Number(tackEditLine[0][1]).toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Line X2 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-lx2" step="1" value="${Number(tackEditLine[1][0]).toFixed(1)}"></label>
          <label class="tm-edit-field"><span>Line Y2 (mm)</span><input class="spectrum-NumberField-input" type="number" id="tack-edit-ly2" step="1" value="${Number(tackEditLine[1][1]).toFixed(1)}"></label>
        </div>
        <div class="tm-edit-row3" id="tack-edit-edge-fields"${tackEditKind === "edge_segment" || tackEditKind === "edge_seam" ? "" : " hidden"}>
          <label class="tm-edit-field"><span>Outline edge / seam line</span><select class="spectrum-Picker-input" id="tack-edit-edge-id">${tackEdgeChoices(pieces, null).map(([v, l]) => opt(v, tackEditEdgeKey, l)).join("")}</select></label>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-update-tack" type="button">Update tack</button>
        </div>` : ""}
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="image"></span> UV seam and packing editor</button>
        <p class="tm-section-note">Build a seam-aware UV layout from the last simulation through <code>muslin_core::uv_edit::UvEditDocument</code>, click near a triangle edge to mark or unmark a seam, transform an island, repack, undo and redo. The edit is stored in <code>Pattern::uv_edit</code> and saved in <code>.muslin</code>. OBJ (final pose and animation frames), glTF, GLB, FBX and textured exports use the manual UV layout when a saved UV edit is present (and the pattern still matches the simulated mesh). Manual UV edits are carried through decimation and remesh: the mesh-density controls in the Export panel apply the core's QEM decimation/uniform remesh with the manual UVs interpolated and report UV distortion.</p>
        <div class="tm-uv-note" id="uv-note">${
          state.uv
            ? `${state.uv.islandCount} island(s) · ${(state.uv.manualSeams || []).length} manual seam(s) · stretch max ${Number(state.uv.stats.stretch_error_max || 0).toFixed(3)} · ${state.uv.overlap ? (state.uv.overlap.overlap_free ? "overlap-free" : `${state.uv.overlap.overlapping_pairs} overlapping pair(s)`) : "overlap n/a"} · UV undo ${state.uv.undoDepth} / redo ${state.uv.redoDepth}`
            : "No UV layout yet. Run a simulation first."
        }</div>
        <canvas class="tm-uv-canvas" id="uv-canvas" width="320" height="320" aria-label="UV atlas"></canvas>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-uv-new" type="button"${state.result ? "" : " disabled"}>Build UV layout</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-restore" type="button"${state.result && state.pattern && state.pattern.uv_edit ? "" : " disabled"}>Restore saved UV edit</button>
        </div>
        ${state.uv ? `
        ${rowSelect("uv-island", "Island", String(state.uvIsland), (state.uv.islands || []).map((isl, idx) => [String(idx), `island ${idx} · piece ${isl.piece} · ${isl.triangle_count} tri · ${isl.flatten}`]))}
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Move dU</span><input class="spectrum-NumberField-input" type="number" id="uv-du" step="0.02" value="0.04"></label>
          <label class="tm-edit-field"><span>Move dV</span><input class="spectrum-NumberField-input" type="number" id="uv-dv" step="0.02" value="0"></label>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-move" type="button">Move island</button>
        </div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Rotate (deg)</span><input class="spectrum-NumberField-input" type="number" id="uv-rot" step="5" value="15"></label>
          <label class="tm-edit-field"><span>Scale factor</span><input class="spectrum-NumberField-input" type="number" id="uv-scale" step="0.1" value="0.9"></label>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-rotate" type="button">Rotate</button>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-scale" type="button">Scale island</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-repack" type="button">Repack</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-undo" type="button">UV undo</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-uv-redo" type="button">UV redo</button>
        </div>` : ""}
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="gear"></span> Solver settings</button>
        ${rowRange("sim-steps", "Steps", state.steps, 10, 300, 10, "time steps")}
        ${rowRange("sim-spacing", "Mesh spacing (mm)", state.spacingMm, 20, 80, 5, "target particle spacing")}
        ${rowRange("sim-substeps", "Substeps", state.substeps, 1, 4, 1, "per step")}
        ${rowRange("sim-iterations", "Constraint iterations", state.iterations, 1, 12, 1, "per substep")}
        ${rowRange("sim-wind", "Wind speed (m/s)", state.windSpeedMS, 0, 10, 0.5)}
        <div class="tm-row-toggle"><label for="sim-self">Self-collision</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="sim-self"${state.selfCollision ? " checked" : ""}></div>
        <p class="tm-section-note" id="sim-cap-warning" hidden></p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-run-panel" type="button"><span data-icon="play"></span> Run simulation</button>
        </div>
        <p class="tm-section-note">The button times the whole <code>simulate</code> call in WebAssembly and shows the real step count, particle count, triangle count and wall time the core returns.</p>
      </div>`;
    $("sim-template").addEventListener("change", async (ev) => {
      state.template = ev.target.value;
      state.avatar = currentTemplateInfo().avatar;
      await loadPattern();
      renderPanel();
    });
    $("sim-fabric").addEventListener("change", (ev) => {
      state.fabric = ev.target.value;
      syncSwatchActive();
      drawPreviews();
      refreshFabricPreview();
      scheduleCapWarning();
    });
    for (const sw of document.querySelectorAll(".tm-swatch")) {
      sw.addEventListener("click", () => {
        state.fabric = sw.dataset.fabric;
        const fab = $("sim-fabric");
        if (fab) fab.value = state.fabric;
        syncSwatchActive();
        updateStatus();
        drawPreviews();
        refreshFabricPreview();
        scheduleCapWarning();
      });
    }
    $("fabric-preview-pattern").addEventListener("change", (ev) => {
      state.fabricPattern = ev.target.value;
      refreshFabricPreview();
    });
    $("sim-body-size").addEventListener("change", (ev) => { state.bodySize = ev.target.value; scheduleCapWarning(); });
    $("sim-body-pose").addEventListener("change", (ev) => { state.bodyPose = ev.target.value; scheduleCapWarning(); });
    $("sim-body-motion").addEventListener("change", (ev) => {
      state.bodyMotion = ev.target.value;
      if (state.bodyMotion !== "none") {
        state.avatar = true;
        const av = $("sim-avatar");
        if (av) av.checked = true;
      }
      renderPanel();
    });
    $("sim-motion-cycles").addEventListener("change", (ev) => {
      state.bodyMotionCycles = Math.max(1, Math.min(100, Math.round(Number(ev.target.value) || 1)));
      ev.target.value = String(state.bodyMotionCycles);
    });
    $("sim-rig").addEventListener("change", (ev) => { state.rigAnimation = ev.target.checked; });
    bindRigEditor();
    const clipSel = $("avatar-clip");
    if (clipSel) {
      clipSel.addEventListener("change", (ev) => {
        try {
          const imported = state.engine.avatarClip(ev.target.value);
          state.importedAvatar = imported.avatar;
          state.importedAvatarSummary = { ...imported.summary, clips: imported.summary.clips || [] };
          state.avatar = true;
          setMessage(`Selected glTF clip "${imported.summary.clip || ev.target.value}" (${Number(imported.summary.durationS || 0).toFixed(2)} s, ${imported.summary.clips.length} clip(s) in the file). Run the simulation to drape over it.`);
          renderPanel();
        } catch (err) {
          setMessage(String(err.message || err), true);
        }
      });
    }
    $("avatar-file").addEventListener("change", async (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (!file) return;
      try {
        const bytes = new Uint8Array(await file.arrayBuffer());
        const imported = state.engine.avatarImport(bytes);
        state.importedAvatar = imported.avatar;
        state.importedAvatarSummary = { ...imported.summary, clips: imported.summary.clips || [] };
        state.avatar = true;
        renderPanel();
        setMessage(`Imported ${imported.summary.name}: ${imported.summary.vertices.toLocaleString("en-US")} vertices, ${imported.summary.triangles.toLocaleString("en-US")} triangles (${imported.summary.sourceFormat}). Run the simulation to drape over it.`);
      } catch (err) {
        setMessage(String(err.message || err), true);
      }
    });
    $("btn-avatar-clear").addEventListener("click", () => {
      try { state.engine.avatarClear(); } catch (e) {}
      state.importedAvatar = null;
      state.importedAvatarSummary = null;
      renderPanel();
      setMessage("Removed the imported avatar; the next run uses the parametric mannequin.");
    });
    $("sim-avatar").addEventListener("change", (ev) => { state.avatar = ev.target.checked; scheduleCapWarning(); });
    $("sim-self").addEventListener("change", (ev) => { state.selfCollision = ev.target.checked; scheduleCapWarning(); });
    bindRange("sim-steps", state, "steps", scheduleCapWarning);
    bindRange("sim-spacing", state, "spacingMm", scheduleCapWarning);
    bindRange("sim-substeps", state, "substeps", scheduleCapWarning);
    bindRange("sim-iterations", state, "iterations", scheduleCapWarning);
    bindRange("sim-wind", state, "windSpeedMS", scheduleCapWarning);
    $("btn-run-panel").addEventListener("click", () => runSimulation());
    scheduleCapWarning();
    $("edit-piece").addEventListener("change", (ev) => {
      state.edit = { piece: ev.target.value, point: "start" };
      ensureEditSelection();
      renderPanel();
      if (state.view === "2d") drawPattern();
    });
    $("edit-point").addEventListener("change", (ev) => {
      state.edit = { piece: state.edit.piece, point: ev.target.value };
      renderPanel();
      if (state.view === "2d") drawPattern();
    });
    $("btn-apply-point").addEventListener("click", () => applyPointEdit());
    $("edit-x").addEventListener("keydown", (ev) => { if (ev.key === "Enter") applyPointEdit(); });
    $("edit-y").addEventListener("keydown", (ev) => { if (ev.key === "Enter") applyPointEdit(); });
    $("btn-undo-edit").addEventListener("click", () => doUndoRedo("undo"));
    $("btn-redo-edit").addEventListener("click", () => doUndoRedo("redo"));
    $("btn-sel-clear").addEventListener("click", () => { state.selection = []; renderPanel(); if (state.view === "2d") drawPattern(); });
    $("btn-sel-delete").addEventListener("click", () => deleteSelection());
    $("btn-sel-rotate").addEventListener("click", () => rotateSelection(90));
    $("btn-grade").addEventListener("click", () => applyGrade());
    const bindSel = (id, key, rerender = true) => {
      const el = $(id);
      if (!el) return;
      el.addEventListener("change", (ev) => {
        state.editSel[key] = ev.target.value;
        if (rerender) renderPanel();
        if (state.view === "2d") drawPattern();
      });
    };
    bindSel("edit-seam", "seam");
    bindSel("edit-seam-segment", "segment");
    bindSel("edit-dart", "dart");
    bindSel("edit-notch", "notch");
    bindSel("edit-pleat", "pleat");
    bindSel("edit-notch-segment", "segment");
    bindSel("edit-sewing", "sewing");
    bindSel("sa-segment", "segment");
    $("btn-rename-piece").addEventListener("click", () => renameSelectedPiece());
    $("btn-duplicate-piece").addEventListener("click", () => duplicateSelectedPiece());
    $("btn-mirror-piece").addEventListener("click", () => mirrorSelectedPiece());
    $("btn-remove-piece").addEventListener("click", () => removeSelectedPiece());
    $("btn-grade-set").addEventListener("click", () => gradeAllSizes());
    $("btn-split-point").addEventListener("click", () => splitSelectedPoint());
    $("btn-remove-point").addEventListener("click", () => removeSelectedPoint());
    $("btn-add-seam").addEventListener("click", () => addSeamLine());
    $("btn-remove-seam").addEventListener("click", () => removeSelectedSeamLine());
    $("btn-dart-intake").addEventListener("click", () => applyDartIntake());
    $("btn-add-dart").addEventListener("click", () => addDartAtCentre());
    $("btn-remove-dart").addEventListener("click", () => removeSelectedDart());
    $("btn-add-notch").addEventListener("click", () => addNotchOnSegment());
    $("btn-remove-notch").addEventListener("click", () => removeSelectedNotch());
    $("btn-resize-pleat").addEventListener("click", () => applyPleatResize());
    $("btn-add-pleat").addEventListener("click", () => addPleatAtCentre());
    $("btn-remove-pleat").addEventListener("click", () => removeSelectedPleat());
    $("btn-rotate-dart").addEventListener("click", () => rotateSelectedDart());
    $("btn-move-dart").addEventListener("click", () => moveSelectedDart());
    $("btn-transfer-dart").addEventListener("click", () => transferSelectedDart());
    $("btn-set-piece-allowance").addEventListener("click", () => applySeamAllowance(false));
    $("btn-set-edge-allowance").addEventListener("click", () => applySeamAllowance(true));
    $("btn-sew-seams").addEventListener("click", () => sewSeamsAction());
    $("btn-remove-sewing").addEventListener("click", () => removeSelectedSewing());
    $("sew-seam-a").addEventListener("change", () => updateSewPreview());
    $("sew-seam-b").addEventListener("change", () => updateSewPreview());
    $("sew-ease").addEventListener("change", () => updateSewPreview());
    $("sew-reverse").addEventListener("change", () => updateSewPreview());
    updateSewPreview();
    $("btn-add-blank-piece").addEventListener("click", () => addBlankPiece());
    bindSel("edit-trim", "trim");
    bindSel("edit-buttonhole", "buttonhole");
    bindSel("edit-pin", "pin");
    bindSel("edit-tack", "tack");
    $("btn-add-trim").addEventListener("click", () => addTrimAction());
    $("btn-remove-trim").addEventListener("click", () => removeSelectedTrim());
    $("trim-kind").addEventListener("change", syncTrimKindFields);
    syncTrimKindFields();
    const editTrimKind = $("trim-edit-kind");
    if (editTrimKind) editTrimKind.addEventListener("change", () => renderPanel());
    const wireClick = (id, fn) => { const el = $(id); if (el) el.addEventListener("click", fn); };
    wireClick("btn-fasten-button", () => fastenSelectedButton(true));
    wireClick("btn-unfasten-button", () => fastenSelectedButton(false));
    wireClick("btn-set-zipper", () => setSelectedZipper());
    $("btn-add-buttonhole").addEventListener("click", () => addButtonholeAction());
    $("btn-remove-buttonhole").addEventListener("click", () => removeSelectedButtonhole());
    $("btn-add-pin").addEventListener("click", () => addPinAction());
    $("btn-remove-pin").addEventListener("click", () => removeSelectedPin());
    $("btn-add-tack").addEventListener("click", () => addTackAction());
    $("btn-remove-tack").addEventListener("click", () => removeSelectedTack());
    const tackKindSel = $("tack-target-kind");
    if (tackKindSel) { tackKindSel.addEventListener("change", syncTackKindFields); syncTackKindFields(); }
    const tackEditKindSel = $("tack-edit-target-kind");
    if (tackEditKindSel) { tackEditKindSel.addEventListener("change", syncTackEditKindFields); syncTackEditKindFields(); }
    const wireUpdate = (id, fn) => { const el = $(id); if (el) el.addEventListener("click", fn); };
    wireUpdate("btn-update-trim", () => updateSelectedTrim());
    wireUpdate("btn-update-buttonhole", () => updateSelectedButtonhole());
    wireUpdate("btn-update-pin", () => updateSelectedPin());
    wireUpdate("btn-update-tack", () => updateSelectedTack());
    $("btn-uv-new").addEventListener("click", () => uvNew());
    $("btn-uv-restore").addEventListener("click", () => uvRestore());
    const bindUv = (id, fn) => { const el = $(id); if (el) el.addEventListener("click", fn); };
    bindUv("btn-uv-move", () => uvIslandOp("move", { du: Number($("uv-du").value), dv: Number($("uv-dv").value) }, "UV move"));
    bindUv("btn-uv-rotate", () => uvIslandOp("rotate", { degrees: Number($("uv-rot").value) }, "UV rotate"));
    bindUv("btn-uv-scale", () => uvIslandOp("scale", { factor: Number($("uv-scale").value) }, "UV scale"));
    bindUv("btn-uv-repack", () => uvAction({ op: "repack" }, "UV repack"));
    bindUv("btn-uv-undo", () => uvAction({ op: "undo" }, "UV undo"));
    bindUv("btn-uv-redo", () => uvAction({ op: "redo" }, "UV redo"));
    const uvIslandSel = $("uv-island");
    if (uvIslandSel) uvIslandSel.addEventListener("change", (ev) => { state.uvIsland = Number(ev.target.value) || 0; drawUvCanvas(); });
    $("btn-save-muslin").addEventListener("click", () => saveMuslinFile());
    $("file-muslin").addEventListener("change", (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (file) openMuslinFile(file);
    });
    const filePattern = $("file-pattern");
    if (filePattern) filePattern.addEventListener("change", (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (file) importPatternFile(file);
    });
    drawUvCanvas();
    return;
  }

  if (panel === "results") {
    const r = state.result;
    const s = r ? r.summary || {} : null;
    const num = (v, d = 2) => (typeof v === "number" ? v.toFixed(d) : "—");
    body.innerHTML = r ? `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="table"></span> Last simulation</button>
        <p class="tm-section-note">Returned by <code>muslin_core::sim::simulate</code> and its <code>SimulationSummary</code>.</p>
        ${Table({ id: "results-table", columns: ["Metric", { label: "Value", numeric: true }], rows: [["Pattern", `${esc(r.patternName)} (${esc(r.template)})`], ["Solver", `${esc(r.solver)} (PBD cloth)`], ["Steps", String(r.steps)], ["Wall time (wasm)", `${state.wallMs.toFixed(1)} ms`], ["Particles", Number(r.particles).toLocaleString("en-US")], ["Triangles", Number(r.triangles).toLocaleString("en-US")], ["Stretch constraints", String(s.stretch_constraint_count ?? "—")], ["Stitch gap max / mean", `${num(s.stitch_gap_max_mm, 2)} / ${num(s.stitch_gap_mean_mm, 2)} mm`], ["Cloth area", `${num(s.total_area_m2, 3)} m²`], ["Fabric mass", `${num(s.fabric_mass_kg, 3)} kg`]] })}
        <dl class="tm-kv">
          <dt>Pattern</dt><dd>${esc(r.patternName)} (${esc(r.template)})</dd>
          <dt>Solver</dt><dd>${esc(r.solver)} (PBD cloth)</dd>
          <dt>Core version</dt><dd>${esc(r.coreVersion)}</dd>
          <dt>Steps</dt><dd>${r.steps}</dd>
          <dt>Simulated time</dt><dd>${num(r.simulatedTimeS, 3)} s</dd>
          <dt>Wall time (wasm)</dt><dd>${state.wallMs.toFixed(1)} ms</dd>
          <dt>Wall time per step</dt><dd>${(state.wallMs / Math.max(1, r.steps)).toFixed(2)} ms</dd>
          <dt>Particles</dt><dd>${Number(r.particles).toLocaleString("en-US")}</dd>
          <dt>Triangles</dt><dd>${Number(r.triangles).toLocaleString("en-US")}</dd>
          <dt>Pieces</dt><dd>${r.pieces}</dd>
          <dt>Pinned particles</dt><dd>${s.pinned_particle_count ?? "—"}</dd>
          <dt>Stretch constraints</dt><dd>${s.stretch_constraint_count ?? "—"}</dd>
          <dt>Bend constraints</dt><dd>${s.bend_constraint_count ?? "—"}</dd>
          <dt>Stitch constraints</dt><dd>${s.stitch_constraint_count ?? "—"}</dd>
          <dt>Sewing relations</dt><dd>${s.sewing_relation_count ?? "—"}</dd>
          <dt>Cloth area</dt><dd>${num(s.total_area_m2, 3)} m²</dd>
          <dt>Fabric mass</dt><dd>${num(s.fabric_mass_kg, 3)} kg</dd>
          <dt>Mean drop</dt><dd>${num(s.mean_drop_m, 4)} m</dd>
          <dt>Ground contact particles</dt><dd>${s.ground_contact_particle_count ?? "—"}</dd>
          <dt>Stretch error max / mean</dt><dd>${num(s.stretch_error_max_ratio, 4)} / ${num(s.stretch_error_mean_ratio, 4)}</dd>
          <dt>Stitch gap max / mean</dt><dd>${num(s.stitch_gap_max_mm, 2)} / ${num(s.stitch_gap_mean_mm, 2)} mm</dd>
          <dt>Max speed</dt><dd>${num(s.max_speed_m_s, 3)} m/s</dd>
          <dt>Kinetic energy</dt><dd>${num(s.kinetic_energy_j, 4)} J</dd>
        </dl>
      </div>` : `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="table"></span> No result yet</button>
        <p class="tm-section-note">Pick a template in the Pattern panel and press Run simulation. The results panel lists the real counts and errors from the core.</p>
      </div>`;
    return;
  }

  if (panel === "views") {
    body.innerHTML = `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="gear"></span> Views</button>
        <p class="tm-section-note"><strong>3D Drape</strong> draws the final cloth positions from the core in WebGL with two-sided fabric shading and an orbit camera. <strong>2D Pattern</strong> draws the pattern pieces, internal lines and labels from the pattern JSON.</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-view-3d" type="button">3D Drape</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-view-2d" type="button">2D Pattern</button>
        </div>
        <div class="tm-row-toggle"><label for="view-wire">Wireframe overlay in 3D</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="view-wire"${state.wireframe ? " checked" : ""}></div>
        <div class="tm-row-toggle"><label for="view-collision">Collision overlay in 3D</label><input class="spectrum-Switch-input tm-switch-input" type="checkbox" id="view-collision"${state.showCollision ? " checked" : ""}></div>
        <p class="tm-section-note" id="collision-readout-panel" role="status">Overlay is off.</p>
        <div class="tm-section">
          <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="image"></span> Avatar mapping preview</button>
          <div class="tm-btn-row">
            <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-map-avatar" type="button"><span data-icon="rocket"></span> Map pattern on avatar</button>
          </div>
          <p class="tm-section-note" id="map-status" role="status">Map the current 2D pattern onto the avatar with the desktop wrap placement (no solver run).</p>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-reset-cam2" type="button"><span data-icon="sync"></span> Reset camera</button>
        </div>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="info"></span> Current pattern</button>
        <dl class="tm-kv">
          <dt>Template</dt><dd>${esc(state.template)}</dd>
          <dt>Pieces</dt><dd>${state.pattern ? state.pattern.pieces.length : "—"}</dd>
          <dt>Pattern edits</dt><dd>undo ${state.undoDepth} · redo ${state.redoDepth}</dd>
          <dt>Sewing relations</dt><dd>${state.pattern && state.pattern.sewing ? state.pattern.sewing.length : "—"}</dd>
          <dt>Pins</dt><dd>${state.pattern && state.pattern.pins ? state.pattern.pins.length : "—"}</dd>
          <dt>Trims</dt><dd>${state.pattern && state.pattern.trims ? state.pattern.trims.length : "—"}</dd>
          <dt>Pleats</dt><dd>${state.pattern && state.pattern.pleats ? state.pattern.pleats.length : "—"}</dd>
          <dt>Simulation</dt><dd>${state.result ? `${state.result.steps} steps, ${state.wallMs.toFixed(0)} ms` : "not run"}</dd>
        </dl>
      </div>`;
    $("btn-view-3d").addEventListener("click", () => switchView("3d"));
    $("btn-view-2d").addEventListener("click", () => switchView("2d"));
    $("view-wire").addEventListener("change", (ev) => { state.wireframe = ev.target.checked; draw(); });
    $("view-collision").addEventListener("change", (ev) => {
      state.showCollision = ev.target.checked;
      state.collisionError = null;
      if (state.showCollision) refreshCollisionOverlay();
      draw();
    });
    collisionReadoutText();
    updateMappingStatus();
    $("btn-map-avatar").addEventListener("click", () => mapPatternOnAvatar());
    $("btn-reset-cam2").addEventListener("click", () => resetCamera());
    return;
  }

  if (panel === "share") {
    body.innerHTML = `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="link"></span> Share link (no backend)</button>
        <p class="tm-section-note">The link carries the template id and the edits you made, inside the URL fragment (<code>#pattern=v1...</code>) so the server never sees it. It does not carry the simulated mesh/drape or manual UV edits. The whole URL must be ${SHARE_LINK_MAX.toLocaleString("en-US")} characters or fewer; a longer link is refused and never truncated. The same template and edits give the same link in this browser. Press Copy link and the panel lists by name which parts of the current document the link leaves out.</p>
        <p class="tm-section-note" id="share-state">Building the link…</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-copy" type="button" disabled>Copy link</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-share-refresh" type="button">Rebuild link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-link" rows="4" readonly aria-label="Share link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-warning" hidden></p>
        <p class="tm-section-note" id="share-copy-msg"></p>
        <p class="tm-section-note" id="share-not-carried"></p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="play"></span> Run link (opens straight into a run)</button>
        <p class="tm-section-note">A run link (<code>#run=v2...</code>, same fragment and ${SHARE_LINK_MAX.toLocaleString("en-US")}-character cap; older <code>#run=v1...</code> links still open with page defaults for the new settings) carries the pattern and every setting the solver uses: steps, fabric preset, mesh spacing (mm), substeps, constraint iterations, wind speed (m/s), avatar placement and self-collision, plus the avatar body it was made with: body size (s/m/l), body pose (a_pose/t_pose/arms_down/sitting), optional custom avatar measurements, pose blend and an imported avatar mesh when it fits under the cap. Opening it rebuilds the pattern, restores all of those settings and body/avatar controls and starts the drape on load; two people with the same link get the same result because the same pattern and body/avatar settings are applied. older #run=v1... links still open with page defaults for the new settings, and older #run=v2 links without body fields still open with the default body m a_pose and no custom measurements, pose blend or imported avatar. Desktop #run=v3 links carry the full pattern and the same body/avatar fields and open in the browser too. The mesh is computed here, not carried: a run link holds no simulated mesh or drape state, and it cannot carry manual UV edits. The same template, edits and run settings give the same run link in this browser. Press Copy run link and the panel lists by name which parts of the current document the link leaves out, and what pushes the link over the cap if it does.</p>
        <p class="tm-section-note" id="share-run-state">Building the run link…</p>
        <p class="tm-section-note" id="share-run-single-warning" hidden></p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-run-copy" type="button" disabled>Copy run link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-run-link" rows="4" readonly aria-label="Share run link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-run-warning" hidden></p>
        <p class="tm-section-note" id="share-run-copy-msg"></p>
        <p class="tm-section-note" id="share-run-not-carried"></p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="link"></span> Full link v4 (full pattern, UV edits, final drape)</button>
        <p class="tm-section-note">The full link v4 carries the full pattern object (including any manual UV edits saved in <code>Pattern::uv_edit</code>), the run settings and the last final drape positions (quantized to 0.1 mm). Opening it restores the same pattern, UV edit and drape on the other side without running the solver. A pattern opened from a .muslin file also uses v4 in the Link and Run link fields above. Patterns or drapes that do not fit under the 8,000-character cap are refused with a clear message and are not cut down. Animation timeline frames, rig clips, resolved trim/buttonhole/tack overlays, undo/redo history and view/camera/theme/panel state still cannot travel.</p>
        <p class="tm-section-note" id="share-full-state">Building the full link…</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-full-copy" type="button" disabled>Copy full link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-full-link" rows="4" readonly aria-label="Full share link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-full-warning" hidden></p>
        <p class="tm-section-note" id="share-full-copy-msg"></p>
        <p class="tm-section-note" id="share-full-not-carried"></p>
        <p class="tm-section-note" id="share-full-run-state">Building the full run link…</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-full-run-copy" type="button" disabled>Copy full run link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-full-run-link" rows="4" readonly aria-label="Full share run link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-full-run-warning" hidden></p>
        <p class="tm-section-note" id="share-full-run-copy-msg"></p>
        <p class="tm-section-note" id="share-full-run-not-carried"></p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="link"></span> Rich link v5 (timeline frames, rig clips, view state)</button>
        <p class="tm-section-note">The v5 link carries the full pattern, run settings, final drape, every animation timeline frame (positions quantized to 0.1 mm, up to 120 frames), the rig joints and clips (names, key times, rotations and translations) and the view, camera, theme, panel and playback state. The measured character cap is 64,000 characters; links over the cap are refused with the named contributors and are not cut down. Old v1 to v4 links still open. Still cannot travel: resolved trim/buttonhole/tack overlays, undo/redo history, library items and a hosted short link (the optional short-link server stores a payload behind a short id; with no server configured the long link is used).</p>
        <p class="tm-section-note" id="share-v5-state">Building the v5 link…</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-v5-copy" type="button" disabled>Copy v5 link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-v5-link" rows="4" readonly aria-label="V5 share link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-v5-warning" hidden></p>
        <p class="tm-section-note" id="share-v5-copy-msg"></p>
        <p class="tm-section-note" id="share-v5-not-carried"></p>
        <p class="tm-section-note" id="share-v5-run-state">Building the v5 run link…</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-v5-run-copy" type="button" disabled>Copy v5 run link</button>
        </div>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-v5-run-link" rows="4" readonly aria-label="V5 share run link"></textarea>
        <p class="tm-section-note tm-share-warning" id="share-v5-run-warning" hidden></p>
        <p class="tm-section-note" id="share-v5-run-copy-msg"></p>
        <p class="tm-section-note" id="share-v5-run-not-carried"></p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="link"></span> Short links (optional server) and link history</button>
        <p class="tm-section-note">Share links are long URL fragments. If you run the small <code>muslin-share-server</code>, it stores one payload behind a short id: <code>POST /api/share</code> creates it and <code>GET /&lt;id&gt;</code> returns it, so the link becomes <code>&lt;base&gt;/&lt;id&gt;</code> (for example <code>http://127.0.0.1:8787/abc123defghij</code>). With no base URL configured, or when the server cannot be reached, the long links above stay in use and nothing breaks. The cap stays 64,000 characters; a longer payload is refused, not stored. Every made link (long or short) is kept in this browser's localStorage so it can be reopened; entries drop oldest first at 50 entries or 2,000,000 URL characters.</p>
        <label class="tm-edit-field"><span>Short-link server base URL (http://host:port, empty = use the long link)</span><input class="spectrum-TextField-input" type="text" id="share-base-input" placeholder="http://127.0.0.1:8787" autocomplete="off"></label>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-share-base-save" type="button">Save base URL</button>
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-share-short-create" type="button">Create short link</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-share-short-copy" type="button" disabled>Copy short link</button>
        </div>
        <p class="tm-section-note" id="share-base-state"></p>
        <p class="tm-section-note" id="share-short-state"></p>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-short-box" rows="2" readonly aria-label="Short share link"></textarea>
        <div class="tm-subhead">Link history (stored in this browser)</div>
        <div class="tm-btn-row"><button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-share-history-clear" type="button">Clear history</button></div>
        <div id="share-history-list"></div>
        <p class="tm-section-note" id="share-history-state"></p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="upload"></span> Open a pasted link</button>
        <textarea class="spectrum-TextField-input tm-share-box" id="share-open-input" rows="2" placeholder="#pattern=v1z... or #run=v1z... or a full share URL" aria-label="Pasted share link"></textarea>
        <div class="tm-btn-row"><button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-share-open" type="button">Open link</button></div>
        <p class="tm-section-note" id="share-open-msg"></p>
        <p class="tm-section-note">A legacy link cannot carry the simulated mesh or drape state, or manual UV edits (UV layout needs the simulated mesh). A run link carries only the solver settings listed above; view, camera, theme and panel state are not in it. It also cannot rebuild a pattern opened from a .muslin file; use the full v4 link above for that. A full v4 link carries the full pattern, manual UV edits and final drape; animation frames, resolved trim/buttonhole/tack overlays, undo/redo history and view/camera/theme/panel state still cannot travel.</p>
      </div>`;
    $("btn-share-copy").addEventListener("click", () => copyShareLink());
    $("btn-share-run-copy").addEventListener("click", () => copyShareLink("run"));
    $("btn-share-full-copy").addEventListener("click", () => copyShareLink("full"));
    $("btn-share-full-run-copy").addEventListener("click", () => copyShareLink("fullRun"));
    $("btn-share-v5-copy").addEventListener("click", () => copyShareLink("v5"));
    $("btn-share-v5-run-copy").addEventListener("click", () => copyShareLink("v5Run"));
    $("btn-share-refresh").addEventListener("click", () => refreshShareLink());
    $("btn-share-open").addEventListener("click", () => openShareFromInput());
    $("share-base-input").value = readShareBase();
    updateShareBaseState();
    renderShareHistory();
    $("btn-share-base-save").addEventListener("click", () => saveShareBaseFromPanel());
    $("btn-share-short-create").addEventListener("click", () => createShortLinkFromPanel());
    $("btn-share-short-copy").addEventListener("click", async () => {
      const url = state.shareShort && state.shareShort.url ? state.shareShort.url : "";
      if (!url) return;
      let copied = false;
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(url);
          copied = true;
        }
      } catch (e) {}
      setMessage(copied ? `Copied the short link (${url.length} characters).` : "Clipboard is not available; select the short link box and copy it.", !copied);
    });
    $("btn-share-history-clear").addEventListener("click", () => {
      clearShareHistory();
      if ($("share-history-state")) $("share-history-state").textContent = "History cleared.";
      renderShareHistory();
    });
    $("share-history-list").addEventListener("click", (ev) => {
      const target = ev.target;
      if (!target || !target.classList || !target.classList.contains("tm-history-reopen")) return;
      const index = Number(target.dataset.index);
      if (Number.isInteger(index) && index >= 0) reopenShareHistory(index);
    });
    refreshShareLink();
    return;
  }

  if (panel === "export") {
    body.innerHTML = `
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="download"></span> Garment exports</button>
        <p class="tm-section-note">Written by <code>muslin-core</code> from the last simulation result. Run a simulation first.</p>
        <label class="tm-edit-field"><span>Mesh state for OBJ, glTF and GLB</span>
          <select class="spectrum-Picker-input" id="export-mesh-state">
            <option value="draped" selected>Draped 3D state (simulated cloth particle positions)</option>
            <option value="flat">Flat pattern (rest positions in the pattern plane, Z = 0)</option>
          </select>
        </label>
        <p class="tm-section-note">Draped writes the simulated particle positions of the last result. Flat writes the pattern rest positions with Z = 0. Both include the seam allowance when it is set (the meshed outline is offset) and the cloth mesh only: no avatar, floor, sewing thread, trims outside the cloth or simulation frames.</p>
        <div class="tm-subhead">Mesh density (decimation and remesh)</div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Decimate triangle target</span><input class="spectrum-NumberField-input" type="number" id="export-decimate" min="4" step="50" placeholder="off, keep all triangles"></label>
          <label class="tm-edit-field"><span>Remesh</span><select class="spectrum-Picker-input" id="export-remesh"><option value="none">none</option><option value="uniform">uniform (edge-length)</option></select></label>
          <label class="tm-edit-field"><span>Remesh target edge (mm)</span><input class="spectrum-NumberField-input" type="number" id="export-target-edge" min="1" step="1" placeholder="auto from target"></label>
        </div>
        <p class="tm-section-note">Mesh density goes through <code>muslin_core::decimate</code>: QEM edge collapse to the triangle target and optional uniform remesh. A saved manual UV edit is carried through both (per-corner seams and island transforms stay; manual seams and simulation seams are preserved). The core report below lists before/after counts and the UV stretch and area distortion.</p>
        <div class="tm-subhead">Textured exports (baked fabric paint)</div>
        <div class="tm-edit-row3">
          <label class="tm-edit-field"><span>Fabric paint pattern</span><select class="spectrum-Picker-input" id="export-texture-pattern"><option value="plain">plain</option><option value="stripes">stripes</option><option value="checks">checks</option><option value="denim_twill">denim twill</option></select></label>
          <label class="tm-edit-field"><span>Texture size (px)</span><select class="spectrum-Picker-input" id="export-texture-size"><option value="256">256</option><option value="512" selected>512</option><option value="1024">1024</option></select></label>
        </div>
        <p class="tm-section-note">Textured OBJ downloads three files (<code>.obj</code>, <code>muslin.mtl</code>, <code>muslin_fabric_texture.png</code>); textured glTF and GLB embed the baked PNG as the cloth <code>baseColorTexture</code>.</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--fill spectrum-Button--accent spectrum-Button--sizeS" id="btn-export-obj" type="button"><span data-icon="download"></span> Download OBJ</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-gltf" type="button"><span data-icon="download"></span> Download glTF</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-glb" type="button"><span data-icon="download"></span> Download GLB</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-fbx" type="button"><span data-icon="download"></span> Download FBX</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-fbx-binary" type="button"><span data-icon="download"></span> Download binary FBX (rig + clips)</button>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-obj-textured" type="button"><span data-icon="download"></span> Download textured OBJ + MTL + PNG</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-gltf-textured" type="button"><span data-icon="download"></span> Download textured glTF</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-glb-textured" type="button"><span data-icon="download"></span> Download textured GLB</button>
        </div>
        <div class="tm-subhead">Rig and authored animation exports</div>
        <p class="tm-section-note" id="rig-export-note">Writes the last drape with the rig binding skin, bind pose and every clip (walk, turn and clips authored in the browser) through the core glTF/GLB exporter. Rig JSON downloads the core <code>RigData</code>.</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-rig-gltf" type="button"><span data-icon="download"></span> Download rigged glTF</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-rig-glb" type="button"><span data-icon="download"></span> Download rigged GLB</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-rig-json" type="button"><span data-icon="download"></span> Download rig JSON</button>
        </div>
        <label class="tm-edit-field"><span>Open rig JSON (from desktop or browser)</span><input class="spectrum-TextField-input" type="file" id="rig-json-file" accept=".json,application/json"></label>
        <p class="tm-section-note" id="export-report">${state.exportReport ? exportReportText(state.exportReport) : "No export written yet. The export report (mesh-process method, before/after counts, UV stretch and area error) appears here after an export."}</p>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-svg" type="button"><span data-icon="image"></span> Download SVG preview</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-view" type="button"><span data-icon="image"></span> Download PNG view</button>
        </div>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="file-binary"></span> Documents</button>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-result" type="button"><span data-icon="file-binary"></span> Download simulation JSON</button>
        </div>
        <div class="tm-btn-row">
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-pattern" type="button"><span data-icon="file-binary"></span> Download pattern JSON</button>
          <button class="spectrum-Button spectrum-Button--secondary spectrum-Button--sizeS" id="btn-export-pattern-svg" type="button"><span data-icon="image"></span> Download pattern SVG</button>
        </div>
        <p class="tm-section-note">The pattern SVG is written by <code>muslin_core::export_pattern_svg</code>: outlines, seam lines, dart and pleat geometry, notches, seam allowances, real <code>&lt;text&gt;</code> annotations (XML-escaped, class <code>muslin-annotation</code>) and the embedded pattern JSON.</p>
        <p class="tm-section-note">The simulation JSON is the core's <code>SimulationResult</code> schema; the pattern JSON is the core's <code>Pattern</code> schema, the same document the desktop CLI and MCP tools read. To send an edited pattern without a file, use the <strong>Share</strong> button: it builds a URL-fragment link with the template id and edits, up to ${SHARE_LINK_MAX.toLocaleString("en-US")} characters; it does not carry the simulated mesh or manual UV edits.</p>
      </div>
      <div class="tm-section">
        <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="alert"></span> Not in the browser build</button>
        <p class="tm-section-note">Animated morph targets, rig export of edited skeletons/IK, library management (saving a single pattern file works), and the desktop wgpu studio renderer. (OBJ/glTF/GLB avatar import with glTF clip playback, built-in Walk/Turn body motion with a jointed mannequin collision body, 13-joint rig and walk/turn clip summaries, 3D avatar mesh drawing, texture mapping on the 3D cloth and validation reports are now in the browser.) FBX, textured OBJ/MTL/PNG, textured glTF/GLB and mesh-density (decimation/remesh) exports are written by the core here; OBJ and FBX can be parsed back through the core importers.</p>
        <p class="tm-section-note">Pattern editing here covers what <code>muslin_core::edit</code> and <code>muslin_core::markings</code> expose through the ABI: outline points (move, add, remove), grading, pieces (rename, duplicate, remove, blank polygon piece), full darts (add, set intake, remove, rotate, move, transfer), pleats (resize, add, remove), notches, seam lines, seam allowance rules and sewing relations. The solver runs in a Web Worker; the page loads the returned result back into the core for exports.</p>
      </div>`;
    $("btn-export-obj").addEventListener("click", () => exportFormat("obj"));
    $("btn-export-gltf").addEventListener("click", () => exportFormat("gltf"));
    $("btn-export-glb").addEventListener("click", () => exportFormat("glb"));
    $("btn-export-rig-gltf").addEventListener("click", () => exportRig("gltf"));
    $("btn-export-rig-glb").addEventListener("click", () => exportRig("glb"));
    $("btn-export-rig-json").addEventListener("click", () => exportRig("rig_json"));
    if ($("rig-json-file")) $("rig-json-file").addEventListener("change", async (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (!file) return;
      try {
        importRigJsonText(await file.text(), file.name);
      } catch (err) {
        setMessage(String(err.message || err), true);
      }
    });
    $("btn-export-fbx").addEventListener("click", () => exportFormat("fbx"));
    if ($("btn-export-fbx-binary")) $("btn-export-fbx-binary").addEventListener("click", () => exportFormat("fbx-binary"));
    $("btn-export-obj-textured").addEventListener("click", () => exportFormat("obj-textured"));
    $("btn-export-gltf-textured").addEventListener("click", () => exportFormat("gltf-textured"));
    $("btn-export-glb-textured").addEventListener("click", () => exportFormat("glb-textured"));
    $("btn-export-svg").addEventListener("click", () => exportFormat("svg"));
    $("btn-export-result").addEventListener("click", () => exportFormat("resultJson"));
    $("btn-export-pattern").addEventListener("click", () => exportFormat("patternJson"));
    $("btn-export-pattern-svg").addEventListener("click", () => exportFormat("patternSvg"));
    $("btn-export-view").addEventListener("click", () => exportPngView());
    return;
  }
}

// Sections render their disclosure rows as S2 ActionButtons. The body of each
// section is wrapped once per render; the open/closed state is kept per panel.
const collapsedSections = new Set();
function wirePanelDisclosures() {
  const body = $("panel-body");
  if (!body) return;
  body.querySelectorAll("[data-icon]").forEach((el) => {
    if (!el.firstChild) el.innerHTML = icon(el.getAttribute("data-icon"), 16);
  });
  for (const sec of body.querySelectorAll(".tm-section")) {
    const title = sec.querySelector(":scope > .tm-section-title");
    if (!title) continue;
    const wrap = document.createElement("div");
    wrap.className = "tm-section-body";
    while (title.nextSibling) wrap.appendChild(title.nextSibling);
    sec.appendChild(wrap);
    const key = `${state.panel}|${(title.textContent || "").trim()}`;
    if (collapsedSections.has(key)) {
      sec.classList.add("is-collapsed");
      title.setAttribute("aria-expanded", "false");
    }
    title.addEventListener("click", () => {
      const closed = sec.classList.toggle("is-collapsed");
      title.setAttribute("aria-expanded", closed ? "false" : "true");
      if (closed) collapsedSections.add(key); else collapsedSections.delete(key);
    });
  }
}
function validationIssueText(issue) {
  const piece = issue.piece_id || "pattern";
  const segment = issue.segment_id ? ` · segment ${issue.segment_id}` : "";
  return `${piece}${segment}: ${issue.message}`;
}

/** Validation panel at the top of the inspector: every core issue, click to select. */
function renderValidationSection() {
  const body = $("panel-body");
  if (!body) return;
  for (const el of body.querySelectorAll(".tm-validation-section")) el.remove();
  const issues = state.validation || [];
  if (!issues.length) return;
  body.insertAdjacentHTML(
    "afterbegin",
    `<section class="tm-section tm-validation-section" aria-label="Pattern validation">
      <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="true"><span data-icon="triangle-alert"></span> ${issues.length} validation error(s)</button>
      <div class="tm-section-body">
        ${issues
          .map(
            (issue, index) =>
              `<button type="button" class="tm-validation-issue spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" data-validation-index="${index}" data-validation-piece="${esc(issue.piece_id || "")}" data-validation-segment="${esc(issue.segment_id || "")}">${esc(validationIssueText(issue))}</button>`,
          )
          .join("")}
      </div>
    </section>`,
  );
  for (const btn of body.querySelectorAll("[data-validation-index]")) {
    btn.addEventListener("click", () => {
      const issue = (state.validation || [])[Number(btn.dataset.validationIndex)];
      if (!issue) return;
      const piece = (state.pattern ? state.pattern.pieces || [] : []).find((pc) => pc.id === issue.piece_id);
      if (piece) {
        state.edit.piece = piece.id;
        state.editSel.segment = issue.segment_id || "";
        state.edit.point = issue.segment_id || "start";
        state.editSel.point = state.edit.point;
      }
      if (state.view !== "2d") switchView("2d");
      renderPanel();
      drawPattern();
      updateReadout();
    });
  }
}

function renderPanel() {
  renderPanelBody();
  renderValidationSection();
  wirePanelDisclosures();
  syncAllSliderFills($("panel-body"));
  applyPanelSearch();
  const searchEl = $("inspector-search");
  if (searchEl && !searchEl.dataset.bound) {
    searchEl.dataset.bound = "1";
    searchEl.addEventListener("input", applyPanelSearch);
  }
}

/** Search filters visible rows in the inspector; empty query shows everything. */
function applyPanelSearch() {
  const q = (($("inspector-search") || {}).value || "").trim().toLowerCase();
  const body = $("panel-body");
  if (!body) return;
  for (const row of body.querySelectorAll(".tm-row, .tm-edit-field")) {
    if (!q) row.hidden = false;
    else row.hidden = !(row.textContent || "").toLowerCase().includes(q);
  }
}

function selectPanel(name) {
  if (!PANEL_META[name]) return;
  state.panel = name;
  for (const b of document.querySelectorAll(".tm-rail-btn")) {
    b.classList.toggle("is-active", b.dataset.panel === name);
  }
  renderPanel();
}

function switchView(view) {
  if (!["3d", "2d"].includes(view)) return;
  state.view = view;
  for (const t of document.querySelectorAll(".tm-view-tab")) {
    const active = t.dataset.view === view;
    t.classList.toggle("is-active", active);
    t.setAttribute("aria-selected", active ? "true" : "false");
  }
  $("canvas-wrap").dataset.view = view;
  canvas3d.hidden = view !== "3d";
  $("collision-overlay").hidden = view !== "3d" || !state.showCollision;
  if ($("rig-overlay")) $("rig-overlay").hidden = view !== "3d" || !state.rigPreview;
  $("collision-readout").hidden = view !== "3d" || !state.showCollision;
  canvas2d.hidden = view !== "2d";
  $("canvas-hint").hidden = view !== "3d";
  $("canvas-hint").textContent = "Drag to orbit · wheel to zoom · double-click to reset camera";
  if (view === "2d") {
    $("canvas-msg").hidden = true;
    drawPattern();
  } else {
    if (!state.view3d) {
      $("canvas-msg").textContent = state.pattern
        ? "Press Run simulation to drape the pattern."
        : "No pattern yet.";
      $("canvas-msg").hidden = false;
    } else {
      $("canvas-msg").hidden = true;
    }
    draw3d();
  }
  updateDrag3dHandle();
  updateDrag3dItemHandles();
  const viewChip = $("view-chip");
  if (viewChip) viewChip.textContent = view === "2d" ? "2D Pattern" : "3D Drape";
  for (const id of ["rail-3d", "rail-2d"]) {
    const b = $(id);
    if (!b) continue;
    const on = id === `rail-${view}`;
    b.classList.toggle("is-active", on);
    b.setAttribute("aria-pressed", on ? "true" : "false");
  }
  drawPreviews();
  const ct = $("card-title");
  if (ct) ct.textContent = `${state.pattern ? state.pattern.name : state.template} · ${view === "2d" ? "2D Pattern" : "3D Drape"}`;
}

// ---------------------------------------------------------------------------
// Exports
// ---------------------------------------------------------------------------
function download(name, blob) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 4000);
}

function exportSettings() {
  const val = (id) => { const el = document.getElementById(id); return el ? el.value : ""; };
  const num = (v) => (String(v).trim() === "" ? null : Number(v));
  const meshState = val("export-mesh-state") === "flat" ? "flat" : "draped";
  return {
    meshState,
    process: {
      decimateTriangles: num(val("export-decimate")),
      remesh: val("export-remesh") || "none",
      targetEdgeMm: num(val("export-target-edge")),
    },
    texture: {
      pattern: val("export-texture-pattern") || "plain",
      size: Number(val("export-texture-size")) || 512,
    },
  };
}
function base64ToBytes(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
function exportReportText(r) {
  if (!r) return "No export written yet.";
  const after = r.after || {};
  const f = (v, d = 4) => (typeof v === "number" && Number.isFinite(v) ? v.toFixed(d) : "—");
  return `${r.label} (${r.format}${r.manualUv ? ", manual UV edit" : ""}) · mesh process ${r.method}: triangles ${r.source_triangles} → ${r.output_triangles}, vertices ${r.source_vertices} → ${r.output_vertices} · UV stretch mean ${f(after.uv_stretch_error_mean)} / UV area error mean ${f(after.uv_area_error_mean)} · seam edges kept ${r.seam_preserved}, boundary kept ${r.boundary_preserved} · area ratio ${f(r.area_ratio, 3)} · files: ${(r.files || []).map((x) => `${x.name} ${x.bytes} B`).join(", ")}`;
}

// Open a RigData JSON written by the browser or the desktop Rig panel: same core RigData
// format and core validate path on both sides.
function importRigJsonText(text, label) {
  if (!state.result) throw new Error("run a simulation first");
  state.engine.rigImport(text);
  const res = state.engine.rigApply({ action: "get" });
  state.rig = res.rig || null;
  state.rigEditMessage = "Imported rig JSON";
  renderPanel();
  const joints = (state.rig && state.rig.joints) || [];
  const clips = (state.rig && state.rig.clips) || [];
  setMessage(`Imported rig JSON${label ? ` ${label}` : ""}: ${joints.length} joints, ${clips.length} clips.`);
  return state.rig;
}

function rigDo(params) {
  try {
    const res = state.engine.rigApply(params);
    state.rig = res.rig;
    state.rigEditMessage = res.message || "";
    setMessage(res.message || "Rig updated");
    if (state.rigPreview) {
      const clip = state.rigPreview.clip;
      const still = (state.rig.clips || []).some((c) => c.name === clip);
      if (still) poseRigPreview(clip, state.rigPreview.timeS);
      else exitRigPreview(true);
    }
    return res;
  } catch (err) {
    setMessage(String(err.message || err), true);
    return null;
  }
}

function bindRigEditor() {
  const num = (id, d = 0) => { const el = $(id); const v = el ? Number(el.value) : d; return Number.isFinite(v) ? v : d; };
  const jointSel = $("rig-joint");
  if (jointSel) jointSel.addEventListener("change", (ev) => { state.rigJoint = Math.max(0, Number(ev.target.value) || 0); renderPanel(); });
  const clipSel = $("rig-clip");
  if (clipSel) clipSel.addEventListener("change", (ev) => { state.rigClip = ev.target.value; renderPanel(); });
  if ($("btn-rig-update")) $("btn-rig-update").addEventListener("click", () => {
    const parentVal = $("rig-joint-parent").value;
    if (!rigDo({ action: "update_joint", index: state.rigJoint, name: $("rig-joint-name").value, parent: parentVal === "" ? null : Number(parentVal), x: num("rig-joint-x"), y: num("rig-joint-y"), z: num("rig-joint-z") })) return;
    renderPanel(); draw(); updateStatus();
  });
  if ($("btn-rig-add")) $("btn-rig-add").addEventListener("click", () => {
    const parentVal = $("rig-joint-parent").value;
    const res = rigDo({ action: "add_joint", name: $("rig-joint-name").value || `joint_${(state.rig.joints || []).length}`, parent: parentVal === "" ? null : Number(parentVal), x: num("rig-joint-x"), y: num("rig-joint-y"), z: num("rig-joint-z") });
    if (!res) return;
    state.rigJoint = Math.max(0, (res.rig.joints || []).length - 1);
    renderPanel(); draw(); updateStatus();
  });
  if ($("btn-rig-remove")) $("btn-rig-remove").addEventListener("click", () => {
    const res = rigDo({ action: "remove_joint", index: state.rigJoint });
    if (!res) return;
    state.rigJoint = Math.max(0, Math.min(state.rigJoint, (res.rig.joints || []).length - 1));
    renderPanel(); draw(); updateStatus();
  });
  if ($("btn-rig-create-clip")) $("btn-rig-create-clip").addEventListener("click", () => {
    const name = ($("rig-new-clip").value || "").trim() || "authored";
    const res = rigDo({ action: "create_clip", name, times: [0, 0.5] });
    if (!res) return;
    state.rigClip = name;
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-delete-clip")) $("btn-rig-delete-clip").addEventListener("click", () => {
    const clip = $("rig-clip").value;
    if (!clip) return;
    const res = rigDo({ action: "delete_clip", name: clip });
    if (!res) return;
    state.rigClip = "";
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-set-key")) $("btn-rig-set-key").addEventListener("click", () => {
    const clip = $("rig-clip").value;
    if (!clip) { setMessage("Create a clip first.", true); return; }
    const params = { action: "set_key", clip, joint: $("rig-key-joint").value, time: num("rig-key-time"), rotation: [num("rig-key-qx"), num("rig-key-qy"), num("rig-key-qz", 1), num("rig-key-qw", 1)] };
    if ($("rig-key-use-translation") && $("rig-key-use-translation").checked) params.translation = [num("rig-key-tx"), num("rig-key-ty"), num("rig-key-tz")];
    const res = rigDo(params);
    if (!res) return;
    state.rigClip = clip;
    state.rigKeyTime = num("rig-key-time");
    renderPanel(); updateStatus();
  });
  // Live clip preview controls (item 3): pick clip, scrub time, play/pause, speed, skeleton.
  if ($("rig-preview-clip")) $("rig-preview-clip").addEventListener("change", (ev) => {
    stopRigPreviewPlayback();
    state.rigPreviewClip = ev.target.value;
    state.rigPreviewTime = 0;
    poseRigPreview(state.rigPreviewClip, 0);
    updateStatus();
  });
  if ($("rig-preview-speed")) $("rig-preview-speed").addEventListener("change", (ev) => {
    state.rigPreviewSpeed = Math.max(0.25, Number(ev.target.value) || 1);
  });
  if ($("rig-preview-skeleton")) $("rig-preview-skeleton").addEventListener("change", (ev) => {
    state.rigPreviewShowSkeleton = ev.target.checked;
    draw();
  });
  const scrubPreview = (value) => {
    const clip = ($("rig-preview-clip") && $("rig-preview-clip").value) || state.rigPreviewClip || state.rigClip;
    stopRigPreviewPlayback();
    state.rigPreviewClip = clip;
    const t = Math.max(0, Math.min(rigPreviewClipDuration(clip), Number(value) || 0));
    state.rigPreviewTime = t;
    poseRigPreview(clip, t);
    updateStatus();
  };
  if ($("rig-preview-time")) $("rig-preview-time").addEventListener("input", (ev) => scrubPreview(ev.target.value));
  if ($("rig-preview-time-n")) $("rig-preview-time-n").addEventListener("change", (ev) => scrubPreview(ev.target.value));
  if ($("btn-rig-preview-play")) $("btn-rig-preview-play").addEventListener("click", () => {
    const clip = ($("rig-preview-clip") && $("rig-preview-clip").value) || state.rigPreviewClip || state.rigClip;
    if (clip) state.rigPreviewClip = clip;
    toggleRigPreviewPlayback();
    updateStatus();
  });
  if ($("btn-rig-preview-exit")) $("btn-rig-preview-exit").addEventListener("click", () => {
    exitRigPreview(true);
    renderPanel(); updateStatus();
  });
  const keySel = $("rig-delete-key-time");
  if (keySel) keySel.addEventListener("change", (ev) => { state.rigKeyTime = Number(ev.target.value); });
  const easingSel = $("rig-easing-time");
  if (easingSel) easingSel.addEventListener("change", (ev) => { state.rigEasingTime = Number(ev.target.value); renderPanel(); });
  const easingKind = $("rig-key-easing");
  if (easingKind) easingKind.addEventListener("change", (ev) => { state.rigKeyEasing = ev.target.value; });
  if ($("btn-rig-delete-key")) $("btn-rig-delete-key").addEventListener("click", () => {
    const clip = $("rig-clip").value;
    if (!clip) { setMessage("Select a clip first.", true); return; }
    const time = num("rig-delete-key-time");
    const res = rigDo({ action: "delete_key", clip, time });
    if (!res) return;
    state.rigClip = clip;
    state.rigKeyTime = null;
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-apply-easing")) $("btn-rig-apply-easing").addEventListener("click", () => {
    const clip = $("rig-clip").value;
    if (!clip) { setMessage("Select a clip first.", true); return; }
    const time = num("rig-easing-time");
    const easing = $("rig-key-easing").value;
    const res = rigDo({ action: "set_easing", clip, time, easing });
    if (!res) return;
    state.rigClip = clip;
    state.rigEasingTime = time;
    state.rigKeyEasing = easing;
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-retarget")) $("btn-rig-retarget").addEventListener("click", () => {
    const clip = $("rig-retarget-clip").value;
    if (!clip) { setMessage("Select a clip to retarget first.", true); return; }
    const newName = ($("rig-retarget-name").value || "").trim();
    const res = rigDo({ action: "retarget", clip, newName: newName || undefined });
    if (!res) return;
    renderPanel(); updateStatus();
  });
  const currentHandleId = () => {
    const sel = $("rig-ik-handle");
    if (sel && sel.value) return sel.value;
    return (state.rig.ikHandles || [])[0] ? state.rig.ikHandles[0].id : "";
  };
  if ($("rig-ik-handle")) $("rig-ik-handle").addEventListener("change", (ev) => { state.rigHandle = ev.target.value; renderPanel(); });
  if ($("btn-rig-add-ik")) $("btn-rig-add-ik").addEventListener("click", () => {
    const joints = state.rig.joints || [];
    const joint = joints[Math.max(0, Math.min(Number(state.rigJoint) || 0, joints.length - 1))];
    const id = ($("rig-ik-id").value || "").trim();
    const params = { action: "add_ik", joint: joint.name, target: [num("rig-ik-x"), num("rig-ik-y"), num("rig-ik-z")], iterations: Math.max(1, Math.round(num("rig-ik-iterations", 16))) };
    if (id) params.id = id;
    const res = rigDo(params);
    if (!res) return;
    const handles = res.rig.ikHandles || [];
    state.rigHandle = handles.length ? handles[handles.length - 1].id : "";
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-update-ik")) $("btn-rig-update-ik").addEventListener("click", () => {
    const id = currentHandleId();
    if (!id) { setMessage("Add an IK handle first.", true); return; }
    const res = rigDo({ action: "update_ik", id, target: [num("rig-ik-x"), num("rig-ik-y"), num("rig-ik-z")], iterations: Math.max(1, Math.round(num("rig-ik-iterations", 16))) });
    if (!res) return;
    state.rigHandle = id;
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-remove-ik")) $("btn-rig-remove-ik").addEventListener("click", () => {
    const id = currentHandleId();
    if (!id) { setMessage("No IK handle to remove.", true); return; }
    const res = rigDo({ action: "remove_ik", id });
    if (!res) return;
    state.rigHandle = "";
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-solve-ik")) $("btn-rig-solve-ik").addEventListener("click", () => {
    const id = currentHandleId();
    if (!id) { setMessage("Add an IK handle first.", true); return; }
    const clipName = ($("rig-ik-clip-name").value || "").trim();
    const params = { action: "apply_ik", id };
    if (clipName) params.clip = clipName;
    const res = rigDo(params);
    if (!res) return;
    state.rigIkReport = res.ikReport || null;
    state.rigHandle = id;
    if (clipName) state.rigClip = clipName;
    renderPanel(); updateStatus();
  });
  const pad = $("rig-ik-pad");
  if (pad) {
    let drag = null;
    const readTarget = () => [num("rig-ik-x", 0), num("rig-ik-y", 0), num("rig-ik-z", 0)];
    const writeTarget = (x, y, z) => {
      $("rig-ik-x").value = x.toFixed(4);
      $("rig-ik-y").value = y.toFixed(4);
      $("rig-ik-z").value = z.toFixed(4);
      const dot = $("rig-ik-pad-dot");
      if (dot) {
        dot.style.left = `${(Math.max(0, Math.min(1, (x + 0.6) / 1.2)) * 100).toFixed(2)}%`;
        dot.style.top = `${(Math.max(0, Math.min(1, (1.8 - y) / 1.8)) * 100).toFixed(2)}%`;
      }
      pad.setAttribute("aria-valuetext", `X ${x.toFixed(3)} m, Y ${y.toFixed(3)} m`);
    };
    const clampTarget = (x, y) => [Math.min(0.6, Math.max(-0.6, x)), Math.min(1.8, Math.max(0, y))];
    pad.addEventListener("pointerdown", (ev) => {
      ev.preventDefault();
      try { pad.setPointerCapture(ev.pointerId); } catch (e) {}
      const t = readTarget();
      drag = { id: ev.pointerId, startX: ev.clientX, startY: ev.clientY, x: t[0], y: t[1], z: t[2] };
      pad.classList.add("is-active");
    });
    pad.addEventListener("pointermove", (ev) => {
      if (!drag) return;
      const [nx, ny] = clampTarget(drag.x + (ev.clientX - drag.startX) * 0.001, drag.y - (ev.clientY - drag.startY) * 0.001);
      writeTarget(nx, ny, drag.z);
    });
    const endPad = (ev) => {
      if (!drag) return;
      const d = drag;
      drag = null;
      pad.classList.remove("is-active");
      try { pad.releasePointerCapture(ev.pointerId); } catch (e) {}
      if (Math.hypot(ev.clientX - d.startX, ev.clientY - d.startY) < 2) return;
      const [nx, ny] = clampTarget(d.x + (ev.clientX - d.startX) * 0.001, d.y - (ev.clientY - d.startY) * 0.001);
      const r4 = (v) => Math.round(v * 10000) / 10000;
      const handleId = currentHandleId();
      if (!handleId) { setMessage("Add an IK handle before dragging its target.", true); return; }
      const res = rigDo({ action: "update_ik", id: handleId, target: [r4(nx), r4(ny), d.z], iterations: Math.max(1, Math.round(num("rig-ik-iterations", 16))) });
      if (!res) return;
      state.rigHandle = handleId;
      renderPanel(); updateStatus();
    };
    pad.addEventListener("pointerup", endPad);
    pad.addEventListener("pointercancel", endPad);
  }
  if ($("rig-paint-joint")) $("rig-paint-joint").addEventListener("change", (ev) => {
    state.rigPaintJoint = ev.target.value;
    if (state.rigPoseEnabled) applyRigPosePreview(true);
    renderPanel();
  });
  if ($("rig-paint-radius")) $("rig-paint-radius").addEventListener("change", (ev) => {
    const v = Number(ev.target.value);
    if (Number.isFinite(v)) state.rigPaintRadius = v;
  });
  if ($("rig-paint-strength")) $("rig-paint-strength").addEventListener("change", (ev) => {
    const v = Number(ev.target.value);
    if (Number.isFinite(v)) state.rigPaintStrength = v;
  });
  if ($("rig-paint-falloff")) $("rig-paint-falloff").addEventListener("change", (ev) => {
    state.rigPaintFalloff = ev.target.value;
  });
  if ($("rig-paint-mode")) $("rig-paint-mode").addEventListener("change", (ev) => {
    state.rigPaintMode = Boolean(ev.target.checked);
    state.rigPaintStroke = null;
    setMessage(state.rigPaintMode
      ? `Paint mode on: drag on the 3D cloth view to paint joint '${rigPaintJointName()}' weights (${state.rigPaintFalloff} falloff, radius ${Number(state.rigPaintRadius).toFixed(2)} m, strength ${Number(state.rigPaintStrength).toFixed(2)}).`
      : "Paint mode off.");
    updateRigSkinStatus();
  });
  if ($("rig-pose-enabled")) $("rig-pose-enabled").addEventListener("change", (ev) => {
    state.rigPoseEnabled = Boolean(ev.target.checked);
    if (!applyRigPosePreview(state.rigPoseEnabled) && state.rigPoseEnabled) {
      state.rigPoseEnabled = false;
      setMessage("Pose preview needs a rig, a cloth mesh and a 3D view.", true);
    }
    renderPanel();
  });
  if ($("rig-pose-axis")) $("rig-pose-axis").addEventListener("change", (ev) => {
    state.rigPoseAxis = ev.target.value;
    if (state.rigPoseEnabled) applyRigPosePreview(true);
    renderPanel();
  });
  if ($("rig-pose-angle")) $("rig-pose-angle").addEventListener("change", (ev) => {
    const v = Number(ev.target.value);
    if (Number.isFinite(v)) state.rigPoseAngle = v;
    if (state.rigPoseEnabled) applyRigPosePreview(true);
    renderPanel();
  });
  if ($("btn-rig-reset-weights")) $("btn-rig-reset-weights").addEventListener("click", () => {
    const res = rigDo({ action: "reset_weights" });
    if (!res) return;
    state.rigPaintReport = res.skinPaint || null;
    if (state.rigPoseEnabled) applyRigPosePreview(true); else updateRigSkinStatus();
    renderPanel(); updateStatus();
  });
  if ($("btn-rig-undo-weights")) $("btn-rig-undo-weights").addEventListener("click", () => {
    const res = rigDo({ action: "undo_weights" });
    if (!res) return;
    state.rigPaintReport = res.skinPaint || null;
    if (state.rigPoseEnabled) applyRigPosePreview(true); else updateRigSkinStatus();
    renderPanel(); updateStatus();
  });
}

async function exportRig(kind) {
  if (!state.result) { setMessage("Run a simulation first: the rig export needs the last result.", true); return; }
  if (!state.rig) { setMessage("No rig yet: enable Rig animation and run a simulation first.", true); return; }
  try {
    const t0 = performance.now();
    const bytes = state.engine.rigExport(kind);
    const ext = kind === "rig_json" ? "rig.json" : kind;
    const mime = kind === "rig_json" ? "application/json" : kind === "gltf" ? "model/gltf+json" : "model/gltf-binary";
    const name = `muslin-${state.template}-rig.${ext}`;
    download(name, new Blob([bytes], { type: mime }));
    state.rigExport = { kind, name, bytes: bytes.length, clips: (state.rig.clips || []).map((c) => c.name), joints: (state.rig.joints || []).length };
    const ms = performance.now() - t0;
    const el = $("export-report");
    if (el) el.textContent = `Rig export (${kind}): ${name} ${bytes.length} bytes, ${state.rigExport.joints} joints, clips ${state.rigExport.clips.join("/") || "none"} in ${ms.toFixed(0)} ms.`;
    setMessage(`Rig export written: ${name} (${bytes.length.toLocaleString("en-US")} bytes, clips ${state.rigExport.clips.join("/") || "none"})`);
  } catch (err) {
    setMessage(String(err.message || err), true);
  }
}

async function exportFormat(kind) {
  if (kind !== "patternJson" && kind !== "patternSvg" && !state.result) {
    setMessage("Run a simulation first: the export needs the last result.", true);
    return;
  }
  setBusy("Writing export…");
  await new Promise((r) => setTimeout(r, 20));
  try {
    const t0 = performance.now();
    let written = [];
    if (kind === "patternJson") {
      const bytes = state.engine.patternJson();
      const name = `${state.template}.muslin`;
      download(name, new Blob([bytes], { type: "application/json" }));
      written.push({ name, bytes: bytes.length });
    } else if (kind === "patternSvg") {
      const bytes = state.engine.patternSvg();
      const name = `${state.template}-pattern.svg`;
      download(name, new Blob([bytes], { type: "image/svg+xml" }));
      written.push({ name, bytes: bytes.length });
    } else if (kind === "resultJson") {
      const bytes = state.engine.resultJson();
      const name = `${state.template}.sim.json`;
      download(name, new Blob([bytes], { type: "application/json" }));
      written.push({ name, bytes: bytes.length });
    } else if (kind === "svg") {
      const bytes = state.engine.exportFormat("svg");
      const name = "muslin-preview.svg";
      download(name, new Blob([bytes], { type: "image/svg+xml" }));
      written.push({ name, bytes: bytes.length });
    } else {
      const settings = exportSettings();
      const textured = kind.endsWith("-textured");
      const baseKind = kind.replace("-textured", "");
      const flatSuffix = settings.meshState === "flat" ? "-flat" : "";
      const baseName = `muslin-${state.template}${flatSuffix}${textured ? "-textured" : ""}`;
      const res = state.engine.exportRequest({
        format: kind,
        meshState: settings.meshState,
        process: settings.process,
        texture: settings.texture,
        baseName,
      });
      for (const f of res.files || []) {
        download(f.name, new Blob([base64ToBytes(f.base64)], { type: f.mime }));
      }
      written = (res.files || []).map((f) => ({ name: f.name, bytes: f.bytes }));
      state.exportReport = {
        label: res.label, format: kind, meshState: res.meshState, manualUv: res.manualUv,
        files: written, ...(res.report || { method: "none" }),
      };
      const reportEl = document.getElementById("export-report");
      if (reportEl) reportEl.textContent = exportReportText(state.exportReport);
      lastExportMessage = res.message;
    }
    const ms = performance.now() - t0;
    const total = written.reduce((a, w) => a + w.bytes, 0);
    const names = written.map((w) => w.name).join(", ");
    setMessage(`${names}: ${total.toLocaleString("en-US")} bytes written in ${ms.toFixed(0)} ms${lastExportMessage ? ` (${lastExportMessage})` : ""}`);
    lastExportMessage = "";
  } catch (err) {
    setMessage(String(err.message || err), true);
  } finally {
    setBusy(null);
  }
}
let lastExportMessage = "";

function exportPngView() {
  const canvas = state.view === "3d" ? canvas3d : canvas2d;
  if (state.view === "3d") draw3d(); else drawPattern();
  canvas.toBlob((blob) => {
    if (!blob) { setMessage("Could not capture the viewport", true); return; }
    download(`muslin-${state.template}-${state.view}.png`, blob);
    setMessage(`PNG view exported: ${blob.size.toLocaleString("en-US")} bytes`);
  }, "image/png");
}

// ---------------------------------------------------------------------------
// Status dialog, theme, boot
// ---------------------------------------------------------------------------
function buildStatusBody() {
  const ver = state.engine ? state.engine.version : "?";
  const r = state.result;
  $("status-body").innerHTML = `
    <p><strong>Muslin Web</strong> runs the repository's own <code>muslin-core</code> ${esc(ver)} compiled to WebAssembly (${state.engine ? (state.engine.wasmBytes / 1024).toFixed(0) + " KB" : "?"}) with ${esc(state.backend)}. Current pattern: ${esc(state.template)} (${state.pattern ? state.pattern.pieces.length : 0} pieces)${r ? `; last run: ${r.steps} steps in ${state.wallMs.toFixed(0)} ms, ${Number(r.particles).toLocaleString("en-US")} particles, ${Number(r.triangles).toLocaleString("en-US")} triangles` : "; no simulation run yet"}.</p>
    <h3>What works</h3>
    <ul>
      <li><strong>Patterns:</strong> six built-in templates from <code>templates::create_pattern</code> (drape, panel, t-shirt, layered outfit, three-layer stack, shirt and pleated skirt) with their pieces, sewing relations, pins, pleats, trims and notches.</li>
      <li><strong>Pattern editing:</strong> move, add (split a segment) or remove outline points, grade with the core's M-based size table (XS–XXL), rename, duplicate, remove or draw blank polygon pieces, add/remove full darts and set intake, rotate, move or transfer darts, resize/add/remove pleats, add and remove notches and seam lines, set piece and per-edge seam allowances, sew or unsew seam lines, add/remove trims (button, zipper, piping) with a material from the 20 core fabric presets and kind-specific controls (buttonhole link and fasten/unfasten for buttons; open fraction for zippers; no extra controls for piping), add/remove buttonholes, drag trim and buttonhole ring handles in the 2D pattern view (trim: start along its edge and offset from it; buttonhole: centre) with one core edit per drag and one undo step, shift+click and rubber-band drag-select to select points, pieces, darts, trims, buttonholes, pins, tacks, pleats and seam allowances together (markers drawn from the core anchors), drag the selection centre handle to move them, drag the rotation handle (44 px above the centre) to rotate them around the selection centre, or press Delete/Backspace or the panel button to delete them — each action is one <code>muslin_core::edit::transform_selection</code> or <code>delete_selection</code> call and one undo step; in the 3D view the selected piece has a move ring and rotation knob and each selected point, trim or buttonhole has its own drag handle that moves only that item in the pattern plane; a tack can target a point, a line, a whole outline segment or a whole seam line (edge target); undo also works after a saved <code>.muslin</code> file is opened — and add/remove pin groups and tacks — all through <code>muslin_core::edit</code> and <code>muslin_core::markings</code>. Each accepted edit is validated, undoable (8 steps) and the next simulation runs on the edited pattern.</li>
      <li><strong>UV editor:</strong> after a simulation, build a seam-aware UV layout through <code>muslin_core::uv_edit::UvEditDocument</code>, mark or unmark manual seams on mesh edges, move/rotate/scale islands, repack, and undo/redo. The edit is stored in <code>Pattern::uv_edit</code> and saved in <code>.muslin</code>; OBJ (final pose and animation frames), glTF and GLB exports use the manual UV layout when it is present (with per-corner seams and island transforms); textured exports use the same layout. Manual UV edits are carried through decimation and remesh: the Export panel's mesh-density controls (decimate triangle target, uniform remesh, target edge mm) apply the core's QEM decimation/uniform remesh on the split manual-UV mesh, and the core report lists before/after counts and UV stretch and area distortion.</li>
      <li><strong>Trims and buttonholes in the views:</strong> the 2D pattern view draws every trim and buttonhole from the core's own trim mesh builders (<code>tm_attachments</code>), and the 3D view draws the simulated trim and buttonhole meshes bound to the cloth. Existing trims, buttonholes, pin groups and tacks can be edited in place (<code>set_trim</code>, <code>set_buttonhole</code>, <code>set_pin</code>, <code>set_tack</code>) or removed. A trim's material is one of the 20 <code>muslin_core</code> fabric presets: it is stored in the pattern, saved in <code>.muslin</code>, carried into the simulation result and used for the trim material in glTF/GLB export. The core reports each preset's base colour (linear RGB); the 2D view fills the trim mesh with its sRGB value and the 3D view uploads the linear value and lights it with the same shader as the cloth. Only the base colour is drawn: no texture, sheen or roughness, so very light presets (chiffon, organza, tulle, linen, canvas, fleece, cotton poplin) can look near-white and organza and tulle look close. No colour is invented: all 20 presets have a base colour in <code>muslin_core::fabric</code>. Buttonholes stay red and thread/teeth keep the accent colour. In the 2D view every trim and buttonhole has a ring handle: dragging a trim handle maps the pointer onto the trim's attachment edge and calls <code>set_trim</code> with a new start and offset; dragging a buttonhole handle calls <code>set_buttonhole</code> with a new centre. One drag is one edit and one undo step; the preview mesh follows the pointer rigidly and the core recomputes placement on release.</li>
      <li><strong>Validation, seam hints, collision and fabric/avatar:</strong> every pattern validation error from the core validator is listed with the offending piece and segment highlighted in the 2D view, selected on click, and counted in the status bar. Seam preview shows both seam lengths, the difference in millimetres and percent, warns past 15% before the relation exists, and asks which side absorbs the difference as ease or gathering (stored on the relation; the core mesher pairs the seams differently for ease, gather, or the old equal-fraction default and reports stitch count plus spacing per seam). A toggleable collision overlay (off by default) draws self-collision contacts coloured shallow/deep from <code>muslin_core::collision_overlay_vec3</code> with pair count, deepest depth, build time and final-frame index. Fabric swatches, the 20 fabric presets and core-baked 2D texture preview come from the core; avatar S/M/L sizes and A/T/arms-down/sitting poses come from the core enums; OBJ, glTF and GLB avatars import through the core parser, feed body collision on the next run and are drawn in the 3D view from the same core mesh (<code>imported_avatar_mesh</code>); the mannequin is drawn from <code>mannequin_mesh_custom</code>. The browser timeline plays the core frames (<code>simulate_with_frames</code>): Play/Pause timeline, Previous frame, Next frame, Loop playback, 0.5x/1x/2x speed and a scrub slider with the desktop state names (<code>frames</code>, <code>current_frame</code>, <code>playing</code>, <code>loop_playback</code>, <code>playback_speed</code>) and label Frame X / Y; playback uses the frame spacing from the core frame times divided by speed. Shared core animation: imported glTF/GLB clips are picked by name and posed by the core at each captured frame time, built-in Walk/Turn body motion moves the jointed mannequin that the cloth collides with (<code>animate_body_primitives</code>/<code>mannequin_mesh_animated</code>), and the rig summary (13 joints, walk/turn clips keyed on the solver frame times) comes from <code>generate_rig</code>. Not in the browser: rig export/editing and texture mapping on trims.</li>
      <li><strong>Project files:</strong> open a <code>.muslin</code> pattern file through the core reader (<code>Pattern::from_json</code>, validated) and save the current edited pattern as <code>.muslin</code>; an edited pattern and its saved UV edit survive a page reload by saving and opening the file.</li>
      <li><strong>Share link (no backend):</strong> the Share button builds a versioned link (<code>#pattern=v1z...</code> or <code>v1p...</code>) in the URL fragment with the template id and the edit operations, compressed with deflate-raw and base64url where the browser supports it. Opening the link rebuilds the pattern by replaying the edits through <code>muslin_core::edit</code>. The whole URL must be at or under 8,000 characters; a longer link is refused before copy, with the length and cap shown. A link does not carry the simulated mesh/drape or manual UV edits, and an opened <code>.muslin</code> file has no share link.</li>
      <li><strong>Thread:</strong> the cloth solver runs in a Web Worker with its own wasm instance; the page sends the current pattern JSON and settings, and loads the returned result back into the core for exports.</li>
      <li><strong>Simulation:</strong> the real particle cloth solver (<code>sim::simulate</code>, PBD constraints, stitch constraints, ground plane, optional avatar mannequin collision, wind, self-collision) compiled to wasm. You choose template, fabric preset, steps, mesh spacing, substeps, iterations, wind and self-collision. The step count, simulated time, particle and triangle counts, stretch error, stitch gap and wall time are real numbers measured around the call.</li>
      <li><strong>Views:</strong> 3D drape of the final cloth positions in WebGL 2 (with a WebGL 1 fallback via <code>?gl=1</code>) with orbit and zoom; 2D pattern view drawn from the core's pattern JSON (outlines, internal lines, labels, bounds).</li>
      <li><strong>Export:</strong> OBJ, glTF and GLB of the last result, an SVG preview, the full simulation JSON (<code>SimulationResult</code>) and the pattern JSON (<code>Pattern</code>), plus PNG snapshots of either view. A seam allowance set on a piece is part of the cloth mesh itself, so the extra outward panel geometry appears in the 3D drape and in the glTF/GLB export (checked in <code>check-web.mjs</code>: a 15 mm allowance adds vertices and triangles to the export). ASCII FBX, textured OBJ with MTL and a baked fabric-paint PNG, textured glTF and textured GLB are written by the core too, with a fabric-paint pattern selector (plain, stripes, checks, denim twill); exported OBJ and FBX parse back through the core importers. Mesh-density controls (QEM decimation triangle target, uniform remesh, target edge mm) with a report of before/after counts and UV distortion sit in the same panel.</li>
    </ul>
    <h3>Missing against the desktop app</h3>
    <ul>
      <li>Multi-select covers points, pieces, darts, trims, buttonholes, pins (point targets only; a seam pin has no free 2D position), tacks, pleats and piece seam allowances; a seam allowance has no 2D position, so a move leaves it unchanged while Delete removes its rules. Drag-select takes anchors inside the band. Deleting a point that a seam line uses is refused by the core with an error while nothing changes. A share link does not carry a .muslin file, the simulated mesh, manual UV edits or the last simulation result.</li>
      <li>Trim and buttonhole drag limits: a trim handle changes only its start along the attached edge and its offset from the edge (clamped to the edge length); it cannot change the attachment edge, spacing, size or angle. A buttonhole handle changes only its centre; angle and length stay numeric fields. Rotation is around the selection's bounding-box centre only (or 90° steps with the panel button); the 3D drag ring moves the selected piece in the pattern X/Y plane only (world Z is ignored) and needs a simulated cloth. Trim colour limits: only the flat base colour of the fabric preset is drawn (no texture, sheen or roughness); light presets (chiffon, organza, tulle, linen, canvas, fleece, cotton poplin) can look near-white and organza and tulle are close; buttonholes stay red and thread/teeth keep the accent. The 3D item handles move one selected point, trim or buttonhole at a time in the pattern plane (world Z is ignored); a line-target tack stays a line when edited, and an edge target follows a whole outline segment or seam line. Textured exports bake the fabric-paint PNG only for the cloth (no trim materials in the texture atlas).</li>
      <li>The wgpu studio renderer, fabric swatches on the 3D view, rig export/editing and trim texture/shading.</li>
      <li>Animated morph targets, library save/load and the AI prompt/spec/sketch workflows (FBX, textured OBJ/MTL/PNG, textured glTF/GLB exports and validation reports are in the Export/Inspector panels).</li>
      <li>The desktop library browser and MCP server/CLI. A single <code>.muslin</code> pattern file opens and saves here; the desktop's newer project workflow around the library is not in the page.</li>
    </ul>
    <h3>Not tested</h3>
    <ul>
      <li>A hardware GPU, Safari, iOS or a physical phone. The browser check runs in headless Chromium with SwiftShader (software GL). Headless Firefox 162 was also run for the core/UI features (web/checks/firefox-report.json), but WebGL did not start in that headless environment, so the 3D WebGL view was not exercised in Firefox.</li>
      <li>Large garments: the UI caps steps at 300 and mesh spacing at 20 mm. The solver runs single-threaded in a Web Worker, so the page stays animated but a very large run takes as long as the core takes; the core itself allows up to 1,000 steps and 5 mm spacing.</li>
      <li>Pattern edits and undo history are in memory only; saving to a <code>.muslin</code> file keeps the pattern across reloads, but the undo stack and last simulation result are not saved.</li>
    </ul>`;
}

function currentTheme() {
  return document.documentElement.getAttribute("data-color-mode") || "dark";
}
function applyTheme(mode) {
  document.documentElement.setAttribute("data-color-mode", mode);
  try { localStorage.setItem("muslin-web-theme", mode); } catch (e) {}
  const eff = mode === "auto" ? (window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark") : mode;
  $("theme-icon").innerHTML = icon(eff === "light" ? "sun" : "moon", 16);
  $("theme-toggle").title = `Colour mode: ${mode}`;
  for (const b of document.querySelectorAll("[data-theme-mode]")) {
    const on = b.getAttribute("data-theme-mode") === mode;
    b.classList.toggle("is-active", on);
    b.setAttribute("aria-pressed", on ? "true" : "false");
  }
  if (state.pattern) draw();
}
function cycleTheme() {
  const cur = currentTheme();
  applyTheme(cur === "dark" ? "light" : cur === "light" ? "auto" : "dark");
}

function wireStaticUi() {
  installPrimitives(document);
  const openStatus = (opener) => { buildStatusBody(); openDialog($("modal-status"), opener || $("btn-status")); };
  document.querySelectorAll("[data-icon]").forEach((el) => {
    el.innerHTML = icon(el.getAttribute("data-icon"), 16);
  });
  $("brand-icon").innerHTML = `<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path fill="currentColor" d="M3 4 H21 L18 12 L15 10 L12 14 L9 10 L6 12 Z M3 4 L6 12 V20 L3 18 Z M21 4 L18 12 V20 L21 18 Z"/></svg>`;
  applyTheme(currentTheme());
  for (const b of document.querySelectorAll(".tm-rail-btn")) {
    b.addEventListener("click", () => selectPanel(b.dataset.panel));
  }
  for (const t of document.querySelectorAll(".tm-view-tab")) {
    t.addEventListener("click", () => switchView(t.dataset.view));
  }
  $("btn-run").addEventListener("click", () => runSimulation());
  $("btn-run-top").addEventListener("click", () => runSimulation());
  $("btn-export").addEventListener("click", () => selectPanel("export"));
  $("btn-share").addEventListener("click", () => selectPanel("share"));
  $("btn-status").addEventListener("click", (ev) => openStatus(ev.currentTarget));
  $("banner-status-link").addEventListener("click", (ev) => openStatus(ev.currentTarget));
  $("theme-toggle").addEventListener("click", cycleTheme);
  for (const b of document.querySelectorAll("[data-theme-mode]")) {
    b.addEventListener("click", () => applyTheme(b.getAttribute("data-theme-mode")));
  }
  $("rail-add").addEventListener("click", () => {
    selectPanel("pattern");
    const add = $("btn-add-blank-piece");
    if (add) add.click();
  });
  $("rail-3d").addEventListener("click", () => switchView("3d"));
  $("rail-2d").addEventListener("click", () => switchView("2d"));
  $("rail-grid").addEventListener("click", () => {
    state.wireframe = !state.wireframe;
    const w = $("view-wire");
    if (w) w.checked = state.wireframe;
    $("rail-grid").classList.toggle("is-active", state.wireframe);
    $("rail-grid").setAttribute("aria-pressed", state.wireframe ? "true" : "false");
    draw();
  });
  $("rail-expand").addEventListener("click", () => {
    const on = $("app").classList.toggle("is-expanded");
    $("rail-expand").classList.toggle("is-active", on);
    $("rail-expand").setAttribute("aria-pressed", on ? "true" : "false");
    resizeCanvases();
    draw();
  });
  $("rail-panel-toggle").addEventListener("click", () => {
    const hidden = $("app").classList.toggle("is-inspector-hidden");
    $("rail-panel-toggle").classList.toggle("is-active", !hidden);
    $("rail-panel-toggle").setAttribute("aria-pressed", hidden ? "false" : "true");
    resizeCanvases();
    draw();
  });
  $("insp-undo").addEventListener("click", () => doUndoRedo("undo"));
  $("insp-redo").addEventListener("click", () => doUndoRedo("redo"));
  $("insp-reset").addEventListener("click", () => resetCamera());
  $("insp-run").addEventListener("click", () => runSimulation());
  $("btn-reset-cam").addEventListener("click", () => resetCamera());
  if ($("tl-play")) {
    $("tl-play").addEventListener("click", () => togglePlayback());
    $("tl-prev").addEventListener("click", () => stepFrame(-1));
    $("tl-next").addEventListener("click", () => stepFrame(1));
    $("tl-loop").addEventListener("click", () => { state.loop_playback = !state.loop_playback; updateTimeline(); });
    $("tl-speed").addEventListener("click", () => {
      state.playback_speed = state.playback_speed < 0.75 ? 1.0 : state.playback_speed < 1.5 ? 2.0 : 0.5;
      updateTimeline();
    });
    $("tl-track").addEventListener("input", (ev) => { stopPlayback(); applyFrame(Number(ev.target.value)); });
    updateTimeline();
  }
  $("btn-zoom-in").addEventListener("click", () => { state.camera.dist = Math.max(1, state.camera.dist * 0.86); draw(); });
  $("btn-zoom-out").addEventListener("click", () => { state.camera.dist = Math.min(7, state.camera.dist * 1.16); draw(); });
  for (const el of document.querySelectorAll("[data-close]")) {
    el.addEventListener("click", () => { closeDialog($("modal-" + el.getAttribute("data-close"))); });
  }
  window.addEventListener("keydown", (ev) => {
    const tag = (ev.target && ev.target.tagName) || "";
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (ev.key.toLowerCase() === "r") resetCamera();
    else if (ev.key === "Escape") closeDialog($("modal-status"));
    else if ((ev.key === "Delete" || ev.key === "Backspace") && state.view === "2d" && state.selection.length) {
      ev.preventDefault();
      deleteSelection();
    }
  });
}

async function boot() {
  wireStaticUi();
  startSimWorker();
  try {
    initGL();
  } catch (err) {
    setMessage("WebGL could not start: " + (err.message || err), true);
    $("canvas-msg").textContent = "WebGL is not available in this browser.";
    $("canvas-msg").hidden = false;
  }
  updateStatus();
  try {
    state.engine = await enginePromise;
    const build = await fetch("build.json").then((r) => (r.ok ? r.json() : null)).catch(() => null);
    if (build) $("build-id").textContent = `${build.version} · ${build.commit}`;
    state.templates = state.engine.templates();
    state.fabrics = state.engine.fabrics();
    state.avatarOptions = state.engine.avatarOptions();
    state.avatar = currentTemplateInfo().avatar;
    refreshFabricPreview();
    setMessage("Building the opening drape pattern with muslin-core…");
    await loadPattern();
    if (location.hash.startsWith("#pattern=") || location.hash.startsWith("#run=")) state.shareBoot = await applyShareLink(location.hash, { autoRun: false });
    const carriedPanel = state.shareBoot && state.shareBoot.ok && state.shareBoot.version === 5 && state.shareBoot.viewStateCarried ? state.shareBoot.viewStateCarried.panel : null;
    selectPanel(carriedPanel && PANEL_META[carriedPanel] ? carriedPanel : "pattern");
    updateStatus();
    // Run the opening drape so the 3D view opens with real cloth. A pattern
    // link shows the rebuilt pattern only; a run link starts its drape with
    // the link's settings.
    const bootDraughtOk = state.shareBoot && state.shareBoot.ok && (state.shareBoot.drapeLoaded || state.shareBoot.kind !== "run");
    if (!bootDraughtOk) await runSimulation();
    if (state.shareBoot) {
      if (state.shareBoot.ok && state.shareBoot.kind === "run" && !state.shareBoot.drapeLoaded) {
        if (state.result) {
          state.shareBoot.ran = true;
          state.shareBoot.runResult = { steps: state.result.steps, particles: state.result.particles, triangles: state.result.triangles, wallMs: state.wallMs, simulatedTimeS: state.result.simulatedTimeS };
          setMessage(`Opened shared #run link: rebuilt the ${state.shareBoot.template} pattern with ${state.shareBoot.edits} edit${state.shareBoot.edits === 1 ? "" : "s"} and ran the drape (${describeRunSettings(state.shareBoot.run)}): ${Number(state.result.particles).toLocaleString("en-US")} particles, ${Number(state.result.triangles).toLocaleString("en-US")} triangles in ${state.wallMs.toFixed(0)} ms. The mesh is computed here, not carried.`);
        } else {
          state.shareBoot.ok = false;
          state.shareBoot.error = "the drape run failed";
          setMessage(`Opened shared #run link, but the drape run failed: ${state.lastError || "see the message above"}`, true);
        }
      } else if (state.shareBoot.ok && state.shareBoot.drapeLoaded) {
        setMessage(`Opened shared v${state.shareBoot.version} full link: restored the carried full pattern (including manual UV edits), final drape (${Number(state.result ? state.result.particles : 0).toLocaleString("en-US")} particles, ${Number(state.result ? state.result.triangles : 0).toLocaleString("en-US")} triangles, ${state.result ? state.result.steps : 0} steps)${state.shareBoot.version === 5 ? `, ${state.shareBoot.timelineFramesCarried} timeline frames, ${state.shareBoot.rigClipsCarried} rig clips and the view/camera/theme/panel state. ${V5_NOT_CARRIED}` : `. ${FULL_NOT_CARRIED}`}`);
      } else if (state.shareBoot.ok) setMessage(`Opened shared link: rebuilt the ${state.shareBoot.template} pattern with ${state.shareBoot.edits} edit${state.shareBoot.edits === 1 ? "" : "s"} in ${state.shareBoot.ms.toFixed(1)} ms. The simulated mesh and manual UV edits are not in a link. Press Run simulation to drape it.`);
      else setMessage(`Share link not opened: ${state.shareBoot.error}`, true);
    }
    state.ready = true;
  } catch (err) {
    setMessage("Could not start Muslin Web: " + (err.message || err), true);
  }
}

window.__muslin = {
  solverThreads: () => detectSolverThreads(),
  plannedWorkerPool: (hw) => planWorkerPool(hw),
  threadsMaxWorkers: THREADS_MAX_WORKERS,
  status: () => ({
    ready: state.ready,
    backend: state.backend,
    coreVersion: state.engine ? state.engine.version : "",
    wasmBytes: state.engine ? state.engine.wasmBytes : 0,
    view: state.view,
    panel: state.panel,
    template: state.template,
    patternOrigin: state.patternOrigin,
    patternImport: state.patternImport ? { ...state.patternImport, ignored_metadata: (state.patternImport.ignored_metadata || []).slice() } : null,
    editCount: state.editLog.length,
    redoCount: state.redoLog.length,
    share: state.share ? { available: !state.share.overCap, edits: state.share.edits, length: state.share.length, cap: state.share.cap, overCap: state.share.overCap, overBy: state.share.overBy, payloadBytes: state.share.payloadBytes, encodedBytes: state.share.encodedBytes, compressed: state.share.compressed, version: state.share.version, mode: state.share.mode, kind: state.share.kind || "pattern" } : null,
    shareRun: state.shareRun ? { available: !state.shareRun.overCap, edits: state.shareRun.edits, length: state.shareRun.length, cap: state.shareRun.cap, overCap: state.shareRun.overCap, overBy: state.shareRun.overBy, payloadBytes: state.shareRun.payloadBytes, encodedBytes: state.shareRun.encodedBytes, compressed: state.shareRun.compressed, version: state.shareRun.version, mode: state.shareRun.mode, kind: state.shareRun.kind, run: state.shareRun.run ? { ...state.shareRun.run } : null } : null,
    shareFull: state.shareFull ? { available: !state.shareFull.overCap, full: true, drape: state.shareFull.drape, length: state.shareFull.length, cap: state.shareFull.cap, overCap: state.shareFull.overCap, overBy: state.shareFull.overBy, payloadBytes: state.shareFull.payloadBytes, encodedBytes: state.shareFull.encodedBytes, compressed: state.shareFull.compressed, version: state.shareFull.version, mode: state.shareFull.mode, kind: state.shareFull.kind } : null,
    shareFullRun: state.shareFullRun ? { available: !state.shareFullRun.overCap, full: true, drape: state.shareFullRun.drape, length: state.shareFullRun.length, cap: state.shareFullRun.cap, overCap: state.shareFullRun.overCap, overBy: state.shareFullRun.overBy, payloadBytes: state.shareFullRun.payloadBytes, encodedBytes: state.shareFullRun.encodedBytes, compressed: state.shareFullRun.compressed, version: state.shareFullRun.version, mode: state.shareFullRun.mode, kind: state.shareFullRun.kind, run: state.shareFullRun.run ? { ...state.shareFullRun.run } : null } : null,
    shareV5: state.shareV5 ? { available: !state.shareV5.overCap, full: true, v5: true, drape: state.shareV5.drape, timelineFrames: state.shareV5.timelineFrames, rigClips: state.shareV5.rigClips, viewState: state.shareV5.viewState, length: state.shareV5.length, cap: state.shareV5.cap, overCap: state.shareV5.overCap, overBy: state.shareV5.overBy, payloadBytes: state.shareV5.payloadBytes, encodedBytes: state.shareV5.encodedBytes, compressed: state.shareV5.compressed, version: state.shareV5.version, mode: state.shareV5.mode, kind: state.shareV5.kind } : null,
    shareV5Run: state.shareV5Run ? { available: !state.shareV5Run.overCap, full: true, v5: true, drape: state.shareV5Run.drape, timelineFrames: state.shareV5Run.timelineFrames, rigClips: state.shareV5Run.rigClips, viewState: state.shareV5Run.viewState, length: state.shareV5Run.length, cap: state.shareV5Run.cap, overCap: state.shareV5Run.overCap, overBy: state.shareV5Run.overBy, payloadBytes: state.shareV5Run.payloadBytes, encodedBytes: state.shareV5Run.encodedBytes, compressed: state.shareV5Run.compressed, version: state.shareV5Run.version, mode: state.shareV5Run.mode, kind: state.shareV5Run.kind, run: state.shareV5Run.run ? { ...state.shareV5Run.run } : null } : null,
    shareV5PatAnalysis: summarizeAnalysis(state.shareV5PatAnalysis),
    shareV5Analysis: summarizeAnalysis(state.shareV5Analysis),
    viewStateNow: fullShareViewState(),
    rigFull: state.rigFull ? {
      joints: state.rigFull.joints.length,
      clips: state.rigFull.clips.map((c) => ({ name: c.name, timesS: (c.times_s || []).slice(), tracks: (c.tracks || []).map((tr) => ({ joint: tr.joint, keys: (tr.rotations || []).length, rotations: (tr.rotations || []).length, translations: (tr.translations || []).length })) })),
    } : null,
    shareNotCarried: shareNotCarriedItems(),
    notCarriedAtCopy: state.notCarriedAtCopy ? { which: state.notCarriedAtCopy.which, text: state.notCarriedAtCopy.text, items: state.notCarriedAtCopy.items.map((i) => ({ ...i })) } : null,
    shareAnalysis: summarizeAnalysis(state.shareAnalysis),
    sharePatAnalysis: summarizeAnalysis(state.sharePatAnalysis),
    simCapWarning: state.simCapWarning || "",
    shareBoot: state.shareBoot ? { ...state.shareBoot } : null,
    shareLast: state.shareLast ? { ...state.shareLast } : null,
    shareBase: readShareBase(),
    shareShort: state.shareShort ? { ...state.shareShort } : null,
    shareHistory: readShareHistory().length,
    fabric: state.fabric,
    fabricPattern: state.fabricPattern,
    fabrics: state.fabrics.length,
    fabricPreviewLoaded: Boolean(state.fabricPreviewImg),
    clothTexture3d: state.drawnTexture ? { ...state.drawnTexture } : null,
    bodySize: state.bodySize,
    bodyPose: state.bodyPose,
    bodySizes: state.avatarOptions.sizes.length,
    bodyPoses: state.avatarOptions.poses.length,
    importedAvatar: state.importedAvatarSummary ? { ...state.importedAvatarSummary } : null,
    avatarMeasurements: state.avatarMeasurements ? true : false,
    poseBlend: state.poseBlend ? true : false,
    avatarMesh: state.avatarMesh && state.drawnAvatar ? { ...state.drawnAvatar } : (state.avatarMesh ? { source: state.avatarMesh.source, vertices: state.avatarMesh.vertices, triangles: state.avatarMesh.triangles, bodySize: state.avatarMesh.bodySize, bodyPose: state.avatarMesh.bodyPose, draws: 0 } : null),
    bodyMotion: state.bodyMotion,
    bodyMotionCycles: state.bodyMotionCycles,
    bodyMotionPeakDisplacementM: state.bodyMotionPeakDisplacementM,
    rigAnimation: state.rigAnimation,
    rig: state.rig ? { jointCount: state.rig.jointCount, joints: state.rig.joints, clips: state.rig.clips, ikHandles: state.rig.ikHandles || [], secondaryRig: state.rig.secondaryRig || null } : null,
    rigEditMessage: state.rigEditMessage || "",
    rigIkReport: state.rigIkReport ? { ...state.rigIkReport } : null,
    rigExport: state.rigExport ? { ...state.rigExport } : null,
    rigPreview: state.rigPreview ? {
      clip: state.rigPreview.clip,
      timeS: state.rigPreview.timeS,
      durationS: state.rigPreview.durationS,
      elapsedMs: state.rigPreview.elapsedMs,
      maxDisplacementM: state.rigPreview.maxDisplacementM,
      movedVertices: state.rigPreview.movedVertices,
      vertices: state.rigPreview.vertices,
      joints: state.rigPreview.joints,
      iterations: state.rigPreview.iterations,
      jointWorldPositions: state.rigPreview.jointWorldPositions,
    } : null,
    rigPreviewClip: state.rigPreviewClip,
    rigPreviewPlaying: state.rigPreviewPlaying,
    rigPreviewSpeed: state.rigPreviewSpeed,
    rigPreviewShowSkeleton: state.rigPreviewShowSkeleton,
    rigSkin: {
      paintMode: Boolean(state.rigPaintMode),
      paintJoint: rigPaintJointName(),
      strokes: state.rigStrokes || 0,
      report: state.rigPaintReport ? { ...state.rigPaintReport } : null,
      poseEnabled: Boolean(state.rigPoseEnabled),
      poseActive: Boolean(state.rigPose && state.rigPose.active),
      pose: state.rigPose && state.rigPose.report ? { ...state.rigPose.report, positions: undefined } : null,
    },
    frameIntervalS: state.frameIntervalS,
    playbackIntervalS: frameIntervalSeconds() / Math.max(0.25, state.playback_speed),
    frameTimesS: state.frames.map((f) => f.simulatedTimeS),
    clothCentroidXZ: (() => {
      const p = state.positions;
      if (!p || p.length < 3) return null;
      let x = 0;
      let z = 0;
      const n = Math.floor(p.length / 3);
      for (let i = 0; i < n; i++) {
        x += p[i * 3];
        z += p[i * 3 + 2];
      }
      return [x / n, z / n];
    })(),
    bodyFrame: bodyFrameStatus(),
    mapping: state.mapping ? {
      active: state.viewMapping,
      particles: state.mapping.particles,
      triangles: state.mapping.triangleCount,
      layerSpacingM: state.mapping.layerSpacingM,
      bodySize: state.mapping.bodySize,
      bodyPose: state.mapping.bodyPose,
      firstPosition: state.mapping.firstPosition.slice(),
      error: state.mappingError,
    } : { active: false, particles: 0, triangles: 0, error: state.mappingError },
    frameFirstPosition: state.frames.length ? [state.frames[0].positions[0], state.frames[0].positions[1], state.frames[0].positions[2]] : null,
    validationCount: (state.validation || []).length,
    validation: (state.validation || []).map((v) => ({ ...v })),
    showCollision: state.showCollision,
    collision: state.collision ? { frame: state.collision.frame, frameCount: state.collision.frameCount, contactPairs: state.collision.overlay.contact_pairs, maxDepthMm: state.collision.overlay.max_depth_mm, elapsedMs: state.collision.overlay.elapsed_ms } : null,
    stepsSetting: state.steps,
    spacingMm: state.spacingMm,
    substeps: state.substeps,
    iterations: state.iterations,
    windSpeedMS: state.windSpeedMS,
    selfCollision: state.selfCollision,
    avatar: state.avatar,
    steps: state.result ? state.steps : 0,
    frames: state.frames.length,
    current_frame: state.current_frame,
    playing: state.playing,
    loop_playback: state.loop_playback,
    playback_speed: state.playback_speed,
    frameSteps: state.frames.map((f) => f.step),
    frameTimeS: state.frames.length ? state.frames[state.current_frame].simulatedTimeS : null,
    lastMs: state.wallMs,
    hasResult: Boolean(state.result),
    attachments: state.attachments ? {
      trims: (state.attachments.trims || []).map((t) => ({ id: t.id, kind: t.kind, piece: t.piece, vertices: t.vertices.length, triangles: t.triangles.length, threadTriangles: (t.threadTriangles || []).length })),
      buttonholes: (state.attachments.buttonholes || []).map((h) => ({ id: h.id, piece: h.piece, vertices: h.vertices.length, triangles: h.triangles.length })),
      pins: (state.attachments.pins || []).map((p) => ({ id: p.id, piece: p.piece, kind: p.kind, at: p.at, seam: p.seam ?? null })),
      tacks: (state.attachments.tacks || []).map((t) => ({ id: t.id, pieceA: t.pieceA, atA: t.atA, targetKind: t.targetKind, targetPiece: t.targetPiece, targetLine: t.targetLine, targetAt: t.targetAt, segment: t.segment ?? null, seam: t.seam ?? null })),
      pleats: (state.attachments.pleats || []).map((p) => ({ id: p.id, piece: p.piece, start: p.start, end: p.end, at: p.at })),
      seamAllowances: (state.attachments.seamAllowances || []).map((r) => ({ piece: r.piece, at: r.at, allowMm: r.allowMm, rules: r.rules })),
    } : null,
    simTrims: (state.trims || []).map((t) => ({ id: t.id, kind: t.kind, material: t.material || null, color: t.color || null, piece: t.piece, vertices: t.vertices.length / 3, triangles: t.triangles.length / 3, threadTriangles: (t.threadTriangles || []).length / 3 })),
    simButtonholes: (state.buttonholes || []).map((h) => ({ id: h.id, piece: h.piece, vertices: h.vertices.length / 3, triangles: h.triangles.length / 3 })),
    overlayDraw: state.overlayDraw || null,
    result: state.result ? {
      steps: state.result.steps,
      simulatedTimeS: state.result.simulatedTimeS,
      particles: state.result.particles,
      triangles: state.result.triangles,
      pieces: state.result.pieces,
      coreVersion: state.result.coreVersion,
      summary: state.result.summary,
    } : null,
    worker: Boolean(simWorker),
    simPath: state.simPath,
    solverMode: state.solverMode || (state.simPath === "worker" ? "" : "single-thread"),
    pattern: state.pattern ? (() => {
      const p = state.pattern;
      const darts = [];
      const seamLines = [];
      for (const pc of p.pieces || []) {
        for (const line of pc.internal_lines || []) {
          if (line.kind === "dart" && line.dart) {
            const a = xy(line.dart.leg_a);
            const b = xy(line.dart.leg_b);
            darts.push({ piece: pc.id, line: line.id, intakeMm: Math.hypot(a[0] - b[0], a[1] - b[1]), apex: xy(line.dart.apex), mouth: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] });
          }
        }
        for (const sm of pc.seam_lines || []) seamLines.push({ piece: pc.id, id: sm.id, segments: sm.segment_ids });
      }
      return {
        name: p.name,
        pieces: p.pieces.length,
        pieceIds: p.pieces.map((pc) => pc.id),
        pieceNames: p.pieces.map((pc) => pc.name),
        sewing: p.sewing ? p.sewing.length : 0,
        sewings: (p.sewing || []).map((sw) => ({ id: sw.id, name: sw.name, a: sw.a, b: sw.b, reverse_b: sw.reverse_b })),
        seamAllowances: (p.seam_allowances || []).map((r) => ({ piece: r.piece, segment: r.segment ?? null, allow_mm: r.allow_mm })),
        trims: (p.trims || []).map((tr) => ({ id: tr.id, name: tr.name, piece: tr.piece, kind: tr.kind, material: tr.material, attachment: tr.attachment, seam: tr.seam ?? null, line: tr.line ?? null, spacing_mm: tr.spacing_mm, size_mm: tr.size_mm, offset_mm: tr.offset_mm, start_mm: tr.start_mm, buttonhole: tr.buttonhole ?? null, fastened: tr.fastened, open_fraction: tr.open_fraction })),
        buttonholes: (p.buttonholes || []).map((h) => ({ id: h.id, name: h.name, piece: h.piece, at: xy(h.at), angle_deg: h.angle_deg, length_mm: h.length_mm })),
        pins: (p.pins || []).map((pin) => ({ id: pin.id, piece: pin.piece, target: pin.target, release_step: pin.release_step ?? null })),
        tacks: (p.tacks || []).map((tk) => ({ id: tk.id, name: tk.name, pieceA: tk.piece_a, atA: xy(tk.at_a), target: tk.target, release_step: tk.release_step ?? null })),
        hasUvEdit: Boolean(p.uv_edit),
        uvSeams: p.uv_edit && p.uv_edit.manual_seams ? p.uv_edit.manual_seams.length : 0,
        pleats: (p.pleats || []).map((pl) => ({ id: pl.id, piece: pl.piece, name: pl.name, width_mm: pl.width_mm, depth_mm: pl.depth_mm, kind: pl.kind })),
        darts,
        notches: (p.notches || []).map((n) => ({ id: n.id, piece: n.piece, segment: n.segment, t: n.t, kind: n.kind, depth_mm: n.depth_mm, label: n.label ?? null })),
        seamLines,
        segmentCounts: (p.pieces || []).map((pc) => (pc.outline && pc.outline.segments ? pc.outline.segments.length : 0)),
      };
    })() : null,
    uv: state.uv ? {
      islands: state.uv.islandCount,
      manualSeams: (state.uv.manualSeams || []).length,
      transforms: (state.uv.transforms || []).length,
      undoDepth: state.uv.undoDepth,
      redoDepth: state.uv.redoDepth,
      stretchMax: state.uv.stats ? state.uv.stats.stretch_error_max : null,
      overlapFree: state.uv.overlap ? state.uv.overlap.overlap_free : null,
      seamCutEdges: state.uv.seamCutEdges,
      islandTransforms: state.uv.islandTransforms,
    } : null,
    uvIsland: state.uvIsland,
    edit: { ...state.edit },
    undoDepth: state.undoDepth,
    redoDepth: state.redoDepth,
    exportReport: state.exportReport || null,
    points: editablePoints().map((p) => ({ piece: p.piece, point: p.point, x: p.x, y: p.y })).slice(0, 40),
    message: state.message,
    lastError: state.lastError,
    camera: { ...state.camera },
    wireframe: state.wireframe,
  }),
  renderNow: () => (state.view === "3d" ? readGLPixels() : read2DPixels()),
  overlayNow: () => readOverlayPixels(),
  avatarPixels: () => readAvatarPixels(),
  attachments: () => state.attachments,
  validation: () => (state.validation || []).map((issue) => ({ ...issue, text: validationIssueText(issue) })),
  attachmentDraw: () => state.attachmentDraw,
  handleDraw: () => state.handleDraw || null,
  markerPositions: () => state.markerDraw || [],
  bandDraw: () => state.bandDraw || null,
  bandLast: () => state.bandLast || null,
  drag3dItems: () => state.drag3dItems || [],
  drag3dItemHandles: () => drag3dItemHandles().map((h) => ({ key: h.key, type: h.type, piece: h.piece, mm: h.mm, x: h.x, y: h.y, world: h.world })),
  basisAt: (world) => drag3dBasis(world),
  pieceOutline: (pieceId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    return pc ? {
      start: xy(pc.outline.start),
      segments: (pc.outline.segments || []).map((sg) => ({ id: sg.id, to: xy(sg.to) })),
      seams: (pc.seam_lines || []).map((sm) => ({ id: sm.id, segment_ids: sm.segment_ids })),
    } : null;
  },
  exportReport: () => state.exportReport || null,
  exportSettings: () => exportSettings(),
  meshImport: (format, text) => state.engine.meshImport(format, text),
  selectionDraw: () => state.selectionDraw || null,
  selection: () => state.selection.map((it) => ({ ...it, key: selectionKey(it) })),
  // Screen positions (CSS pixels, client coordinates) of outline points in the 2D view.
  editablePointPositions: () => {
    const t = state.view2d;
    if (!t || !state.pattern || state.view !== "2d") return [];
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    return editablePoints().map((pt) => ({
      piece: pt.piece, point: pt.point, field: pt.field, x: pt.x, y: pt.y,
      cssX: rect.left + (t.ox + pt.x * t.scale) / dpr,
      cssY: rect.top + (t.oy - pt.y * t.scale) / dpr,
    }));
  },
  // Screen positions (CSS pixels, client coordinates) of piece outline centroids in the 2D view.
  pieceCentrePositions: () => {
    const t = state.view2d;
    if (!t || !state.pattern || state.view !== "2d") return [];
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    return (state.pattern.pieces || []).map((piece) => {
      const pts = flattenOutline(piece);
      const cx = pts.reduce((a, p) => a + p[0], 0) / Math.max(1, pts.length);
      const cy = pts.reduce((a, p) => a + p[1], 0) / Math.max(1, pts.length);
      return { piece: piece.id, x: cx, y: cy, cssX: rect.left + (t.ox + cx * t.scale) / dpr, cssY: rect.top + (t.oy - cy * t.scale) / dpr };
    });
  },
  // Screen positions (CSS pixels, client coordinates) of the selection centre and rotation handles.
  selectionHandles: () => {
    const t = state.view2d;
    if (!t || !state.pattern || state.view !== "2d") return null;
    const frame = selectionFrame();
    if (!frame) return null;
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    const knob = selectionKnobPx(t, frame, dpr);
    return {
      count: state.selection.length,
      centre: { x: frame.cx, y: frame.cy },
      scale: t.scale, dpr,
      centreCss: { x: rect.left + (t.ox + frame.cx * t.scale) / dpr, y: rect.top + (t.oy - frame.cy * t.scale) / dpr },
      knobCss: { x: rect.left + knob[0] / dpr, y: rect.top + knob[1] / dpr },
    };
  },
  editablePoint: (piece, point) => {
    const found = editablePoints().find((pt) => pt.piece === piece && pt.point === point);
    return found ? { piece: found.piece, point: found.point, x: found.x, y: found.y } : null;
  },
  pieceStart: (pieceId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    return pc ? xy(pc.outline.start) : null;
  },
  pieceSegmentCount: (pieceId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    return pc ? (pc.outline.segments || []).length : 0;
  },
  dartGeometry: (pieceId, lineId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    const ln = pc && (pc.internal_lines || []).find((l) => l.id === lineId && l.dart);
    if (!ln) return null;
    const a = xy(ln.dart.leg_a), b = xy(ln.dart.leg_b);
    return { apex: xy(ln.dart.apex), legA: a, legB: b, mouth: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] };
  },
  // Dart apex and mouth positions in CSS client coordinates in the 2D view.
  dartPositions: () => {
    if (!state.pattern || state.view !== "2d") return [];
    const out = [];
    for (const piece of state.pattern.pieces || []) {
      for (const line of piece.internal_lines || []) {
        if (line.kind !== "dart" || !line.dart) continue;
        const apex = xy(line.dart.apex), a = xy(line.dart.leg_a), b = xy(line.dart.leg_b);
        const mouth = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
        out.push({ piece: piece.id, line: line.id, apexCss: window.__muslin.mmToCss(apex[0], apex[1]), mouthCss: window.__muslin.mmToCss(mouth[0], mouth[1]) });
      }
    }
    return out;
  },
  // Flattened piece outlines in CSS client coordinates in the 2D view.
  piecePolygons: () => {
    const t = state.view2d;
    if (!t || !state.pattern || state.view !== "2d") return [];
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    return (state.pattern.pieces || []).map((piece) => ({
      piece: piece.id,
      pts: flattenOutline(piece).map(([x, y]) => ({ x: rect.left + (t.ox + x * t.scale) / dpr, y: rect.top + (t.oy - y * t.scale) / dpr })),
    }));
  },
  // Pattern millimetres to CSS client coordinates in the 2D view.
  mmToCss: (x, y) => {
    const t = state.view2d;
    if (!t || state.view !== "2d") return null;
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    return { x: rect.left + (t.ox + x * t.scale) / dpr, y: rect.top + (t.oy - y * t.scale) / dpr };
  },
  // Screen positions (CSS pixels, client coordinates) of the 2D trim/buttonhole handles.
  handlePositions: () => {
    const t = state.view2d;
    if (!t || !state.pattern || state.view !== "2d") return [];
    const rect = canvas2d.getBoundingClientRect();
    const dpr = t.dpr || 1;
    return attachmentHandles().map((h) => ({
      kind: h.kind, id: h.id, piece: h.piece, subkind: h.subkind,
      x: h.x, y: h.y, dpr, scale: t.scale,
      cssX: rect.left + (t.ox + h.x * t.scale) / dpr,
      cssY: rect.top + (t.oy - h.y * t.scale) / dpr,
    }));
  },
  uvDetail: () => state.uv,
  shareLink: () => (state.patternOrigin === "template" ? buildShareLink(location.href.split("#")[0], state.template, state.editLog) : Promise.resolve(null)),
  patternJsonText: () => new TextDecoder().decode(state.engine.patternJson()),
  rigImportJson: (text) => importRigJsonText(text),
  // Measurement probe: time `runs` calls of one rig action through the same wasm entry
  // point (tm_rig_apply) the IK panel calls. `build` is called before every run so each run
  // sends a fresh action object. Returns the sorted wall times in ms and the last report.
  rigApplyTimed: (build, runs) => {
    const n = Math.max(1, Number(runs) || 1);
    const times = [];
    let res = null;
    let batchMs = 0;
    for (let i = 0; i < n; i++) {
      const params = typeof build === "function" ? build(i) : build;
      const t0 = performance.now();
      res = state.engine.rigApply(params);
      const dt = performance.now() - t0;
      batchMs += dt;
      times.push(dt);
    }
    times.sort((a, b) => a - b);
    return {
      runs: n,
      medianMs: times[Math.floor(n / 2)],
      minMs: times[0],
      maxMs: times[n - 1],
      batchMs,
      perCallMs: batchMs / n,
      message: res ? res.message || "" : "",
      report: res && res.ikReport ? res.ikReport : null,
      handle: res && res.rig && res.rig.ikHandles && res.rig.ikHandles[0] ? res.rig.ikHandles[0] : null,
    };
  },
  runLinkFor: (ops, run) => buildShareLink(location.href.split("#")[0], state.template, ops, { run: run || currentRunSettings() }),
  analyzeRun: (ops, run) => analyzeRunLink(location.href.split("#")[0], state.template, ops, run || currentRunSettings(), { fabrics: FABRIC_IDS }),
  notCarried: () => shareNotCarriedItems(),
  applyShare: (raw) => applyShareLink(raw),
  drag3dHandle: () => drag3dHandle(),
  drag3dRotateHandle: () => drag3dRotateHandle(),
  /** Screen position of the cloth vertex with the strongest weight for a joint (for paint tests). */
  rigPaintProbe: (joint) => {
    if (!state.rig || !state.positions || state.view !== "3d") return null;
    const name = joint || rigPaintJointName();
    const res = state.engine.rigApply({ action: "weights", joint: name });
    const skin = res.skin || {};
    const weights = skin.weights || [];
    let best = -1, bestW = -1;
    for (let i = 0; i < weights.length; i++) {
      if (weights[i] > bestW) { bestW = weights[i]; best = i; }
    }
    if (best < 0) return null;
    const world = [state.positions[best * 3], state.positions[best * 3 + 1], state.positions[best * 3 + 2]];
    const css = projectWorldCss(world);
    return { joint: skin.joint, jointName: skin.jointName, vertex: best, weight: bestW, world, css };
  },
  /** Current skin weights for one joint (array of per-vertex weights). */
  rigSkinWeights: (joint) => {
    if (!state.rig) return null;
    return state.engine.rigApply({ action: "weights", joint: joint || rigPaintJointName() }).skin || null;
  },
  rigSkinState: () => ({
    paintMode: Boolean(state.rigPaintMode),
    paintJoint: rigPaintJointName(),
    strokes: state.rigStrokes || 0,
    report: state.rigPaintReport ? { ...state.rigPaintReport } : null,
    poseEnabled: Boolean(state.rigPoseEnabled),
    poseActive: Boolean(state.rigPose && state.rigPose.active),
    pose: state.rigPose && state.rigPose.report ? { ...state.rigPose.report, positions: undefined } : null,
  }),
  poseSnapshot: () => (state.rigPose && state.rigPose.active ? Array.from(state.rigPose.positions) : null),
  handleBasis: (pieceId) => { const w = pieceRegionMean(pieceId); return w ? drag3dBasis(w) : null; },
  pieceParticleMean: (pieceId) => pieceRegionMean(pieceId),
  pieceBounds: (pieceId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    return pc ? pieceBounds(pc) : null;
  },
  pieceOutlineStart: (pieceId) => {
    const pc = state.pattern && (state.pattern.pieces || []).find((p) => p.id === pieceId);
    return pc ? xy(pc.outline.start) : null;
  },
  positionsSnapshot: () => (state.positions ? Array.from(state.positions) : null),
  mapPatternOnAvatar: () => mapPatternOnAvatar(),
  applyFrame: (index) => applyFrame(index),
  simulateDirect: (params) => {
    const t0 = performance.now();
    const data = state.engine.simulate(params);
    return { wallMs: performance.now() - t0, steps: data.steps, particles: data.particles, triangles: data.triangles };
  },
};

boot();
