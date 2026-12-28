# Muslin Web 2.7.0-web.11 (muslin-core 2.6.0)

Design-system gate release for the 25tonsna design-system order. Desktop 2.6.0 is the matching native build.

- **Tokens:** Tier 1 **2,737** (2,724 official `@adobe/spectrum-tokens` 15.9.1 tokens + 7 motion + 6 z-layer), Tier 2 semantic **84**, Tier 3 component **66**; generated `web/vendor/spectrum2.css` is 6,481 lines with 6,416 custom property declarations; dark/light, comfortable/compact density, reduced-motion off.
- **Primitives:** 23 shared primitives in `web/src/primitives.js` (Button, IconButton, Tabs, SegmentedControl, SliderField, NumberField, TextField, Picker, ComboBox, Switch, Checkbox, Tooltip, Section, Disclosure, SplitPane, Table, Badge, Toast, Dialog, ScrollList, StatusBar, Toolbar, PanelHeader) with token-only styles in `web/src/primitives.css`.
- **Workbench:** `workbench.html` (built at `web/dist/workbench.html`), 10 cards, every primitive in every state, colour-mode / density / reduced-motion controls, dialog focus trap, floating tooltip, slider fill following the value, ComboBox filtering. Screenshots in `docs/measurements/workbench-web-*.png`.
- **Workspace:** `index.html` sets `data-density="compact"`; edit fields no longer clip (min-width 0 in edit grids), status bar limits fit, floating S2 tooltips replace native-only hints, Status dialog traps Tab and restores focus.
- **Wasm:** local release build 2.7.0-web.11, core 2.6.0, **1,987,161 bytes**, SHA-256 `ef7f37179744d55e09c9947e584d8cafdc1f20c388f50bcde71e82879d8ff66d`. Live Pages rebuilds from `main` on merge; `build.json` reports the live commit and hash.
- **Checks:** `node web/scripts/check-spectrum.mjs` (tokens, tiers, density, reduced motion, Primer absence, no hard-coded colour/font size/spacing/radius in web and desktop primitives, S2 classes), `check-web.mjs` (Playwright at 1440/390, dark/light, workbench, interactions), desktop fmt / clippy / tests.
- **Limits:** unchanged from 2.7.0-web.10 (no wgpu desktop renderer in the browser, no hardware GPU/Firefox/Safari/iOS testing); see README.
