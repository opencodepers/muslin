// Muslin component workbench (web).
// Every primitive in every state, in dark/light and comfortable/compact.
// Rendered with web/src/primitives.js; the desktop workbench is
// `muslin-editor --ui-demo spectrum-workbench`.

import { icon } from "./icons.js";
import {
  installPrimitives, openDialog, esc, Button, IconButton, Tabs, SegmentedControl, SliderField,
  NumberField, TextField, Picker, ComboBox, Switch, Checkbox, Badge, Tooltip,
  Section, Disclosure, SplitPane, Table, Toast, Dialog, ScrollList, Toolbar,
  StatusBar, PanelHeader,
} from "./primitives.js";

const params = new URLSearchParams(location.search);
const root = document.getElementById("workbench");
const q = (key, fallback) => params.get(key) || fallback;
document.documentElement.setAttribute("data-color-mode", q("theme", "dark"));
document.documentElement.setAttribute("data-density", q("density", "comfortable"));
if (q("motion", "") === "reduce") document.documentElement.setAttribute("data-reduced-motion", "true");

const row = (label, html) => `<div class="op-state"><span class="op-state-label">${esc(label)}</span><div class="op-state-row">${html}</div></div>`;
const card = (id, title, note, body, wide = false) => `<article class="op-card${wide ? " op-card-wide" : ""}" id="wb-${esc(id)}">
  <header class="op-card-head"><h2 class="op-card-title">${esc(title)}</h2><span class="op-card-note">${esc(note)}</span></header>
  <div class="op-states">${body}</div>
</article>`;

const brand = `<span class="tm-brand"><span class="tm-mark">${icon("image", 16)}</span><span class="tm-brand-name">Muslin</span><span class="spectrum-Badge spectrum-Badge--accent">Workbench</span></span>`;
const top = Toolbar({
  label: "Workbench toolbar",
  left: `${brand}<button class="spectrum-ActionButton spectrum-ActionButton--sizeS" type="button" data-go-app>Open workspace</button>`,
  title: "Design workbench",
  subtitle: "Muslin · Spectrum 2 primitives · desktop and web",
  right: `${Badge({ label: "@adobe/spectrum-tokens 15.9.1", variant: "neutral" })}${IconButton({ label: "Primitive source on GitHub", icon: "code" })}`,
});

const controls = `<div class="op-wb-subbar" role="region" aria-label="Workbench controls">
  <div class="op-wb-subbar-title"><strong>Every primitive, every state</strong><span>Default, hover, active, focus, disabled, error, empty and loading. Dark and light. Comfortable and compact density.</span></div>
  <div class="op-wb-controls">
    <div class="op-wb-control"><span>Colour mode</span>${SegmentedControl({ id: "wb-theme", label: "Colour mode", items: [{ label: "Auto", value: "auto" }, { label: "Light", value: "light" }, { label: "Dark", value: "dark" }], selected: ["auto", "light", "dark"].indexOf(q("theme", "dark")) })}</div>
    <div class="op-wb-control"><span>Density</span>${SegmentedControl({ id: "wb-density", label: "Density", items: [{ label: "Comfortable", value: "comfortable" }, { label: "Compact", value: "compact" }], selected: q("density", "comfortable") === "compact" ? 1 : 0 })}</div>
    <div class="op-wb-control"><span>Motion</span>${Switch({ id: "wb-motion", label: "Reduce motion", checked: q("motion", "") === "reduce" })}</div>
  </div>
</div>`;

const buttons = card("button", "Button and IconButton", "Spectrum 2 Button / ActionButton", [
  row("default", `${Button({ label: "Run simulation", variant: "accent", icon: "play" })}${Button({ label: "Export", icon: "download" })}${Button({ label: "Quiet", variant: "quiet", icon: "link" })}`),
  row("hover", Button({ label: "Run simulation", variant: "accent", icon: "play", state: "hover" }) + Button({ label: "Export", icon: "download", state: "hover" })),
  row("active", Button({ label: "Run simulation", variant: "accent", icon: "play", state: "active" }) + Button({ label: "Export", icon: "download", state: "active" })),
  row("focus", Button({ label: "Run simulation", variant: "accent", icon: "play", state: "focus" }) + Button({ label: "Export", icon: "download", state: "focus" })),
  row("disabled", Button({ label: "Run simulation", variant: "accent", icon: "play", disabled: true }) + Button({ label: "Export", icon: "download", disabled: true })),
  row("loading", Button({ label: "Running 60 steps…", variant: "accent", loading: true })),

  row("icon default", `${IconButton({ label: "Pattern and run", icon: "image", selected: true })}${IconButton({ label: "Simulation results", icon: "table" })}${IconButton({ label: "Add a blank pattern piece", icon: "plus" })}`),
  row("icon hover", IconButton({ label: "Views", icon: "gear", state: "hover" }) + IconButton({ label: "Reset view", icon: "sync", state: "hover" })),
  row("icon active", IconButton({ label: "Views", icon: "gear", state: "active" })),
  row("icon focus", IconButton({ label: "Share link", icon: "link", state: "focus", selected: true })),
  row("icon disabled", IconButton({ label: "Undo", icon: "undo", disabled: true }) + IconButton({ label: "Redo", icon: "redo", disabled: true })),
].join(""));

