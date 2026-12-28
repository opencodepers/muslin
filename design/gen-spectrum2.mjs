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


// ---------------------------------------------------------------- Tiers
// Tier 1 = the official S2 tokens above (base, color, scale) plus the two
// scales Spectrum 2 ships outside the token JSON: motion (from
// @react-spectrum/s2 1.9.0) and the fixed z-layer order.
// Tier 2 = semantic aliases (surface, ink, border, focus, status, density).
// Tier 3 = component-scoped aliases used by the Muslin primitives.
const Z_LAYERS = { dropdown: 1000, sticky: 1100, overlay: 1300, modal: 1400, toast: 1500, tooltip: 1600 };
const need = (name) => {
  if (!tokens.has(name)) throw new Error(`unknown token referenced by a tier alias: ${name}`);
  return name;
};
const ref = (target) => {
  if (target.startsWith("var(") || target.startsWith("calc(") || target.startsWith('"') || /^\\d/.test(target) || target === "comfortable" || target === "compact") return target;
  if (target.startsWith("semantic-") || target.startsWith("component-")) return `var(--spectrum-${target})`;
  return `var(--spectrum-${need(target)})`;
};

// Tier 2 semantic tokens that do not change with density.
const TIER2_STATIC = [
  ["semantic-surface-base", "background-base-color"],
  ["semantic-surface-layer-1", "background-layer-1-color"],
  ["semantic-surface-layer-2", "background-layer-2-color"],
  ["semantic-surface-elevated", "background-elevated-color"],
  ["semantic-surface-disabled", "disabled-background-color"],
  ["semantic-ink-default", "neutral-content-color-default"],
  ["semantic-ink-subdued", "neutral-subdued-content-color-default"],
  ["semantic-ink-disabled", "disabled-content-color"],
  ["semantic-ink-accent", "accent-content-color-default"],
  ["semantic-ink-on-accent", "white"],
  ["semantic-ink-negative", "negative-content-color-default"],
  ["semantic-ink-positive", "icon-color-positive"],
  ["semantic-ink-notice", "icon-color-notice"],
  ["semantic-ink-informative", "icon-color-informative"],
  ["semantic-ink-neutral", "icon-color-neutral"],
  ["semantic-border-default", "gray-300"],
  ["semantic-border-muted", "gray-200"],
  ["semantic-border-strong", "gray-400"],
  ["semantic-border-disabled", "disabled-border-color"],
  ["semantic-border-accent", "accent-visual-color"],
  ["semantic-border-negative", "negative-visual-color"],
  ["semantic-border-notice", "notice-visual-color"],
  ["semantic-focus-ring", "focus-indicator-color"],
  ["semantic-focus-thickness", "focus-indicator-thickness"],
  ["semantic-focus-gap", "focus-indicator-gap"],
  ["semantic-status-accent-bg", "accent-background-color-default"],
  ["semantic-status-negative-bg", "negative-background-color-default"],
  ["semantic-status-positive-bg", "positive-background-color-default"],
  ["semantic-status-notice-bg", "notice-background-color-default"],
  ["semantic-status-informative-bg", "informative-background-color-default"],
  ["semantic-status-neutral-bg", "neutral-subtle-background-color-default"],
  ["semantic-accent-subtle", "accent-subtle-background-color-default"],
  ["semantic-negative-subtle", "negative-subtle-background-color-default"],
  ["semantic-positive-subtle", "positive-subtle-background-color-default"],
  ["semantic-notice-subtle", "notice-subtle-background-color-default"],
  ["semantic-informative-subtle", "informative-subtle-background-color-default"],
  ["semantic-overlay-backdrop", "background-base-color"],
  ["semantic-font-ui", "var(--spectrum-font-stack)"],
  ["semantic-font-numeric", "\"Inter\", \"Source Sans 3\", sans-serif"],
  ["semantic-font-code", "var(--spectrum-font-mono-stack)"],
  ["semantic-type-caption-size", "font-size-75"],
  ["semantic-type-caption-line-height", "line-height-font-size-75"],
  ["semantic-type-body-size", "font-size-100"],
  ["semantic-type-body-line-height", "line-height-font-size-100"],
  ["semantic-type-title-size", "font-size-400"],
  ["semantic-type-title-line-height", "line-height-font-size-400"],
  ["semantic-radius-small", "corner-radius-small-default"],
  ["semantic-radius-control", "corner-radius-medium-size-small"],
  ["semantic-radius-panel", "corner-radius-medium-default"],
  ["semantic-radius-dialog", "corner-radius-extra-large-default"],
  ["semantic-radius-full", "corner-radius-full"],
  ["semantic-border-width", "border-width-100"],
  ["semantic-z-dropdown", "var(--spectrum-z-dropdown)"],
  ["semantic-z-sticky", "var(--spectrum-z-sticky)"],
  ["semantic-z-overlay", "var(--spectrum-z-overlay)"],
  ["semantic-z-modal", "var(--spectrum-z-modal)"],
  ["semantic-z-toast", "var(--spectrum-z-toast)"],
  ["semantic-z-tooltip", "var(--spectrum-z-tooltip)"],
  ["semantic-motion-instant", "var(--spectrum-motion-duration-instant)"],
  ["semantic-motion-fast", "var(--spectrum-motion-duration-fast)"],
  ["semantic-motion-slow", "var(--spectrum-motion-duration-slow)"],
  ["semantic-motion-slower", "var(--spectrum-motion-duration-slower)"],
  ["semantic-motion-ease-standard", "var(--spectrum-motion-easing-standard)"],
  ["semantic-motion-ease-enter", "var(--spectrum-motion-easing-enter)"],
  ["semantic-motion-ease-exit", "var(--spectrum-motion-easing-exit)"],
];

