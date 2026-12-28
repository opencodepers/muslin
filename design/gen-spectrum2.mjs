#!/usr/bin/env node
// Generate the Spectrum 2 token layer for Muslin Web and the desktop app
// from the official Adobe token JSON. Never edit the outputs by hand.
//
//   input : design/spectrum-tokens/src/*.json  (pinned, see PIN.json)
//   output: web/vendor/spectrum2.css          (CSS custom properties)
//           crates/muslin-app/src/spectrum_tokens.rs (Rust constants)
//
// Usage: node design/gen-spectrum2.mjs [--check]
//   --check exits 1 when an output file differs from what is generated.

import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { dirname, join, resolve as resolvePath } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolvePath(here, "..");
const tokenDir = join(here, "spectrum-tokens", "src");
const pin = JSON.parse(readFileSync(join(here, "spectrum-tokens", "PIN.json"), "utf8"));
const CSS_OUT = join(root, "web", "vendor", "spectrum2.css");
const RS_OUT = join(root, "crates", "muslin-app", "src", "spectrum_tokens.rs");

// ---------------------------------------------------------------- load
const tokens = new Map(); // name -> { file, def }
for (const file of readdirSync(tokenDir).filter((f) => f.endsWith(".json")).sort()) {
  const data = JSON.parse(readFileSync(join(tokenDir, file), "utf8"));
  for (const [name, def] of Object.entries(data)) {
    if (tokens.has(name)) throw new Error(`duplicate token ${name} in ${file}`);
    tokens.set(name, { file, def });
  }
}

const setKeys = (def) => (def.sets ? Object.keys(def.sets).sort() : []);
const kindOf = (def) => {
  const keys = setKeys(def);
  if (keys.includes("light") && keys.includes("dark")) return "color";
  if (keys.includes("desktop") && keys.includes("mobile")) return "scale";
  return "base";
};
// Kind of the token at the end of an alias chain: an alias with no sets of its
// own (for example background-base-color -> gray-25) belongs with the tokens
// it resolves to, so the Rust constants get a dark and a light value.
function finalKind(name, seen = []) {
  const { def } = tokens.get(name);
  const kind = kindOf(def);
  if (kind !== "base" || seen.includes(name)) return kind;
  const a = aliasName(def.value);
  return a ? finalKind(a, [...seen, name]) : "base";
}
function rawValue(def, mode) {
  if (!def.sets) return def.value;
  if (mode && def.sets[mode]) return def.sets[mode].value;
  const first = def.sets[Object.keys(def.sets)[0]];
  return first.value;
}
const aliasName = (v) => (typeof v === "string" && /^\{[a-z0-9-]+\}$/.test(v) ? v.slice(1, -1) : null);

// Resolve a token to a literal value for the given mode context
// ("light"/"dark" for colour tokens, "desktop"/"mobile" for scale tokens).
function resolve(name, mode, seen = []) {
  if (!tokens.has(name)) throw new Error(`alias target missing: ${name}`);
  if (seen.includes(name)) throw new Error(`alias loop: ${[...seen, name].join(" -> ")}`);
  const { def } = tokens.get(name);
  const kind = kindOf(def);
  // A base token with no sets keeps the mode of the caller, so an alias like
  // background-base-color -> gray-25 resolves to the dark or the light palette.
  const nextMode = kind === "color" ? (mode === "dark" ? "dark" : "light") : mode;
  const v = rawValue(def, nextMode);
  const a = aliasName(v);
  if (a) return resolve(a, nextMode, [...seen, name]);
  return v;
}

const weights = { light: 300, regular: 400, medium: 500, bold: 700, "extra-bold": 800, black: 900 };
function cssValue(v) {
  if (typeof v === "string") {
    const a = aliasName(v);
    if (a) return `var(--spectrum-${a})`;
    if (v in weights) return String(weights[v]);
    if (v.endsWith("dp")) return v.replace(/dp$/, "px");
    return v;
  }
  if (Array.isArray(v)) {
    // drop shadows: [{x, y, blur, spread, color}, ...]
    return v
      .map((s) => {
        const c = aliasName(s.color) ? `var(--spectrum-${aliasName(s.color)})` : s.color;
        return `${s.x} ${s.y} ${s.blur} ${s.spread} ${c}`;
      })
      .join(", ");
  }
  if (v && typeof v === "object") return null; // composite typography, expanded by the caller
  return String(v);
}

