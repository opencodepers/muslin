#!/usr/bin/env node
// Static Spectrum 2 design-system checks. Runs before the browser check in CI
// and fails on:
//   1. a generated token file that no longer matches design/gen-spectrum2.mjs;
//   2. missing Tier 2 / Tier 3 / density / reduced-motion sections in the
//      generated layer;
//   3. a Primer class, Primer vendor stylesheet or Primer token left in the
//      page, styles or scripts;
//   4. a colour, font size, spacing or radius written as a literal in
//      app.css, primitives.css, the HTML style attributes, or the JS styles;
//   5. an interactive control in index.html or workbench.html without a
//      Spectrum 2 component class;
//   6. a hard-coded colour or font size in the desktop app (app.rs,
//      spectrum.rs) or a hard-coded radius/spacing in the desktop primitives
//      (spectrum.rs).
// Usage: node web/scripts/check-spectrum.mjs

import { readFileSync, existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..", "..");
const read = (p) => readFileSync(join(root, p), "utf8");
const failures = [];
const fail = (rule, msg) => failures.push(`[${rule}] ${msg}`);

// 1. Generated token layers are current.
const gen = spawnSync(process.execPath, [join(root, "design", "gen-spectrum2.mjs"), "--check"], { encoding: "utf8" });
if (gen.status !== 0) fail("generated", (gen.stderr || gen.stdout || "generator check failed").trim());

// 2. Tier 2 / Tier 3 / density / reduced-motion sections exist.
const tokenCss = read("web/vendor/spectrum2.css");
const tokenRs = read("crates/muslin-app/src/spectrum_tokens.rs");
for (const marker of ["--spectrum-semantic-surface-base:", "--spectrum-semantic-ink-default:", "--spectrum-semantic-border-default:", "--spectrum-semantic-focus-ring:", "--spectrum-semantic-status-positive-bg:", "Density: comfortable", "Density: compact", "Reduced motion", "--spectrum-z-tooltip:", "--spectrum-component-button-height:", "--spectrum-component-dialog-max-width:"]) {
  if (!tokenCss.includes(marker)) fail("tiers", `generated CSS is missing ${marker}`);
}
for (const marker of ["pub const TOKEN_TIER1_COUNT:", "pub const TOKEN_TIER2_COUNT:", "pub const TOKEN_TIER3_COUNT:", "pub mod density_comfortable", "pub mod density_compact", "pub mod z {"]) {
  if (!tokenRs.includes(marker)) fail("tiers", `generated Rust is missing ${marker}`);
}
const genCounts = spawnSync(process.execPath, [join(root, "design", "gen-spectrum2.mjs")], { encoding: "utf8" });
if (genCounts.status !== 0) fail("generated", "generator failed while counting tokens");
const tierMatch = /"tier1":(\d+),"tier2":(\d+),"tier3":(\d+)/.exec(genCounts.stdout || "");

// 3. No Primer left.
const html = read("web/index.html");
const css = read("web/src/app.css");
const js = read("web/src/app.js");
const primCss = read("web/src/primitives.css");
const primJs = read("web/src/primitives.js");
const wbJs = read("web/src/workbench.js");
const wbHtml = read("web/workbench.html");
const SOURCES = [
  ["web/index.html", html], ["web/src/app.css", css], ["web/src/app.js", js],
  ["web/src/primitives.css", primCss], ["web/src/primitives.js", primJs],
  ["web/workbench.html", wbHtml], ["web/src/workbench.js", wbJs],
];

// 2b. The workbench exists and calls every shared primitive at least once.
const PRIMITIVES = ["Button", "IconButton", "Tabs", "SegmentedControl", "SliderField", "NumberField", "TextField", "Picker", "ComboBox", "Switch", "Checkbox", "Tooltip", "Section", "Disclosure", "SplitPane", "Table", "Badge", "Toast", "Dialog", "ScrollList", "StatusBar", "Toolbar", "PanelHeader"];
if (!wbHtml.includes("workbench.js") || !wbJs.includes("workbench")) fail("workbench", "workbench.html does not load the workbench module");
for (const name of PRIMITIVES) {
  if (!new RegExp("\\b" + name + "\\s*\\(").test(wbJs)) fail("workbench", `workbench.js does not render the ${name} primitive`);
}
const desktopWb = read("crates/muslin-app/src/workbench.rs");
for (const name of ["button", "icon_button", "tabs", "segmented_control", "slider_field", "number_field", "text_field", "picker", "combobox", "switch", "checkbox", "tooltip", "section", "disclosure", "split_pane", "table", "badge", "toast", "dialog", "scroll_list", "status_bar", "toolbar", "panel_header"]) {
  if (!new RegExp("\\b(?:prim::)?" + name + "\\s*\\(").test(desktopWb)) fail("workbench", `desktop workbench.rs does not render the ${name} primitive`);
}

for (const [name, text] of SOURCES) {
  if (/primer/i.test(text)) fail("no-primer", `${name} mentions Primer`);
  for (const cls of ["btn btn-", "form-select", "form-control", "Label--", "flash-warn", "flash-error", "Box-title", "Counter"]) {
    if (text.includes(cls)) fail("no-primer", `${name} still has the Primer class "${cls}"`);
  }
  if (/--color-[a-z-]+/.test(text)) fail("no-primer", `${name} uses a Primer token (--color-…)`);
}
for (const f of ["web/vendor/primer.css", "web/vendor/primer-primitives-dark.css", "web/vendor/primer-primitives-light.css"]) {
  if (existsSync(join(root, f))) fail("no-primer", `${f} still exists`);
}
if (/primer/i.test(tokenCss.split("\n")[0])) fail("no-primer", "token layer header mentions Primer");

// 4. No hard-coded colour, font size, spacing or radius.
const NAMED = new Set(["white", "black", "red", "green", "blue", "yellow", "orange", "purple", "pink", "gray", "grey", "silver", "navy", "teal", "maroon", "olive", "lime", "aqua", "fuchsia", "brown", "gold", "indigo", "violet", "crimson", "salmon", "tan", "beige", "ivory", "khaki", "coral", "cyan", "magenta"]);

function colourLiteral(v) {
  const m = v.match(/#[0-9a-fA-F]{3,8}\b|(?:rgba?|hsla?|oklch|oklab|lab|lch)\(/);
  return m ? m[0] : null;
}
function stripVars(value) {
  let out = value, prev;
  do { prev = out; out = out.replace(/var\((--[a-z0-9-]+)\)/g, "TOKEN"); } while (out !== prev);
  return out;
}

const COLOUR_PROPS = /^(color|background|background-color|border|border-(top|right|bottom|left|inline|block)(-(color|width))?|border-color|outline|outline-color|fill|stroke|box-shadow|text-shadow|accent-color|caret-color|text-decoration-color|column-rule-color)$/;
const FONT_PROPS = /^font-size$/;
const SPACING_PROPS = /^(margin|padding|gap|row-gap|column-gap|border-radius|border-(top|bottom|start|end)-(left|right)-radius|border-width|border-(top|right|bottom|left|inline|block)-width|outline-width|outline-offset|inset|top|right|bottom|left|scroll-padding|scroll-margin|letter-spacing|word-spacing|text-underline-offset|text-underline-position)$/;
const LENGTH = /(?<![\w-])-?(?:\d+\.?\d*|\.\d+)(px|rem|em|pt|pc|cm|mm|in|ex|ch|vw|vh|vmin|vmax)\b/gi;
const COLOUR_FUNCS = /(?<![\w-])(?:rgba?|hsla?|oklch|oklab|lch|lab)\(/i;

function checkDecl(where, prop, value, allowColour) {
  const p = prop.trim().toLowerCase();
  const v = value.trim();
  if (!/^-{0,2}[a-z-]+$/.test(p)) return; // custom properties may hold anything
  if (COLOUR_PROPS.test(p) || allowColour) {
    if (colourLiteral(v.replace(/var\([^)]*\)/g, "TOKEN"))) fail("no-hard-code", `${where}: ${p}: ${v} has a colour literal (use a var(--spectrum-…) token)`);
    if (p === "box-shadow" || p === "text-shadow") {
      const bare = stripVars(v);
      if (LENGTH.test(bare)) { LENGTH.lastIndex = 0; fail("no-hard-code", `${where}: ${p}: ${v} has a raw length`); }
      LENGTH.lastIndex = 0;
    }
    if (p === "border" || p === "border-top" || p === "border-right" || p === "border-bottom" || p === "border-left" || p === "outline") {
      const bare = stripVars(v);
      if (LENGTH.test(bare)) { LENGTH.lastIndex = 0; fail("no-hard-code", `${where}: ${p}: ${v} has a raw width (use var(--spectrum-border-width-…))`); }
      LENGTH.lastIndex = 0;
    }
    for (const w of v.replace(/var\([^)]*\)/g, "TOKEN").replace(/[a-z-]+\([^()]*\)/gi, "F").split(/[\s,/]+/)) {
      if (NAMED.has(w.toLowerCase())) fail("no-hard-code", `${where}: ${p}: ${v} uses the named colour "${w}"`);
    }
  }
  if (FONT_PROPS.test(p)) {
    if (!/^var\(--spectrum-[a-z0-9-]+\)$/.test(v)) fail("no-hard-code", `${where}: font-size: ${v} is not a font-size token`);
  }
  if (SPACING_PROPS.test(p)) {
    const bare = stripVars(v).replace(/TOKEN/g, "").replace(/calc\(|\)/g, " ");
    if (LENGTH.test(bare)) { LENGTH.lastIndex = 0; fail("no-hard-code", `${where}: ${p}: ${v} has a raw length (use a --spectrum-… token)`); }
    LENGTH.lastIndex = 0;
  }
}

// CSS files: strip comments, walk declarations inside blocks.
for (const [cssName, cssText] of [["app.css", css], ["primitives.css", primCss]]) {
  const cssNoComments = cssText.replace(/\/\*[\s\S]*?\*\//g, "");
  let line = 0;
  for (const rawLine of cssNoComments.split("\n")) {
    line++;
    const t = rawLine.trim();
    if (!t || t.startsWith("@") || t.startsWith("/*")) continue;
    const m = /^([a-z-]+)\s*:\s*([^;{}]+);/.exec(t);
    if (m) checkDecl(`${cssName}:${line}`, m[1], m[2], COLOUR_PROPS.test(m[1]));
    if (/^(background|background-image|border|outline|box-shadow)\s*:/.test(t) && COLOUR_FUNCS.test(t.replace(/var\([^)]*\)/g, ""))) fail("no-hard-code", `${cssName}:${line} has a colour function`);
  }
  if (/style\s*=/.test(cssText)) fail("no-hard-code", `${cssName} has a style attribute`);
}

// HTML style="..." attributes (index and workbench).
for (const [htmlName, htmlText] of [["index.html", html], ["workbench.html", wbHtml]]) {
  for (const m of htmlText.matchAll(/style="([^"]*)"/g)) {
    for (const d of m[1].split(";")) {
      const [p, ...rest] = d.split(":");
      if (p && rest.length) checkDecl(`${htmlName} style attribute`, p, rest.join(":"));
    }
  }
}