const fields = card("fields", "Text, number, picker", "TextField / NumberField / Picker", [
  row("default", `<div class="op-wb-two">${TextField({ id: "wb-text", label: "Piece name", value: "Front panel", hint: "Shown in the pattern outliner" })}${NumberField({ id: "wb-number", label: "Nest gap", value: 40, min: 0, max: 200, unit: "mm", hint: "Between graded pieces" })}</div>`),
  row("focus", `<div class="op-wb-two">${TextField({ id: "wb-text-focus", label: "Piece name", value: "Front panel", state: "focus" })}${NumberField({ id: "wb-number-focus", label: "Nest gap", value: 40, unit: "mm", state: "focus" })}</div>`),
  row("error", `<div class="op-wb-two">${TextField({ id: "wb-text-error", label: "Piece name", value: "", placeholder: "Name is required", error: "Enter a piece name" })}${NumberField({ id: "wb-number-error", label: "Nest gap", value: -5, unit: "mm", error: "Must be 0 mm or more" })}</div>`),
  row("disabled", `<div class="op-wb-two">${TextField({ id: "wb-text-disabled", label: "Piece name", value: "Front panel", disabled: true, hint: "Read-only while running" })}${NumberField({ id: "wb-number-disabled", label: "Nest gap", value: 40, unit: "mm", disabled: true })}</div>`),
  row("picker", Picker({ id: "wb-picker", label: "Fabric", value: "cotton_poplin", options: [["cotton_poplin", "Cotton poplin"], ["denim", "Denim"], ["silk", "Silk"]], hint: "Core preset" })),
  row("picker error", Picker({ id: "wb-picker-error", label: "Fabric", value: "denim", options: [["denim", "Denim"]], error: "Choose a fabric with at least one constraint row" })),
  row("picker disabled", Picker({ id: "wb-picker-disabled", label: "Template", value: "drape", options: [["drape", "Two-panel drape"]], disabled: true })),
].join(""));

const combo = card("combo", "ComboBox", "Type to filter, arrow keys, Enter, Escape", [
  row("default", ComboBox({ id: "wb-combo", label: "Template", value: "", options: [["drape", "Two-panel drape"], ["panel", "Single panel"], ["tshirt", "T-shirt on avatar"], ["skirt", "Pleated skirt"]], placeholder: "Type to filter" })),
  row("open", ComboBox({ id: "wb-combo-open", label: "Template", value: "", options: [["drape", "Two-panel drape"], ["panel", "Single panel"], ["tshirt", "T-shirt on avatar"]], open: true, hint: "Filtered list" })),
  row("error", ComboBox({ id: "wb-combo-error", label: "Template", value: "unknown", options: [["drape", "Two-panel drape"]], error: "No template matches this name" })),
  row("disabled", ComboBox({ id: "wb-combo-disabled", label: "Template", value: "Two-panel drape", options: [["drape", "Two-panel drape"]], disabled: true })),
].join(""));

const slider = card("slider", "Slider with number field", "SliderField: 4 px track, 16 px handle, value follows thumb", [
  row("default", SliderField({ id: "wb-slider", label: "Simulation steps", value: 40, min: 10, max: 120, step: 5, hint: "10 to 120" })),
  row("focus", SliderField({ id: "wb-slider-focus", label: "Wind speed", value: 65, min: 0, max: 100, step: 1, unit: "m/s", state: "focus" })),
  row("disabled", SliderField({ id: "wb-slider-disabled", label: "Iterations", value: 4, min: 1, max: 20, step: 1, disabled: true })),
  row("error", SliderField({ id: "wb-slider-error", label: "Self-collision distance", value: 0, min: 0, max: 20, step: 1, unit: "mm", error: "Must be above 0 mm" })),
].join(""));