function parseColor(v) {
  const m = /^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,\s/]+([\d.]+))?\s*\)$/.exec(String(v).trim());
  if (m) return [Math.round(+m[1]), Math.round(+m[2]), Math.round(+m[3]), m[4] === undefined ? 255 : Math.round(+m[4] * 255)];
  if (String(v).trim() === "transparent") return [0, 0, 0, 0];
  return null;
}

// ---------------------------------------------------------------- CSS
const names = [...tokens.keys()].sort();
const base = [], color = [], scale = [];
for (const name of names) {
  const { def } = tokens.get(name);
  const kind = finalKind(name);
  (kind === "color" ? color : kind === "scale" ? scale : base).push([name, def]);
}

function cssBlock(entries, mode, out) {
  for (const [name, def] of entries) {
    const v = rawValue(def, mode);
    if (v && typeof v === "object" && !Array.isArray(v)) {
      // composite typography shorthand: expand each part to its own variable
      for (const [part, pv] of Object.entries(v)) {
        const kebab = part.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
        out.push(`  --spectrum-${name}-${kebab}: ${cssValue(pv)};`);
      }
      continue;
    }
    let s = cssValue(v);
    if (s === null) continue;
    // corner-radius-1000 is a multiplier token (0.5): as a CSS length it is
    // 0.5rem = 8px, the pill radius used for round handles, tracks and badges.
    if (/^corner-radius-/.test(name) && /^\d*\.?\d+$/.test(String(s))) s = `${s}rem`;
    out.push(`  --spectrum-${name}: ${s};`);
  }
}

const css = [];
css.push("/* Muslin Spectrum 2 token layer — GENERATED FILE, DO NOT EDIT.");
css.push(`   Source: @adobe/spectrum-tokens ${pin.version} (Apache-2.0)`);
css.push(`   Input : design/spectrum-tokens/src/*.json (${names.length} tokens)`);
css.push("   Run   : node design/gen-spectrum2.mjs");
css.push("");
css.push("   Structure: base tokens in :root; colour tokens in light and dark blocks");
css.push("   (negative, informative, notice, positive, accent, neutral, background,");
css.push("   border, text, focus indicator, disabled); desktop scale in :root and");
css.push("   mobile scale at <= 640 px or [data-spectrum-scale=\"mobile\"].");
css.push("   Font stack: Adobe Clean is Adobe's licensed font and is not bundled;");
css.push("   adobe-clean is used where the machine has it, then Source Sans 3, then");
css.push("   Inter (both bundled, SIL OFL 1.1). */");
css.push("");
css.push(":root {");
css.push("  --spectrum-font-stack: \"adobe-clean\", \"Adobe Clean\", \"Source Sans 3\", \"Inter\", var(--spectrum-sans-serif-font-family), sans-serif;");
css.push("  --spectrum-font-mono-stack: \"Source Code Pro\", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;");
css.push("  /* Motion: @adobe/spectrum-tokens 15.9.1 has no motion tokens. These four");
css.push("     durations and three curves are the ones @react-spectrum/s2 1.9.0");
css.push("     (Apache-2.0) uses for its transitions: .13s, .15s (most controls),");
css.push("     .2s and .3s, with cubic-bezier(.45, 0, .4, 1), (0, 0, .4, 1) and (.5, 0, 1, 1). */");
css.push("  --spectrum-motion-duration-instant: 130ms;");
css.push("  --spectrum-motion-duration-fast: 150ms;");
css.push("  --spectrum-motion-duration-slow: 200ms;");
css.push("  --spectrum-motion-duration-slower: 300ms;");
css.push("  --spectrum-motion-easing-standard: cubic-bezier(0.45, 0, 0.4, 1);");
css.push("  --spectrum-motion-easing-enter: cubic-bezier(0, 0, 0.4, 1);");
css.push("  --spectrum-motion-easing-exit: cubic-bezier(0.5, 0, 1, 1);");
const baseOut = [];
cssBlock(base, undefined, baseOut);
css.push(...baseOut);
css.push("}");
css.push("");
css.push("/* Colour tokens: light (default) */");
css.push(":root, [data-color-mode=\"light\"] {");
const lightOut = [];
cssBlock(color, "light", lightOut);
css.push(...lightOut);
css.push("}");
css.push("");
css.push("/* Colour tokens: dark */");
css.push("[data-color-mode=\"dark\"] {");
const darkOut = [];
cssBlock(color, "dark", darkOut);
css.push(...darkOut);
css.push("}");
css.push("");
css.push("@media (prefers-color-scheme: dark) {");
css.push("  [data-color-mode=\"auto\"] {");
css.push(...darkOut.map((l) => "  " + l));
css.push("  }");
css.push("}");
css.push("");
css.push("/* Desktop scale (default) */");
css.push(":root, [data-spectrum-scale=\"desktop\"] {");
const deskOut = [];
cssBlock(scale, "desktop", deskOut);
css.push(...deskOut);
css.push("}");
css.push("");
css.push("/* Mobile scale */");
css.push("@media (max-width: 640px) {");
css.push("  :root {");
const mobOut = [];
cssBlock(scale, "mobile", mobOut);
css.push(...mobOut);
css.push("  }");
css.push("}");
css.push("[data-spectrum-scale=\"mobile\"] {");
css.push(...mobOut);
css.push("}");
css.push("");