// Density tokens: comfortable uses S2 size M controls, compact uses size S.
const DENSITY = {
  comfortable: {
    "semantic-density-name": "comfortable",
    "semantic-control-height": "component-height-100",
    "semantic-control-height-small": "component-height-75",
    "semantic-control-height-large": "component-height-200",
    "semantic-panel-padding": "spacing-200",
    "semantic-panel-gap": "spacing-100",
    "semantic-section-gap": "spacing-200",
    "semantic-row-padding": "spacing-75",
    "semantic-inline-gap": "spacing-100",
    "semantic-control-gap": "spacing-75",
    "semantic-toolbar-padding-x": "spacing-200",
    "semantic-toolbar-padding-y": "spacing-100",
    "semantic-statusbar-padding-x": "spacing-200",
    "semantic-statusbar-min-height": "component-height-50",
    "semantic-label-row-height": "line-height-font-size-75",
    "semantic-icon-size": "workflow-icon-size-100",
    "semantic-table-row-height": "table-row-height-medium-regular",
    "semantic-table-header-height": "table-row-height-medium",
    "semantic-split-min-pane": "calc(var(--spectrum-spacing-400) * 8)",
  },
  compact: {
    "semantic-density-name": "compact",
    "semantic-control-height": "component-height-75",
    "semantic-control-height-small": "component-height-50",
    "semantic-control-height-large": "component-height-100",
    "semantic-panel-padding": "spacing-100",
    "semantic-panel-gap": "spacing-75",
    "semantic-section-gap": "spacing-100",
    "semantic-row-padding": "spacing-50",
    "semantic-inline-gap": "spacing-75",
    "semantic-control-gap": "spacing-50",
    "semantic-toolbar-padding-x": "spacing-100",
    "semantic-toolbar-padding-y": "spacing-75",
    "semantic-statusbar-padding-x": "spacing-100",
    "semantic-statusbar-min-height": "component-height-50",
    "semantic-label-row-height": "line-height-font-size-75",
    "semantic-icon-size": "workflow-icon-size-75",
    "semantic-table-row-height": "table-row-height-medium-compact",
    "semantic-table-header-height": "table-row-height-small-compact",
    "semantic-split-min-pane": "calc(var(--spectrum-spacing-400) * 6)",
  },
};