// JS styles (app.js, primitives.js, workbench.js).
for (const [jsName, jsText] of [["app.js", js], ["primitives.js", primJs], ["workbench.js", wbJs]]) {
  for (const m of jsText.matchAll(/#[0-9a-fA-F]{3,8}\b|(?<![\w-])(?:rgba|rgb|hsla|hsl)\(/g)) {
    const ln = jsText.slice(0, m.index).split("\n").length;
    fail("no-hard-code", `${jsName}:${ln} has the colour literal "${m[0]}"`);
  }
  for (const m of jsText.matchAll(/\.style\.([a-zA-Z]+)\s*=\s*([^;\n]+)/g)) {
    const prop = m[1].replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
    const val = m[2];
    if (COLOUR_PROPS.test(prop) && colourLiteral(val)) fail("no-hard-code", `${jsName} style.${m[1]} = ${val.trim()}`);
    if (SPACING_PROPS.test(prop) && LENGTH.test(val.replace(/var\([^)]*\)/g, "TOKEN"))) { LENGTH.lastIndex = 0; fail("no-hard-code", `${jsName} style.${m[1]} = ${val.trim()}`); }
    LENGTH.lastIndex = 0;
    if (FONT_PROPS.test(prop) && !/var\(|TOKEN|cssVar/.test(val)) fail("no-hard-code", `${jsName} style.fontSize = ${val.trim()}`);
  }
  for (const m of jsText.matchAll(/(?:style=|\.style\.cssText\s*=\s*)[\"'`]([^\"'`]*)[\"'`]/g)) {
    for (const d of m[1].split(";")) {
      const [p, ...rest] = d.split(":");
      if (p && rest.length) checkDecl(`${jsName} inline style`, p, rest.join(":"));
    }
  }
  for (const m of jsText.matchAll(/ctx\.font\s*=\s*[\"'`]([^\"'`]*)[\"'`]/g)) {
    if (/\d(?:px|pt|rem|em)\b/.test(m[1])) fail("no-hard-code", `${jsName} ctx.font literal: ${m[1]}`);
  }
}

// 5. Every interactive control in the static HTML carries an S2 class.
const INTERACTIVE = /<(button|select|input|a)\b([^>]*)>/g;
for (const [htmlName, htmlText] of [["index.html", html], ["workbench.html", wbHtml]]) {
  for (const m of htmlText.matchAll(INTERACTIVE)) {
    const tag = m[1], attrs = m[2];
    if (tag === "input") {
      const type = (/type="([^"]*)"/.exec(attrs) || [])[1] || "text";
      if (type === "file" || type === "hidden") continue;
    }
    const cls = (/class="([^"]*)"/.exec(attrs) || [])[1] || "";
    if (!/\bspectrum-(Button|ActionButton|TextField-input|Picker-input|NumberField-input|Slider-input|Tabs-item|Switch-input|Checkbox-input|Link|Menu-item|FieldLabel)\b/.test(cls)) {
      fail("s2-class", `${htmlName} <${tag} ${(attrs.match(/id="[^"]*"/) || [""])[0]}> has no Spectrum 2 component class (class="${cls}")`);
    }
  }
}

// 6. Desktop sources: no hard-coded colour or numeric font size in app.rs and
// spectrum.rs; no hard-coded radius / margin / spacing in the primitive module.
function withoutTests(src) {
  const cut = src.search(/\n#\[cfg\(test\)\]\s*\nmod tests/);
  return cut >= 0 ? src.slice(0, cut) : src;
}
function lineOf(text, index) { return text.slice(0, index).split("\n").length; }
const desktopSpectrum = withoutTests(read("crates/muslin-app/src/spectrum.rs"));
const desktopApp = withoutTests(read("crates/muslin-app/src/app.rs"));
const desktopPrimitives = withoutTests(read("crates/muslin-app/src/primitives.rs"));
const desktopWorkbench = withoutTests(read("crates/muslin-app/src/workbench.rs"));
for (const [name, src] of [["spectrum.rs", desktopSpectrum], ["app.rs", desktopApp], ["primitives.rs", desktopPrimitives], ["workbench.rs", desktopWorkbench]]) {
  for (const m of src.matchAll(/Color32::(?:from_rgb\b|from_rgba_unmultiplied\(\s*\d|from_gray\b|WHITE|BLACK|TRANSPARENT)/g)) {
    fail("desktop-hard-code", `${name}:${lineOf(src, m.index)} has a hard-coded colour (${m[0].slice(0, 32)}); use a spectrum_tokens constant`);
  }
  for (const m of src.matchAll(/\.size\(\s*\d+(?:\.\d+)?\s*\)/g)) {
    fail("desktop-hard-code", `${name}:${lineOf(src, m.index)} has a numeric font size (${m[0]}); use a TEXT_* token`);
  }
}
for (const [name, src] of [["spectrum.rs", desktopSpectrum], ["primitives.rs", desktopPrimitives], ["workbench.rs", desktopWorkbench]]) {
  for (const m of src.matchAll(/(?:CornerRadius::same|Margin::same|Margin::symmetric|add_space)\(\s*\d+(?:\.\d+)?/g)) {
    fail("desktop-hard-code", `${name}:${lineOf(src, m.index)} has a numeric radius/spacing value (${m[0]}); use a token constant`);
  }
}

if (failures.length) {
  console.error(`Spectrum 2 static checks FAILED (${failures.length}):`);
  for (const f of failures) console.error("  " + f);
  process.exit(1);
}
const tokens = tokenCss.match(/--spectrum-[a-z0-9-]+\s*:/g) || [];
console.log(`Spectrum 2 static checks passed: generated token layers current (Tier 1 ${tierMatch ? tierMatch[1] : "?"}, Tier 2 ${tierMatch ? tierMatch[2] : "?"}, Tier 3 ${tierMatch ? tierMatch[3] : "?"}; ${tokens.length} custom property declarations), density and reduced-motion blocks present, no Primer class or token, no hard-coded colour / font size / spacing / radius in web styles, HTML or JS or in the desktop primitives, every static HTML control carries a Spectrum 2 component class.`);
