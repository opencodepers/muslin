// Muslin Web: browser studio around muslin-core (WebAssembly). The core builds
// the pattern templates, runs the real particle cloth solver and writes the
// exports. This file is the Primer workspace, the WebGL 3D drape view, the 2D
// pattern canvas and the export buttons.

import { loadEngine } from "./wasm.js";
import { icon } from "./icons.js";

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
  template: "drape",
  fabric: "cotton_poplin",
  steps: 60,
  spacingMm: 45,
  substeps: 1,
  iterations: 4,
  avatar: false,
  windSpeedMS: 0,
  selfCollision: false,
  pattern: null,
  edit: { piece: null, point: "start" },
  editSel: {},
  simPath: "main",
  undoDepth: 0,
  redoDepth: 0,
  result: null,
  positions: null,
  triangles: null,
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
const canvas3d = $("viewport3d");
const canvas2d = $("viewport2d");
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
attribute vec3 a_pos; attribute vec3 a_nrm; attribute vec3 a_col;
uniform mat4 u_mvp; uniform float u_pos_scale; varying vec3 v_nrm; varying vec3 v_col;
void main() { v_nrm = a_nrm; v_col = a_col; gl_Position = u_mvp * vec4(a_pos * u_pos_scale, 1.0); }`;
const clothFS = `
precision mediump float;
varying vec3 v_nrm; varying vec3 v_col; uniform float u_wire;
void main() {
  if (u_wire > 0.5) { gl_FragColor = vec4(0.96, 0.86, 0.62, 1.0); return; }
  vec3 n = normalize(v_nrm);
  vec3 l1 = normalize(vec3(0.5, 0.8, 0.45));
  vec3 l2 = normalize(vec3(-0.6, 0.25, -0.5));
  float d1 = abs(dot(n, l1));
  float d2 = abs(dot(n, l2));
  float rim = pow(1.0 - abs(n.z), 2.0) * 0.25;
  vec3 c = v_col * (0.28 + 0.62 * d1 + 0.22 * d2) + vec3(0.12, 0.10, 0.08) * rim;
  gl_FragColor = vec4(pow(c, vec3(0.92)), 1.0);
}`;

const gfx = { prog: null, fill: null, wire: null };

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
// Cloth geometry: normalised positions, per-vertex normals and vertex colours.
// ---------------------------------------------------------------------------
function disposeView(view) {
  const gl = state.gl;
  if (!view || !gl) return;
  for (const k of ["vbo", "nbo", "cbo", "ibo", "wireIbo"]) if (view[k]) gl.deleteBuffer(view[k]);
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
  if (!state.positions || !state.triangles || state.positions.length === 0) return;
  const pos = state.positions;
  const tris = state.triangles;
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
  function make(posArr, nrmArr, colArr, indices, elementType) {
    const vbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, posArr, gl.STATIC_DRAW);
    const nbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, nbo);
    gl.bufferData(gl.ARRAY_BUFFER, nrmArr, gl.STATIC_DRAW);
    const cbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, cbo);
    gl.bufferData(gl.ARRAY_BUFFER, colArr, gl.STATIC_DRAW);
    const ibo = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    return { vbo, nbo, cbo, ibo, count: indices.length, type: elementType };
  }
  const triIdx = new IndexArray(tris.length);
  triIdx.set(tris);
  state.view3d = make(npos, nrm, col, triIdx, use32 && can32 ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT);
  const wireArr = new IndexArray(wireIdx.length);
  wireArr.set(wireIdx);
  const wireIbo = gl.createBuffer();
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, wireIbo);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, wireArr, gl.STATIC_DRAW);
  state.view3d.wireIbo = wireIbo;
  state.view3d.wireCount = wireArr.length;
  state.view2d = { pieces: state.pattern ? state.pattern.pieces : [] };
}

function draw3d() {
  const gl = state.gl;
  if (!gl) return;
  resizeCanvases();
  gl.viewport(0, 0, canvas3d.width, canvas3d.height);
  gl.clearColor(0.018, 0.025, 0.036, 1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.disable(gl.DEPTH_TEST);
  for (let i = 0; i < 8; i++) gl.disableVertexAttribArray(i);
  const mesh = state.view3d;
  if (!mesh) return;
  const { vp } = cameraMatrices();
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.disable(gl.CULL_FACE);
  gl.useProgram(gfx.prog);
  gl.uniformMatrix4fv(gl.getUniformLocation(gfx.prog, "u_mvp"), false, vp);
  const aPos = gl.getAttribLocation(gfx.prog, "a_pos");
  const aNrm = gl.getAttribLocation(gfx.prog, "a_nrm");
  const aCol = gl.getAttribLocation(gfx.prog, "a_col");
  gl.bindBuffer(gl.ARRAY_BUFFER, mesh.vbo);
  gl.enableVertexAttribArray(aPos);
  gl.vertexAttribPointer(aPos, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, mesh.nbo);
  gl.enableVertexAttribArray(aNrm);
  gl.vertexAttribPointer(aNrm, 3, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, mesh.cbo);
  gl.enableVertexAttribArray(aCol);
  gl.vertexAttribPointer(aCol, 3, gl.FLOAT, false, 0, 0);

  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 0);
  gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.0);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.ibo);
  gl.drawElements(gl.TRIANGLES, mesh.count, mesh.type, 0);

  if (state.wireframe) {
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_wire"), 1);
    gl.uniform1f(gl.getUniformLocation(gfx.prog, "u_pos_scale"), 1.003);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.wireIbo);
    gl.drawElements(gl.LINES, mesh.wireCount, mesh.type, 0);
  }
}

function readGLPixels() {
  const gl = state.gl;
  if (!gl) return null;
  draw3d();
  const w = canvas3d.width;
  const h = canvas3d.height;
  const px = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
  let sum = 0, bright = 0, warm = 0, count = 0;
  const step = Math.max(1, Math.floor((w * h) / 20000));
  for (let i = 0; i < w * h; i += step) {
    const r = px[i * 4], g = px[i * 4 + 1], b = px[i * 4 + 2];
    const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    sum += lum;
    count++;
    if (lum > 80) bright++;
    if (r > g + 20 && r > b + 20) warm++;
  }
  return { mode: "3d", width: w, height: h, mean: count ? sum / count : 0, bright, warm };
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
  const fg = getComputedStyle(document.body).color || "#c9d1d9";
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
  ctx.font = `${Math.max(11, 12 * dpr)}px -apple-system, "Segoe UI", "Noto Sans", sans-serif`;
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
    ctx.fillStyle = `rgba(${Math.round(col[0] * 255)}, ${Math.round(col[1] * 255)}, ${Math.round(col[2] * 255)}, 0.42)`;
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
    ctx.fillText(`${pts.length} pts · layer ${piece.layer ?? 0}`, tx, ty + 8 * dpr);
    ctx.restore();
  });
  // Highlight the point selected for editing.
  const sel = selectedEditablePoint();
  if (sel) {
    const px = ox + sel.x * scale;
    const py = oy - sel.y * scale;
    const r = 7 * dpr;
    ctx.save();
    ctx.beginPath();
    ctx.arc(px, py, r + 2 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = "rgba(154, 107, 47, 0.35)";
    ctx.fill();
    ctx.beginPath();
    ctx.arc(px, py, r - 2 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = "#e6b34a";
    ctx.fill();
    ctx.lineWidth = Math.max(1.4, 1.6 * dpr);
    ctx.strokeStyle = fg;
    ctx.stroke();
    ctx.restore();
  }
  // Bounds caption.
  ctx.textAlign = "left";
  ctx.textBaseline = "top";
  ctx.fillStyle = fg;
  ctx.save();
  ctx.globalAlpha = 0.7;
  ctx.fillText(`${pattern.name} · ${pattern.pieces.length} pieces · ${Math.round(spanX)} × ${Math.round(spanY)} mm`, 10 * dpr, 10 * dpr);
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
}

// ---------------------------------------------------------------------------
// Orbit interaction on the 3D canvas.
// ---------------------------------------------------------------------------
canvas3d.addEventListener("pointerdown", (ev) => {
  canvas3d.setPointerCapture(ev.pointerId);
  const p = state.pointer;
  p.down = true;
  p.lastX = ev.clientX;
  p.lastY = ev.clientY;
});
canvas3d.addEventListener("pointermove", (ev) => {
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
  try { canvas3d.releasePointerCapture(ev.pointerId); } catch (e) {}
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

// Click in the 2D pattern view selects the nearest editable outline point.
canvas2d.addEventListener("pointerdown", (ev) => {
  if (state.view !== "2d" || !state.pattern) return;
  const t = state.view2d;
  if (!t) return;
  const rect = canvas2d.getBoundingClientRect();
  const dpr = t.dpr || 1;
  const px = (ev.clientX - rect.left) * dpr;
  const py = (ev.clientY - rect.top) * dpr;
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
  }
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
  state.result = null;
  state.positions = null;
  state.triangles = null;
  state.wallMs = 0;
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
  if (state.panel === "pattern" || state.panel === "views" || state.panel === "results" || state.panel === "export") renderPanel();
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
    const pattern = state.engine.edit(payload);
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
    const pattern = state.engine.edit({ op: "grade", base, target });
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
function editAction(payload, label) {
  try {
    const pattern = state.engine.edit(payload);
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
  editAction({ op: "add_piece", piece: piece.id, id, name: `${piece.name} ${n}` }, `Duplicated piece ${piece.id} to ${id}`);
}
function removeSelectedPiece() {
  const piece = currentPiece();
  if (!piece) return;
  editAction({ op: "remove_piece", piece: piece.id }, `Removed piece ${piece.id}`);
}
function openMuslinFile(file) {
  if (!file) return;
  setBusy("Opening .muslin pattern…");
  return new Promise((resolve) => setTimeout(resolve, 20)).then(async () => {
    try {
      const text = await file.text();
      const t0 = performance.now();
      const pattern = state.engine.loadPattern(text);
      state.edit = { piece: null, point: "start" };
      state.editSel = {};
      state.undoDepth = 0;
      state.redoDepth = 0;
      applyPattern(pattern, `Opened ${file.name} (${pattern.pieces.length} pieces) through muslin-core Pattern::from_json in ${(performance.now() - t0).toFixed(1)} ms. Press Run simulation to drape the loaded pattern.`);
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
      template: state.template,
      fabric: state.fabric,
      steps: state.steps,
      spacingMm: state.spacingMm,
      substeps: state.substeps,
      iterations: state.iterations,
      avatar: state.avatar,
      windSpeedMS: state.windSpeedMS,
      selfCollision: state.selfCollision,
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
    } else {
      data = state.engine.simulate(params);
      wall = performance.now() - t0;
      state.simPath = "main";
    }
    state.wallMs = wall;
    state.result = data;
    state.positions = new Float32Array(data.positions);
    state.triangles = new Uint32Array(data.triangleIndices);
    buildClothView();
    $("canvas-msg").hidden = true;
    draw();
    updateStatus();
    updateReadout();
    if (state.panel === "results" || state.panel === "export" || state.panel === "views") renderPanel();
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
  $("status-limits").innerHTML = `limits: 6 built-in templates · pattern editor (points, grading, pieces, darts, pleats, notches, seam lines) and .muslin open/save · simulation in a Web Worker · steps 10–300 in the UI (core allows 1,000) · no UV editor, avatar import or animation in the browser · renderer ${esc(state.backend)}`;
}

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------
const PANEL_META = {
  pattern: { title: "Pattern and run", icon: "image", chip: "muslin-core solver" },
  results: { title: "Results", icon: "table", chip: "core summary" },
  views: { title: "Views", icon: "gear", chip: "3D + 2D" },
  export: { title: "Export", icon: "download", chip: "OBJ · glTF · GLB · SVG · JSON" },
};

function rowRange(id, label, value, min, max, step, hint = "") {
  return `<div class="tm-row">
    <div class="tm-row-head"><label for="${id}">${label}</label><span class="tm-row-hint">${hint}</span></div>
    <div class="tm-row-inputs">
      <input class="tm-range" type="range" id="${id}" min="${min}" max="${max}" step="${step}" value="${value}">
      <input class="form-control input-sm tm-num" type="number" id="${id}-n" aria-label="${label} value" min="${min}" max="${max}" step="${step}" value="${value}">
    </div>
  </div>`;
}
function rowSelect(id, label, value, options, hint = "") {
  return `<div class="tm-row">
    <div class="tm-row-head"><label for="${id}">${label}</label><span class="tm-row-hint">${hint}</span></div>
    <div class="tm-row-inputs single"><select class="form-select form-select-sm tm-select" id="${id}">${options
      .map(([v, l]) => `<option value="${v}"${v === value ? " selected" : ""}>${l}</option>`)
      .join("")}</select></div>
  </div>`;
}
function bindRange(id, obj, key) {
  const range = $(id);
  const num = $(id + "-n");
  if (!range || !num) return;
  const set = (v) => {
    const n = Number(v);
    if (!Number.isFinite(n)) return;
    obj[key] = n;
    range.value = String(n);
    num.value = String(n);
  };
  range.addEventListener("input", () => set(range.value));
  num.addEventListener("change", () => set(num.value));
}

function renderPanel() {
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
    const templateOptions = state.templates.map((t) => [t.id, `${t.name} (${t.id})${t.avatar ? " · avatar" : ""}`]);
    body.innerHTML = `
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="image"></span> Pattern</div>
        <p class="tm-section-note">Templates come from <code>muslin_core::templates::create_pattern</code> in WebAssembly. Changing the template rebuilds the pattern; press Run simulation to drape it.</p>
        ${rowSelect("sim-template", "Template", state.template, templateOptions)}
        ${rowSelect("sim-fabric", "Fabric", state.fabric, FABRICS, "core preset")}
        <div class="tm-row-toggle"><label for="sim-avatar">Avatar placement and body collision</label><input type="checkbox" id="sim-avatar"${state.avatar ? " checked" : ""}></div>
        <p class="tm-section-note">${info.name}: ${info.avatar ? "built for avatar placement; the mannequin collides with the cloth." : "built for flat simulation on the ground."}</p>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="zap"></span> Edit pattern</div>
        <p class="tm-section-note">Edits go through the core's own <code>muslin_core::edit</code> and <code>grading</code> code: each accepted edit is validated, can be undone (8 steps), and the next simulation runs on the edited pattern. Click a point in the 2D Pattern view to select it.</p>
        ${rowSelect("edit-piece", "Piece", state.edit.piece || (state.pattern && state.pattern.pieces[0] ? state.pattern.pieces[0].id : ""), (state.pattern ? state.pattern.pieces : []).map((pc) => [pc.id, `${pc.name} (${pc.id})`]))}
        ${rowSelect("edit-point", "Outline point", state.edit.point || "start", editablePoints().filter((pt) => pt.piece === (state.edit.piece || (state.pattern && state.pattern.pieces[0] ? state.pattern.pieces[0].id : ""))).map((pt) => [pt.point, `${pt.point}${pt.kind ? " (" + pt.kind + ")" : ""} · ${pt.x.toFixed(0)}, ${pt.y.toFixed(0)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>X (mm)</span><input class="form-control input-sm" type="number" id="edit-x" step="1" value="${selectedEditablePoint() ? selectedEditablePoint().x.toFixed(1) : "0"}"></label>
          <label class="tm-edit-field"><span>Y (mm)</span><input class="form-control input-sm" type="number" id="edit-y" step="1" value="${selectedEditablePoint() ? selectedEditablePoint().y.toFixed(1) : "0"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-primary btn-sm" id="btn-apply-point" type="button">Apply point</button>
          <button class="btn btn-sm" id="btn-undo-edit" type="button"${state.undoDepth ? "" : " disabled"}>Undo (${state.undoDepth})</button>
          <button class="btn btn-sm" id="btn-redo-edit" type="button"${state.redoDepth ? "" : " disabled"}>Redo (${state.redoDepth})</button>
        </div>
        <div class="tm-grade-row">
          <label class="tm-edit-field"><span>Grade from</span><select class="form-select form-select-sm" id="grade-base">${["xs", "s", "m", "l", "xl", "xxl"].map((v) => `<option value="${v}"${v === "m" ? " selected" : ""}>${v.toUpperCase()}</option>`).join("")}</select></label>
          <label class="tm-edit-field"><span>to size</span><select class="form-select form-select-sm" id="grade-target">${["xs", "s", "m", "l", "xl", "xxl"].map((v) => `<option value="${v}"${v === "l" ? " selected" : ""}>${v.toUpperCase()}</option>`).join("")}</select></label>
          <button class="btn btn-sm" id="btn-grade" type="button">Grade</button>
        </div>
        <p class="tm-section-note">Grading uses the core's size table (bust, waist, hip, shoulder, back length). Changing the template resets edits.</p>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="file-binary"></span> Project (.muslin)</div>
        <p class="tm-section-note">Open a <code>.muslin</code> pattern file through the core reader (<code>Pattern::from_json</code>, validated) and save the current edited pattern as a <code>.muslin</code> file. The file holds the pattern document; open it again after a reload to continue editing.</p>
        <label class="tm-edit-field"><span>Open .muslin file</span><input class="form-control input-sm" type="file" id="file-muslin" accept=".muslin,.json"></label>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-save-muslin" type="button">Save .muslin</button>
          <span class="tm-section-note" id="muslin-doc-note">${state.undoDepth ? `Edited, ${state.undoDepth} undo step${state.undoDepth === 1 ? "" : "s"}` : "No edits in history"}</span>
        </div>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="zap"></span> Pieces, points, seams, darts, notches and pleats</div>
        <p class="tm-section-note">Each control calls <code>muslin_core::edit</code> or <code>muslin_core::markings</code> in WebAssembly, validates the change and adds one undo step.</p>
        <div class="tm-subhead">Piece</div>
        <label class="tm-edit-field"><span>Piece name</span><input class="form-control input-sm" type="text" id="edit-piece-name" value="${piece ? esc(piece.name) : ""}"></label>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-rename-piece" type="button">Rename piece</button>
          <button class="btn btn-sm" id="btn-duplicate-piece" type="button">Duplicate piece</button>
          <button class="btn btn-sm" id="btn-remove-piece" type="button">Remove piece</button>
        </div>
        <div class="tm-subhead">Outline point</div>
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Split segment at t (0–1)</span><input class="form-control input-sm" type="number" id="edit-point-t" step="0.05" min="0.05" max="0.95" value="0.5"></label>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-split-point" type="button">Add point (split segment)</button>
          <button class="btn btn-sm" id="btn-remove-point" type="button">Remove point</button>
        </div>
        <div class="tm-subhead">Seam line</div>
        ${rowSelect("edit-seam", "Seam line", pickOption(piece ? (piece.seam_lines || []) : [], state.editSel.seam, "id"), (piece ? (piece.seam_lines || []) : []).map((sm) => [sm.id, `${sm.name} (${sm.id}) · ${(sm.segment_ids || []).join("+")}`]))}
        ${rowSelect("edit-seam-segment", "Outline segment", pickOption(pieceSegments(piece), state.editSel.segment, "id"), pieceSegments(piece).map((sg) => [sg.id, `${sg.id} (${sg.kind})`]))}
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-add-seam" type="button">Add seam line</button>
          <button class="btn btn-sm" id="btn-remove-seam" type="button">Remove seam line</button>
        </div>
        <div class="tm-subhead">Dart</div>
        ${rowSelect("edit-dart", "Full dart", pickOption(pieceDarts(piece), state.editSel.dart, "id"), pieceDarts(piece).map((ln) => [ln.id, `${ln.name} (${ln.id}) · intake ${dartIntake(ln.dart).toFixed(1)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Intake (mm)</span><input class="form-control input-sm" type="number" id="dart-intake" step="0.5" min="1" value="${pieceDarts(piece).length ? dartIntake(pieceDarts(piece).find((l) => l.id === pickOption(pieceDarts(piece), state.editSel.dart, "id")).dart).toFixed(1) : "12"}"></label>
          <label class="tm-edit-field"><span>New dart length (mm)</span><input class="form-control input-sm" type="number" id="dart-length" step="5" min="10" value="80"></label>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-dart-intake" type="button">Set intake</button>
          <button class="btn btn-sm" id="btn-add-dart" type="button">Add dart</button>
          <button class="btn btn-sm" id="btn-remove-dart" type="button">Remove dart</button>
        </div>
        <div class="tm-subhead">Notch</div>
        ${rowSelect("edit-notch", "Notch", pickOption(state.pattern ? (state.pattern.notches || []) : [], state.editSel.notch, "id"), (state.pattern ? (state.pattern.notches || []) : []).map((nt) => [nt.id, `${nt.id} · ${nt.piece}/${nt.segment} t=${nt.t} (${nt.kind})`]))}
        <div class="tm-edit-row3">
          ${rowSelect("edit-notch-segment", "Segment", pickOption(pieceSegments(piece), state.editSel.segment, "id"), pieceSegments(piece).map((sg) => [sg.id, sg.id]))}
          <label class="tm-edit-field"><span>At t</span><input class="form-control input-sm" type="number" id="edit-notch-t" step="0.05" min="0" max="1" value="0.5"></label>
          <label class="tm-edit-field"><span>Depth mm</span><input class="form-control input-sm" type="number" id="edit-notch-depth" step="1" min="1" value="8"></label>
        </div>
        <label class="tm-edit-field"><span>Kind</span><select class="form-select form-select-sm" id="edit-notch-kind">${["single", "double", "v"].map((k) => `<option value="${k}">${k}</option>`).join("")}</select></label>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-add-notch" type="button">Add notch</button>
          <button class="btn btn-sm" id="btn-remove-notch" type="button">Remove notch</button>
        </div>
        <div class="tm-subhead">Pleat</div>
        ${rowSelect("edit-pleat", "Pleat", pickOption(state.pattern ? (state.pattern.pleats || []) : [], state.editSel.pleat, "id"), (state.pattern ? (state.pattern.pleats || []) : []).map((pl) => [pl.id, `${pl.id} · ${Number(pl.width_mm).toFixed(1)} × ${Number(pl.depth_mm).toFixed(1)} mm`]))}
        <div class="tm-edit-xy">
          <label class="tm-edit-field"><span>Width (mm)</span><input class="form-control input-sm" type="number" id="pleat-width" step="0.5" min="1" value="${pleatSel ? Number(pleatSel.width_mm).toFixed(1) : "10"}"></label>
          <label class="tm-edit-field"><span>Depth (mm)</span><input class="form-control input-sm" type="number" id="pleat-depth" step="0.5" min="0" value="${pleatSel ? Number(pleatSel.depth_mm).toFixed(1) : "5"}"></label>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-resize-pleat" type="button">Resize pleat</button>
        </div>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="gear"></span> Solver settings</div>
        ${rowRange("sim-steps", "Steps", state.steps, 10, 300, 10, "time steps")}
        ${rowRange("sim-spacing", "Mesh spacing (mm)", state.spacingMm, 20, 80, 5, "target particle spacing")}
        ${rowRange("sim-substeps", "Substeps", state.substeps, 1, 4, 1, "per step")}
        ${rowRange("sim-iterations", "Constraint iterations", state.iterations, 1, 12, 1, "per substep")}
        ${rowRange("sim-wind", "Wind speed (m/s)", state.windSpeedMS, 0, 10, 0.5)}
        <div class="tm-row-toggle"><label for="sim-self">Self-collision</label><input type="checkbox" id="sim-self"${state.selfCollision ? " checked" : ""}></div>
        <div class="tm-btn-row">
          <button class="btn btn-primary btn-sm" id="btn-run-panel" type="button"><span data-icon="play"></span> Run simulation</button>
        </div>
        <p class="tm-section-note">The button times the whole <code>simulate</code> call in WebAssembly and shows the real step count, particle count, triangle count and wall time the core returns.</p>
      </div>`;
    $("sim-template").addEventListener("change", async (ev) => {
      state.template = ev.target.value;
      state.avatar = currentTemplateInfo().avatar;
      await loadPattern();
      renderPanel();
    });
    $("sim-fabric").addEventListener("change", (ev) => { state.fabric = ev.target.value; });
    $("sim-avatar").addEventListener("change", (ev) => { state.avatar = ev.target.checked; });
    $("sim-self").addEventListener("change", (ev) => { state.selfCollision = ev.target.checked; });
    bindRange("sim-steps", state, "steps");
    bindRange("sim-spacing", state, "spacingMm");
    bindRange("sim-substeps", state, "substeps");
    bindRange("sim-iterations", state, "iterations");
    bindRange("sim-wind", state, "windSpeedMS");
    $("btn-run-panel").addEventListener("click", () => runSimulation());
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
    $("btn-rename-piece").addEventListener("click", () => renameSelectedPiece());
    $("btn-duplicate-piece").addEventListener("click", () => duplicateSelectedPiece());
    $("btn-remove-piece").addEventListener("click", () => removeSelectedPiece());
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
    $("btn-save-muslin").addEventListener("click", () => saveMuslinFile());
    $("file-muslin").addEventListener("change", (ev) => {
      const file = ev.target.files && ev.target.files[0];
      if (file) openMuslinFile(file);
    });
    return;
  }

  if (panel === "results") {
    const r = state.result;
    const s = r ? r.summary || {} : null;
    const num = (v, d = 2) => (typeof v === "number" ? v.toFixed(d) : "—");
    body.innerHTML = r ? `
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="table"></span> Last simulation</div>
        <p class="tm-section-note">Returned by <code>muslin_core::sim::simulate</code> and its <code>SimulationSummary</code>.</p>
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
        <div class="tm-section-title"><span data-icon="table"></span> No result yet</div>
        <p class="tm-section-note">Pick a template in the Pattern panel and press Run simulation. The results panel lists the real counts and errors from the core.</p>
      </div>`;
    return;
  }

  if (panel === "views") {
    body.innerHTML = `
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="gear"></span> Views</div>
        <p class="tm-section-note"><strong>3D Drape</strong> draws the final cloth positions from the core in WebGL with two-sided fabric shading and an orbit camera. <strong>2D Pattern</strong> draws the pattern pieces, internal lines and labels from the pattern JSON.</p>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-view-3d" type="button">3D Drape</button>
          <button class="btn btn-sm" id="btn-view-2d" type="button">2D Pattern</button>
        </div>
        <div class="tm-row-toggle"><label for="view-wire">Wireframe overlay in 3D</label><input type="checkbox" id="view-wire"${state.wireframe ? " checked" : ""}></div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-reset-cam2" type="button"><span data-icon="sync"></span> Reset camera</button>
        </div>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="info"></span> Current pattern</div>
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
    $("btn-reset-cam2").addEventListener("click", () => resetCamera());
    return;
  }

  if (panel === "export") {
    body.innerHTML = `
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="download"></span> Garment exports</div>
        <p class="tm-section-note">Written by <code>muslin-core</code> from the last simulation result. Run a simulation first.</p>
        <div class="tm-btn-row">
          <button class="btn btn-primary btn-sm" id="btn-export-obj" type="button"><span data-icon="download"></span> Download OBJ</button>
          <button class="btn btn-sm" id="btn-export-gltf" type="button"><span data-icon="download"></span> Download glTF</button>
          <button class="btn btn-sm" id="btn-export-glb" type="button"><span data-icon="download"></span> Download GLB</button>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-export-svg" type="button"><span data-icon="image"></span> Download SVG preview</button>
          <button class="btn btn-sm" id="btn-export-view" type="button"><span data-icon="image"></span> Download PNG view</button>
        </div>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="file-binary"></span> Documents</div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-export-result" type="button"><span data-icon="file-binary"></span> Download simulation JSON</button>
        </div>
        <div class="tm-btn-row">
          <button class="btn btn-sm" id="btn-export-pattern" type="button"><span data-icon="file-binary"></span> Download pattern JSON</button>
        </div>
        <p class="tm-section-note">The simulation JSON is the core's <code>SimulationResult</code> schema; the pattern JSON is the core's <code>Pattern</code> schema, the same document the desktop CLI and MCP tools read.</p>
      </div>
      <div class="tm-section">
        <div class="tm-section-title"><span data-icon="alert"></span> Not in the browser build</div>
        <p class="tm-section-note">FBX, textured OBJ with fabric paint maps, animated morph targets, rig export, avatar OBJ/glTF import, seam allowance and sewing editing, the UV seam/packing editor, validation reports, library management (saving a single pattern file works), and the desktop wgpu studio renderer.</p>
        <p class="tm-section-note">Pattern editing here covers what <code>muslin_core::edit</code> and <code>muslin_core::markings</code> expose through the ABI: outline points (move, add, remove), grading, pieces (rename, duplicate, remove), full darts (add, set intake, remove), pleats (resize width and depth), and notch and seam line add/remove. The solver runs in a Web Worker; the page loads the returned result back into the core for exports.</p>
      </div>`;
    $("btn-export-obj").addEventListener("click", () => exportFormat("obj"));
    $("btn-export-gltf").addEventListener("click", () => exportFormat("gltf"));
    $("btn-export-glb").addEventListener("click", () => exportFormat("glb"));
    $("btn-export-svg").addEventListener("click", () => exportFormat("svg"));
    $("btn-export-result").addEventListener("click", () => exportFormat("resultJson"));
    $("btn-export-pattern").addEventListener("click", () => exportFormat("patternJson"));
    $("btn-export-view").addEventListener("click", () => exportPngView());
    return;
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

async function exportFormat(kind) {
  if (kind !== "patternJson" && !state.result) {
    setMessage("Run a simulation first: the export needs the last result.", true);
    return;
  }
  setBusy("Writing export…");
  await new Promise((r) => setTimeout(r, 20));
  try {
    const t0 = performance.now();
    let bytes, name, mime;
    if (kind === "patternJson") {
      bytes = state.engine.patternJson();
      name = `${state.template}.muslin`;
      mime = "application/json";
    } else if (kind === "resultJson") {
      bytes = state.engine.resultJson();
      name = `${state.template}.sim.json`;
      mime = "application/json";
    } else {
      bytes = state.engine.exportFormat(kind);
      const map = {
        obj: [`muslin-${state.template}.obj`, "text/plain"],
        gltf: [`muslin-${state.template}.gltf`, "model/gltf+json"],
        glb: [`muslin-${state.template}.glb`, "model/gltf-binary"],
        svg: ["muslin-preview.svg", "image/svg+xml"],
      };
      [name, mime] = map[kind];
    }
    const ms = performance.now() - t0;
    download(name, new Blob([bytes], { type: mime }));
    setMessage(`${name}: ${bytes.length.toLocaleString("en-US")} bytes written in ${ms.toFixed(0)} ms`);
  } catch (err) {
    setMessage(String(err.message || err), true);
  } finally {
    setBusy(null);
  }
}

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
      <li><strong>Pattern editing:</strong> move, add (split a segment) or remove outline points, grade with the core's M-based size table (XS–XXL), rename, duplicate or remove pieces, add and remove full darts and set their intake, resize pleats (width and depth), add and remove notches and seam lines — all through <code>muslin_core::edit</code> and <code>muslin_core::markings</code>. Each accepted edit is validated, undoable (8 steps) and the next simulation runs on the edited pattern.</li>
      <li><strong>Project files:</strong> open a <code>.muslin</code> pattern file through the core reader (<code>Pattern::from_json</code>, validated) and save the current edited pattern as <code>.muslin</code>; an edited pattern survives a page reload by saving and opening the file.</li>
      <li><strong>Thread:</strong> the cloth solver runs in a Web Worker with its own wasm instance; the page sends the current pattern JSON and settings, and loads the returned result back into the core for exports.</li>
      <li><strong>Simulation:</strong> the real particle cloth solver (<code>sim::simulate</code>, PBD constraints, stitch constraints, ground plane, optional avatar mannequin collision, wind, self-collision) compiled to wasm. You choose template, fabric preset, steps, mesh spacing, substeps, iterations, wind and self-collision. The step count, simulated time, particle and triangle counts, stretch error, stitch gap and wall time are real numbers measured around the call.</li>
      <li><strong>Views:</strong> 3D drape of the final cloth positions in WebGL 2 (with a WebGL 1 fallback via <code>?gl=1</code>) with orbit and zoom; 2D pattern view drawn from the core's pattern JSON (outlines, internal lines, labels, bounds).</li>
      <li><strong>Export:</strong> OBJ, glTF and GLB of the last result, an SVG preview, the full simulation JSON (<code>SimulationResult</code>) and the pattern JSON (<code>Pattern</code>), plus PNG snapshots of either view.</li>
    </ul>
    <h3>Missing against the desktop app</h3>
    <ul>
      <li>Seam allowance and sewing relation editing, pleat add/remove (resize works), dart rotate/transfer/move, and the UV seam and packing editor. Pieces can be renamed, duplicated and removed, but a new blank piece cannot be drawn from scratch.</li>
      <li>The wgpu studio renderer, textures and fabric paint, fabric swatches on the 3D view, avatars beyond the parametric mannequin, OBJ/glTF avatar import, animation clips, rigs, body motion and timeline playback.</li>
      <li>FBX export, textured OBJ/MTL/PNG export, textured glTF/GLB with baked fabric, animated morph targets, validation reports, library save/load and the AI prompt/spec/sketch workflows.</li>
      <li>The desktop library browser and MCP server/CLI. A single <code>.muslin</code> pattern file opens and saves here; the desktop's newer project workflow around the library is not in the page.</li>
    </ul>
    <h3>Not tested</h3>
    <ul>
      <li>A hardware GPU, Firefox, Safari, iOS or a physical phone. The browser check runs in headless Chromium with SwiftShader (software GL).</li>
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
  if (state.pattern) draw();
}
function cycleTheme() {
  const cur = currentTheme();
  applyTheme(cur === "dark" ? "light" : cur === "light" ? "auto" : "dark");
}

function wireStaticUi() {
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
  $("btn-status").addEventListener("click", () => { buildStatusBody(); $("modal-status").hidden = false; });
  $("banner-status-link").addEventListener("click", () => { buildStatusBody(); $("modal-status").hidden = false; });
  $("theme-toggle").addEventListener("click", cycleTheme);
  $("btn-reset-cam").addEventListener("click", () => resetCamera());
  $("btn-zoom-in").addEventListener("click", () => { state.camera.dist = Math.max(1, state.camera.dist * 0.86); draw(); });
  $("btn-zoom-out").addEventListener("click", () => { state.camera.dist = Math.min(7, state.camera.dist * 1.16); draw(); });
  for (const el of document.querySelectorAll("[data-close]")) {
    el.addEventListener("click", () => { $("modal-" + el.getAttribute("data-close")).hidden = true; });
  }
  window.addEventListener("keydown", (ev) => {
    const tag = (ev.target && ev.target.tagName) || "";
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (ev.key.toLowerCase() === "r") resetCamera();
    else if (ev.key === "Escape") $("modal-status").hidden = true;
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
    state.avatar = currentTemplateInfo().avatar;
    setMessage("Building the opening drape pattern with muslin-core…");
    await loadPattern();
    selectPanel("pattern");
    updateStatus();
    // Run the opening drape so the 3D view opens with real cloth.
    await runSimulation();
    state.ready = true;
  } catch (err) {
    setMessage("Could not start Muslin Web: " + (err.message || err), true);
  }
}

window.__muslin = {
  status: () => ({
    ready: state.ready,
    backend: state.backend,
    coreVersion: state.engine ? state.engine.version : "",
    wasmBytes: state.engine ? state.engine.wasmBytes : 0,
    view: state.view,
    panel: state.panel,
    template: state.template,
    fabric: state.fabric,
    avatar: state.avatar,
    steps: state.result ? state.steps : 0,
    lastMs: state.wallMs,
    hasResult: Boolean(state.result),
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
    pattern: state.pattern ? (() => {
      const p = state.pattern;
      const darts = [];
      const seamLines = [];
      for (const pc of p.pieces || []) {
        for (const line of pc.internal_lines || []) {
          if (line.kind === "dart" && line.dart) {
            const a = xy(line.dart.leg_a);
            const b = xy(line.dart.leg_b);
            darts.push({ piece: pc.id, line: line.id, intakeMm: Math.hypot(a[0] - b[0], a[1] - b[1]), apex: xy(line.dart.apex) });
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
        pleats: (p.pleats || []).map((pl) => ({ id: pl.id, width_mm: pl.width_mm, depth_mm: pl.depth_mm })),
        darts,
        notches: (p.notches || []).map((n) => ({ id: n.id, piece: n.piece, segment: n.segment, t: n.t, kind: n.kind, depth_mm: n.depth_mm })),
        seamLines,
        segmentCounts: (p.pieces || []).map((pc) => (pc.outline && pc.outline.segments ? pc.outline.segments.length : 0)),
      };
    })() : null,
    edit: { ...state.edit },
    undoDepth: state.undoDepth,
    redoDepth: state.redoDepth,
    points: editablePoints().map((p) => ({ piece: p.piece, point: p.point, x: p.x, y: p.y })).slice(0, 40),
    message: state.message,
    lastError: state.lastError,
    camera: { ...state.camera },
    wireframe: state.wireframe,
  }),
  renderNow: () => (state.view === "3d" ? readGLPixels() : read2DPixels()),
  simulateDirect: (params) => {
    const t0 = performance.now();
    const data = state.engine.simulate(params);
    return { wallMs: performance.now() - t0, steps: data.steps, particles: data.particles, triangles: data.triangles };
  },
};

boot();
