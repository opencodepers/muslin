#!/usr/bin/env node
// Static Spectrum 2 checks for OpenEmber Web. Runs before the browser check in
// CI and fails on:
//   1. a generated token file that no longer matches design/gen-spectrum2.mjs;
//   2. a Primer class, Primer vendor stylesheet or Primer token name left in
//      the page, app.css or app.js;
//   3. a colour, font size or spacing written as a literal in app.css, in the
//      page's style attributes, or in the JS styles (hex, rgb(), hsl(), a
//      named colour, or a px/rem/em length on a spacing property);
//   4. an interactive control in index.html without a Spectrum 2 component
//      class (`spectrum-…`).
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

// 2. No Primer left.
const html = read("web/index.html");
const css = read("web/src/app.css");
const js = read("web/src/app.js");
for (const [name, text] of [["web/index.html", html], ["web/src/app.css", css], ["web/src/app.js", js]]) {
  if (/primer/i.test(text)) fail("no-primer", `${name} mentions Primer`);
  for (const cls of ["btn btn-", "form-select", "form-control", "Label--", "flash-warn", "flash-error", "Box-title", "Counter"]) {
    if (text.includes(cls)) fail("no-primer", `${name} still has the Primer class "${cls}"`);
  }
  if (/--color-[a-z-]+/.test(text)) fail("no-primer", `${name} uses a Primer token (--color-…)`);
}
for (const f of ["web/vendor/primer.css", "web/vendor/primer-primitives-dark.css", "web/vendor/primer-primitives-light.css"]) {
  if (existsSync(join(root, f))) fail("no-primer", `${f} still exists`);
}
if (/primer/i.test(read("web/vendor/spectrum2.css").split("\n")[0])) fail("no-primer", "token layer header mentions Primer");

// 3. No hard-coded colour, font size or spacing in app.css or the JS styles.
const NAMED = new Set(["white", "black", "red", "green", "blue", "yellow", "orange", "purple", "pink", "gray", "grey", "silver", "navy", "teal", "maroon", "olive", "lime", "aqua", "fuchsia", "brown", "gold", "indigo", "violet", "crimson", "salmon", "tan", "beige", "ivory", "khaki", "coral", "cyan", "magenta"]);
const OK_WORDS = new Set(["transparent", "currentcolor", "inherit", "initial", "unset", "none", "auto", "solid", "dashed", "dotted", "linear-gradient", "color-mix", "insrgb", "insrgb", "calc", "var", "to", "right", "left", "top", "bottom", "repeat", "minmax", "fit-content", "min-content", "max-content", "round"]);