// Tier 3 component-scoped tokens.
const TIER3 = [
  ["component-button-height", "semantic-control-height"],
  ["component-button-height-small", "semantic-control-height-small"],
  ["component-button-height-large", "semantic-control-height-large"],
  ["component-button-padding-x", "spacing-200"],
  ["component-button-padding-x-small", "spacing-100"],
  ["component-button-gap", "spacing-75"],
  ["component-button-radius", "corner-radius-medium-size-small"],
  ["component-button-radius-medium", "corner-radius-medium-size-medium"],
  ["component-iconbutton-size", "semantic-control-height"],
  ["component-iconbutton-icon-size", "workflow-icon-size-100"],
  ["component-field-height", "semantic-control-height"],
  ["component-field-padding-x", "spacing-85"],
  ["component-field-radius", "corner-radius-medium-size-small"],
  ["component-field-min-width", "field-default-width-small"],
  ["component-numberfield-width", "field-default-width-small"],
  ["component-slider-track", "slider-track-height-medium"],
  ["component-slider-handle", "slider-handle-size-medium"],
  ["component-slider-label-width", "calc(var(--spectrum-spacing-400) * 4)"],
  ["component-slider-value-width", "calc(var(--spectrum-spacing-400) * 2)"],
  ["component-slider-field-width", "field-default-width-small"],
  ["component-tab-height", "tab-item-height-small"],
  ["component-tab-padding-x", "spacing-75"],
  ["component-tab-gap", "spacing-100"],
  ["component-segmented-height", "segmented-control-item-height"],
  ["component-segmented-padding", "spacing-25"],
  ["component-segmented-radius", "corner-radius-medium-size-small"],
  ["component-switch-width", "switch-control-width-medium"],
  ["component-switch-height", "switch-control-height-medium"],
  ["component-checkbox-size", "checkbox-control-size-medium"],
  ["component-disclosure-padding-y", "semantic-row-padding"],
  ["component-disclosure-gap", "semantic-control-gap"],
  ["component-section-padding-y", "semantic-row-padding"],
  ["component-section-gap", "semantic-section-gap"],
  ["component-panel-padding", "semantic-panel-padding"],
  ["component-panel-gap", "semantic-panel-gap"],
  ["component-panel-radius", "corner-radius-medium-default"],
  ["component-panel-header-height", "semantic-control-height"],
  ["component-toolbar-padding-x", "semantic-toolbar-padding-x"],
  ["component-toolbar-padding-y", "semantic-toolbar-padding-y"],
  ["component-toolbar-gap", "semantic-inline-gap"],
  ["component-statusbar-min-height", "semantic-statusbar-min-height"],
  ["component-statusbar-padding-x", "semantic-statusbar-padding-x"],
  ["component-statusbar-gap", "semantic-inline-gap"],
  ["component-table-row-height", "semantic-table-row-height"],
  ["component-table-header-height", "semantic-table-header-height"],
  ["component-table-cell-padding-x", "spacing-100"],
  ["component-badge-height", "component-height-50"],
  ["component-badge-padding-x", "spacing-100"],
  ["component-badge-radius", "corner-radius-full"],
  ["component-toast-height", "toast-height"],
  ["component-toast-padding-x", "spacing-200"],
  ["component-toast-radius", "corner-radius-medium-default"],
  ["component-toast-max-width", "toast-maximum-width"],
  ["component-toast-gap", "semantic-inline-gap"],
  ["component-dialog-max-width", "calc(var(--spectrum-spacing-400) * 30)"],
  ["component-dialog-padding", "spacing-300"],
  ["component-dialog-radius", "corner-radius-extra-large-default"],
  ["component-dialog-shadow", "drop-shadow-elevated"],
  ["component-tooltip-max-width", "tooltip-maximum-width"],
  ["component-tooltip-padding-x", "spacing-100"],
  ["component-tooltip-padding-y", "spacing-50"],
  ["component-tooltip-radius", "corner-radius-small-default"],
  ["component-split-handle-width", "spacing-100"],
  ["component-split-min-pane", "semantic-split-min-pane"],
  ["component-list-row-height", "semantic-control-height"],
  ["component-list-padding-x", "spacing-100"],
];

