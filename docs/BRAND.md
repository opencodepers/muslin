# Muslin brand guide (Meridian)

Muslin is a plain-woven cotton cloth used for toiles and pattern tests. The name fits a tool that lets designers test ideas in cloth before cutting the final fabric. The brand is a dark working studio with warm cloth and a single thread-gold accent. It is calm, precise, and honest about what is finished.

**Source note.** The brief points to the Meridian design system at `/mnt/archil/buffy/work/meridian/DESIGN.md`. That file was not available on the build machine. This document records the fallback Meridian tokens and rules for v0.1.0. Reconcile them with the canonical Meridian file before GUI work begins, and update the assets if the tokens change. Context is in [DECISIONS.md](DECISIONS.md#d-13-brand-fallback-because-the-meridian-design-file-was-not-reachable).

![Muslin mark](../assets/brand/muslin-mark.svg)

## Name and voice

- **Name:** Muslin (capital M in prose; `muslin` in commands and code).
- **Tagline:** "Open-source 3D clothing design and cloth simulation."
- **Short description:** "Free, open-source (MIT) 3D clothing design and cloth simulation studio: pattern drafting, sewing, draping, and export. Built in Rust with wgpu. CLI and MCP server included."
- **Voice:** direct, technical, restrained. Short sentences. Active voice. Say what exists and say what does not. No hype, no fake promises, no "revolutionary".
- **No emoji and no glyph icons** in the product, docs, README, or assets. Use Lucide icons in the future UI.
- Performance and physics claims must name the machine and the measurement. "Feels fast" is not a claim; "125 ms on this VM" is.

## Logo mark

The mark is a cloth swag hanging from a small brass rail: a warm muslin outer drape and a thread-gold inner fold. It is a simple, geometric studio tool mark, not a literal garment.

- **Files:** `assets/brand/muslin-mark.svg` (vector mark), `assets/brand/muslin-wordmark.svg` (mark + wordmark), `assets/brand/social-preview.svg` (1280 x 640 source social card) and `assets/brand/social-preview.jpg` (480 x 240 compact render for the README banner; render the SVG at 1280 x 640 for the GitHub social preview setting).
- **Clear space:** keep at least 25% of the tile width free on every side. Do not crop the rounded tile.
- **Minimum size:** 24 px for the tile mark; below that, use the tile mark alone, never the full wordmark.
- **Backgrounds:** use the tile on dark or neutral surfaces. On dark studio surfaces the tile blends in with its own border. Do not place the transparent SVG mark on busy photos.
- **Do not:** rotate, stretch, recolour outside the tokens, add glows/shadows, outline the curves, or put the mark inside another shape.
- **Wordmark:** Inter SemiBold, tight negative tracking, lowercase. The wordmark SVG includes its own dark tile background; do not place it on white without the tile.

## Palette

| Token | Hex | Use |
| --- | --- | --- |
| Ink | `#0E1013` | App background, dark tiles, primary text background |
| Surface | `#161B21` | Panels, cards, inputs |
| Raised | `#1D242B` | Hover/raised rows, menus |
| Line | `#2A333D` | Hairline borders, dividers, floor grid hints |
| Text | `#ECE7DF` | Primary text on dark surfaces (warm off-white) |
| Muted | `#9AA3AD` | Secondary text, metadata, captions |
| Accent (thread gold) | `#D6A35C` | Primary actions, active selection, stitch highlights, brand eyebrow text |
| Accent soft | `#E9C48F` | Hover on accent, subtle highlights |
| Muslin | `#D8C3A5` | Cloth panels, warm fabric preview, illustration |
| Steel | `#AABAC4` | Secondary cloth piece, cool neutral illustrations |
| Success | `#7FB58A` | Successful runs, saved state |
| Warning | `#D9B45B` | Stale simulation, mismatch warnings |
| Danger | `#D97A6C` | Errors, destructive actions |

Rules:

- Dark studio only in v0.1.0 assets. Future light mode, if requested, is a separate reviewed palette.
- The accent is restrained. Use it for the primary action, selection, focus ring, stitch/thread motifs, and small labels. Do not paint large surfaces in accent gold.
- Cloth colors are quiet and warm/cool: muslin and steel first, thread gold and sage as alternates for extra pieces in previews.
- Text contrast: use Text on Ink/Surface; never put Muted text below 12 px in the future UI. Check contrast before shipping UI components.
- Do not use pure black `#000000` or pure white `#FFFFFF` for large surfaces.

## Typography

- **UI, headings, body:** Inter (SIL Open Font License), with fallback to Helvetica Neue, Helvetica, Arial, sans-serif. Use tabular numerals for measurements. Headings 500-600 weight; body 400.
- **Code, data, MCP payloads:** JetBrains Mono (SIL Open Font License), fallback ui-monospace, SFMono-Regular, Menlo, Consolas, monospace.
- Font files are not redistributed in this repository. SVG assets reference `Inter` and the fallback stack. The WebP/JPEG preview assets were rendered with Inter on the build machine; see `docs/assets/drape-preview.webp` (600 px wide), a conversion of real CLI SVG preview output.
- Hierarchy: large pattern titles 20-24 px in previews, section labels 11-13 px uppercase with wide tracking, body 13-15 px in a future UI. Do not use all caps for long sentences.

## Layout and components (rules for the future GUI)

- Grid: 4 px base; spacing steps 4, 8, 12, 16, 24, 32, 48. Panels use 8 px or 12 px radii; the main canvas stays square-edged and quiet.
- Borders: 1 px Line color. Elevation comes from value steps (Ink -> Surface -> Raised), not heavy shadows or glassmorphism.
- Canvas-first: the 2D and 3D work areas are the largest surfaces. Chrome is compact, dark, and low contrast.
- Icons: Lucide only. 16 px or 20 px, 1.5-2 px stroke. No emoji, no Unicode glyph icons, no icon fonts. Every icon-only button needs a tooltip and an accessible label.
- Primary buttons: Accent fill with Ink text. Secondary: Surface/Raised with Line border and Text. Destructive: Danger text/border, never a large Danger fill unless confirming.
- Simulation state: running uses Accent, success uses Success, stale results use Warning, failures use Danger. Show the word next to the color, not color alone.
- Motion: 120-200 ms ease-out for panel and hover transitions; no looping decorative animation. Respect reduced-motion settings.
- Empty states: one Lucide icon, one sentence, one primary action. No cartoons, no emoji.
- Tables and metrics: right-aligned numbers, tabular figures, units always shown.

## Preview style

The headless SVG preview uses the same palette:

- Background: radial gradient from `#1C252E` through `#11171D` to `#080A0D`.
- Floor grid: `#25303A` at 55% opacity, 0.1 m steps.
- Cloth: muslin `(216, 197, 168)` first piece, steel `(170, 186, 196)` second, thread `(201, 164, 122)` third, sage `(157, 173, 160)` fourth.
- Labels: `MUSLIN` in Accent with wide tracking, pattern title in Text, metadata in Muted, footer line `HEADLESS RENDER / NO GUI IN v0.1.0`.
- Headless previews are rendered from real simulation output. They are labelled as software previews and never presented as GUI screenshots.

## UI copy examples

- Empty state, no pattern: "No pattern open. Create a drape or open a `.muslin` file." Primary button: "New pattern".
- Stale simulation: "Pattern changed. Re-run the simulation to refresh results." Action: "Run simulation".
- Missing capability: "Self-collision is not available yet. It is planned for v0.4." Do not hide unbuilt features behind fake buttons.
- MCP error text: short, actionable, e.g. "No simulation result is available. Call run_simulation first."

## Checklist for new assets or UI

- [ ] Uses only palette tokens (or a documented extension agreed with the brand owner).
- [ ] No emoji or glyph icons; Lucide only in UI.
- [ ] Text is real copy, no lorem ipsum, no invented claims.
- [ ] Dark surfaces use Ink/Surface/Raised value steps; no pure black.
- [ ] Accent used sparingly.
- [ ] Mark clear space and minimum size rules respected.
- [ ] Any preview is real output and labelled as software preview until the GUI exists.
- [ ] Screens can be read with keyboard focus and sufficient contrast in the future GUI.