const tabs = card("tabs", "Tabs and SegmentedControl", "Tabs / SegmentedControl", [
  row("default", Tabs({ items: ["3D Drape", "2D Pattern", "UV atlas", "Texture"], selected: 0, label: "View tabs" })),
  row("focus", Tabs({ items: ["3D Drape", "2D Pattern", "UV atlas"], selected: 1, state: "focus", label: "View tabs focus" })),
  row("disabled", Tabs({ items: [{ label: "3D Drape" }, { label: "2D Pattern", disabled: true }], selected: 0, label: "View tabs disabled" })),
  row("segmented", SegmentedControl({ items: [{ label: "Auto", value: "auto" }, { label: "Light", value: "light" }, { label: "Dark", value: "dark" }], selected: 2, label: "Colour mode specimen" })),
  row("seg. focus", SegmentedControl({ items: ["System", "Light", "Dark"], selected: 1, state: "focus", label: "Segmented focus specimen" })),
  row("seg. disabled", SegmentedControl({ items: ["System", "Light", "Dark"], selected: 0, disabled: true, label: "Segmented disabled specimen" })),
].join(""));

const toggles = card("toggles", "Switch and Checkbox", "Switch / Checkbox", [
  row("off", `<div class="op-wb-two">${Switch({ id: "wb-switch-off", label: "Avatar placement and body collision", checked: false })}${Checkbox({ id: "wb-check-off", label: "Reverse seam direction", checked: false })}</div>`),
  row("on", `<div class="op-wb-two">${Switch({ id: "wb-switch-on", label: "Wireframe overlay in 3D", checked: true })}${Checkbox({ id: "wb-check-on", label: "Show seam allowance", checked: true, hint: "Adds a 15 mm allowance to the 3D view" })}</div>`),
  row("focus", `<div class="op-wb-two">${Switch({ id: "wb-switch-focus", label: "Body collision", checked: true, state: "focus" })}${Checkbox({ id: "wb-check-focus", label: "Show seam allowance", checked: true, state: "focus" })}</div>`),
  row("disabled", `<div class="op-wb-two">${Switch({ id: "wb-switch-disabled", label: "Self-collision", checked: true, disabled: true })}${Checkbox({ id: "wb-check-disabled", label: "Symmetry", checked: false, disabled: true })}</div>`),
  row("error", Checkbox({ id: "wb-check-error", label: "I understand the drape will be replaced", checked: false, error: "Tick this box to run the new simulation" })),
].join(""));

const feedback = card("feedback", "Badge, Tooltip, Toast", "Badge / Tooltip / Toast", [
  row("badges", `${Badge({ label: "SIMULATED", variant: "positive" })}${Badge({ label: "UNSAVED", variant: "notice" })}${Badge({ label: "ERROR", variant: "negative" })}${Badge({ label: "INFO", variant: "informative" })}${Badge({ label: "NEUTRAL", variant: "neutral" })}${Badge({ label: "muslin-core", variant: "accent" })}`),
  row("tooltip", Tooltip({ text: "Drag to orbit, wheel to zoom, double-click to reset the camera", label: "Hover or focus for tooltip" }) + Tooltip({ text: "This is a floating S2 tooltip with a 320 ms delay", label: "Second tooltip" })),
  row("toast ok", `<div class="op-wb-status">${Toast({ id: "wb-toast-ok", message: "Copied the pattern link (128 characters).", variant: "positive" })}</div>`),
  row("toast error", `<div class="op-wb-status">${Toast({ id: "wb-toast-error", message: "Could not copy: clipboard is not available.", variant: "negative", action: "Retry" })}</div>`),
].join(""));

const sections = card("sections", "Section and Disclosure", "Section / Disclosure", [
  row("open", Section({ id: "wb-section-open", title: "Pattern", icon: "image", value: "2 pieces", open: true, children: `<p class="tm-section-note">Templates come from muslin_core::templates::create_pattern. A long title truncates with an ellipsis and keeps its value on the right.</p>${Picker({ id: "wb-section-picker", label: "Template", value: "drape", options: [["drape", "Two-panel drape"], ["panel", "Single panel"]] })}` })),
  row("collapsed", Disclosure({ id: "wb-section-closed", title: "Multi-select and rotation", icon: "gear", value: "off", open: false, children: `<p class="tm-section-note">Collapsed body.</p>` })),
  row("empty", Disclosure({ id: "wb-section-empty", title: "Solver diagnostics", icon: "info", open: true, children: `<div class="op-empty">No diagnostics yet. Run a simulation to list contact and stretch data.</div>` })),
].join(""));