function colourLiteral(v) {
  const m = v.match(/#[0-9a-fA-F]{3,8}\b|(?:rgba?|hsla?|oklch|oklab|lab|lch)\(/);
  if (m) return m[0];
  return null;
}
function stripVars(value) {
  // Remove every var(...) and calc(...) argument text that only wraps tokens.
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
    if (colourLiteral(v.replace(/var\([^)]*\)/g, "TOKEN"))) fail("no-hard-code", `${where}: ${p}: ${v} has a colour literal (use var(--spectrum-…))`);
    if (p === "box-shadow" || p === "text-shadow") {
      // shadow geometry must come from tokens too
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

// app.css: strip comments, walk declarations inside blocks. Everything outside
// @media preludes and selectors is a declaration.
const cssNoComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
let line = 0;
for (const rawLine of cssNoComments.split("\n")) {
  line++;
  const t = rawLine.trim();
  if (!t || t.startsWith("@") || t.startsWith("/*")) continue;
  const m = /^([a-z-]+)\s*:\s*([^;{}]+);/.exec(t);
  if (m) checkDecl(`app.css:${line}`, m[1], m[2], COLOUR_PROPS.test(m[1]));
  if (/^(background|background-image|border|outline|box-shadow)\s*:/.test(t) && COLOUR_FUNCS.test(t.replace(/var\([^)]*\)/g, ""))) fail("no-hard-code", `app.css:${line} has a colour function`);
}
if (/style\s*=/.test(css)) fail("no-hard-code", "app.css has a style attribute");

// index.html: every style="..." attribute and every <style> block.
for (const m of html.matchAll(/style="([^"]*)"/g)) {
  for (const d of m[1].split(";")) {
    const [p, ...rest] = d.split(":");
    if (p && rest.length) checkDecl("index.html style attribute", p, rest.join(":"));
  }
}
// JS styles: colour literals anywhere in the file, style property writes with
// raw lengths, inline style="..." strings in templates, and canvas fonts.
for (const m of js.matchAll(/#[0-9a-fA-F]{3,8}\b|(?<![\w-])(?:rgba|rgb|hsla|hsl)\(/g)) {
  const ln = js.slice(0, m.index).split("\n").length;
  fail("no-hard-code", `app.js:${ln} has the colour literal "${m[0]}"`);
}
for (const m of js.matchAll(/\.style\.([a-zA-Z]+)\s*=\s*([^;\n]+)/g)) {
  const prop = m[1].replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
  const val = m[2];
  if (COLOUR_PROPS.test(prop) && colourLiteral(val)) fail("no-hard-code", `app.js style.${m[1]} = ${val.trim()}`);
  if (SPACING_PROPS.test(prop) && LENGTH.test(val.replace(/var\([^)]*\)/g, "TOKEN"))) { LENGTH.lastIndex = 0; fail("no-hard-code", `app.js style.${m[1]} = ${val.trim()}`); }
  LENGTH.lastIndex = 0;
  if (FONT_PROPS.test(prop) && !/var\(|TOKEN|cssVar/.test(val)) fail("no-hard-code", `app.js style.fontSize = ${val.trim()}`);
}
for (const m of js.matchAll(/(?:style=|\.style\.cssText\s*=\s*)["'`]([^"'`]*)["'`]/g)) {
  for (const d of m[1].split(";")) {
    const [p, ...rest] = d.split(":");
    if (p && rest.length) checkDecl("app.js inline style", p, rest.join(":"));
  }
}
for (const m of js.matchAll(/ctx\.font\s*=\s*["'`]([^"'`]*)["'`]/g)) {
  if (/\d(?:px|pt|rem|em)\b/.test(m[1])) fail("no-hard-code", `app.js ctx.font literal: ${m[1]}`);
}

// 4. Every interactive control in index.html carries a Spectrum 2 class.
const INTERACTIVE = /<(button|select|input|a)\b([^>]*)>/g;
for (const m of html.matchAll(INTERACTIVE)) {
  const tag = m[1], attrs = m[2];
  if (tag === "input") {
    const type = (/type="([^"]*)"/.exec(attrs) || [])[1] || "text";
    if (type === "file" || type === "hidden") continue;
  }
  const cls = (/class="([^"]*)"/.exec(attrs) || [])[1] || "";
  if (!/\bspectrum-(Button|ActionButton|Picker-input|NumberField-input|Slider-input|Tabs-item|Switch-input|Checkbox-input|Link|Menu-item|FieldLabel)\b/.test(cls)) {
    fail("s2-class", `index.html <${tag} ${(attrs.match(/id="[^"]*"/) || [""])[0]}> has no Spectrum 2 component class (class="${cls}")`);
  }
}

if (failures.length) {
  console.error(`Spectrum 2 static checks FAILED (${failures.length}):`);
  for (const f of failures) console.error("  " + f);
  process.exit(1);
}
const tokens = read("web/vendor/spectrum2.css").match(/--spectrum-[a-z0-9-]+\s*:/g) || [];
console.log(`Spectrum 2 static checks passed: generated token layers current, no Primer class or token, no hard-coded colour / font size / spacing in app.css, index.html or app.js, every index.html control carries a Spectrum 2 component class. spectrum2.css defines ${tokens.length} custom properties.`);