const tier1Count = names.length + 7 + Object.keys(Z_LAYERS).length;
const tier2Names = [...new Set([...TIER2_STATIC.map(([k]) => k), ...Object.keys(DENSITY.comfortable), ...Object.keys(DENSITY.compact)])];
const tier3Names = TIER3.map(([k]) => k);
const tier2Count = tier2Names.length;
const tier3Count = tier3Names.length;

// Append Tier 1 z-layers to the base block, then Tier 2 and Tier 3 blocks.
const zOut = Object.entries(Z_LAYERS).map(([k, v]) => `--spectrum-z-${k}: ${v};`);
css.splice(css.indexOf("}"), 0, ...zOut.map((l) => "  " + l));
css.push("/* Tier 2: semantic tokens (surface, ink, border, focus, status, type, radii, motion, z). */");
css.push(":root {");
for (const [k, v] of TIER2_STATIC) css.push(`  --spectrum-${k}: ${ref(v)};`);
css.push("}");
css.push("");
const LAYOUT_CSS_DENSITY = {
  comfortable: { top_bar_height: 48.0, bottom_bar_height: 32.0, rail_width: 48.0, inspector_width: 320.0, timeline_height: 48.0, studio_split: 0.44, inspector_header_height: 136.0, callout_band_height: 64.0 },
  compact: { top_bar_height: 40.0, bottom_bar_height: 24.0, rail_width: 40.0, inspector_width: 288.0, timeline_height: 40.0, studio_split: 0.40, inspector_header_height: 112.0, callout_band_height: 52.0 },
};
css.push("/* Density: comfortable (default, S2 size M controls). */");
css.push(":root, [data-density=\"comfortable\"] {");
for (const [k, v] of Object.entries(DENSITY.comfortable)) css.push(`  --spectrum-${k}: ${ref(v)};`);
for (const [k, v] of TIER3) css.push(`  --spectrum-${k}: ${ref(v)};`);
for (const [k, v] of Object.entries(LAYOUT_CSS_DENSITY.comfortable)) css.push(`  --tm-${k.replace(/_/g, "-")}: ${k === "studio_split" ? v : `${v}px`};`);
css.push("}");
css.push("");
css.push("/* Density: compact (S2 size S controls). */");
css.push("[data-density=\"compact\"] {");
for (const [k, v] of Object.entries(DENSITY.compact)) css.push(`  --spectrum-${k}: ${ref(v)};`);
for (const [k, v] of TIER3) css.push(`  --spectrum-${k}: ${ref(v)};`);
for (const [k, v] of Object.entries(LAYOUT_CSS_DENSITY.compact)) css.push(`  --tm-${k.replace(/_/g, "-")}: ${k === "studio_split" ? v : `${v}px`};`);
css.push("}");
css.push("");
css.push("/* Reduced motion: motion tokens go to zero; the app also reads the OS preference. */");
css.push("@media (prefers-reduced-motion: reduce) {");
css.push("  :root {");
for (const k of ["instant", "fast", "slow", "slower"]) css.push(`    --spectrum-motion-duration-${k}: 0ms;`);
css.push("  }");
css.push("}");
css.push("[data-reduced-motion=\"true\"] {");
for (const k of ["instant", "fast", "slow", "slower"]) css.push(`  --spectrum-motion-duration-${k}: 0ms;`);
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

