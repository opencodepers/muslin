# Muslin brand and interface guide

Status for v0.1.0. Muslin is a clean dark studio tool for pattern makers and 3D clothing designers. The interface should feel calm, precise, and technical, like a well-made instrument, not a game or a toy.

## Source of truth and the Meridian fallback

The product brief names the Meridian design system at `/mnt/archil/buffy/work/meridian/DESIGN.md`. That file is on Cudic's local machine and was not available in this build environment. Cudic is offline. Following the brief's fallback rule, this document records a small Meridian-compatible token set: a clean dark studio UI with a restrained accent, Lucide icons, and no emoji or glyph icons. Reconciliation against the canonical `DESIGN.md` is open work for when it is reachable. Treat the tokens below as the interim source of truth for code and assets.

## Principles

1. **Quiet surface, precise marks.** Deep ink-blue neutrals carry the UI; one warm accent marks actions and focus. Avoid neon, gradients on large surfaces, and loud drop shadows.
2. **Let the cloth be the brightest thing.** The work area and cloth previews carry the light. Chrome stays low-contrast.
3. **One accent, used sparingly.** Primary actions, active tools, selection focus, and key numbers only. Never paint whole panels in the accent.
4. **No decorative clutter.** No emoji, no glyph icons, no sticker badges. Icons come from Lucide (`lucide` / `lucide-react` / `lucide-static`) at consistent stroke width and optical size.
5. **Numbers are data, not decoration.** Units are always shown (`mm`, `m`, `ms`, `g/m2`). Right-align tabular numbers.
6. **Honest presentation.** Do not show fake UI chrome or fake screenshots. The README preview is labelled as a software render.

## Colour tokens

The accent is named **meridian gold** for the Meridian fallback. Values are sRGB hex.

| Token | Hex | Use |
| --- | --- | --- |
| `bg.canvas` | `#0B0E12` | Application background, deepest layer |
| `bg.surface` | `#11161C` | Panels, sidebars |
| `bg.raised` | `#161D25` | Popovers, floating toolbars, cards |
| `bg.inset` | `#0C1015` | Inputs, viewport wells, code blocks |
| `border.subtle` | `#1F2832` | Separators, panel edges |
| `border.strong` | `#2A3542` | Focusable control outlines, split handles |
| `text.primary` | `#ECE7DF` | Primary text on dark |
| `text.secondary` | `#A7B0BA` | Labels, secondary info |
| `text.muted` | `#7C8792` | Hints, disabled, metadata |
| `accent` | `#D6A35C` | Primary actions, active tool, focus ring, key marks |
| `accent.hover` | `#E2B574` | Accent hover |
| `accent.pressed` | `#BE8B45` | Accent pressed |
| `accent.subtle` | `#3A2E1D` | Accent-tinted selected rows and badges |
| `success` | `#7FB08C` | Passing checks, valid seams |
| `warning` | `#D9A04E` | Warnings; close to accent, use sparingly |
| `danger` | `#D26A5C` | Errors, destructive actions |
| `info` | `#7FA6C9` | Informational highlights, links in UI |
| `cloth.muslin` | `#D8C5A8` | Default cloth swatch and preview piece 0 |
| `cloth.steel` | `#AABAC4` | Preview piece 1, neutral secondary cloth |
| `cloth.thread` | `#C9A47A` | Preview piece 2, thread / leather tones |
| `cloth.sage` | `#9DADA0` | Preview piece 3, knit tones |

Light mode is not designed in v0.1.0. When the GUI arrives, dark is the default and the canvas tokens above are the reference.

### Preview and export colours

The SVG preview uses the four `cloth.*` swatches above in piece order and repeats. Its background is a dark radial gradient from `#18212B` to `#080A0D`; floor grid lines use `#2A3542` at low opacity; shading is multiplicative with a warm light. The labels use `text.primary`, `text.secondary`, and `accent`.

The social preview uses the same ink background gradient (`#131A21` -> `#0C1015` -> `#07090C`), an accent glow at low opacity, and the muslin/steel/tan curve motif. The wordmark uses `text.primary` for "muslin" and `text.muted` for the descriptor.

## Typography

- **UI and display:** Inter (weights 400, 500, 600). Fallback stack: `Inter, 'Helvetica Neue', Helvetica, Arial, sans-serif`.
- **Code, numbers in tables, file paths:** JetBrains Mono where available, fallback `ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`.
- **Scale (application):** 11 px captions/overlines, 12 px tool labels and status bar, 13 px body/controls, 15 px section headings, 20 px panel titles. Uppercase overlines use 0.08-0.12 em tracking.
- **Numbers:** use tabular figures (`font-variant-numeric: tabular-nums`).
- No font files are bundled in the repository in v0.1.0. SVGs reference Inter by name with system fallbacks. If fonts are added to the app later, check their licenses and keep Inter under the SIL Open Font License.