// ---------------------------------------------------------------- Rust
const SN = (name) => name.replace(/-/g, "_").toUpperCase();
const rsColor = (c) =>
  c[3] === 255
    ? `Color32::from_rgb(${c[0]}, ${c[1]}, ${c[2]})`
    : `Color32::from_rgba_unmultiplied_const(${c[0]}, ${c[1]}, ${c[2]}, ${c[3]})`;

const rs = [];
rs.push("//! Spectrum 2 tokens for the desktop app — GENERATED FILE, DO NOT EDIT.");
rs.push("//!");
rs.push(`//! Source: @adobe/spectrum-tokens ${pin.version} (Apache-2.0),`);
rs.push("//! input `design/spectrum-tokens/src/*.json`. Regenerate with");
rs.push("//! `node design/gen-spectrum2.mjs`. Values are resolved from the JSON");
rs.push("//! (aliases followed to a literal value); nothing here is typed by hand.");
rs.push("//!");
rs.push(`//! ${names.length} tokens: ${color.length} colour-set, ${scale.length} scale-set, ${base.length} base.`);
rs.push("");
rs.push(`/// Version of the Adobe token package these values came from.`);
rs.push(`pub const TOKEN_VERSION: &str = "${pin.version}";`);
rs.push(`/// Number of tokens read from the package.`);
rs.push(`pub const TOKEN_COUNT: usize = ${names.length};`);
rs.push("");

