// Muslin Spectrum 2 primitive library (web).
//
// One set of composable controls shared by the Muslin workspace and the
// component workbench. Every visual value comes from the generated token layer
// (vendor/spectrum2.css, design/gen-spectrum2.mjs); no colour, font size,
// spacing or radius is written here. The names match the desktop primitives in
// crates/muslin-app/src/spectrum.rs: Button, IconButton, Tabs, SegmentedControl,
// SliderField, NumberField, TextField, Picker, ComboBox, Switch, Checkbox,
// Tooltip, Section, Disclosure, SplitPane, Table, Badge, Toast, Dialog,
// ScrollList, StatusBar, Toolbar, PanelHeader.

import { icon } from "./icons.js";

export function esc(value) {
  return String(value ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}
const join = (...parts) => parts.filter(Boolean).join(" ");
const stateClass = (state) => (state ? ({ hover: "is-hover", active: "is-down", focus: "is-focus", loading: "is-loading", error: "is-error" }[state] || "") : "");
const attrs = (extra = "") => (extra ? " " + extra : "");
const iconHtml = (name, size = 16) => (name ? `<span class="op-icon" data-icon="${esc(name)}">${icon(name, size)}</span>` : "");
const spinner = `<span class="spectrum-ProgressCircle op-spinner" aria-hidden="true"></span>`;

// ---------------------------------------------------------------- Button
export function Button({ id = "", label = "Button", variant = "secondary", size = "S", icon: iconName = "", disabled = false, loading = false, state = "", title = "", type = "button", extra = "" } = {}) {
  if (loading) state = state || "loading";
  const classes = join(
    "spectrum-Button",
    variant === "accent" ? "spectrum-Button--fill spectrum-Button--accent" : variant === "secondary" ? "spectrum-Button--secondary" : "spectrum-Button--quiet",
    size === "M" ? "spectrum-Button--sizeM" : size === "L" ? "spectrum-Button--sizeL" : "spectrum-Button--sizeS",
    stateClass(state),
  );
  return `<button${id ? ` id="${esc(id)}"` : ""} class="${classes}" type="${esc(type)}"${disabled ? " disabled" : ""}${title ? ` data-tooltip="${esc(title)}"` : ""}${attrs(extra)}>${loading ? spinner : iconHtml(iconName)}<span class="tm-btn-label">${esc(label)}</span></button>`;
}

// ---------------------------------------------------------------- IconButton
export function IconButton({ id = "", label = "Action", icon: iconName = "plus", selected = false, disabled = false, variant = "quiet", state = "", type = "button", extra = "" } = {}) {
  return `<button${id ? ` id="${esc(id)}"` : ""} class="${join("spectrum-ActionButton spectrum-ActionButton--sizeS tm-icon-only tm-rail-btn", variant === "quiet" ? "spectrum-ActionButton--quiet" : "", selected ? "is-active" : "", stateClass(state))}" type="${esc(type)}" aria-label="${esc(label)}" aria-pressed="${selected ? "true" : "false"}" data-tooltip="${esc(label)}"${disabled ? " disabled" : ""}${attrs(extra)}>${iconHtml(iconName)}</button>`;
}

// ---------------------------------------------------------------- Tabs
export function Tabs({ id = "", items = [], selected = 0, label = "Tabs", state = "", extra = "" } = {}) {
  const buttons = items.map((item, i) => {
    const value = typeof item === "string" ? item : item.label;
    const itemState = typeof item === "object" && item.disabled ? "disabled" : i === selected ? "active" : "";
    return `<button class="${join("tm-view-tab spectrum-Tabs-item", i === selected ? "is-active" : "", state === "focus" && i === selected ? "is-focus" : "")}" type="button" role="tab" aria-selected="${i === selected ? "true" : "false"}" data-tab-index="${i}"${itemState === "disabled" ? " disabled" : ""}>${esc(value)}</button>`;
  }).join("");
  return `<div${id ? ` id="${esc(id)}"` : ""} class="tm-view-tabs spectrum-Tabs${stateClass(state) ? " " + stateClass(state) : ""}" role="tablist" aria-label="${esc(label)}"${attrs(extra)}>${buttons}</div>`;
}

// ---------------------------------------------------------------- SegmentedControl
export function SegmentedControl({ id = "", items = [], selected = 0, label = "Options", state = "", disabled = false, extra = "" } = {}) {
  const buttons = items.map((item, i) => {
    const value = typeof item === "string" ? item : item.label;
    const key = typeof item === "string" ? item : item.value ?? item.label;
    const itemDisabled = disabled || (typeof item === "object" && item.disabled);
    return `<button class="${join("spectrum-ActionButton spectrum-ActionButton--sizeS tm-seg-btn", i === selected ? "is-active" : "", state === "focus" && i === selected ? "is-focus" : "")}" type="button" data-seg-value="${esc(key)}" data-seg-index="${i}" aria-pressed="${i === selected ? "true" : "false"}"${itemDisabled ? " disabled" : ""}>${esc(value)}</button>`;
  }).join("");
  return `<div${id ? ` id="${esc(id)}"` : ""} class="spectrum-SegmentedControl${stateClass(state) ? " " + stateClass(state) : ""}" role="group" aria-label="${esc(label)}"${attrs(extra)}>${buttons}</div>`;
}

// ---------------------------------------------------------------- SliderField (slider + number field)
export function SliderField({ id = "slider", label = "Value", value = 0, min = 0, max = 100, step = 1, unit = "", hint = "", error = "", disabled = false, state = "", extra = "" } = {}) {
  const labelId = `${id}-label`;
  return `<div class="tm-row op-slider${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <div class="tm-row-head"><label id="${labelId}" for="${id}">${esc(label)}</label><span class="tm-row-hint">${esc(error || hint)}</span></div>
    <div class="tm-row-inputs">
      <input class="spectrum-Slider-input tm-range${state === "focus" ? " is-focus" : ""}" type="range" id="${esc(id)}" min="${esc(min)}" max="${esc(max)}" step="${esc(step)}" value="${esc(value)}" aria-labelledby="${labelId}"${disabled ? " disabled" : ""}>
      <input class="spectrum-NumberField-input tm-num${state === "focus" ? " is-focus" : ""}" type="number" id="${esc(id)}-n" aria-label="${esc(label)} value" min="${esc(min)}" max="${esc(max)}" step="${esc(step)}" value="${esc(value)}"${disabled ? " disabled" : ""}>
    </div>
    ${error ? `<p class="tm-section-note op-field-message is-error" role="alert">${iconHtml("alert", 12)} ${esc(error)}</p>` : ""}
  </div>`;
}

// ---------------------------------------------------------------- NumberField
export function NumberField({ id = "number", label = "Number", value = 0, min, max, step = 1, unit = "", hint = "", error = "", placeholder = "", disabled = false, state = "", extra = "" } = {}) {
  return `<div class="tm-edit-field op-field${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <label for="${esc(id)}">${esc(label)}${unit ? ` <span class="op-field-unit">${esc(unit)}</span>` : ""}</label>
    <div class="op-number-wrap"><input class="spectrum-NumberField-input tm-num" type="number" id="${esc(id)}" value="${esc(value)}"${min !== undefined ? ` min="${esc(min)}"` : ""}${max !== undefined ? ` max="${esc(max)}"` : ""} step="${esc(step)}" placeholder="${esc(placeholder)}" aria-describedby="${esc(id)}-hint"${disabled ? " disabled" : ""}>${unit ? `<span class="op-unit-box spectrum-TextField">${esc(unit)}</span>` : ""}</div>
    <span class="op-field-hint${error ? " is-error" : ""}" id="${esc(id)}-hint">${esc(error || hint)}</span>
  </div>`;
}

// ---------------------------------------------------------------- TextField
export function TextField({ id = "text", label = "Text", value = "", placeholder = "", hint = "", error = "", disabled = false, readOnly = false, state = "", type = "text", extra = "" } = {}) {
  return `<div class="tm-edit-field op-field${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <label for="${esc(id)}">${esc(label)}</label>
    <input class="spectrum-TextField-input${type === "search" ? " op-search" : ""}" type="${esc(type)}" id="${esc(id)}" value="${esc(value)}" placeholder="${esc(placeholder)}" aria-describedby="${esc(id)}-hint"${readOnly ? " readonly" : ""}${disabled ? " disabled" : ""}>
    <span class="op-field-hint${error ? " is-error" : ""}" id="${esc(id)}-hint">${error ? iconHtml("alert", 12) + " " : ""}${esc(error || hint)}</span>
  </div>`;
}

// ---------------------------------------------------------------- Picker
export function Picker({ id = "picker", label = "Picker", options = [], value = "", hint = "", error = "", disabled = false, state = "", extra = "" } = {}) {
  const list = options.map((o) => (Array.isArray(o) ? o : [o, o]));
  return `<div class="tm-row op-field${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <div class="tm-row-head"><label for="${esc(id)}">${esc(label)}</label><span class="tm-row-hint${error ? " is-error" : ""}">${esc(error || hint)}</span></div>
    <div class="tm-row-inputs single"><select class="spectrum-Picker-input tm-select" id="${esc(id)}"${disabled ? " disabled" : ""}>${list.map(([v, l]) => `<option value="${esc(v)}"${String(v) === String(value) ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></div>
  </div>`;
}

// ---------------------------------------------------------------- ComboBox
export function ComboBox({ id = "combo", label = "ComboBox", options = [], value = "", placeholder = "Type to filter", hint = "", error = "", disabled = false, open = false, state = "", extra = "" } = {}) {
  const list = options.map((o) => (Array.isArray(o) ? o : [o, o]));
  return `<div class="op-field op-combo${open ? " is-open-specimen" : ""}${stateClass(state) ? " " + stateClass(state) : ""}" data-op-combo${attrs(extra)}>
    <label for="${esc(id)}">${esc(label)}</label>
    <div class="op-combo-wrap">
      <input class="spectrum-TextField-input op-combo-input" type="text" role="combobox" id="${esc(id)}" value="${esc(value)}" placeholder="${esc(placeholder)}" autocomplete="off" aria-expanded="${open ? "true" : "false"}" aria-controls="${esc(id)}-list" aria-describedby="${esc(id)}-hint"${disabled ? " disabled" : ""}>
      <span class="op-combo-caret" aria-hidden="true">${icon("chevron-down", 12)}</span>
      <ul class="op-combo-list spectrum-Menu" id="${esc(id)}-list" role="listbox"${open ? "" : " hidden"}>${list.map(([v, l]) => `<li class="op-combo-option spectrum-Menu-item" role="option" data-value="${esc(v)}" aria-selected="${String(v) === String(value) ? "true" : "false"}">${esc(l)}</li>`).join("")}</ul>
    </div>
    <span class="op-field-hint${error ? " is-error" : ""}" id="${esc(id)}-hint">${esc(error || hint)}</span>
  </div>`;
}

// ---------------------------------------------------------------- Switch
export function Switch({ id = "switch", label = "Switch", checked = false, hint = "", disabled = false, state = "", extra = "" } = {}) {
  return `<div class="op-toggle-row${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <span class="op-toggle-text"><label for="${esc(id)}">${esc(label)}</label>${hint ? `<span class="op-field-hint">${esc(hint)}</span>` : ""}</span>
    <input class="spectrum-Switch-input tm-switch-input${state === "focus" ? " is-focus" : ""}" type="checkbox" role="switch" id="${esc(id)}"${checked ? " checked" : ""}${disabled ? " disabled" : ""}>
  </div>`;
}

// ---------------------------------------------------------------- Checkbox
export function Checkbox({ id = "check", label = "Checkbox", checked = false, hint = "", error = "", disabled = false, state = "", extra = "" } = {}) {
  return `<div class="op-toggle-row op-checkbox-row${stateClass(state) ? " " + stateClass(state) : ""}"${attrs(extra)}>
    <input class="tm-checkbox-input${state === "focus" ? " is-focus" : ""}" type="checkbox" id="${esc(id)}"${checked ? " checked" : ""}${disabled ? " disabled" : ""}>
    <span class="op-toggle-text"><label for="${esc(id)}">${esc(label)}</label>${error ? `<span class="op-field-hint is-error" role="alert">${iconHtml("alert", 12)} ${esc(error)}</span>` : hint ? `<span class="op-field-hint">${esc(hint)}</span>` : ""}</span>
  </div>`;
}

// ---------------------------------------------------------------- Badge
export function Badge({ label = "Badge", variant = "neutral", icon: iconName = "" } = {}) {
  const v = ["accent", "positive", "negative", "notice", "informative", "neutral"].includes(variant) ? variant : "neutral";
  return `<span class="spectrum-Badge spectrum-Badge--${v}">${iconHtml(iconName, 12)}${esc(label)}</span>`;
}

// ---------------------------------------------------------------- Tooltip
export function Tooltip({ text = "Tooltip", label = "Hover or focus me" } = {}) {
  return `<button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" type="button" data-tooltip="${esc(text)}">${esc(label)}</button>`;
}

// ---------------------------------------------------------------- Section / Disclosure
export function Disclosure({ id = "section", title = "Section", icon: iconName = "", value = "", open = true, children = "", extra = "" } = {}) {
  return `<section${id ? ` id="${esc(id)}"` : ""} class="tm-section op-disclosure${open ? "" : " is-collapsed"}"${attrs(extra)}>
    <button type="button" class="tm-section-title spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet" aria-expanded="${open ? "true" : "false"}" data-op-disclosure>${iconHtml(iconName, 16)}<span class="op-disclosure-label">${esc(title)}</span>${value ? `<span class="op-disclosure-value">${esc(value)}</span>` : ""}</button>
    <div class="tm-section-body">${children}</div>
  </section>`;
}
export function Section(opts = {}) {
  return Disclosure(opts);
}

// ---------------------------------------------------------------- SplitPane
export function SplitPane({ id = "split", left = "", right = "", label = "Split pane", ratio = 50, min = 25, max = 75 } = {}) {
  return `<div class="op-split" id="${esc(id)}" data-op-split data-ratio="${esc(ratio)}" data-min="${esc(min)}" data-max="${esc(max)}" style="--op-split-ratio:${esc(ratio)}%">
    <div class="op-split-pane op-split-left">${left}</div>
    <div class="op-split-handle" role="separator" aria-orientation="vertical" aria-label="${esc(label)}" aria-valuenow="${esc(ratio)}" aria-valuemin="${esc(min)}" aria-valuemax="${esc(max)}" tabindex="0" data-op-split-handle></div>
    <div class="op-split-pane op-split-right">${right}</div>
  </div>`;
}

// ---------------------------------------------------------------- Table
export function Table({ id = "table", columns = [], rows = [], caption = "", empty = "No rows", loading = false, selected = -1, extra = "" } = {}) {
  const head = columns.map((c) => `<th scope="col">${esc(typeof c === "string" ? c : c.label)}</th>`).join("");
  const body = loading
    ? `<tr><td class="op-table-state" colspan="${Math.max(1, columns.length)}">${spinner} Loading rows…</td></tr>`
    : rows.length === 0
      ? `<tr><td class="op-table-state" colspan="${Math.max(1, columns.length)}">${esc(empty)}</td></tr>`
      : rows.map((row, i) => `<tr class="${i === selected ? "is-selected" : ""}"${i === selected ? ' aria-selected="true"' : ""}>${row.map((cell, c) => `<td${typeof columns[c] === "object" && columns[c].numeric ? ' class="op-numeric"' : ""}>${esc(cell)}</td>`).join("")}</tr>`).join("");
  return `<table class="spectrum-Table op-table${stateClass(extra) ? " " + stateClass(extra) : ""}"${id ? ` id="${esc(id)}"` : ""}>
    ${caption ? `<caption>${esc(caption)}</caption>` : ""}
    <thead><tr>${head}</tr></thead>
    <tbody>${body}</tbody>
  </table>`;
}

// ---------------------------------------------------------------- Toast
export function Toast({ id = "toast", message = "Saved", variant = "positive", visible = true, action = "" } = {}) {
  return `<div id="${esc(id)}" class="spectrum-Toast op-toast is-${esc(variant)}" role="status" aria-live="polite"${visible ? "" : " hidden"}>
    <span class="op-toast-icon">${iconHtml(variant === "negative" ? "alert" : variant === "notice" ? "alert" : "check", 16)}</span>
    <span class="op-toast-text">${esc(message)}</span>
    ${action ? `<button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet op-toast-action" type="button" data-op-toast-action>${esc(action)}</button>` : ""}
    <button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet tm-icon-only op-toast-close" type="button" aria-label="Dismiss notification" data-op-toast-close>${iconHtml("x", 12)}</button>
  </div>`;
}

// ---------------------------------------------------------------- Dialog
export function Dialog({ id = "dialog", title = "Dialog", children = "", footer = "", open = false, width = "" } = {}) {
  return `<div class="tm-modal op-dialog-layer" id="${esc(id)}"${open ? "" : " hidden"}>
    <div class="tm-modal-backdrop" data-op-dialog-close></div>
    <div class="tm-modal-box spectrum-Card op-dialog${width === "wide" ? " op-dialog-wide" : ""}" role="dialog" aria-modal="true" aria-labelledby="${esc(id)}-title">
      <div class="tm-box-head"><div class="tm-box-head-row"><h2 class="tm-box-title" id="${esc(id)}-title">${esc(title)}</h2><button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet tm-icon-only" type="button" aria-label="Close dialog" data-op-dialog-close>${iconHtml("x", 16)}</button></div></div>
      <div class="tm-modal-body op-dialog-body">${children}</div>
      ${footer ? `<div class="op-dialog-footer">${footer}</div>` : ""}
    </div>
  </div>`;
}

// ---------------------------------------------------------------- ScrollList
export function ScrollList({ id = "list", items = [], selected = 0, label = "List", empty = "No items", extra = "" } = {}) {
  const body = items.length === 0
    ? `<li class="op-list-empty">${esc(empty)}</li>`
    : items.map((item, i) => `<li><button type="button" class="op-list-item spectrum-ActionButton spectrum-ActionButton--sizeS${i === selected ? " is-active" : ""}" data-op-list-item="${i}"${i === selected ? ' aria-current="true"' : ""}>${esc(typeof item === "string" ? item : item.label)}${typeof item === "object" && item.value ? `<span class="op-list-value">${esc(item.value)}</span>` : ""}</button></li>`).join("");
  return `<div class="op-scroll-list spectrum-ScrollList"${id ? ` id="${esc(id)}"` : ""} aria-label="${esc(label)}" role="list"${attrs(extra)}><ul>${body}</ul></div>`;
}

// ---------------------------------------------------------------- Toolbar
export function Toolbar({ left = "", title = "", subtitle = "", right = "", label = "Toolbar", banner = "" } = {}) {
  return `<header class="tm-toolbar op-toolbar spectrum-Toolbar" role="banner" aria-label="${esc(label)}">
    <div class="tm-toolbar-left">${left}</div>
    ${title ? `<div class="tm-toolbar-title"><span class="tm-doc-title">${esc(title)}</span>${subtitle ? `<span class="tm-doc-sub">${esc(subtitle)}</span>` : ""}</div>` : ""}
    <div class="tm-toolbar-right">${right}</div>
    ${banner}
  </header>`;
}

// ---------------------------------------------------------------- StatusBar
export function StatusBar({ groups = [], extra = "" } = {}) {
  return `<footer class="tm-status op-statusbar spectrum-StatusBar" aria-label="Status line"${attrs(extra)}>${groups.map((g, i) => `<span class="tm-status-group${i === groups.length - 1 ? " tm-status-group-end" : ""}">${(Array.isArray(g) ? g : [g]).map((item) => `<span class="tm-status-item">${item}</span>`).join("")}</span>`).join("")}</footer>`;
}

// ---------------------------------------------------------------- PanelHeader
export function PanelHeader({ title = "Panel", icon: iconName = "", subtitle = "", badge = "", actions = "", extra = "" } = {}) {
  return `<div class="tm-box-head op-panel-header spectrum-PanelHeader"${attrs(extra)}>
    <div class="tm-box-head-row"><h2 class="tm-box-title">${iconHtml(iconName, 16)}<span>${esc(title)}</span></h2>${badge}</div>
    ${subtitle ? `<p class="tm-panel-sub">${esc(subtitle)}</p>` : ""}
    ${actions ? `<div class="tm-inspector-actions" role="group" aria-label="Panel actions">${actions}</div>` : ""}
  </div>`;
}

// ================================================================ Behaviour
let tooltipEl = null;
let tooltipTimer = 0;
let tooltipTarget = null;
let installed = false;
let lastFocusBeforeDialog = null;

function ensureTooltip() {
  if (tooltipEl) return tooltipEl;
  tooltipEl = document.createElement("div");
  tooltipEl.id = "op-tooltip";
  tooltipEl.className = "spectrum-Tooltip op-tooltip";
  tooltipEl.setAttribute("role", "tooltip");
  tooltipEl.hidden = true;
  document.body.appendChild(tooltipEl);
  return tooltipEl;
}

function tooltipTextOf(el) {
  if (!el) return "";
  return el.getAttribute("data-tooltip") || el.getAttribute("data-op-title") || el.getAttribute("title") || "";
}

function placeTooltip(el) {
  const tip = ensureTooltip();
  const text = tooltipTextOf(el);
  if (!text) return;
  tip.textContent = text;
  tip.hidden = false;
  const r = el.getBoundingClientRect();
  const t = tip.getBoundingClientRect();
  const gap = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--spectrum-spacing-50")) || 0;
  let left = r.left + r.width / 2 - t.width / 2;
  left = Math.max(4, Math.min(left, innerWidth - t.width - 4));
  let top = r.top - t.height - gap;
  let placement = "top";
  if (top < 4) { top = r.bottom + gap; placement = "bottom"; }
  tip.setAttribute("data-placement", placement);
  tip.style.setProperty("--op-tip-x", `${Math.round(left)}px`);
  tip.style.setProperty("--op-tip-y", `${Math.round(top)}px`);
}

function hideTooltip() {
  clearTimeout(tooltipTimer);
  tooltipTimer = 0;
  if (tooltipEl) tooltipEl.hidden = true;
  if (tooltipTarget) {
    const t = tooltipTarget.getAttribute("data-op-title");
    if (t && !tooltipTarget.getAttribute("title")) tooltipTarget.setAttribute("title", t);
    tooltipTarget.removeAttribute("data-op-title");
    tooltipTarget = null;
  }
}

function armTooltip(el) {
  if (!el || el.disabled) return;
  const text = el.getAttribute("data-tooltip") || el.getAttribute("title") || "";
  if (!text) return;
  if (tooltipTarget && tooltipTarget !== el) hideTooltip();
  tooltipTarget = el;
  if (el.hasAttribute("title")) {
    el.setAttribute("data-op-title", el.getAttribute("title"));
    el.removeAttribute("title");
  }
  clearTimeout(tooltipTimer);
  tooltipTimer = setTimeout(() => {
    if (tooltipTarget === el && document.contains(el)) placeTooltip(el);
  }, 320);
}

function focusables(root) {
  return [...root.querySelectorAll('button:not([disabled]), [href], input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])')].filter((el) => {
    const cs = getComputedStyle(el);
    return cs.display !== "none" && cs.visibility !== "hidden";
  });
}

export function openDialog(modal, opener = document.activeElement) {
  if (!modal) return;
  lastFocusBeforeDialog = opener || null;
  modal.hidden = false;
  const box = modal.querySelector('[role="dialog"]');
  if (box) {
    const first = focusables(box).find((el) => !el.matches("[data-op-dialog-close]")) || focusables(box)[0];
    if (first) first.focus();
  }
}

export function closeDialog(modal) {
  if (!modal) return;
  modal.hidden = true;
  if (lastFocusBeforeDialog && document.contains(lastFocusBeforeDialog)) {
    try { lastFocusBeforeDialog.focus(); } catch (e) {}
  }
  lastFocusBeforeDialog = null;
}

export function syncSliderFill(input) {
  if (!input) return;
  const min = Number(input.min || 0);
  const max = Number(input.max || 100);
  const v = Number(input.value);
  const pct = max > min ? Math.max(0, Math.min(100, ((v - min) / (max - min)) * 100)) : 0;
  input.style.setProperty("--tm-fill", `${pct.toFixed(2)}%`);
  input.setAttribute("aria-valuetext", `${input.value}${input.dataset.unit ? " " + input.dataset.unit : ""}`);
}

export function syncAllSliderFills(root = document) {
  root.querySelectorAll(".spectrum-Slider-input").forEach(syncSliderFill);
}

let toastTimer = 0;
export function showToast(message, variant = "positive", action = "") {
  let el = document.getElementById("toast");
  if (!el) return;
  el.className = `spectrum-Toast op-toast is-${variant}`;
  el.innerHTML = `<span class="op-toast-icon">${icon(variant === "negative" || variant === "notice" ? "alert" : "check", 16)}</span><span class="op-toast-text">${esc(message)}</span>${action ? `<button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet op-toast-action" type="button" data-op-toast-action>${esc(action)}</button>` : ""}<button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet tm-icon-only op-toast-close" type="button" aria-label="Dismiss notification" data-op-toast-close>${icon("x", 12)}</button>`;
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, 5000);
}

function setSplitRatio(split, ratio) {
  const min = Number(split.dataset.min || 20);
  const max = Number(split.dataset.max || 80);
  const r = Math.max(min, Math.min(max, ratio));
  split.dataset.ratio = String(r);
  split.style.setProperty("--op-split-ratio", `${r.toFixed(2)}%`);
  const handle = split.querySelector("[data-op-split-handle]");
  if (handle) handle.setAttribute("aria-valuenow", String(Math.round(r)));
}

function comboboxUpdate(input) {
  const wrap = input.closest("[data-op-combo]");
  const list = wrap.querySelector(".op-combo-list");
  const q = input.value.trim().toLowerCase();
  let shown = 0;
  for (const li of list.querySelectorAll(".op-combo-option")) {
    const text = (li.textContent || "").toLowerCase();
    const hit = !q || text.includes(q);
    li.hidden = !hit;
    if (hit) shown++;
  }
  list.hidden = false;
  input.setAttribute("aria-expanded", "true");
  if (!shown) {
    let empty = list.querySelector(".op-combo-empty");
    if (!empty) {
      empty = document.createElement("li");
      empty.className = "op-combo-empty";
      empty.setAttribute("role", "presentation");
      list.appendChild(empty);
    }
    empty.textContent = "No matches";
    empty.hidden = false;
  } else {
    const empty = list.querySelector(".op-combo-empty");
    if (empty) empty.hidden = true;
  }
}

function comboboxClose(input) {
  const wrap = input.closest("[data-op-combo]");
  if (!wrap) return;
  const list = wrap.querySelector(".op-combo-list");
  list.hidden = true;
  input.setAttribute("aria-expanded", "false");
}

function installGlobalBehavior() {
  if (installed) return;
  installed = true;
  ensureTooltip();

  document.addEventListener("pointerover", (ev) => {
    const el = ev.target.closest && ev.target.closest("[data-tooltip], [title]");
    if (el && el !== tooltipTarget) armTooltip(el);
  });
  document.addEventListener("pointerout", (ev) => {
    if (!tooltipTarget) return;
    const to = ev.relatedTarget;
    if (!to || !tooltipTarget.contains(to)) hideTooltip();
  });
  document.addEventListener("focusin", (ev) => {
    const el = ev.target.closest && ev.target.closest("[data-tooltip], [title]");
    if (el) armTooltip(el);
  });
  document.addEventListener("focusout", (ev) => {
    if (tooltipTarget && (ev.target === tooltipTarget || tooltipTarget.contains(ev.target))) hideTooltip();
  });
  window.addEventListener("scroll", hideTooltip, true);
  window.addEventListener("resize", hideTooltip);

  document.addEventListener("input", (ev) => {
    const t = ev.target;
    if (t && t.classList && t.classList.contains("spectrum-Slider-input")) {
      syncSliderFill(t);
      const num = document.getElementById(t.id + "-n");
      if (num && String(num.value) !== String(t.value)) num.value = t.value;
    }
    if (t && t.classList && t.classList.contains("op-combo-input")) comboboxUpdate(t);
  });
  document.addEventListener("change", (ev) => {
    const t = ev.target;
    if (t && t.classList && t.classList.contains("spectrum-Slider-input")) {
      syncSliderFill(t);
      const num = document.getElementById(t.id + "-n");
      if (num && String(num.value) !== String(t.value)) num.value = t.value;
    }
    if (t && t.classList && t.classList.contains("tm-num")) {
      const range = document.getElementById(t.id.replace(/-n$/, ""));
      if (range && range.classList.contains("spectrum-Slider-input")) {
        const min = Number(range.min || 0), max = Number(range.max || 100);
        const v = Math.max(min, Math.min(max, Number(t.value)));
        if (Number.isFinite(v)) { range.value = String(v); syncSliderFill(range); }
      }
    }
  });

  document.addEventListener("click", (ev) => {
    const t = ev.target;
    if (!t || !t.closest) return;
    const closeBtn = t.closest("[data-op-dialog-close]");
    if (closeBtn) { closeDialog(closeBtn.closest(".tm-modal")); return; }
    const toastClose = t.closest("[data-op-toast-close]");
    if (toastClose) { const toast = toastClose.closest(".op-toast"); if (toast) toast.hidden = true; return; }
    const disclosure = t.closest("[data-op-disclosure]");
    if (disclosure) {
      const sec = disclosure.closest(".op-disclosure");
      const closed = sec.classList.toggle("is-collapsed");
      disclosure.setAttribute("aria-expanded", closed ? "false" : "true");
      return;
    }
    const opt = t.closest(".op-combo-option");
    if (opt) {
      const combo = opt.closest("[data-op-combo]");
      const input = combo.querySelector(".op-combo-input");
      input.value = opt.dataset.value || opt.textContent.trim();
      combo.querySelectorAll(".op-combo-option").forEach((o) => o.setAttribute("aria-selected", o === opt ? "true" : "false"));
      comboboxClose(input);
      input.dispatchEvent(new Event("change", { bubbles: true }));
      input.focus();
      return;
    }
    if (!t.closest("[data-op-combo]")) document.querySelectorAll(".op-combo-input").forEach(comboboxClose);
    const listItem = t.closest("[data-op-list-item]");
    if (listItem) {
      const list = listItem.closest(".op-scroll-list");
      list.querySelectorAll(".op-list-item").forEach((b) => { b.classList.toggle("is-active", b === listItem); if (b === listItem) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); });
    }
  });

  document.addEventListener("keydown", (ev) => {
    const openModal = [...document.querySelectorAll(".tm-modal")].find((m) => !m.hidden);
    if (openModal) {
      if (ev.key === "Escape") { ev.preventDefault(); closeDialog(openModal); return; }
      if (ev.key === "Tab") {
        const box = openModal.querySelector('[role="dialog"]');
        const list = box ? focusables(box) : [];
        if (!list.length) return;
        const first = list[0], last = list[list.length - 1];
        if (ev.shiftKey && (document.activeElement === first || !box.contains(document.activeElement))) { ev.preventDefault(); last.focus(); }
        else if (!ev.shiftKey && (document.activeElement === last || !box.contains(document.activeElement))) { ev.preventDefault(); first.focus(); }
      }
    }
    const input = ev.target;
    if (input && input.classList && input.classList.contains("op-combo-input")) {
      const wrap = input.closest("[data-op-combo]");
      const list = wrap.querySelector(".op-combo-list");
      const visible = [...list.querySelectorAll(".op-combo-option")].filter((o) => !o.hidden);
      if (ev.key === "ArrowDown") { ev.preventDefault(); comboboxUpdate(input); const first = visible[0]; if (first) first.setAttribute("data-active", "true"); }
      else if (ev.key === "Enter" && !list.hidden && visible.length) { ev.preventDefault(); visible.find((o) => o.dataset.active === "true")?.click() || visible[0].click(); }
      else if (ev.key === "Escape") { comboboxClose(input); }
    }
  });

  document.addEventListener("pointerdown", (ev) => {
    const handle = ev.target.closest && ev.target.closest("[data-op-split-handle]");
    if (!handle) return;
    const split = handle.closest("[data-op-split]");
    const rect = split.getBoundingClientRect();
    const move = (e) => setSplitRatio(split, ((e.clientX - rect.left) / rect.width) * 100);
    const up = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); document.body.classList.remove("is-resizing"); };
    document.body.classList.add("is-resizing");
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  });

  document.addEventListener("keydown", (ev) => {
    const handle = ev.target.closest && ev.target.closest("[data-op-split-handle]");
    if (!handle) return;
    const split = handle.closest("[data-op-split]");
    const ratio = Number(split.dataset.ratio || 50);
    if (ev.key === "ArrowLeft") { ev.preventDefault(); setSplitRatio(split, ratio - 2); }
    if (ev.key === "ArrowRight") { ev.preventDefault(); setSplitRatio(split, ratio + 2); }
  });
}

export function installPrimitives(root = document) {
  installGlobalBehavior();
  syncAllSliderFills(root);
}

// Compatibility aliases with the shared opencodepers-ui component names.
export const TextInput = TextField;
export const NumberInput = NumberField;
export const Slider = SliderField;
export const Toggle = Switch;
export const Dropdown = Picker;
export const SectionHeader = Section;