## Spacing, radius, and elevation

- **Spacing unit:** 4 px. Common steps: 4, 8, 12, 16, 24, 32, 48.
- **Radius:** 4 px for buttons and inputs, 8 px for cards and floating panels, 16 px for large dialogs, pill only for status chips.
- **Borders:** 1 px `border.subtle` for structure; 1 px `border.strong` on interactive controls. Hairlines never use pure white or pure black.
- **Elevation:** prefer borders and a one-step lighter surface over shadows. Floating elements may use `0 8px 24px rgba(0,0,0,0.35)`.
- **Motion:** 120-160 ms ease-out for hover and selection, 200 ms for panel reveal. No looping decorative animation. Respect the OS reduced-motion setting.

## Iconography

- Use **Lucide** icons only. Consistent 16 px grid in dense toolbars and 20 px in the rail; stroke width 1.75 or 2. Do not mix icon families.
- Never use emoji, Unicode symbol glyphs (checkmarks, arrows, stars, etc.), or hand-drawn icon fonts in the UI. A plain text label is better than an ambiguous glyph.
- Icon-only buttons need a tooltip and an accessible name.
- Suggested Lucide names for planned screens: `Scissors` (cut/split), `Ruler` (measure), `PenTool` (draw outline), `Spline` (Bezier), `Move` and `Hand` (viewport), `Rotate3d` (orbit), `Layers` (layers), `Pin` (pins), `Magnet` (snap), `Play`, `Pause`, `SkipBack`, `SkipForward` (timeline), `Undo2`, `Redo2`, `Save`, `FolderOpen`, `FilePlus2` (files), `Terminal` (CLI/console), `Bot` (MCP/AI), `Box` and `Download` (export), `Sun`, `Moon`, `Camera` (view and capture), `Settings`, `SlidersHorizontal`.

## Logo and brand assets

The mark is a simplified hanging cloth arc between two pin points under a horizontal rail, drawn on a rounded ink tile. The outer drape uses the muslin gradient (`#F1E9DA` -> `#D8C3A5`), the inner fold is meridian gold, and the rail and pin points are accent dots. It reads as cloth pinned to a rail, not as a letter monogram.

Files in `assets/brand/`:

- `muslin-mark.svg`: 256 x 256 mark on a rounded tile.
- `muslin-wordmark.svg`: 720 x 200 tile with the mark and lowercase "muslin" wordmark and descriptor `OPEN-SOURCE CLOTH STUDIO`.
- `social-preview.svg`: 1280 x 640 source artwork for the GitHub social preview.
- `social-preview.jpg`: 480 x 240 optimized render of the social preview for README banner use and as a compact preview image. For the GitHub social preview setting, upload a 1280 x 640 render of `social-preview.svg` (the SVG is the source of truth; GitHub's recommended size is 1280 x 640).

Preview image: `docs/assets/drape-preview.webp` (600 px wide). Rendered from the actual SVG preview output of the example drape. The full-resolution source SVG is regenerated with `muslin simulate ... --preview`.

Logo usage:

- Keep clear space of at least the pin-point radius on all sides. Minimum mark size 24 px.
- Do not stretch, rotate, recolour outside the palette, add glows, or place on busy photography.
- Use the wordmark rather than retyping "muslin" in a different typeface for headers.
- "Muslin" is a common noun and the project name; no trademark claim is made. Do not imply affiliation with Marvelous Designer or CLO 3D.

## Voice and copy

- Plain, concrete sentences. Say what a control does and what unit it uses.
- No hype words, no exclamation marks, no emoji. No fake "AI-powered" claims where there is no model.
- State limits plainly: "No GUI in v0.1.0", "Headless preview, not a PBR render", "Deterministic on the same build target".
- Errors say what happened and what to do next: "step count must be between 1 and 1000000, got 0".

## Applying the tokens in future UI code

When the wgpu app is added, define the tokens once (for example in a `theme` module), use them through semantic roles rather than raw hex in widgets, and keep the accent for one primary action per view. Use Lucide SVG paths or a Lucide crate; do not paste emoji into labels. Check text contrast on `bg.canvas` and `bg.surface`: primary, secondary, and accent text meet normal-text contrast on these surfaces; `text.muted` is for non-essential metadata only. Focus rings use `accent` with a 2 px outer stroke or offset.