// colours: dark / light / base
const darkC = [], lightC = [], baseC = [];
for (const [name, def] of color) {
  const d = parseColor(resolve(name, "dark"));
  const l = parseColor(resolve(name, "light"));
  if (d) darkC.push(`pub const ${SN(name)}: Color32 = ${rsColor(d)};`);
  if (l) lightC.push(`pub const ${SN(name)}: Color32 = ${rsColor(l)};`);
}
for (const [name, def] of base) {
  const v = rawValue(def);
  const c = typeof v === "string" && !aliasName(v) ? parseColor(resolve(name)) : null;
  if (c) baseC.push(`pub const ${SN(name)}: Color32 = ${rsColor(c)};`);
}
rs.push("/// Colour tokens in the dark scheme (text, background, border, accent,");
rs.push("/// neutral, negative, informative, notice, positive, focus indicator).");
rs.push("pub mod dark {");
rs.push("    use egui::Color32;");
rs.push(...darkC.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// Colour tokens in the light scheme.");
rs.push("pub mod light {");
rs.push("    use egui::Color32;");
rs.push(...lightC.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// Colour tokens that are the same in both schemes (palette, static, transparent).");
rs.push("pub mod base_color {");
rs.push("    use egui::Color32;");
rs.push(...baseC.map((l) => "    " + l));
rs.push("}");
rs.push("");

// lengths / numbers
const numRe = /^(-?[\d.]+)(px|dp|%|em|rem)?$/;
// Shortest literal that round-trips to the same f32 (clippy: excessive_precision).
const f32 = (n) => {
  const f = Math.fround(n);
  if (Number.isInteger(f)) return f + ".0";
  for (let p = 1; p <= 9; p++) {
    const v = Number(f.toPrecision(p));
    if (Math.fround(v) === f) return String(v);
  }
  return String(f);
};
const asNumber = (v) => {
  const m = numRe.exec(String(v).trim());
  if (!m) return null;
  if (m[2] && m[2] !== "px" && m[2] !== "dp" && m[2] !== "%") return null;
  return Number(m[1]);
};
const deskN = [], mobN = [], baseN = [], baseS = [];
for (const [name, def] of scale) {
  const d = asNumber(resolve(name, "desktop"));
  const m = asNumber(resolve(name, "mobile"));
  if (d !== null) deskN.push(`pub const ${SN(name)}: f32 = ${f32(d)};`);
  if (m !== null) mobN.push(`pub const ${SN(name)}: f32 = ${f32(m)};`);
}
for (const [name, def] of base) {
  const v = rawValue(def);
  if (v && typeof v === "object") continue;
  const a = aliasName(v);
  if (a) {
    const r = resolve(name);
    const n = asNumber(r);
    if (n !== null) baseN.push(`pub const ${SN(name)}: f32 = ${f32(n)};`);
    continue;
  }
  const n = asNumber(v);
  if (n !== null) baseN.push(`pub const ${SN(name)}: f32 = ${f32(n)};`);
  else if (typeof v === "string" && !parseColor(v) && !parseColor(resolve(name))) {
    const s = v in weights ? weights[v] : v.endsWith("dp") ? v.replace(/dp$/, "px") : v;
    if (/^-?[\d.]+$/.test(String(s))) baseN.push(`pub const ${SN(name)}: f32 = ${Number(s).toFixed(1)};`);
    else baseS.push(`pub const ${SN(name)}: &str = ${JSON.stringify(s)};`);
  }
}
rs.push("/// Spacing, component sizes, radii, typography sizes and line heights on the desktop scale.");
rs.push("pub mod desktop {");
rs.push(...deskN.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// The same tokens on the mobile scale.");
rs.push("pub mod mobile {");
rs.push(...mobN.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// Numbers that do not change with the scale (border widths, weights, ratios, opacity).");
rs.push("pub mod base_number {");
rs.push(...baseN.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// Font families, styles and text transforms.");
rs.push("pub mod text {");
rs.push(...baseS.map((l) => "    " + l));
rs.push("}");
rs.push("");
rs.push("/// Motion durations (seconds) and easing curves. @adobe/spectrum-tokens");
rs.push("/// 15.9.1 has no motion tokens; these are the values @react-spectrum/s2");
rs.push("/// 1.9.0 (Apache-2.0) uses: .13s, .15s (most controls), .2s, .3s.");
rs.push("pub mod motion {");
rs.push("    pub const DURATION_INSTANT_S: f32 = 0.13;");
rs.push("    pub const DURATION_FAST_S: f32 = 0.15;");
rs.push("    pub const DURATION_SLOW_S: f32 = 0.2;");
rs.push("    pub const DURATION_SLOWER_S: f32 = 0.3;");
rs.push("    pub const EASE_STANDARD: [f32; 4] = [0.45, 0.0, 0.4, 1.0];");
rs.push("    pub const EASE_ENTER: [f32; 4] = [0.0, 0.0, 0.4, 1.0];");
rs.push("    pub const EASE_EXIT: [f32; 4] = [0.5, 0.0, 1.0, 1.0];");
rs.push("}");
rs.push("");

// rustfmt wraps a const line longer than 100 columns after the `=`; emit the
// same layout so `cargo fmt --check` stays clean on the generated Rust file.
const rsFmt = [];
for (const line of rs) {
  if (line.startsWith("    pub const ") && line.length > 100 && line.endsWith(";")) {
    const eq = line.indexOf(" = ");
    if (eq > 0) {
      rsFmt.push(line.slice(0, eq + 2));
      rsFmt.push("        " + line.slice(eq + 3));
      continue;
    }
  }
  rsFmt.push(line);
}

const outputs = [
  [CSS_OUT, css.join("\n")],
  [RS_OUT, rsFmt.join("\n")],
];

if (process.argv.includes("--check")) {
  let ok = true;
  for (const [path, text] of outputs) {
    const current = existsSync(path) ? readFileSync(path, "utf8") : "";
    if (current !== text) {
      console.error(`out of date: ${path}`);
      ok = false;
    }
  }
  if (!ok) process.exit(1);
  console.log(`generated files match (${names.length} tokens, @adobe/spectrum-tokens ${pin.version})`);
  process.exit(0);
}
for (const [path, text] of outputs) writeFileSync(path, text);
const counts = { tokens: names.length, color: color.length, scale: scale.length, base: base.length };
console.log(JSON.stringify(counts));
console.log(`css ${css.length} lines -> ${CSS_OUT}`);
console.log(`rust: dark ${darkC.length}, light ${lightC.length}, base_color ${baseC.length}, desktop ${deskN.length}, mobile ${mobN.length}, base_number ${baseN.length}, text ${baseS.length}`);