const data = card("data", "Table and Scrollable list", "Table / ScrollList", [
  row("table", Table({ id: "wb-table", columns: [{ label: "Size" }, { label: "Bust", numeric: true }, { label: "Waist", numeric: true }, { label: "Hip", numeric: true }], rows: [["XS", "82", "64", "88"], ["S", "88", "70", "94"], ["M", "94", "76", "100"], ["L", "102", "84", "108"]], selected: 2, caption: "Grading table (cm)" })),
  row("table empty", Table({ id: "wb-table-empty", columns: ["Size", "Bust", "Waist"], rows: [], empty: "No graded sizes yet" })),
  row("table loading", Table({ id: "wb-table-loading", columns: ["Size", "Bust", "Waist"], rows: [], loading: true })),
  row("list", ScrollList({ id: "wb-list", label: "Pieces", items: [{ label: "Front panel", value: "2D" }, { label: "Back panel", value: "1D" }, { label: "Sleeve left", value: "Dart" }, { label: "Sleeve right", value: "Notch" }], selected: 0 })),
  row("list empty", ScrollList({ id: "wb-list-empty", label: "Search results", items: [], empty: "No pieces match the filter" })),
].join(""), true);

const layout = card("layout", "Split pane, Dialog, Toolbar, Status bar, Panel header", "Layout primitives", [
  row("split pane", SplitPane({
    id: "wb-split",
    ratio: 42,
    left: `<div class="op-wb-stack">${PanelHeader({ title: "Pattern and run", icon: "image", subtitle: "Two-panel drape", badge: Badge({ label: "muslin-core", variant: "accent" }), actions: IconButton({ label: "Undo", icon: "undo" }) + IconButton({ label: "Redo", icon: "redo" }) })}<p class="tm-section-note">Drag the divider, or focus it and use Left and Right arrows. Panes shrink to their minimum before scrolling.</p></div>`,
    right: `<div class="op-wb-stack"><strong class="op-card-title">Inspector</strong><p class="tm-section-note">The divider is a role="separator" with aria-valuenow; drag it or use the keyboard.</p>${SliderField({ id: "wb-split-slider", label: "Steps", value: 60, min: 10, max: 120, step: 5 })}</div>`,
  })),
  row("dialog", `${Button({ label: "Open dialog…", variant: "accent", extra: "data-open-dialog" })}<span class="op-card-note">Escape closes, Tab stays inside, focus returns to the button.</span>`),
  row("panel header", `<div class="op-wb-panel"><div class="tm-box-head op-panel-header spectrum-PanelHeader"><div class="tm-box-head-row"><h2 class="tm-box-title">${icon("image", 16)}<span>Pattern and run</span></h2>${Badge({ label: "muslin-core", variant: "accent" })}</div><p class="tm-panel-sub">Two-panel drape · cotton poplin</p><div class="tm-inspector-actions"><button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet tm-icon-only" type="button" aria-label="Undo">${icon("undo", 16)}</button><button class="spectrum-ActionButton spectrum-ActionButton--sizeS spectrum-ActionButton--quiet tm-icon-only" type="button" aria-label="Redo">${icon("redo", 16)}</button></div></div></div>`),
].join(""), true);

const dialog = Dialog({
  id: "wb-dialog",
  title: "Export the drape",
  open: false,
  footer: `${Button({ label: "Cancel", extra: "data-op-dialog-close" })}${Button({ label: "Export OBJ", variant: "accent" })}`,
  children: `<p class="tm-section-note">The modal traps Tab and Shift+Tab inside the dialog, closes on Escape, and returns focus to the button that opened it.</p><div class="op-wb-two">${TextField({ id: "wb-dialog-name", label: "File name", value: "drape-two-panel" })}${Picker({ id: "wb-dialog-format", label: "Format", value: "obj", options: [["obj", "OBJ"], ["gltf", "glTF"], ["glb", "GLB"]] })}</div>${Checkbox({ id: "wb-dialog-sew", label: "Include seam allowance", checked: true })}`,
});

const statusBar = StatusBar({ groups: [
  ["Muslin core <b>2.6.0</b> (wasm32)", "pattern <b>drape</b> (2 pieces)"],
  ["simulation <b>60</b> steps in <b>37</b> ms", "renderer <b>WebGL 2</b>"],
  ["limits: 6 built-in templates · pattern editor · UV editor · full list in Status"],
] });