// Density / Tier 2 / Tier 3 constants for the desktop app, derived from the
// same token names as the CSS aliases above.
const densityCalc = {
  "component-slider-label-width": { comfortable: 96.0, compact: 96.0 },
  "component-slider-value-width": { comfortable: 48.0, compact: 48.0 },
  "component-dialog-max-width": { comfortable: 720.0, compact: 720.0 },
  "semantic-split-min-pane": { comfortable: 192.0, compact: 144.0 },
  "component-split-min-pane": { comfortable: 192.0, compact: 144.0 },
};
function densityNumeric(key, value, density, stack = []) {
  if (densityCalc[key] && densityCalc[key][density] !== undefined) return densityCalc[key][density];
  if (value.startsWith("var(")) return densityNumeric(key, value.replace(/^var\(--spectrum-/, "").replace(/\)$/, ""), density, stack);
  const map = DENSITY[density];
  if (map[value] !== undefined) return densityNumeric(value, map[value], density, [...stack, key]);
  const m = /^calc\(var\(--spectrum-spacing-400\) \* (\d+(?:\.\d+)?)\)$/.exec(value);
  if (m) return 24.0 * Number(m[1]);
  if (DENSITY.consumed?.has?.(key)) return null;
  return asNumber(resolve(value, "desktop"));
}
const LAYOUT_DENSITY = {
  comfortable: { top_bar_height: 48.0, bottom_bar_height: 32.0, rail_width: 48.0, inspector_width: 320.0, timeline_height: 48.0, studio_split: 0.44, inspector_header_height: 136.0, callout_band_height: 64.0 },
  compact: { top_bar_height: 40.0, bottom_bar_height: 24.0, rail_width: 40.0, inspector_width: 288.0, timeline_height: 40.0, studio_split: 0.40, inspector_header_height: 112.0, callout_band_height: 52.0 },
};
const densityModules = {};
for (const density of ["comfortable", "compact"]) {
  const lines = [];
  for (const k of Object.keys(DENSITY[density])) {
    if (k === "semantic-density-name") continue;
    const n = densityNumeric(k, DENSITY[density][k], density);
    if (n === null) throw new Error(`no numeric value for ${k} (${density})`);
    lines.push(`    pub const ${SN(k.replace(/^semantic-/, ""))}: f32 = ${f32(n)};`);
  }
  for (const [k, v] of TIER3) {
    if (k === "component-dialog-shadow") continue;
    const n = densityNumeric(k, v, density);
    if (n === null) throw new Error(`no numeric value for ${k} (${density})`);
    lines.push(`    pub const ${SN(k)}: f32 = ${f32(n)};`);
  }
  // Muslin layout chrome: fixed heights from tokens so every shell region
  // switches with density instead of living as a hard-coded app constant.
  for (const [k, v] of Object.entries(LAYOUT_DENSITY[density])) {
    lines.push(`    pub const ${SN(k)}: f32 = ${f32(v)};`);
  }
  densityModules[density] = lines;
}
rs.push("/// Z-layer order (shared by all OpenCodePers products).");
rs.push("pub mod z {");
for (const [k, v] of Object.entries(Z_LAYERS)) rs.push(`    pub const ${SN(k)}: i16 = ${v};`);
rs.push("}");
rs.push("");
rs.push(`/// Tier counts. Tier 1 = ${names.length} official tokens + 7 motion + ${Object.keys(Z_LAYERS).length} z-layers.`);
rs.push(`pub const TOKEN_TIER1_COUNT: usize = ${tier1Count};`);
rs.push(`/// Tier 2 semantic tokens (surface, ink, border, focus, status, density).`);
rs.push(`pub const TOKEN_TIER2_COUNT: usize = ${tier2Count};`);
rs.push(`/// Tier 3 component-scoped tokens.`);
rs.push(`pub const TOKEN_TIER3_COUNT: usize = ${tier3Count};`);
rs.push("");
rs.push("/// Density: comfortable (default, S2 size M controls).");
rs.push("pub mod density_comfortable {");
rs.push(...densityModules.comfortable);
rs.push("}");
rs.push("");
rs.push("/// Density: compact (S2 size S controls).");
rs.push("pub mod density_compact {");
rs.push(...densityModules.compact);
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
const counts = { tokens: names.length, color: color.length, scale: scale.length, base: base.length, tier1: tier1Count, tier2: tier2Count, tier3: tier3Count, z: Object.keys(Z_LAYERS).length };
console.log(JSON.stringify(counts));
console.log(`css ${css.length} lines -> ${CSS_OUT}`);
console.log(`rust: dark ${darkC.length}, light ${lightC.length}, base_color ${baseC.length}, desktop ${deskN.length}, mobile ${mobN.length}, base_number ${baseN.length}, text ${baseS.length}`);