const timeline = card("timeline", "Timeline playback", "IconButton / Button / SliderField: Play/Pause timeline, Previous/Next frame, Loop playback, 0.5x/1x/2x and scrub", [
  row("idle", `${IconButton({ label: "Play timeline", icon: "play" })}${IconButton({ label: "Previous frame", icon: "skip-back", disabled: true })}${IconButton({ label: "Next frame", icon: "skip-forward", disabled: true })}${IconButton({ label: "Loop playback", icon: "rotate-ccw", selected: true })}${Button({ label: "1.0x", variant: "secondary" })}`),
  row("playing", `${IconButton({ label: "Pause timeline", icon: "pause", selected: true })}${IconButton({ label: "Previous frame", icon: "skip-back" })}${IconButton({ label: "Next frame", icon: "skip-forward" })}${IconButton({ label: "Loop playback", icon: "rotate-ccw" })}${Button({ label: "2.0x", variant: "secondary" })}`),
  row("scrub", SliderField({ id: "wb-timeline", label: "Timeline frame", value: 4, min: 0, max: 6, step: 1, hint: "Frame 5 / 7 | 0.50 s" })),
].join(""));

const mapping = card("mapping", "Avatar mapping preview", "Button / note: Map pattern on avatar (core avatar_wrap_map through wasm), status and refusal text", [
  row("mapped", `${Button({ label: "Map pattern on avatar", variant: "secondary", icon: "rocket" })}<p class="tm-section-note">Showing mapped preview: 546 particles, 960 triangles on the l t_pose avatar, layer spacing 6.3 mm.</p>`),
  row("refused", `${Button({ label: "Map pattern on avatar", variant: "secondary", icon: "rocket" })}<p class="tm-section-note tm-share-warning" role="alert">Mapping refused: simulation error: avatar layout needs at least one body piece</p>`),
].join(""));

const main = `<main class="op-wb-main" id="wb-main">
  <div class="op-wb-intro">${Badge({ label: "dark / light", variant: "neutral" })}${Badge({ label: "comfortable / compact", variant: "neutral" })}${Badge({ label: "reduced motion", variant: "neutral" })}<span>Primitives: Button, IconButton, Tabs, SegmentedControl, SliderField, NumberField, TextField, Picker, ComboBox, Switch, Checkbox, Tooltip, Section, Disclosure, SplitPane, Table, Badge, Toast, Dialog, ScrollList, StatusBar, Toolbar, PanelHeader.</span></div>
  <div class="op-wb-grid">${buttons}${fields}${combo}${slider}${timeline}${mapping}${tabs}${toggles}${feedback}${sections}${data}${layout}</div>
  <p class="op-wb-footer">Muslin design workbench · generated tokens from @adobe/spectrum-tokens 15.9.1 · the desktop equivalent is <code>muslin-editor --ui-demo spectrum-workbench</code>. Every future UI change adds a workbench case and a screenshot before merge.</p>
</main>`;

root.innerHTML = `${top}${controls}${main}${dialog}${statusBar}`;
installPrimitives(root);

// Workbench controls.
function bindSegmented(id, handler) {
  const group = document.getElementById(id);
  if (!group) return;
  group.querySelectorAll("[data-seg-value]").forEach((b) => {
    b.addEventListener("click", () => {
      group.querySelectorAll("[data-seg-value]").forEach((x) => { x.classList.toggle("is-active", x === b); x.setAttribute("aria-pressed", x === b ? "true" : "false"); });
      handler(b.dataset.segValue);
    });
  });
}
bindSegmented("wb-theme", (mode) => document.documentElement.setAttribute("data-color-mode", mode));
bindSegmented("wb-density", (density) => document.documentElement.setAttribute("data-density", density));
const motion = document.getElementById("wb-motion");
if (motion) {
  motion.addEventListener("change", () => {
    if (motion.checked) document.documentElement.setAttribute("data-reduced-motion", "true");
    else document.documentElement.removeAttribute("data-reduced-motion");
  });
}
document.querySelector("[data-go-app]")?.addEventListener("click", () => { location.href = "index.html"; });
document.querySelector("[data-open-dialog]")?.addEventListener("click", (ev) => {
  const modal = document.getElementById("wb-dialog");
  if (modal) openDialog(modal, ev.currentTarget);
});
if (q("dialog", "") === "1") {
  const modal = document.getElementById("wb-dialog");
  modal.hidden = false;
}
