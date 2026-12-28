<p align="center">
  <img src="assets/showcase/studio-clean-render.png" alt="Muslin 3D studio: denim T-shirt on the avatar in a clean studio render" width="100%">
</p>

<h1 align="center">Muslin</h1>

<p align="center"><strong>Free, open-source 3D clothing design and cloth simulation.</strong><br>
An MIT-licensed alternative to Marvelous Designer and CLO 3D, built in Rust with wgpu.</p>

<p align="center">
  <a href="https://github.com/opencodepers/muslin/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/opencodepers/muslin/ci.yml?branch=main&style=flat-square&label=ci&labelColor=0E1013&color=D6A35C" alt="CI status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-D6A35C?style=flat-square&labelColor=0E1013" alt="MIT license"></a>
  <a href="https://github.com/opencodepers/muslin/releases/tag/v2.1.0"><img src="https://img.shields.io/badge/version-v2.5.0-D6A35C?style=flat-square&labelColor=0E1013" alt="Version v2.5.0"></a>
  <img src="https://img.shields.io/badge/rust-1.100.1%20tested-D6A35C?style=flat-square&labelColor=0E1013" alt="Tested with Rust 1.100.1">
</p>

> **v2.5.0 and web 2.7.0-web.10: full Adobe Spectrum 2 redesign of the desktop app and the web app, layout from the 25tonsna mockup, and a full visual design audit.** One pinned token source (`@adobe/spectrum-tokens` 15.9.1, Apache-2.0) and one committed generator write the web CSS token layer (`web/vendor/spectrum2.css`, 6,167 custom properties) and the desktop Rust token module (`crates/muslin-app/src/spectrum_tokens.rs`). Every web control and every egui widget is rebuilt to the S2 component spec; Primer CSS, `primer.rs` and the `opencodepers-ui` dependency are gone. Fonts: `adobe-clean` first, then bundled Source Sans 3 and Inter (SIL OFL; Adobe Clean is not copied, so Source Sans 3 draws on a machine without Adobe Clean). Read [docs/SPECTRUM2.md](docs/SPECTRUM2.md) (controls, token counts, honest unused-component list), [docs/DESIGN_AUDIT.md](docs/DESIGN_AUDIT.md) (findings, fixes, before/after) and the [component gallery](docs/spectrum2-gallery.html) ([dark](docs/measurements/gallery-dark.png), [light](docs/measurements/gallery-light.png)). Proof: 232/232 browser checks, `check-spectrum.mjs` static checks in CI, desktop fmt / clippy / 29 tests, before and after images in [docs/measurements](docs/measurements/).

> **v2.1.0 adds a manual UV seam and packing editor, field-aligned edge-loop retopology, and pattern notches with per-piece and per-edge seam allowance.** Pick UV seams by hand in the 3D viewport and 2D atlas, move/rotate/scale/repack islands with a live overlap badge and undo/redo; follow the cloth curvature field so quads run in edge loops (target-edge mode stays available); mark single/double/V notches and seam allowance in mm, drawn in 2D, exported to SVG/DXF, and carried into the sewn simulation. It builds on v2.0.0's offline prompt/spec/sketch garment workflow. Pattern and result schema stay `1`; MCP has **80 tools** (16 new), the editor panels use Primer light/dark with Octicons only (Primer was replaced by Spectrum 2 in v2.5.0), and older files still load. Measured on VM `w8f40yayit` (release CLI): field-aligned prompt workflow 1,810.0 ms wall median (4,575 quads, 898 loops, 526 boundary edges, 23.8 deg field alignment), target-edge 948.1 ms; see [PERFORMANCE.md](docs/PERFORMANCE.md).
## Quick start (v2.1.0)

```sh
# Prompt or structured spec in, full garment out (14 files: pattern, preview,
# textured OBJ/MTL/PNG, retopo quad OBJ/MTL/PNG with UVs, FBX, glTF, GLB, report).
muslin generate "long sleeve wrap dress, relaxed fit, knee length, denim" \
  --texture-pattern denim_twill --out-dir dress-generate

muslin generate --spec examples/pleated-skirt.spec.json --out-dir skirt-generate

# Clean two-contour front/back SVG or PNG sheet (or single contour with mirrored back).
muslin generate-sketch examples/sketch-front-back.svg \
  --texture-pattern checks --out-dir sheet-generate

# Open the editor AI Studio (or capture the headless UI state).
muslin-editor --mode ai
muslin-editor --screenshot ai.png --ui-demo generate --mode ai
```

The AI workflow is local and deterministic; read [docs/AI.md](docs/AI.md) for exactly what it can and cannot do. Existing commands (`design`, `sketch`, `design-to-mesh`, `simulate`, `export`, `render-3d`) are unchanged.

## Try it in your browser

**Live web app:** <https://opencodepers.github.io/muslin/> — free, no account,
no install. It runs this repository's own `muslin-core` 2.5.0 compiled to
WebAssembly (local release build for 2.7.0-web.10: **1,987,161 bytes**, SHA-256 `40b3fece…47ee3e`, same size as round 7 because the version string `2.5.0` has the same length as `2.4.0` and the core API did not change; live Pages build for 2.7.0-web.10: **1,986,585 bytes**, SHA-256 `21dc7802…2cb04a5`, commit `17fd6d3`, `build.json` version `2.7.0-web.10` core `2.5.0` — two separate figures, CI toolchain vs this machine; Pages rebuilds on later main pushes with the same wasm, and `build.json` shows the current commit): six
built-in pattern templates, the real particle cloth solver in a Web Worker
with a real step count and timing, a pattern editor (outline points, grading,
darts, pleats, notches, seam lines, seam allowances, sewing, trims with a
material from 20 presets and kind-specific controls, buttonholes, pins and
tacks, draggable trim and buttonhole ring handles in the 2D pattern view,
shift+click and rubber-band multi-select of points, pieces, darts, trims,
buttonholes, pins, tacks, pleats and seam allowances with a centre move
handle, a rotation handle and Delete/Backspace — each one core edit and one
undo step — a 3D move ring, a rotation knob 30 px above it that turns the
piece about its own mean, and one 3D drag handle per selected point, trim or
buttonhole, duplicate-with-new-name, mirror and grade-all-six-sizes piece
buttons (one undo step each), tacks that target a point, a line, a whole
outline edge or a seam line, flat vs draped mesh state for OBJ/glTF/GLB
export, a mesh-density control (decimate triangles, uniform remesh, target
edge) that keeps a manual UV edit and reports UV distortion, FBX and textured
OBJ/MTL/PNG and glTF/GLB export with baked fabric paint, trims
painted in their chosen fabric colour in 2D and
3D, and seam allowances carried into the 3D drape and glTF/GLB export), a UV seam
and packing editor, share links (pattern and full-settings
run links), a WebGL 2 3D drape view (WebGL 1 fallback with `?gl=1`), a 2D
pattern view, and OBJ, glTF, GLB, FBX, textured OBJ/glTF/GLB, SVG, simulation JSON, pattern JSON and PNG
export. Build steps and the honest missing list: [web/README.md](web/README.md).

![Muslin Web in the dark theme: the pattern and run panel, the 3D drape of the two-panel pattern and the status line with solver version, steps, timing, renderer and limits](web/checks/desktop-dark-1440.png)

![Muslin Web on a phone in the light theme: the 2D pattern view](web/checks/phone-light-390.png)

`node web/scripts/check-web.mjs` drives headless Chromium with real pointer,
keyboard and download events at 1440 and 390 px, dark and light, plus WebGL 1:
232 checks, all passing (including Spectrum 2 runtime scans of every visible
control). Screenshots and the JSON report are in
[web/checks/](web/checks/report.json). See
[docs/releases/web-2.7.0-web.10.md](docs/releases/web-2.7.0-web.10.md) for the
numbers from this machine. The browser build has no feature parity with the
desktop app: the wgpu studio renderer, textures and fabric paint, fabric
swatches on the 3D view, avatars beyond the parametric mannequin, avatar
import, animation, rigs, timeline playback, FBX and textured exports, validation
reports, library management and the AI workflows are missing and listed in the
app's Status dialog. The 2D and 3D views paint each trim in the flat base
colour of its chosen fabric preset (no texture or sheen; very light presets
such as chiffon, organza and tulle can look near-white); buttonholes stay red.
A trim or buttonhole handle drag moves a trim's start and offset along its
edge or a buttonhole's centre; angle, length, spacing and size stay numeric
fields. A hardware GPU, Firefox, Safari, iOS and physical phones
are untested.


## Showcase

### v2.5.0 Spectrum 2 redesign (desktop and web)

Both clients now use the Spectrum 2 token layer, S2 components and the layout from the 25tonsna mockup. Before/after pairs for 1440 and 390 px, dark and light, are in [docs/measurements](docs/measurements/); the full audit is in [docs/DESIGN_AUDIT.md](docs/DESIGN_AUDIT.md).

![Muslin desktop 2.5.0 in the dark theme after the Spectrum 2 rebuild: icon rail, toolbar, main card with view tabs and 3D view, preview cards, inspector and status bar](docs/measurements/after-desktop-1440-dark.png)

![Muslin desktop 2.5.0 in the light theme after the Spectrum 2 rebuild](docs/measurements/after-desktop-1440-light.png)

![Muslin Web in the dark theme after the Spectrum 2 rebuild](docs/measurements/after-web-1440-dark.png)

![Muslin Web in the light theme after the Spectrum 2 rebuild](docs/measurements/after-web-1440-light.png)

![Muslin Web on a phone at 390 px in the dark theme after the Spectrum 2 rebuild](docs/measurements/after-web-390-dark.png)

![Spectrum 2 component gallery: web components left, desktop gallery right, dark scheme](docs/measurements/gallery-dark.png)

### v2.1.0 manual UV seams, field retopology, and pattern markings

Manual UV seams and packing in the AI Studio editor: island list, move/rotate/scale, repack, overlap badge, undo/redo, and seam picking in the viewport and atlas.

![Manual UV seam and packing editor in Primer light mode](assets/showcase/v21-uv-light.png)

![Manual UV seam and packing editor in Primer dark mode](assets/showcase/v21-uv-dark.png)

Field-aligned edge-loop retopology: mode and Field relax controls with quad ratio, loop count, boundary edges, surface distance, and field alignment metrics.

![Field-aligned edge-loop retopology in Primer light mode](assets/showcase/v21-retopo-field-light.png)

![Field-aligned edge-loop retopology in Primer dark mode](assets/showcase/v21-retopo-field-dark.png)

Pattern notches and seam allowance: dashed allowance outline, notch slits, dots and labels in the 2D pattern, with the Notches & seam allowance inspector.

![Pattern notches and seam allowance in Primer light mode](assets/showcase/v21-pattern-markings-light.png)

![Pattern notches and seam allowance in Primer dark mode](assets/showcase/v21-pattern-markings-dark.png)

### v2.0.0 AI workflow, target-edge retopo, and fabric textures

![AI Studio texture step in Primer light mode](assets/showcase/v20-ai-light.png)

*AI Studio in Primer light mode (`--ui-demo generate --theme light`, 1440 x 900): prompt and sketch inputs, retopo edge, fit retries, UV method, texture pattern/size/colours, Generate garment and offline badge; the eight-step rail shows real previews and the selected Fabric texture step displays the actual baked denim-twill atlas with metrics (3447 quads, 21.5 mm mean edge, 4 UV islands, 25.0% texel coverage).*

![AI Studio texture step in Primer dark mode](assets/showcase/v20-ai-dark.png)

*AI Studio in Primer dark mode (`--ui-demo generate --theme dark`, 1440 x 900).*

![AI Studio retopology step with real quad overlay in Primer light mode](assets/showcase/v20-retopo-light.png)

*AI Studio Retopology step in Primer light mode (`--ui-demo generate-retopo --theme light`, 1440 x 900): the simulated dress on the avatar with the real retopologised quad edges drawn as a cyan wgpu line overlay, plus target edge 30 mm, mean quad edge 21.5 mm, 3447 quads, 0 leftover triangles, and 100% quad coverage.*

![AI Studio retopology step in Primer dark mode](assets/showcase/v20-retopo-dark.png)

*AI Studio Retopology step in Primer dark mode (`--ui-demo generate-retopo --theme dark`, 1440 x 900).*

### v1.9.0 Grading, dart and pleat editing, motion import, and pattern export

![Grading table and six-size graded nest in Primer light mode](assets/showcase/v19-grading-light.png)

*Grading panel in Primer light mode (`--ui-demo grading --theme light`, 1440 x 900): the XS-XXL measurement table (bust, waist, hip, shoulder, back length), base size, nest gap, Show graded nest, Grade to size, and Export all sizes sit above the fold; the 2D canvas shows the six-size graded nest.*

![Grading table and six-size graded nest in Primer dark mode](assets/showcase/v19-grading-dark.png)

*Grading panel in Primer dark mode (`--ui-demo grading --theme dark`, 1440 x 900).*

![Dart and pleat editing controls in Primer light mode](assets/showcase/v19-dart-pleat-light.png)

*Dart and pleat controls in Primer light mode (`--ui-demo dart-pleat --theme light`, 1440 x 900): each dart shows Intake, Length, Move X/Y, Rotate, and Delete; pleats show Width, Depth, Spacing, Move X, and fold kind/side, with live 2D and 3D updates.*

![Dart and pleat editing controls in Primer dark mode](assets/showcase/v19-dart-pleat-dark.png)

*Dart and pleat controls in Primer dark mode (`--ui-demo dart-pleat --theme dark`, 1440 x 900).*

![Motion capture panel with BVH clip and transport in Primer light mode](assets/showcase/v19-motion-import-light.png)

*Motion capture panel in Primer light mode (`--ui-demo motion-import --theme light`, 1440 x 900): imported `examples/motion/walk.bvh`, retime controls, Apply to rig, clip preview selector, Blend A/B with weight, and timeline transport playing `walk_bvh`.*

![Motion capture panel with BVH clip and transport in Primer dark mode](assets/showcase/v19-motion-import-dark.png)

*Motion capture panel in Primer dark mode (`--ui-demo motion-import --theme dark`, 1440 x 900).*

### v1.8.0 Pattern import, layered pressure garments, walk/turn motion, and live window check

![Pattern import dialog in Primer light mode](assets/showcase/v18-pattern-light.png)

*Pattern import dialog in Primer light mode (`--ui-demo pattern --theme light`, 1440 x 900): source path, Scale, Layer, "Find matching piece edges and sew them", and Import/Cancel sit above the fold; imported Front and Back pieces, hole, grain lines, and 2 mapped seams show in the canvas and inspector.*

![Pattern import dialog in Primer dark mode](assets/showcase/v18-pattern-dark.png)

*Pattern import dialog in Primer dark mode (`--ui-demo pattern --theme dark`, 1440 x 900).*

![Layer stack panel with per-layer fabric and pressure in Primer light mode](assets/showcase/v18-layer-stack-light.png)

*Layer stack in Primer light mode (`--ui-demo layer-stack --theme light`, 1440 x 900): L0-L3 each with a fabric combo and pressure multiplier (1.00x/1.40x/1.80x/1.20x), plus Body motion and Cycles, above the fold; the layered outfit drapes on the avatar.*

![Layer stack panel in Primer dark mode](assets/showcase/v18-layer-stack-dark.png)

*Layer stack in Primer dark mode (`--ui-demo layer-stack --theme dark`, 1440 x 900).*

![Walk cycle with playback controls in Primer light mode](assets/showcase/v18-motion-light.png)

*Walk cycle in Primer light mode (`--ui-demo motion --theme light`, 1440 x 900): Body motion is Walk cycle with 1 cycle and the timeline exposes play/pause, frame step, Loop playback, and 1.0x speed.*

![Walk cycle in Primer dark mode](assets/showcase/v18-motion-dark.png)

*Walk cycle in Primer dark mode (`--ui-demo motion --theme dark`, 1440 x 900).*

![Live Xvfb window after importing a DXF pattern](assets/showcase/v18-live-pattern.png)

*Real Xvfb 1440 x 900 window driven by xdotool on `k11fifbu5e` (llvmpipe Vulkan): top-bar upload opened the dialog, the DXF path was typed into the focused field, and Import loaded the uppercase FRONT/BACK DXF pieces.*

![Live Xvfb window with the pattern import dialog and typed DXF path](assets/showcase/v18-live-pattern-dialog.png)

*The same live Xvfb window with the typed `examples/patterns/muslin_sample_tee.dxf` path before clicking Import.*

![Live Xvfb window with layer fabric, pressure, motion, and playback controls changed](assets/showcase/v18-live-layer.png)

*Real Xvfb window driven by xdotool: L1 fabric changed wool -> Silk, L0 pressure dragged 1.00x -> 2.00x, Body motion set to Walk cycle, and playback speed clicked to 2.0x with play active; the status line asks to Simulate to update the drape.*

### v1.7.0 Rigid trims, per-tooth zipper, arbitrary seams, and rig editor

![Rig panel in Primer light mode](assets/showcase/v17-rig-light.png)

*Rig panel in Primer light mode (`--ui-demo rig --theme light`, 1440 x 900): joint selector, name and parent, XYZ rest position, Update/Add/Remove joint, IK handle selector and target with Add IK / Solve IK, Retarget clip, Export GLB / Rig JSON, all above the fold.*

![Rig panel in Primer dark mode](assets/showcase/v17-rig-dark.png)

*Rig panel in Primer dark mode (`--ui-demo rig --theme dark`, 1440 x 900).*

![Trim panel with per-tooth zipper readout and rigid trim bodies in Primer light mode](assets/showcase/v17-trim-light.png)

*Trim and hardware panel in Primer light mode (`--ui-demo trim --theme light`, 1440 x 900): the per-tooth zipper slider and open readout, tooth counts, and rigid trim body counts/contacts sit above the trim list and above the fold.*

![Trim panel in Primer dark mode](assets/showcase/v17-trim-dark.png)

*Trim and hardware panel in Primer dark mode (`--ui-demo trim --theme dark`, 1440 x 900).*

![Blocks panel with any-seam-to-any-seam controls in Primer light mode](assets/showcase/v17-blocks-light.png)

*Blocks panel in Primer light mode (`--ui-demo blocks --theme light`, 1440 x 900) with the Any seam to any seam combos, Sew seams, and unsew actions.*

![Blocks panel with any-seam-to-any-seam controls in Primer dark mode](assets/showcase/v17-blocks-dark.png)

*Blocks panel in Primer dark mode (`--ui-demo blocks --theme dark`, 1440 x 900).*

![Live Xvfb window with zipper slider dragged open](assets/showcase/v17-live-trim-slider.png)

*Real Xvfb window driven by xdotool (`rqsekr2v1k`, llvmpipe Vulkan): Trim zipper slider dragged to open 1.00, status "Set zipper 'front-zipper' open to 1.00".*

![Live Xvfb window with arbitrary seam sewn](assets/showcase/v17-live-blocks-sewn.png)

*Real Xvfb window driven by xdotool: Blocks Seam A/Seam B combo popups selected `shirt_front / hem` and `shirt_front / side_right`, Sew seams added a relation (cues 10 -> 11) and reported it in the status bar.*

![Live Xvfb window with rig IK and retarget](assets/showcase/v17-live-rig-retarget.png)

*Real Xvfb window driven by xdotool: Rig panel added an IK handle, solved it into `walk`, and retargeted `walk` as `walk_template` (clips 2 -> 3, 10 tracks).*

### v1.6.0 Trim closures, sewn blocks, rigging, and benchmarks

![Trim panel with buttonholes, zipper slider, and Fasten/Unfasten in Primer light mode](assets/showcase/v16-trim-light.png)

*Trim and hardware panel in Primer light mode (`--ui-demo trim --theme light`, 1600 x 900). The Buttonholes subsection adds holes with X/Y/angle/length; the hole card shows Fastened/Unfastened with a Fasten/Unfasten action; the zipper open slider sits above the hole list.*

![Blocks panel with Sew block and Unsew block in Primer dark mode](assets/showcase/v16-blocks-dark.png)

*Blocks panel in Primer dark mode (`--ui-demo blocks --theme dark`, 1600 x 900) with Sew block and Unsew block for the selected piece; the avatar and block controls remain visible with no new control below the fold.*

### v1.5.0 Trim and hardware, garment blocks, and pleats

![Trim and hardware panel in Primer light mode](assets/showcase/v15-trim-light.png)

*Trim panel in Primer light mode (`--ui-demo trim --theme light`, 1600 x 1000, llvmpipe headless). The type picker selects Button, Zipper, or Piping; Piece, Edge (seam or internal line), Name, Spacing, Size, Offset, Start, and Material feed **Add trim**. The list shows the ensemble's zipper, four buttons, and neckline piping with a per-trim offset control and a remove action.*

![Blocks panel in Primer dark mode](assets/showcase/v15-blocks-dark.png)

*Blocks panel in Primer dark mode (`--ui-demo blocks --theme dark`). Browse Bodice, Sleeve, or Skirt, pick a standard size card XS-XL, read the block measurements, pieces, and bounds, and insert it as normal editable pieces.*

![Ensemble front render with zipper, buttons, piping, and pleated skirt](assets/showcase/v15-ensemble-front.png)

*Ensemble on the avatar (`muslin render-3d`, front view, 1400 x 1400, llvmpipe). The linen shirt from the size-M bodice block carries a centre-front zipper with teeth and slider, four leather buttons with shanks and thread crosses, and silk neckline piping; the denim skirt from the size-M skirt block has box and knife pleats and hangs from waist tacks.*

![Ensemble back render with pleated skirt](assets/showcase/v15-ensemble-back.png)

*The same result from the back: the pleated skirt's folds show below the shirt, and the shirt seams close the bodice block.*

![Hardware close-up](assets/showcase/v15-hardware-closeup.png)

*Hardware close-up (`--yaw 16 --pitch 4 --distance 1.55 --target-y 1.2`): zipper tape, alternating teeth, slider and pull; button disc, shank and thread cross; and the rounded piping tube along the neckline. The trims are bound to the cloth triangles and follow the drape.*


### v1.4.0 Imported avatars, animated drape, multi-layer cloth, fabric library, and faster solver

![Fabric preset library search in Primer light mode](assets/showcase/v14-fabric-library-light.png)

*Fabric library search in Primer light mode (`--ui-demo fabric-library --theme light`). Typing `wool` filters the built-in 20-preset library to Wool, Flannel, Tweed, and Velvet with category and weight; clicking a card selects the fabric.*

![Imported OBJ avatar with cloth and avatar summary](assets/showcase/v14-avatar-import.png)

*Avatar import (`--ui-demo avatar-import --avatar-file examples/avatar-body.obj`). The imported body replaces the mannequin and collides with the T-shirt; the Avatar panel shows the file summary and Remove.*

![Animated glTF avatar draped with cloth at the start of the clip](assets/showcase/v14-animated-drape.png)

![Animated glTF avatar draped with cloth at mid clip on the timeline](assets/showcase/v14-animated-drape-mid.png)

*Animated drape (`--ui-demo avatar-import --avatar-file examples/avatar-rigged.glb --avatar-animation sway --frame first|mid`). The rigged body is posed per frame and the timeline scrubs the captured animation; the body collides with the cloth through the motion.*

![Three-layer stack template in the editor](assets/showcase/v14-layers-stack.png)

*Three-layer stack template (`--ui-demo layers --hide-avatar`) with base, middle, and top pieces on layers 0, 1, and 2.*

![Multi-layer outfit render](assets/showcase/v14-layered-outfit.png)

*Multi-layer outfit 3D render (`muslin render-3d`, layered shirt, skirt, and jacket pieces colliding on the avatar).*

![Imported OBJ avatar with cloth in the studio](assets/showcase/v14-avatar-obj.png)

*OBJ avatar import in the studio (`render-3d` of a simulation with `--avatar-obj examples/avatar-body.obj`).*

### v1.3.0 Full darts, all-quad retopology, and sewing timing

![Dart tool with a full two-leg dart on the front piece in Primer light mode](assets/showcase/v13-dart-light.png)

*Full dart in the 2D editor in Primer light mode (`muslin-editor --screenshot ... --mode 2d --ui-demo dart --theme light`, 1600 x 1000, llvmpipe headless). The Dart tool is active; the canvas draws the dart wedge, mouth and leg lines, and three handles: a square apex handle and round leg handles. The inspector shows the dart's intake and rotate controls in the internal lines list.*

![Dart tool in Primer dark mode](assets/showcase/v13-dart-dark.png)

*The same dart state in Primer dark mode (`--ui-demo dart --theme dark`).*

![Selected sewing relation with explicit start and release step timing](assets/showcase/v13-sewing-timing-dark.png)

*Explicit sewing timing in Primer dark mode (`--ui-demo sewing-timing --theme dark`). The first sewing relation carries `start_step: 2` and `release_step: 10`; the sewing row and selected-relation timing editor expose Start step, Release, and Clear controls.*

![Timeline cue markers for sewing start and release and pin/tack release](assets/showcase/v13-timeline-markers-dark.png)

*Timeline cues in Primer dark mode (`--mode 3d --ui-demo sewing-timing --theme dark --steps 12`). Green ticks mark sewing starts and amber ticks mark seam, pin, and tack releases; the frame readout shows the cue count.*

![Retopo quad OBJ export with quad budget in the export modal](assets/showcase/v13-export-retopo-light.png)

*Retopo export in Primer light mode (`--mode 3d --ui-demo export-retopo --theme light`). The Format selector is Retopo quad OBJ, the destination is `tshirt.obj`, and the optional quad budget is set to `1200` with a note that seam constraints may keep the count above the target.*

*OBJ export also writes `<stem>.mtl` with `map_Kd`/`map_Pr` paths and generated 64 x 64 diffuse and roughness PNG maps per fabric; README and EXPORT give Blender and Autodesk Maya import steps.*

### v1.2.0 GitHub Primer UI

![Muslin editor in GitHub Primer light mode, captured from the live window under Xvfb](assets/showcase/v12-primer-light.png)

*Real windowed capture of `muslin-editor --theme light` under Xvfb with llvmpipe software Vulkan (1440 x 900, root-window XGetImage, no compositing). Primer light chrome surrounds the 2D pattern canvas and 3D avatar viewport; the top bar, tool rail, inspector, timeline, and status bar all use Primer tokens.*

![Muslin editor in GitHub Primer dark mode, captured from the live window under Xvfb](assets/showcase/v12-primer-dark.png)

*Real windowed capture of `muslin-editor --theme dark` under Xvfb with llvmpipe (1440 x 900). Dark Primer roles apply to every panel, icon, list row, input, pill, and button; both window captures come from the running app, not the offscreen screenshot path.*

![2D pattern editor in light mode with all seam hints visible](assets/showcase/v12-primer-2d-light.png)

*2D pattern view in Primer light mode (`--mode 2d --ui-demo measurements --theme light`, 1600 x 1000, llvmpipe headless path). Seam-length hint chips use measured width so labels stay inside the canvas; the selected piece, points, curves, grain lines, and inspector metrics use Primer colours and controls.*

![Theme setting in the inspector in dark mode](assets/showcase/v12-primer-settings-dark.png)

*Settings → Theme in Primer dark mode (`--ui-demo settings --theme dark`). The segmented control offers System, Light, and Dark; the default follows the operating system, and a user pick is saved to `~/.muslin/ui-theme` and applied immediately.*

![Pattern library modal in light mode](assets/showcase/v12-primer-library.png)

*Pattern library modal in Primer light mode (`--ui-demo library --theme light`). Modals use an opaque raised Primer card with a 12 px radius, 1 px border, header close octicon, and Primer buttons; the canvas behind is dimmed.*

![Export modal in light mode](assets/showcase/v12-primer-export-light.png)

*Export modal in Primer light mode (`--mode 3d --ui-demo export-dialog --theme light`). Format select, destination input, primary Export button, and Cancel button follow Primer default, primary, and input components.*

### v1.1.0 Sewing order and auto-fit

![2D editor with sewing stages shown on every sewing row](assets/showcase/v11-sewing-order.png)

*Sewing stages in the 2D editor (`muslin-editor --screenshot ... --mode 2d --pattern reopened.muslin --ui-demo sewing --steps 4`, 1600 x 1000, llvmpipe) after `set-sewing-stage --id shoulder-left --stage 1` and `set-sewing-stage --id sleeve-right-underarm --stage 2`. The sewing list shows `stage 0` / `stage 1` on each relation, the selected relation exposes Stage controls, and the simulation status line reports the staged run (max stage 2, ramp 18 steps in the core-loop script).*

![Auto-fit in the studio editor](assets/showcase/v11-auto-fit.png)

*Auto-fit on the T-shirt (`muslin-editor --screenshot ... --mode studio --pattern reopened.muslin --ui-demo auto-fit --steps 30`, 1600 x 1000, llvmpipe). The real auto-fit worker ran the baseline plus resized candidates and applied the best pattern; the status line reads `Auto-fit kept iteration 1: fit score 74.4/100 (within target)` and the 3D view shows the resized garment on the avatar.*

### v1.0.0 Core loop

![2D editor with mm rulers, snap toggle, seam hints, layer controls, and fit readout](assets/showcase/v10-core-loop-2d.png)

*The 2D editor after the core-loop script (`muslin-editor --screenshot ... --mode 2d --pattern reopened.muslin`, 1600 x 1000, llvmpipe). Millimetre rulers run along the top and left; the magnet button toggles 5 mm snapping; the selected piece panel has rename, layer −/+, and delete; the inspector shows the fit readout and sewing list.*

![Validation error highlighted on the offending piece and segment](assets/showcase/v10-validation.png)

*A real zero-length segment edit (`--ui-demo validation`). The front piece outline turns red, the offending segment gets a red ring and alert icon, and the validation banner names `front · segment bottom`. Clicking an issue selects that piece and segment.*

![Pattern library modal with saved patterns](assets/showcase/v10-library.png)

*The pattern library modal (`MUSLIN_LIBRARY=... --ui-demo library`). Patterns saved by the CLI or the app appear with piece and sewing counts, with Open and Remove buttons; Save As can also save the current pattern to the library.*

### v0.7.0 Retopology, UVs, and export

![UV checker render of the exported T-shirt in Blender](assets/showcase/v07-uv-checker.png)

*UV checker material on the exported `tshirt.glb` imported into Blender 4.2.9 LTS (Cycles CPU, 1100 x 1000). The checker follows the seam-aware UV atlas; islands are cut along piece boundaries and seams.*

![Wireframe before and after decimation](assets/showcase/v07-wireframe-before-after.png)

*Source mesh (1,092 triangles) and QEM-decimated mesh (250 triangles) with seam-aware UVs, rendered in Blender 4.2.9 LTS (1500 x 820). Seam edges are preserved; the decimation report records the quality change.*

![Imported GLB with fabric materials in Blender](assets/showcase/v07-blender-import.png)

*The exported `tshirt.glb` loaded in Blender 4.2.9 LTS with per-piece fabric materials (`fabric_denim` body, `fabric_knit_jersey` sleeves) and sheen inputs (Cycles CPU, 1100 x 1000). Blender rejected the ASCII FBX; see [docs/EXPORT.md](docs/EXPORT.md).*

These are real images from the v0.6.0 app and renderer, not mockups. UI images come from the app's headless screenshot path (`muslin-editor --screenshot ...`), which runs the real egui UI through an offscreen wgpu target on this machine's software Vulkan adapter (llvmpipe). 3D renders come from `muslin render-3d` on the real simulated results. No display server was available in the cloud VM, so the window was not captured from a live desktop session.

### v0.6.0 3D studio

![Clean studio render of the denim T-shirt on the avatar](assets/showcase/studio-clean-render.png)

*Clean studio render (`muslin render-3d ... --camera-preset three-quarter --lighting studio --background clean --floor-style plain --fabric denim`, 450 x 450, release binary on llvmpipe). The denim twill pattern is generated in the fragment shader from pattern-space millimetres; no image textures are used.*

![All inspection overlays on the denim T-shirt](assets/showcase/studio-overlays.png)

*All inspection overlays (`--camera-preset front --lighting studio --background studio --floor-style grid --fabric denim --overlay all --selected-piece 0`, 450 x 450). The selected front piece is tinted and outlined; seam lines, pins, tacks, collision points, wireframe edges, and the measurements readout are drawn by the same renderer used by the app and MCP.*

![Studio panel in the editor](assets/showcase/studio-panel.png)

*Studio inspector and 3D toolbar in the editor (`muslin-editor --pattern examples/tshirt.muslin --mode studio --ui-demo studio --overlay all --selected-piece 0 --camera-preset front --steps 30 --fabric denim --width 1200 --height 750 --screenshot ...`, 1200 x 750). The Studio section has camera presets, orthographic toggle, lighting/background/floor selects, overlay checkboxes, and turntable controls; the 2D canvas shows pin markers and a measurements readout.*

Material previews (320 x 320, same camera, clean background, plain floor, release `muslin render-3d` on llvmpipe):

| Denim twill | Knit rib | Leather grain | Wool | Silk |
| --- | --- | --- | --- | --- |
| ![Denim material preview](assets/showcase/studio-material-denim.png) | ![Knit rib material preview](assets/showcase/studio-material-knit-jersey.png) | ![Leather grain material preview](assets/showcase/studio-material-leather.png) | ![Wool material preview](assets/showcase/studio-material-wool.png) | ![Silk material preview](assets/showcase/studio-material-silk.png) |

*All patterns are procedural and generated in WGSL; roughness, sheen, and specular differ per fabric. They are stylised approximations, not scan-accurate textures.*

Turntable frames (4 frames, 320 x 320, studio lighting, neutral background, grid floor, release `muslin render-3d` on llvmpipe):

| 0° | 90° | 180° | 270° |
| --- | --- | --- | --- |
| ![Turntable frame 0](assets/showcase/studio-turntable-000.png) | ![Turntable frame 1](assets/showcase/studio-turntable-001.png) | ![Turntable frame 2](assets/showcase/studio-turntable-002.png) | ![Turntable frame 3](assets/showcase/studio-turntable-003.png) |

### v0.5.0 editor depth

![Live seam-length mismatch hints in the 2D editor](assets/showcase/seam-mismatch-hints.png)

*Live seam checks in 2D mode (`--mode 2d --ui-demo mismatch --steps 10`). The demo state moves one real outline point with the edit API; the canvas labels show each pair's two seam lengths and signed difference, mismatched seams and rows turn warning colour, and the inspector lists every pair. Pair 1 is 390.0 / 404.8 mm, -14.8 mm (-3.7%).*

![Custom measurements and pose blend in the inspector](assets/showcase/avatar-measurements-panel.png)

*Custom measurements and pose blending (`--mode studio --ui-demo measurements --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 --pose-blend a-pose:t-pose:0.45 --steps 20`). The inspector scrolls to the Avatar section: editable height/chest/waist/hip fields, "Use size preset" reset, From/To pose selects, and a blend slider at 0.45 between A-pose and T-pose; the 3D viewport shows the blended mannequin.*

![Multi-format export dialog](assets/showcase/export-dialog.png)

*Export dialog in 3D mode (`--mode 3d --ui-demo export-dialog --steps 20`). The Format selector offers triangle OBJ, retopo OBJ, glTF, GLB, frame sequences, and animation cache; the default shown is Binary glTF (.glb) with a destination path.*

![Dragging a tack handle in the 2D view](assets/showcase/tack-drag.png)

*Dragging a tack handle (`--mode 2d --ui-demo tack-drag --steps 4` on `examples/layered.muslin`). The skirt-front waist tack anchor is highlighted with a "dragging" label and the status bar reports the moved handle position; tack anchor, point target, and line endpoints are all draggable through the normal edit/undo path.*

![Dragging a pleat handle in the 2D view](assets/showcase/pleat-drag.png)

*Dragging a pleat handle (`--mode 2d --ui-demo pleat-drag --steps 4`). The first skirt-front pleat end handle is highlighted and moved; pleat start/end handles update width/depth through the same edit API.*

### v0.4.0 design assistant: prompt to pattern to mesh

![Design assistant draft preview for a pleated midi skirt](assets/showcase/design-prompt-draft.png)

*Unaccepted draft preview of `"pleated midi skirt in denim"` in the editor (`muslin-editor --screenshot ... --mode 2d --design-prompt "pleated midi skirt in denim"`). The inspector shows what was understood (garment, length, fit, sleeves, neckline, collar, pleats, fabric, colour), the piece/pleat/seam summary, and the proposed sewing plan; `DESIGN DRAFT` marks that nothing is simulated until **Accept and simulate**. The draft is 8 pleats, two pieces, two equal-length side seams.*

![Simulated pleated skirt on the avatar](assets/showcase/design-prompt-render.png)

*Real wgpu render of the simulated prompt skirt from the accepted flow (`muslin render-3d .../result.json --png design-prompt-render.png --width 1200 --height 1500 --yaw 24 --pitch 8`), 1200 x 1500 on llvmpipe. The default fit loop ran baseline plus two retries (ease 148 -> 160 -> 172 mm); iteration 1 was kept at 74.3/100 (mean strain 2.14% against a 2% heuristic target), with zero body penetration and 100% coverage. The skirt sits at the calves and pools on the floor at 110 steps — a simple parametric block, not a tailored skirt.*

### v0.4.0 design assistant: sketch to pattern to mesh

![Traced sketch draft in the editor](assets/showcase/design-sketch-draft.png)

*Draft preview of `examples/sketch-dress.png` (`--mode 2d --design-sketch examples/sketch-dress.png`). The PNG silhouette traced to 7 cubic Bezier curves scaled to 291 x 560 mm, with a mirrored back piece and two equal-length side seams proposed; the front and back pieces are shown before acceptance.*

![Simulated sketch dress on the avatar](assets/showcase/design-sketch-render.png)

*Real wgpu render of the simulated sketch dress on the avatar from the accepted sketch flow, 1200 x 1500 on llvmpipe. The baseline scored 80.75/100 (mean strain 0.60%, coverage 95.8%, fit within target) and beat both 2%-longer retries (79.99). The mirrored outline wraps from the shoulders as a simple poncho-like block; tracing is geometric and does not draft a fitted dress.*

### Earlier scenes preserved

![Layered outfit in the editor](assets/showcase/layered-studio.png)

*Studio view of the layered outfit example (`examples/layered.muslin`): 8 pieces, four layers, 12 mapped seams, 6 pleats, 4 tacks, cotton poplin, 4 m/s wind, 2 m/s gust, 25 Pa pressure on the jacket pieces, rendered after 90 headless steps.*

![Layered outfit rendered from the simulation](assets/showcase/layered-outfit.png)

*Real wgpu render of the same layered simulation from a saved result (`muslin render-3d layered.sim.json --png layered-outfit.png --width 1200 --height 1500 --yaw 26 --pitch 8`), on llvmpipe software Vulkan.*

![T-shirt on the avatar in the editor](assets/showcase/editor-studio.png)

*T-shirt example in the editor; the built-in T-shirt still opens and simulates on the avatar.*

![3D viewport of the T-shirt](assets/showcase/editor-3d.png)

*3D view mode: avatar mannequin, shaded cloth, orbit camera, and timeline.*

![2D pattern view](assets/showcase/editor-2d.png)

*2D pattern view: T-shirt pieces with Bezier outlines, seam lines, grain lines, darts, seam mapping, and the inspector.*

![T-shirt on the avatar, rendered from the simulation](assets/showcase/tshirt-avatar.png)

*Real wgpu render from the saved T-shirt simulation (`--yaw 24 --pitch 7 --distance 3.55`), 1200 x 1500, on llvmpipe software Vulkan.*

![T-shirt side view](assets/showcase/tshirt-side.png)

*Side view of the same simulated T-shirt on the avatar (`--yaw=-65`).*

## What works

- **Manual UV seams and packing, field-aligned edge-loop retopology, and pattern notches with seam allowance (v2.1.0):** `uv_edit.rs` stores hand-picked UV seams and island transforms in the pattern document (`uv_edit`), with move/rotate/scale/repack, live overlap badge, and undo/redo; `edge_loops.rs` and `retopo.rs` add `field_aligned` edge-loop mode (default `field_relax_iterations` 2) reporting quad ratio, loop count, boundary edges, surface distance, and field alignment, with `target-edge` still available; `markings.rs` adds single/double/V notches and per-piece/per-edge seam allowance in mm, drawn in 2D, written to SVG/DXF export, and used in the sewn simulation. CLI adds `uv-edit`, `add-notch`, `set-notch`, `remove-notch`, `list-notches`, `set-seam-allowance`, `list-seam-allowances`, and `retopologize --mode`; MCP has 80 tools (16 new) and `retopologize_mesh` mode/relax_iterations. Measured on VM `w8f40yayit` (release CLI): field-aligned lean prompt workflow **1,810.0 ms** wall median with 4,575 quads (quad ratio 1.0000), **898** edge loops, **526** boundary edges, 23.8 deg field alignment; target-edge **948.1 ms**; fixed-pattern field retopo: T-shirt 475 loops, panel 96, ensemble 607. Full tables in [docs/PERFORMANCE.md](docs/PERFORMANCE.md) and `docs/benchmarks/v2.1.0*.{json,md}`. SVG/DXF import of notch/seam-allowance metadata is still open.
- **Offline AI workflow, target-edge retopo, UV overlap check, and baked fabric textures (v2.0.0):** `generate.rs` runs prompt/spec/sketch -> pattern -> sew -> avatar fit loop -> target-edge quad retopo -> seam-aware UV with a real island-overlap report -> fabric-paint texture -> textured OBJ/FBX/glTF/GLB, fully local and deterministic. `muslin generate` and `muslin generate-sketch` write 14 files; MCP adds `generate_garment`, `generate_from_sketch`, `retopologize_mesh`, `unwrap_uv`, `bake_fabric_texture`, and `export_textured_mesh` (64 tools). The AI Studio editor workspace (`--mode ai`) shows eight real step previews and a 3D retopo quad overlay in Primer light/dark. Measured on `k11fifbu5e` (release CLI): default prompt workflow **5,399.2 ms** wall median (3 runs), lean prompt workflow **787.5 ms** (10 runs), lean sketch front+back workflow **110.8 ms** (10 runs); full tables in [docs/PERFORMANCE.md](docs/PERFORMANCE.md). See [docs/AI.md](docs/AI.md) for the honest procedural limits.

- **Six-size grading with a real measurement table and graded nests (v1.9.0):** `crates/muslin-core/src/grading.rs` adds `GradeSize { Xs, S, M, L, Xl, Xxl }`, `GradeMeasurements`, `SizeMeasurementRow`, `measurement_table()`, `measurements_for(size)`, `GradingRule`, `grading_rules(base)`, `grading_rule(base, target)`, `grade_in_place`, `grade_pattern(pattern, base, target)`, and `grade_nest(pattern, base, sizes, spacing_mm)`. Table in cm: XS 82/64/88/38/39, S 88/70/94/39.5/40, M 94/76/100/41/41, L 102/84/108/43/42, XL 110/92/116/45/43, XXL 118/100/124/47/44 (bust, waist, hip, shoulder, back length). A rule scales X by the bust ratio and Y by the back-length ratio about each piece's bounding-box centre, and scales outlines, internal lines, darts, pins, tacks, pleats, trims, and buttonholes with their piece. `grade_nest` lays one copy per size side by side with `@{size}` ids and `[SIZE]` names and remaps every reference. Editor Grading panel shows the table, base size, nest gap, Show graded nest, Grade to size, and Export all sizes (12 SVG/DXF files, one pair per size); CLI `grade table|rules|apply|nest`; MCP `grade_table`, `grade_rules`, `grade_pattern`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): grade M -> XXL **4.440 ms** (4.102-5.491 ms), six-size nest **5.544 ms** (5.456-7.642 ms).
- **Full dart and pleat editing (v1.9.0):** new core edits `move_dart` (dx/dy), `resize_dart` (intake and/or length), `remove_dart`, `move_pleat`, `resize_pleat` (width/depth), `set_pleat_spacing`, and `set_pleat_fold`. `Pleat` gains `spacing_mm` (pitch for repeated pleats; 0 uses width) and `fold_direction` (+1/-1 knife fold side; box folds both sides), validated and scaled by auto-fit; the mesher builds repeated pleats at the pitch and mirrors knife pleats for -1, with default output unchanged. Editor adds Place dart, Intake/Length DragValues, Move X/Y, Rotate, Delete, and per-pleat Width/Depth/Spacing/Move X/fold kind/side controls; Add pleat modal has spacing and fold side. Edits call the live worker simulation, update the 2D canvas and 3D viewport, are undoable, persist in `.muslin` (schema `1`, serde defaults), and export to SVG/DXF. CLI `move-dart`, `resize-dart`, `remove-dart`, `move-pleat`, `resize-pleat`, `set-pleat-spacing`, `set-pleat-fold`, plus `--spacing`/`--fold-direction` on `add-pleat`; MCP `edit_piece` actions `move_dart`, `resize_dart`, `remove_dart`, `move_pleat`, `resize_pleat`, `set_pleat_spacing`, `set_pleat_fold`.
- **Real BVH and ASCII FBX motion capture import, retime, rig retarget, and clip blend (v1.9.0):** `crates/muslin-core/src/motion.rs` adds `MotionClip`, `MotionJointTrack`, `MotionRetime`, `import_bvh_motion`, `import_fbx_motion`, `import_motion_file`, `retime_motion_clip`, `blend_motion_clips`, `motion_joint_mapping`, `retarget_motion_to_rig`, `blend_rig_clips`, `write_motion_clip`, and `load_motion_clip`. Samples `examples/motion/walk.bvh` (13 joints, 31 frames, 30 fps) and `examples/motion/wave.fbx` (ASCII FBX 7.4 animation curves, 13 models, 31 frames, 30 fps) parse with real channel data. Joint names map to the generated 13-joint rig (hips/pelvis -> root, arms/legs/lower limbs by name); retime applies speed, start offset, optional duration, and sample FPS; blend matches joints by normalized name with quaternion slerp. Editor Motion capture panel imports a clip, retimes, applies it to the rig, blends two clips by weight, and the existing timeline transport plays/scrubs the selected clip. CLI `import-motion`, `retime-motion`, `blend-motion`, `retarget-motion`; MCP `import_motion`, `retime_motion`, `blend_motion`, `apply_motion_to_rig`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): BVH import **2.652 ms**, FBX import **3.229 ms**, retime **2.902 ms**, blend **4.057 ms**, retarget onto the T-shirt rig result **14.596 ms**.
- **SVG and ASCII DXF pattern export with round-trip (v1.9.0):** `crates/muslin-core/src/pattern_export.rs` adds `export_pattern_svg`, `export_pattern_dxf`, and `write_pattern_file`. Exports draw outlines, seams, internal lines, full darts, and pleats as ordinary vector geometry and embed the full pattern as metadata; `import_pattern_str` restores pieces, seams, internal lines, darts, pleats, and sewing exactly. CLI `export-pattern`; MCP `export_pattern`; measured on `k11fifbu5e` (release CLI, median of 10 runs): SVG **4.859 ms**, DXF **5.872 ms** for the ensemble (5 pieces, 6 pleats, 8 darts; 41,309-byte SVG).
- **v1.8.0 rows now closed (v1.9.0):** grading is built (v1.8 had no grading), dart and pleat manipulation is complete in UI/CLI/MCP with live updates (v1.8 only had intake and +/-5 degree rotate), real motion-capture clips load and retime onto the rig (v1.8 only had procedural walk/turn), and patterns export to SVG/DXF with darts and pleats restored (v1.8 only imported). Still open: binary FBX, notches and seam-allowance parsing, curved internal cut shapes, hardware-mouse/window-manager checks, signed/notarised macOS builds, and collaboration/cloud/plugins. See [ROADMAP.md](docs/ROADMAP.md#v190---grading-dart-and-pleat-editing-motion-import-and-pattern-export-shipped-2026-12-22) and [releases/v1.9.0.md](docs/releases/v1.9.0.md).
- **Full-quality UI (v1.9.0):** Grading, Dart and pleat, and Motion capture panels use Primer tokens light/dark and existing Octicon SVGs only (no typed glyphs or emoji), above the fold at 1440 x 900. New `--ui-demo grading|dart-pleat|motion-import` states captured six 1440 x 900 screenshots in `assets/showcase/v19-*.png`, inspected in both themes.

## What works in v1.8.0

- **Real SVG and DXF pattern import (v1.8.0):** `crates/muslin-core/src/pattern_import.rs` adds `import_pattern_file`/`import_pattern_str`, `PatternImportOptions { scale, layer, sew_matching_edges }`, and `PatternImportReport`. SVG reads paths, polygons/polylines, lines, circles, and rects with mm user units from the viewBox width; DXF reads ASCII lines, circles, and closed lwpolylines with `$INSUNITS` conversion. Pieces become validated blocks with outlines, grain lines, and closed holes stored as `InternalLineKind::Hole` internal cut lines (closed and simple, drawn in the app, not cut out of the mesh). Matching piece edges within 0.5 mm become seam lines and ordinary v1.7 arbitrary sewing relations; imported pieces survive a drape. Samples `examples/patterns/muslin_sample_tee.svg` and `.dxf` each hold 2 pieces, 1 hole, 2 grain lines, and yield 2 sewing relations. Editor top-bar upload Octicon opens the Pattern import dialog; CLI `muslin import-pattern`; MCP `import_pattern`. Measured on `k11fifbu5e` (release CLI, median of 10 runs): SVG **0.069 ms** (0.062-0.088 ms), DXF **0.048 ms** (0.045-0.081 ms); process wall median 1.70 ms / 1.48 ms.
- **Layered garments with per-layer fabric and pressure (v1.8.0):** `SimConfig.layer_settings: Vec<LayerSetting { layer, fabric, pressure_scale }>`; `pressure_scale` is 0..=2, per-layer fabric overrides the default (piece fabrics take precedence), and pressure applies `pressure_pa * pressure_scale`. Cross-layer collision keeps layers apart through a full drape. Editor Layer stack panel at the top of the inspector (per-layer pill, fabric combo, pressure DragValue, Body motion, Cycles); CLI `simulate --layer-fabric LAYER=FABRIC` and `--layer-pressure LAYER=SCALE`; MCP `run_simulation.layer_settings`. Measured on `k11fifbu5e` (release, 5-run medians): `pressure_layers_1` **72.7 ms** (772 particles), `pressure_layers_2` **146.9 ms** (1544 particles, 2.02x single), `pressure_layers_3` **218.0 ms** (2316 particles, 3.00x single).
- **Walk and turn body motion (v1.8.0):** `BodyMotion { None, Walk, Turn }` and `body_motion_cycles`; step-wise procedural rig transforms (walk limb swings, turn yaw sweep ±0.85 rad) require `avatar = true` and no imported avatar. Captured frames follow the body through the cycle and stay sewn. Editor Body motion/Cycles controls plus timeline Loop playback and speed cycle 0.5x/1x/2x; CLI `simulate --body-motion walk|turn --motion-cycles N`; MCP `run_simulation.body_motion`/`body_motion_cycles`. On `k11fifbu5e` (release, 45 steps, spacing 40, substeps 1, iterations 8): frames at steps 0/15/30/45, motion steps 1..=45 one cycle; final max stitch gap still 0.53 mm, walk 0.65 mm, turn 3.80 mm; peak centroid displacement walk 1.48 mm, turn 6.67 mm; bench 45-step scenes 5-run medians `motion_still_45` **52.4 ms**, `motion_walk_45` **52.4 ms**, `motion_turn_45` **52.9 ms** (585 particles).
- **Compact spatial-hash self-collision broad phase (v1.8.0):** packed `u64` cell keys in an open-addressed table map to contiguous particle buckets in `SelfCollisionScratch`; ascending particle order preserves the original pair visitation order and output. Before/after on fixed scene `pressure_layers_3` on the same VM `k11fifbu5e`: legacy HashMap grid **223.5 ms** wall median (3 runs) vs compact spatial hash **218.0 ms** (5 runs), **-5.5 ms (-2.5%)**. All four reference scene hashes are unchanged (`3ab2837072a18f9a`, `70f381628236a3d7`, `2ece042284727d65`, `e97757c3dc0e5c79`). No general speedup is claimed.
- **Live window check and UI (v1.8.0):** a real release `muslin-editor` window ran under Xvfb with llvmpipe Vulkan on `k11fifbu5e` and was driven with xdotool: clicked the top-bar upload Octicon, typed the DXF path with ctrl+a, clicked Import, changed L1 fabric via combo, dragged L0 pressure 1.00x to 2.00x, selected Walk cycle, and clicked speed 2.0x, loop, and play. New `--ui-demo pattern|layer-stack|motion` states work headless and live; screenshots in both themes and live captures are listed in the showcase above. All new controls use Primer tokens light/dark and existing Octicon SVGs only, above the fold at 1440 x 900.
- **Rigid trim bodies and per-tooth zipper (v1.7.0):** `TrimBodySpec`/`TrimBodyKind` generate rigid button bodies, zipper sliders, and pulls bound to cloth triangles; the solver integrates each body with gravity, a tether spring to its bound points, triangle collision and friction against cloth, and push-out on nearby cloth particles (reported as `trim_body_count`, `trim_body_collision_count`, `contacts_solved`). Zipper mesh now generates every tooth with per-tooth open/side state; `ResultTrim.teeth` reports each tooth and slider travel, opening follows the slider position tooth by tooth, and `ResultZipperTooth`/`ResultTrimBody` are public result fields. Editor Trim panel shows zipper open/tooth counts, slider, rigid trim body counts and contacts; result summary and validation cover the new fields.
- **Arbitrary seam sewing (v1.7.0):** `sew_seams(pattern, piece_a, seam_a, piece_b, seam_b, name, reverse_b)` sews any seam line to any other seam line on any piece (including two seams on the same piece) regardless of sleeve/armhole/side/shoulder roles; `unsew_seams` removes a relation; `list_sewing` lists every relation with both seam lines, stage, timing, and whether both seams exist. Sewn seams survive a drape, leave the pattern unchanged on failure, and are exposed in the editor Blocks panel (Seam A / Seam B combos, Sew seams, list with unsew), CLI `sew-seams`/`unsew-seams`/`list-sewing`, and MCP `sew_seams`/`unsew_seams`/`list_sewing`.
- **Rig editor (v1.7.0):** `rig.rs` adds `add_joint`, `remove_joint`, `move_joint`, `rename_joint`, `set_joint_parent`, `add_ik_handle`, `solve_ik_handle` (CCD), `apply_ik_handle`, and `retarget_clip`, plus `RigData.ik_handles` (serde default) and validation. Removing a joint remaps skin weights, clip tracks, and IK handles, and skin joint indices stay `0..n` in order for glTF validity. Editor Rig panel edits joints, IK handles, retargets clips, and exports GLB/rig JSON; CLI `rig list|add-joint|remove-joint|move-joint|rename-joint|set-parent|add-ik|solve-ik|retarget` and `export-rig`; MCP `edit_rig`, `retarget_rig`, `export_rig`. Exported GLB checked with Khronos glTF-Validator 2.0.0-dev.3.10: 0 errors, 0 warnings (4 infos, 9 hints; `animationCount: 4`, `hasSkins: true`).
- **Live window check (v1.7.0):** a real `muslin-editor` window ran under Xvfb on `rqsekr2v1k` with llvmpipe Vulkan and was driven with xdotool: typed a trim name, dragged the spacing control and zipper slider, opened and selected Material/Piece combos, added a trim, opened Seam A/Seam B combos and sewed a relation, typed a joint name, dragged a joint coordinate, opened the joint combo, added/solved an IK handle, and retargeted a clip. Captures are in `assets/showcase/v17-live-*.png`; see release notes for the exact recipe.
- **Measured cost (v1.7.0, release build, host `rqsekr2v1k`, 2 logical CPUs, AMD Ryzen 7 3800X):** `ensemble_trims_avatar_60` **612.0 ms wall / 610.0 ms CPU / 8.5 MiB peak RSS** (median of 3 runs), against the v1.6.0 baseline **450.7 ms / 450.0 ms / 8.8 MiB** measured on the same VM and scene. The difference is +161.3 ms wall (+35.8%) for rigid trim bodies and per-tooth zippers. Other v1.7.0 scenes: `tshirt_avatar_60` 181.4 ms / 8.3 MiB, `layered_outfit_avatar_40` 152.6 ms / 8.5 MiB, `stack_three_layer_flat_60` 62.0 ms / 8.5 MiB. Report: `docs/benchmarks/v1.7.0.json`.
- **Trim physics and closures (v1.6.0):** buttons and zippers carry collider volumes (`TrimCollider::Sphere`/`Capsule`) that project non-owning cloth particles out, so trims no longer pass through cloth. Pattern pieces hold `Buttonhole { id, name, piece, at, angle_deg, length_mm }`; a button trim links to a hole and fastens/unfastens through it (projected closure excluded from self-collision). A zipper has `open_fraction`; open stations get an open rest gap (`0.65 * size_mm`) and change garment shape in simulation, viewport, renders, exports, and result JSON (`buttonholes[]`, trim closure fields, and summary counts). Editor Trim panel adds Buttonholes controls, hole list with Fasten/Unfasten, and zipper open slider. CLI `add-buttonhole`, `list-buttonholes`, `remove-buttonhole`, `fasten-button`, `unfasten-button`, `set-zipper`; MCP `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`.
- **Blocks that sew (v1.6.0):** `sew_block(pattern, piece_id, target)` and `unsew_block` connect block seams at seam lines; a sleeve block maps `cap_front`/`cap_back` to the front/back armholes and underarms pair; generic blocks pair side/shoulder seams. Darts and seam lines stay editable and failure leaves the pattern unchanged. The `ensemble` template now includes a sleeve block with three sleeve relations and five buttonholes (front buttons fastened through `placket-hole-1`). Editor Blocks panel Sew block/Unsew block; CLI `sew-block`, `unsew-block`; MCP `sew_block`, `unsew_block`.
- **Rigging and animation export (v1.6.0):** `rig.rs` fits a generated 13-joint humanoid skeleton to the garment bounds, computes two-nearest-joint inverse-square skin weights, and bakes `walk` and `turn` clips on solver frame times. glTF/GLB export writes `JOINTS_0`/`WEIGHTS_0`, joint nodes, a skin with inverse bind matrices, and `cloth_baked`/`walk`/`turn` animations; Khronos glTF-Validator reports 0 errors and 0 warnings. `simulate --rig-animation`, `export-rig`, MCP `run_simulation.rig_animation`/`rig`, and the export modal rig checkbox expose it.
- **Benchmark harness with memory (v1.6.0):** `muslin bench --runs N --json PATH --markdown PATH [--json-stdout]` runs four fixed scenes and records wall time, CPU time (`/proc/self/stat`), peak RSS (`/proc/self/status` VmHWM), hostname, CPU count/model, per-run arrays, medians, and determinism hashes. First report: `docs/benchmarks/v1.6.0.json`.
- **Trim and hardware (v1.5.0):** `Pattern.trims` stores `Trim { id, name, piece, kind: button|zipper|piping, attachment: seam|internal_line, spacing_mm, size_mm, offset_mm, start_mm, material }`. Geometry builders in `muslin-core::trims` create a button with disc, shank, and crossed thread bars; a zipper with two tape strips, alternating teeth, slider, and pull; and an 8-sided rounded piping tube with caps. Each trim vertex binds to the nearest cloth triangle with barycentric weights and a local frame offset, so trims follow the cloth drape without a separate rigid-body solver. The 3D viewport, PNG renders, OBJ/FBX/glTF/GLB exports include trim bodies plus a `trim_thread` accent material. Editor: Trim panel (type picker, piece and edge selection, spacing, size, offset, start, material, add, list, offset move, remove). CLI: `add-trim`, `list-trims`, `move-trim`, `remove-trim`. MCP: `add_trim`, `list_trims`, `move_trim`, `remove_trim`. Validation checks ids, ranges, and that the piece and seam or internal line exist.
- **Garment blocks (v1.5.0):** `muslin-core::blocks` ships bodice, sleeve, and skirt blocks in sizes XS, S, M, L, and XL (15 blocks). Bodice front and back have a curved neckline and armholes, shoulder and side seams, waist darts, and grainlines; the sleeve has cap curves, underarm seams, hem, and grainline; the skirt has side seams, waist darts, and hem. Inserting a block adds normal editable pieces (rename, move points, edit seams and darts like any piece). Editor: Blocks panel (kind, size cards, measurement preview, Insert block). CLI: `blocks list`, `blocks show`, `add-block`. MCP: `list_blocks`, `insert_block`.
- **Knife and box pleats with count (v1.5.0):** `Pleat` gains `kind: knife|box` and `count` (1..=64). Count repeats parallel pleats at the width pitch; knife folds to one side of the fold line and box spreads and lifts on both sides. The mesher writes offsets, lifts, and crease pairs for both kinds; the solver enforces them. Editor Add pleat modal and pleat rows show kind and count; CLI `add-pleat --kind knife|box --count N`; MCP `edit_piece add_pleat` accepts `pleat_kind` and `pleat_count`; batch `add_pleat kind=... count=...`.
- **New `ensemble` template:** size-M bodice and skirt blocks as a shirt and pleated skirt on the avatar, with sewn side and shoulder seams, box and knife pleats, waist tacks, a centre-front zipper, four placket buttons, and neckline piping. Available as CLI/MCP template `ensemble`, editor `--ui-demo trim` / `--ui-demo blocks`, and showcase renders.

- **Full darts (v1.3.0):** `DartSpec { apex, leg_a, leg_b }` on an internal line of kind `dart`, with derived mouth centre, intake (mm), and length, and validation of zero intake/degenerate legs. The mesher closes the wedge between the legs in the rest shape and adds lift plus crease pairs; the solver uses those crease constraints. Editor: the Dart tool creates a full dart on drag, canvas handles drag the apex and both legs, and the selected piece inspector edits intake and rotates ±5°. CLI: `add-dart`, `set-dart`, `rotate-dart`, `transfer-dart`. MCP: `edit_piece` actions `add_dart`, `set_dart`, `rotate_dart`, `transfer_dart`. Legacy straight `dart` internal lines keep the old fold behaviour.
- **All-quad retopology (v1.3.0):** default retopo OBJ is a true quad mesh with three quads per source triangle from one linear Catmull-Clark step, UVs interpolated from the seam-aware layout, smooth quad normals, `quad_only: true`, and zero leftover triangles. Optional QEM budget (`--retopo-quads`, MCP `retopo_quads`, editor export modal Quad budget) decimates seam-preserving before subdivision; the budget is a target and seam constraints can keep the actual count above it (always reported). The v1.2 QEM decimation and uniform remesh tools remain.
- **Explicit sewing, pin, and tack release timing (v1.3.0):** each sewing relation can set `start_step` and `release_step` (1-based, release > start) to override its stage schedule and release a stitch again; each pin group and tack has a `release_step` that frees it at that step. Pins are held until their release step, and released pins and tacks no longer constrain the cloth. The timeline draws green ticks for sewing starts and amber ticks for seam, pin, and tack releases, with a cue count in the frame readout. Timing is saved in the `.muslin` project (schema `1`, serde defaults keep older files valid). Editor: Start/Release fields in the Add sewing form and a selected-relation timing editor with Clear. CLI: `add-sewing --start-step --release-step`, `set-sewing-timing`, `set-pin-release`, `set-tack-release`; MCP: `add_sewing` timing args, `set_sewing_timing`, and `edit_piece` actions `set_pin_release`, `set_tack_release`, `add_tack` `release_step`; batch `add_sewing` accepts the timing options.
- **OBJ material sidecars and texture maps (v1.3.0):** OBJ exports write `<stem>.mtl` plus generated 64 x 64 diffuse and roughness PNG maps (`<stem>_fabric_<name>_diffuse.png`, `<stem>_fabric_<name>_roughness.png`) beside the OBJ and add `mtllib`. The `.mtl` has one `newmtl fabric_<name>` per fabric with `Kd`, `Ks`, `Ns`, `d`, `Pr` factors plus `map_Kd` and `map_Pr` texture paths. Open the pair in a DCC: in **Blender** use File > Import > Wavefront (.obj) and choose `<stem>.obj` (the `.mtl` and PNG maps load from the same folder); in **Autodesk Maya** use File > Import > Wavefront (OBJ), select `<stem>.obj`, and keep material import enabled. OBJ import still does not read `.mtl`.
- **GitHub Primer UI (v1.2.0):** `crates/muslin-app/src/primer.rs` carries the real `@primer/primitives` 11.10.1 light and dark palettes, type scale, 4 px spacing scale, radii, control sizes, Primer visuals for egui built-ins, and custom Primer widgets (icon button, action/primary/danger button, checkbox with octicon check, slider, segmented control, status pill, section label, mark). Every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal is restyled: top bar and file actions, 2D pattern canvas chrome and seam labels, 3D viewport toolbar and overlays, left tool rail, sewing list, layers and piece panel, fit readout, design assistant, export modal, pattern library, Save As, validation banner, dirty prompt, settings, timeline, and status bar. The Theme setting follows the system by default and offers System/Light/Dark in Settings; CLI `--theme system|light|dark` overrides for one run. Icons are 38 unmodified `@primer/octicons` 19.44.0 SVGs in `crates/muslin-app/assets/octicons/`, parsed from their real paths and rasterised to cached alpha textures tinted with the active theme. New `--ui-demo settings` and `--ui-demo physics` states capture the theme control and the lower inspector. Real windowed captures in both modes are in the showcase above.
- **Sewing order:** every sewing relation has a stage (0 = sewn first, up to 999). Stage 0 is held from step 1; stage k starts at step `1 + ceil(ramp * k / (max_stage + 1))`, where `ramp` is the step count or `--sewing-ramp-steps`. Editor: Stage field in the Add sewing modal, `stage N` on every sewing row, Stage −/+ controls for the selected relation; v1.3.0 adds explicit start/release step timing (above). CLI: `add-sewing --stage N`, `set-sewing-stage --id ID --stage N`, `simulate --sewing-ramp-steps N`. MCP: `add_sewing` `stage`, `set_sewing_stage`, `run_simulation` `sewing_ramp_steps`. Batch: `add_sewing ... stage=N`, `set_sewing_stage`, `simulate ... sewing_ramp_steps=N`. All-zero stages keep v1.0.0 behaviour bit-identical; the summary records `sewing_max_stage` and `sewing_ramp_steps`.
- **Auto-fit for any pattern:** the editor **Auto-fit pattern** button runs the fit loop in a worker (baseline plus up to 2 candidates, keeps the best fit score, applies the best pattern through undo, refreshes fit metrics and reports the kept iteration and score). CLI `auto-fit` writes the best pattern, result, and fit report; MCP `auto_fit_pattern` commits the best pattern and result. Width ease is uniform about X = 0 and length scales about the Y origin; pins, tacks, internal lines, and pleats transform with the pattern. It is uniform resizing, not point-level tailoring, and uses the same heuristic fit score as the design flow.
- **Core loop without JSON:** draft a T-shirt from a template, edit curves, points, internal lines, seams, pieces, layers, tacks, pleats, and sewing, set sewing stages, validate, save/open the pattern library, set avatar measurements and pose, simulate with staged sewing, review fit, auto-fit, switch materials, render, retopo/decimate, and export through the CLI, batch, MCP, and the headless editor UI. Run `./scripts/core-loop.sh`; recorded output is in [docs/CORE_LOOP.md](docs/CORE_LOOP.md).
- **Task matrix and gap list:** [docs/MATRIX.md](docs/MATRIX.md) lists 51 core-loop tasks with status (**51 yes, 0 partial, 0 no**), UI/CLI/MCP paths, evidence, and Marvelous Designer comparison notes. The gap list is empty.
- **Editor additions:** validation banner and red piece/segment highlight (ring and alert icon for zero-length segments), unsaved-changes prompt on New/Open/close, mm rulers and 5 mm snapping (`N`), pattern library and Save As with "Save to library", piece delete/rename/layer controls, segment Line/Cubic toggle, cubic handle dragging, internal line list with delete, remove sewing, fit readout (fit score, fit ok, body penetration, silhouette coverage), FBX in the export modal, and new `--ui-demo` states `validation`, `library`, `save-as`, `dirty`.
- **CLI, batch, and MCP parity:** `validate`, `remove-sewing`, `library list|save|open|remove`; batch `validate`, `library`, and all pattern edit commands plus avatar measurements/pose blend/per-piece fabrics/pressure mode/solver and `no_avatar`/`no_floor`; MCP had 25 tools at v1.0.0; v1.1.0 added `set_sewing_stage` and `auto_fit_pattern` (27), and v1.3.0 adds `set_sewing_timing` (28).
- **All v0.7.0 features remain:** seam-aware UVs, QEM decimation/uniform remesh, ASCII FBX export/import, per-fabric glTF materials, Blender 4.2.9 load check, and the v0.6.0 3D studio, v0.5.0 solver hardening, v0.4.0 design assistant, and v0.3.0 physics.

### v0.5.0 editor depth

- **Editor depth** (all headless-testable):
  - **Seam-length mismatch hints:** the 2D canvas shows both seam lengths and the signed difference for every mapped pair while editing, with a 2% warning tolerance; mismatched seams and sewing rows change colour, and the inspector lists all pair lengths and mismatches. Labels are hidden when the canvas is narrower than 700 px (studio split) to avoid overlap; full 2D mode shows them.
  - **Custom avatar measurements and pose blending:** height, chest, waist, and hip in centimetres override the S/M/L preset, with a reset button; pose blending interpolates From/To poses with a 0.0-1.0 slider and readout. Both affect the wrap, collision body, and 3D mannequin.
  - **Per-piece fabric overrides:** override the top-level fabric per piece in the physics inspector, CLI, MCP, or scene config; unknown piece ids are rejected.
  - **Multi-format export:** the Export modal writes triangle OBJ, retopo OBJ, glTF, GLB, frame sequences, or animation cache using the same writers as CLI/MCP. Headless flags `--export-format` and `--export-out` make it testable without a display.
  - **Drag-edited tacks and pleats:** tack anchor/target/line handles and pleat start/end handles draw on the 2D canvas and drag with the pointer, recording edits in undo/redo history.
- **Solver hardening and evaluation:**
  - **Implicit pressure:** `--pressure-mode implicit` applies an implicit CFL-capped normal-velocity update so high pressure on light fabric stays bounded; direct pressure remains the default and unchanged.
  - **Wind fix:** backward-Euler wind drag keeps light silk stable at high wind; high-wind runaway and collision-grid overflow at extreme coordinates are fixed, and body collision ellipsoids are kept inside the wrap radius.
  - **Regression scene pack:** 8 scenes in `examples/regression/` cover cotton T-shirt, layered wool T-pose, pleated skirt denim, high-wind silk, high-pressure organza implicit, stretchy knit with custom measurements/pose blend, fast/tight silk, and layered per-piece fabric. `muslin regression` checks determinism (FNV-1a 64 hash over nanometre-quantised final positions and counts) and stability bounds over repeated runs.
  - **XPBD evaluated:** optional `--solver xpbd` with compliance and Lagrange multipliers; on the 8-scene pack it was deterministic and stable but about 10% slower overall with higher mean stretch on 6 of 8 scenes, so PBD stays the default (raw numbers in [docs/PERFORMANCE.md](docs/PERFORMANCE.md)).
  - **Tunnelling/stress tests:** fast/tight silk wind and body-penetration checks, plus config parsing/validation tests.

- **Design assistant** (`muslin-core::design`, `sketch`, `sewing`, `fit`, `patch`, `pipeline`):
  - **Prompt to pattern:** deterministic grammar with synonyms for garment type (T-shirt, shirt, dress A-line/fitted, skirt straight/A-line/pleated, trousers, hoodie, jacket, coat), length, fit, sleeves, neckline, collar, pleats, fabric, and colour. It prints what it understood (prompt/inferred/spec per field), assumptions, and unrecognised words; prompts without a supported garment are rejected. Structured garment specs can be passed instead through CLI `--spec` or MCP `design_from_spec`.
  - **Sketch to pattern:** SVG paths/shapes and PNG rasters (built-in decoder, threshold + Sobel edge detection, contour following, simplification, cubic Bezier fitting) become a closed validated piece scaled to 560 mm by default, with a mirrored back piece and sewing proposal. Samples: `examples/sketch-dress.svg` and `examples/sketch-dress.png`. How to draw one: [docs/AI.md](docs/AI.md).
  - **Review gate and sewing plan:** label/side/length seam matching with armhole-cap, side, shoulder, underarm, outseam and leg-tube rules, a length-mismatch report, unpaired seams and open edges listed separately. CLI previews by default and requires `--accept`/`--apply`; the editor shows a Design assistant draft panel with **Accept and simulate**, **Edit first**, and **Discard**; MCP keeps drafts separate until `accept_design`.
  - **Validation and repair:** every draft, accepted pattern, and iteration candidate runs core validation; invalid pieces or references are dropped and recorded, never emitted.
  - **Simulate, critique, retry:** measures cloth strain (mean/max), body penetration and gap, same-piece collision pairs, stitch gap, ground contact, and silhouette coverage; scores 0-100; adjusts ease (0..420 mm) and length scale (0.75..1.35) with a recorded reason; default 2 retries (max 4), keeps the best score (ties keep the earlier run), and records every iteration. Fit scoring is a transparent heuristic, not a tailoring standard.
  - **End to end:** `muslin design-to-mesh` / MCP `simulate_design` + `export_mesh` / the editor panel produce validated pattern, simulation, report, SVG preview, triangle OBJ, retopo OBJ with UVs, glTF, and GLB (plus animation cache with frames).
- **CLI, MCP, and editor parity:** v0.5.0 adds `muslin regression`, simulate flags for measurements/pose blend/per-piece fabric/pressure mode/solver, MCP `run_regression` (21 tools total) and matching `run_simulation` arguments, and editor/headless controls. v0.4.0 design tools (`muslin design`, `sketch`, `sewing-proposal`, `design-to-mesh`, 7 MCP tools, Design assistant panel) remain.
- **All v0.3.0 features remain:** spatial-hash self-collision with layer ordering and cloth friction, eight fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L and four poses, glTF/GLB/OBJ-frame/animation-cache/retopo+UV exports, layered showcase, and the physics inspector (now extended by the v0.5.0 controls above).
- **Docs and examples:** [docs/AI.md](docs/AI.md) covers the v0.4.0 design assistant; [examples/README.md](examples/README.md) documents prompt, sketch, spec, regression, and editor-depth runs; `examples/pleated-skirt.muslin` and the `examples/regression/` pack are shipped; new v0.5.0 showcase images are in `assets/showcase/`.
- **Tests:** v0.5 adds implicit pressure, per-piece fabric, XPBD finiteness, fast/tight wind silt tunnelling/body checks, seam report, regression determinism, CLI/MCP measurement/pose/fabric/pressure/solver/regression tests, and app tests for export formats, tack/pleat drag edits, settings-to-config mapping, and all six exports; all earlier v0.1-v0.4 tests remain.

## What the assistant and UI cannot do in v1.9.0

- **Grading is proportional, not a factory rule book.** One rule per size scales the whole pattern about each piece's bounding-box centre (X by bust ratio, Y by back-length ratio); it does not move individual grade points, shoulder slopes, or dart tips independently, and it does not draft new pattern shapes per size. The measurement table is one consistent body chart in centimetres; it is not a regional standard.
- **Motion import is BVH and ASCII FBX animation only.** Binary FBX is rejected with a clear error. FBX Euler order XYZ only; animation curves are resampled onto a common key grid; retargeting maps source joint names to the generated 13-joint rig by name heuristics, not to arbitrary skeletons. Imported clips are rig clips for export and timeline preview; they do not drive cloth simulation or imported avatars.
- **Pattern SVG/DXF export carries Muslin metadata.** Other tools see ordinary vector geometry, but full round-trip (sewing, exact cubics, dart and pleat fields) depends on the embedded JSON metadata or Muslin's class/layer conventions. External files with notches or seam allowance are not parsed.
- **What remains open from v1.8.0:** layer settings and body motion stay app/sim settings, not `.muslin`; live input is headless and Xvfb-based, not a hardware-mouse or window-manager test; hardware GPU and macOS/Windows smoke checks remain open.

## What the assistant and UI cannot do in v1.8.0

- **Pattern import is simple geometry with greedy edge matching.** SVG accepts paths, polygons/polylines, lines, circles, and rects with mm user units from the viewBox width; DXF accepts ASCII lines, circles, and closed lwpolylines with `$INSUNITS` conversion. Holes are stored as closed `InternalLineKind::Hole` cut lines and drawn, not cut out of the cloth mesh. Matching edges become seam lines within 0.5 mm greedily; there is no grading, notches, or seam-allowance parsing.
- **Layer settings and body motion are simulation and app settings.** Per-layer fabric and pressure live in `SimConfig.layer_settings` and the editor settings, not in `.muslin`. Built-in walk/turn cycles are procedural transforms on the parametric rig and cannot drive an imported avatar. Motion tests use short 45-step runs and keep stitch gaps at millimetre scale (turn max 3.80 mm at the tested spacing).
- **Self-collision gain is small and scene-specific.** The compact spatial hash measured -5.5 ms (-2.5%) on `pressure_layers_3` with unchanged reference hashes; other scenes are within run-to-run noise.

## What the assistant and UI cannot do in v1.7.0
Say it plainly; use the CLI or MCP for what the UI lacks, and edit drafts before relying on them:

- **Trims are simplified rigid bodies, not full rigid-body dynamics.** Rigid trim bodies integrate gravity, a tether spring, triangle collision/friction, and cloth push-out per step; they do not use a full constraint solver, jointed cloth contacts, or per-tooth collision between adjacent teeth. Zipper opening is a per-tooth state driven by slider position, not a tearable zipper tape.
- **Rig editing acts on the generated rig and result JSON.** The Rig panel edits joints, IK handles, clips, and retargeting on the generated 13-joint skeleton; it does not paint skin weights, edit keyframes, create arbitrary skeletons, or retarget between unrelated skeletons without matching joint names. IK is CCD against handle targets, not a physics-based solver.
- **Live Xvfb input was tested through xdotool, not a hardware mouse or window manager.** The live check ran without a window manager; window focus was set explicitly with X11 calls. Menu/dialog keyboard navigation, multi-touch, drag-and-drop, and resizing were not exercised.

- **It is not a neural model or LLM.** It is a rule-based grammar plus parametric blocks; arbitrary prose is rejected or falls back to defaults with ignored words listed. It cannot invent new garment types.
- **The generated blocks are simple garment studies**, not tailored production patterns: no built-in dart drafting, grading, lining, closures, pockets, or fitted sleeve shaping (you can add full darts to any piece after the draft). The prompt skirt pools at the floor and the sketch dress wraps as a simple poncho-like block (see the showcase images).
- **Sketch tracing is geometric and single-contour.** It does not interpret sleeves, darts, seams, pockets, or multiple pieces; PNG needs a plain background and one dark silhouette/outline; the back piece is a mirror.
- **Sewing matching is a greedy label/side/length heuristic.** Arbitrary seam names are reported as unpaired, not guessed.
- **Fit critique is a heuristic.** The score weights and thresholds are not validated fit standards, the loop changes only ease and length, and the collision metric is a particle-pair proxy. On the tested prompt skirt it stops at 74.3/100 because mean strain is 2.14% against a 2% target.
- **The Design panel reviews a draft and relies on the canvas tools after Edit first**; there are no form editors for parsed spec fields.
- **Some physics controls remain narrower in the app than in the CLI/MCP:** wind direction is an azimuth slider (no vertical component or numeric vector), gust frequency is not in the UI, pressure piece selection is all or selected piece (not an arbitrary list), and frame exports use the frames captured by the app's simulation. Seam mismatch labels are hidden when the 2D canvas is narrower than 700 px; no multi-select or copy/paste.
- **Implicit pressure is a CFL-capped velocity update**, not a closed-volume gas model. Direct pressure is still the default and can destabilise high pressure on light fabric.
- **XPBD is an opt-in evaluation path** with one compliance mapping; PBD remains the default and is recommended. Regression hashes are deterministic on one machine/build, not a cross-architecture bit-equality guarantee. The fast/tight scene is a stress test, not continuous collision detection.
- **Retopology is linear, not field-aligned.** v1.3.0 writes all-quad output with an optional QEM quad budget, but it does not create edge loops, curvature-aligned quad flow, or a hard face-count guarantee; seam-pinned boundaries can keep the count above the budget. Seam-aware UVs, QEM decimation, and uniform remesh remain available at export, and glTF/GLB carry per-fabric PBR factors and sheen but no textures.
- **Windowed rendering is verified; live pointer interaction is not.** v1.2.0 captured the running editor window in both themes under Xvfb on llvmpipe, which proves the window opens, renders the full UI, and switches themes. v1.3.0 adds headless captures of the dart state, sewing timing with timeline cue markers, and retopo export modal in `assets/showcase/v13-*`, plus Rust tests for dart handle drags, edits, timing, pin/tack release, retopo, and MTL/PNG writing. A human has not clicked through pointer drags (including the new dart handles), typed into intake/timing fields, used keyboard shortcuts, clicked modal buttons, or clicked the Settings theme control in a live session. Settings persistence uses `~/.muslin/ui-theme` and was not tested through a real click in this VM.
- **Primer is a native port, with font stand-ins.** Primer React cannot be embedded in egui, so egui built-ins are styled through Primer visuals and the key components are custom widgets. egui cannot query OS font stacks; bundled Inter and JetBrains Mono stand in for Primer's Mona Sans/system sans and monospace stacks. The 3D viewport scene keeps the renderer's studio lighting and background in both themes; surrounding chrome, overlays, and canvas switch with the theme. The SVG software preview and 3D studio render output are not restyled.
- **The 3D studio materials are procedural shader patterns**, not scan-accurate textures or measured BRDFs; there is no HDRI/image-based lighting and no external texture assets. glTF/GLB and FBX export write material factors only; OBJ writes a `.mtl` sidecar with fabric colours, scalar factors, and generated procedural diffuse/roughness PNG maps (not measured scan textures).
- **FBX is ASCII 7.4 only.** Muslin writes and reads its documented ASCII subset (mesh, normals, UVs, per-piece groups, material factors); binary FBX, FBX animation/skinning/textures, and general FBX files are not supported. Blender 4.2.9 rejects ASCII FBX, so use glTF/GLB or OBJ for Blender.
- **Seam-aware UVs reduce mean distortion on the test scenes**, but max stretch can be higher than the legacy shelf layout on one island; `--uv-mode shelf` remains available. Decimation preserves seam edges exactly and keeps boundaries as boundaries, but boundary edge count can decrease and the requested triangle target is not guaranteed under seam/boundary constraints. glTF/GLB animation is omitted when decimation/remesh changes topology.
- **Camera presets are fixed bookmarks** (front/back/side/three-quarter); user-saved bookmarks are not implemented. Fit uses the last simulation result's cloth bounds. Turntable output is a PNG frame sequence, not a video/GIF encoder. Overlays are render-only and not exported; collision points are sampled from the final result.
- **Windowed camera dragging and live pointer/modal interaction were not manually tested** in the cloud VM; v1.2.0 verified windowed rendering under Xvfb, and interaction verification used headless screenshots with real UI state plus Rust tests of the settings/camera mapping. Performance numbers are wall times on one cloud VM with llvmpipe; no windowed FPS or hardware GPU claim is made.
- **Core-loop gaps:** there are no partial or `no` rows left in v1.3.0. Remaining limits: darts are straight and dart transfer is CLI/MCP only; retopology is linear and its budget can stay above target under seam constraints; **auto-fit is uniform resizing**, not point-level tailoring (cannot show fit pressure maps, and its score is the same heuristic as v0.4.0); **sewing** has stage scheduling plus explicit start/release steps, but no per-seam ramp or stitch tension control, and batch has no `set_sewing_timing` command. Live pointer interaction with the new dart handles/timing fields, Stage −/+ and Auto-fit controls was not tested in the cloud VM; window rendering was verified under Xvfb in v1.2.0. See [docs/MATRIX.md](docs/MATRIX.md).

## What the assistant and UI cannot do in v1.6.0

- **Trims collide by projection, not rigid bodies.** Each trim vertex follows one cloth triangle through barycentric weights and a local offset; button spheres and zipper capsules push non-owning cloth particles out with a 0.4 mm margin, but trims have no mass or collision response. Buttonholes and fastening project the button particle to the hole; zipper opening changes rest gap at open stations. Piping follows the sampled edge polyline. Trim material selects a fabric preset's rendered material; it does not change the cloth solver.
- **Blocks are simplified fixed charts and role-based sewing.** The 15 blocks use one fixed measurement chart per size (no grading rules, ease inputs, or custom measurements) and insert full front/back panels. `sew_block` maps sleeve cap/underarm seams to armholes/underarms or generic side/shoulder seams; it is not an arbitrary seam-pairing editor. The `ensemble` template includes a sleeve sewn into the armhole with three relations. Inserted blocks are normal pieces after insertion, so all existing edit tools apply.
- **Box and knife pleats are construction folds, not permanent press.** They add rest offsets, lifts, and crease constraints, so they open and relax with the solver; there is no steam/heat setting, tack stitches along the fold, or pleat-specific collision.
- **Rigging is generated and baked.** The 13-joint humanoid skeleton is fitted to garment bounds with two-joint inverse-square weights; `walk` and `turn` are baked clips. There is no rig editor, IK, retargeting, or manual skin painting, and rig export is omitted when the mesh is decimated/remeshed.
- **Benchmarks are one process on one VM.** `muslin bench` reports real measured wall/CPU/peak RSS with the VM hostname and CPU count; CPU ticks are 100 Hz quantized, peak RSS is a process high-water mark, and no hardware GPU or competitor comparison is claimed.
- **Live mouse interaction in this release** was checked with headless egui pointer events (Unfasten click, zipper slider drag, Sew block click) because the cloud VM has no X server, Xvfb, or xdotool; a live physical mouse session, combo popups, and typing were not exercised by hand.

## Quick start

Requirements: a stable Rust toolchain (tested with `rustc 1.100.1`). The core, CLI, and MCP server need no GPU or display. The editor and `render-3d` need a Vulkan-capable graphics stack; on Linux without a GPU, install Mesa's lavapipe (`mesa-vulkan-drivers`) and the Vulkan loader (`libvulkan1`). A desktop session also needs the usual X11 or Wayland libraries.

```sh
git clone https://github.com/opencodepers/muslin.git
cd muslin
cargo build --release --locked -p muslin-cli -p muslin-app
./target/release/muslin --version
./target/release/muslin-editor --help
```

Release archives for v1.8.0 are on the [Releases page](https://github.com/opencodepers/muslin/releases/tag/v1.8.0). They contain `muslin`, `muslin-editor`, `README.md`, `LICENSE`, and the `examples/` folder: `tshirt.muslin`, `layered.muslin`, `pleated-skirt.muslin`, `sketch-dress.svg`, `sketch-dress.png`, `pleated-skirt.spec.json`, `patterns/muslin_sample_tee.svg` and `.dxf`, and the `regression/` scene pack with its README.

### Primer UI and theme selection (v1.2.0)

```sh
# Choose a theme for one run; omit --theme to follow the OS, or use the saved Settings pick.
./target/release/muslin-editor --theme light
./target/release/muslin-editor --theme dark
./target/release/muslin-editor --screenshot dark.png --theme dark --width 1600 --height 1000 --ui-demo settings

# The saved preference lives in ~/.muslin/ui-theme (System, light, or dark).
# Settings -> Theme is a System / Light / Dark segmented control that applies immediately.
```

The token tables and component rules are in [docs/BRAND.md](docs/BRAND.md); the Xvfb capture recipe and new timings are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md); decisions D-65 to D-67 are in [docs/DECISIONS.md](docs/DECISIONS.md).

### Sewing order and auto-fit from the CLI and editor (v1.1.0)

```sh
# Set sewing stages: body seams first (stage 0), then shoulders (stage 1), then sleeves (stage 2).
./target/release/muslin new tshirt.muslin --template tshirt
./target/release/muslin set-sewing-stage tshirt.muslin --id shoulder-left --stage 1
./target/release/muslin set-sewing-stage tshirt.muslin --id sleeve-right-underarm --stage 2
./target/release/muslin simulate tshirt.muslin --avatar --steps 120 --spacing 30 --sewing-ramp-steps 100 \
  --save-result staged.sim.json

# Auto-fit an existing pattern: baseline plus up to 2 resized candidates, keeps the best fit score.
./target/release/muslin auto-fit tshirt.muslin --max-iterations 2 --steps 80 --spacing 45 \
  --fabric cotton-poplin --output fitted.muslin --result fitted.sim.json --report fitted.report.json

# The same loop in batch, and the editor's real headless auto-fit state.
./target/release/muslin batch <<< 'new tshirt.muslin template=tshirt
set_sewing_stage id=shoulder-left stage=1
simulate avatar=true steps=60 spacing=40 sewing_ramp_steps=40'
./target/release/muslin-editor --pattern tshirt.muslin --mode studio --ui-demo auto-fit --steps 30 \
  --screenshot auto-fit.png
```

Fit is uniform width ease about X = 0 and length scaling about the Y origin; see [docs/AI.md](docs/AI.md) for the critique metrics and [docs/SPEC.md](docs/SPEC.md) section 18 for the stage activation formula.

### Core loop from the CLI and headless editor (v1.0.0)

```sh
# Run the whole loop: draft, edit, validate, library save/open, avatar + pose,
# simulate, retopo/decimate, render, batch, and headless editor states.
./scripts/core-loop.sh /tmp/muslin-core-loop

# Or drive it a step at a time.
./target/release/muslin new tshirt.muslin --template tshirt --name "Core loop tee"
./target/release/muslin set-segment tshirt.muslin --piece front --segment bottom --kind cubic
./target/release/muslin set-point tshirt.muslin --piece front --segment bottom --field c1 --x=-320 --y 40
./target/release/muslin validate tshirt.muslin
./target/release/muslin library save tshirt.muslin --name "Core loop tee"
./target/release/muslin library list
./target/release/muslin simulate tshirt.muslin --avatar --steps 20 --spacing 60 --iterations 6 \
  --height-cm 172 --chest-cm 92 --waist-cm 74 --hip-cm 98 --pose-blend a-pose:t-pose:0.2 \
  --piece-fabric front=denim --piece-fabric back=knit-jersey --pressure 10 --pressure-mode implicit \
  --save-result core.sim.json --obj core.obj --fbx core.fbx --glb core.glb --mesh-report core.report.json
./target/release/muslin export core.sim.json --obj-retopo core.retopo.obj --decimate 150
./target/release/muslin render-3d core.sim.json --png core.png --width 640 --height 800 \
  --camera-preset three-quarter --fabric denim --lighting studio --background clean
./target/release/muslin-editor --screenshot validation.png --mode 2d --pattern tshirt.muslin --ui-demo validation
```

Recorded output and the MCP path are in [docs/CORE_LOOP.md](docs/CORE_LOOP.md). The task matrix is in [docs/MATRIX.md](docs/MATRIX.md).

### Solver hardening and editor depth from the CLI (v0.5.0)

```sh
# Run the 8-scene regression pack twice per scene (deterministic hash + stability).
./target/release/muslin regression --dir examples/regression --runs 2

# Custom measurements, pose blend, implicit pressure, per-piece fabric, optional XPBD.
./target/release/muslin simulate examples/tshirt.muslin --avatar --fabric organza \
  --steps 40 --spacing 35 --iterations 8 --pressure 6000 --pressure-mode implicit \
  --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --summary measurements.json
./target/release/muslin simulate examples/layered.muslin --avatar --steps 30 --spacing 40 \
  --fabric wool --piece-fabric shirt_front=silk --piece-fabric shirt_back=silk \
  --piece-fabric skirt_front=denim --piece-fabric skirt_back=denim --solver xpbd

# Headless editor demos and multi-format export (no display server).
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d \
  --ui-demo mismatch --steps 10 --screenshot seam-mismatch.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo measurements --height-cm 182 --chest-cm 104 --waist-cm 88 --hip-cm 106 \
  --pose-blend a-pose:t-pose:0.45 --steps 20 --screenshot measurements.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 3d \
  --ui-demo export-dialog --steps 20 --screenshot export-dialog.png
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode 2d --steps 8 \
  --export-format glb --export-out editor.glb --screenshot export-state.png
```

Implicit pressure is a CFL-capped velocity update (not a closed-volume gas law); see [docs/DECISIONS.md](docs/DECISIONS.md#d-41-implicit-pressure-is-a-velocity-limited-cfl-cap-not-a-gas-law). PBD stays the default after the XPBD evaluation; raw per-scene timings are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

### 3D studio from the CLI (v0.6.0)

```sh
# Simulate the T-shirt, then render a clean studio showcase image.
./target/release/muslin simulate examples/tshirt.muslin --avatar --steps 120 \
  --spacing 30 --iterations 10 --fabric denim --save-result tshirt.sim.json
./target/release/muslin render-3d tshirt.sim.json --png studio-clean.png \
  --width 900 --height 900 --camera-preset three-quarter --lighting studio \
  --background clean --floor-style plain --fabric denim

# Material previews (procedural WGSL patterns; no image assets).
./target/release/muslin render-3d tshirt.sim.json --png material-leather.png \
  --width 700 --height 700 --camera-preset three-quarter --distance 2.1 \
  --target-y 1.15 --lighting studio --background clean --floor-style plain --fabric leather

# Inspection overlays: selection, seams, pins, tacks, collision, wireframe, measurements.
./target/release/muslin render-3d tshirt.sim.json --png overlays.png \
  --width 900 --height 900 --camera-preset front --overlay all --selected-piece 0

# Orthographic fit-to-garment and a 12-frame turntable.
./target/release/muslin render-3d tshirt.sim.json --png ortho.png \
  --camera-preset side --ortho --fit --lighting neutral --background neutral --floor-style plain
./target/release/muslin render-3d tshirt.sim.json --png turn.png \
  --width 700 --height 700 --camera-preset three-quarter --lighting studio \
  --background neutral --floor-style grid --turntable 12 --turntable-dir turn --turntable-prefix frame

# Headless editor studio state with all overlays and the Studio inspector visible.
./target/release/muslin-editor --pattern examples/tshirt.muslin --mode studio \
  --ui-demo studio-overlays --steps 30 --fabric denim --screenshot studio-panel.png
```

### Design from a prompt or sketch (v0.4.0)

```sh
# Preview what the offline design assistant understood; nothing is written.
./target/release/muslin design "pleated midi skirt in denim"

# Full flow with the default fit loop: prompt -> validated pattern -> sewing ->
# avatar simulation -> critique/retry -> retopo + UVs -> glTF/GLB/OBJ.
./target/release/muslin design-to-mesh "pleated midi skirt in denim" --out-dir skirt-flow --accept

# Same flow from the shipped PNG sketch or structured spec.
./target/release/muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir dress-flow --accept
./target/release/muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir spec-flow --accept

# Review a draft manually and accept it as a pattern.
./target/release/muslin sketch examples/sketch-dress.svg -o dress.muslin --accept
./target/release/muslin sewing-proposal dress.muslin
```

Outputs land in the `--out-dir`: `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj`, `mesh.gltf`, `mesh.glb` (and `animation.json` with `--frames`). No network or API key is used. See [docs/AI.md](docs/AI.md) for what it does and cannot do.

### Layered outfit showcase from the CLI

```sh
# Simulate the layered outfit with wind, jacket pressure, and frames, and write every export
./target/release/muslin simulate examples/layered.muslin --avatar \
  --steps 90 --spacing 35 --substeps 2 --iterations 8 \
  --fabric cotton-poplin --wind-speed 4 --wind-direction 1,0,0.2 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back \
  --body-size m --body-pose a-pose --frames 15 \
  --save-result layered.sim.json --summary layered.summary.json \
  --obj-retopo layered.retopo.obj --gltf layered.gltf --glb layered.glb \
  --obj-frames frames --animation-cache layered.cache.json

# Render the wgpu viewport headlessly (no display server)
./target/release/muslin render-3d layered.sim.json --png layered.png \
  --width 1200 --height 1500 --yaw 26 --pitch 8

# Re-export any format later from the saved result
./target/release/muslin export layered.sim.json --glb layered.glb \
  --obj-retopo layered.retopo.obj --obj-frames-dir frames \
  --animation-cache layered.cache.json
```

### T-shirt on the avatar from the CLI

```sh
./target/release/muslin new tshirt.muslin --template tshirt
./target/release/muslin simulate tshirt.muslin --avatar --steps 240 --spacing 25 \
  --iterations 12 --save-result tshirt.sim.json --obj tshirt.obj
./target/release/muslin render-3d tshirt.sim.json --png tshirt.png \
  --width 1200 --height 1500 --yaw 24 --pitch 7 --distance 3.55
```

### Open the desktop app

```sh
./target/release/muslin-editor
./target/release/muslin-editor examples/layered.muslin
```

Headless screenshot path (no display server needed; runs the real UI code through offscreen wgpu):

```sh
./target/release/muslin-editor --screenshot editor.png --width 1600 --height 1000 --mode studio
./target/release/muslin-editor --screenshot design-draft.png --width 1600 --height 1000 --mode 2d \
  --design-prompt "pleated midi skirt in denim"
./target/release/muslin-editor --pattern examples/layered.muslin \
  --screenshot layered.png --width 1600 --height 1000 --mode studio --steps 90 \
  --fabric cotton-poplin --wind-speed 4 --wind-gust 2 --wind-direction 78 \
  --pressure 25 --pressure-pieces jacket_front,jacket_back --body-size m --body-pose a-pose
```

Full command and batch reference: [docs/CLI.md](docs/CLI.md).

## Built-in MCP server

`muslin mcp` starts a Model Context Protocol server on stdin/stdout. `--load <pattern.muslin>` preloads a pattern. Example client config:

```json
{
  "mcpServers": {
    "muslin": {
      "command": "/absolute/path/to/muslin",
      "args": ["mcp", "--load", "/absolute/path/to/pattern.muslin"]
    }
  }
}
```

Tools (50): `get_state`, `create_pattern`, `open_pattern`, `import_pattern`, `save_pattern`, `get_pattern`, `add_panel`, `edit_piece`, `add_trim`, `list_trims`, `move_trim`, `remove_trim`, `add_buttonhole`, `list_buttonholes`, `remove_buttonhole`, `fasten_button`, `unfasten_button`, `set_zipper`, `list_blocks`, `insert_block`, `sew_block`, `unsew_block`, `sew_seams`, `unsew_seams`, `list_sewing`, `edit_rig`, `retarget_rig`, `export_rig`, `add_sewing`, `remove_sewing`, `set_sewing_stage`, `set_sewing_timing`, `validate_pattern`, `pattern_library`, `run_simulation`, `auto_fit_pattern`, `export_obj`, `export_mesh`, `import_mesh`, `render_preview`, `render_viewport`, `design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design`, `run_regression`, `search_fabrics`.

The server supports protocol versions `2025-06-18`, `2025-03-26`, and `2024-11-05` (newline-delimited JSON-RPC 2.0, one message per line). See [docs/MCP.md](docs/MCP.md) for tool schemas, error behavior, and examples.

## Measured on this machine

v1.8.0 benchmark measured on host **`k11fifbu5e`** (2 logical CPUs, AMD Ryzen 7 3800X 8-Core Processor, linux x86_64, release build, 5 runs, `muslin bench`): `tshirt_avatar_60` **177.8 ms wall / 180.0 ms CPU / 8.6 MiB peak RSS** (1410 particles); `layered_outfit_avatar_40` **140.7 ms / 140.0 ms / 8.8 MiB** (1644 particles); `ensemble_trims_avatar_60` **596.8 ms / 600.0 ms / 8.9 MiB** (1282 particles); `stack_three_layer_flat_60` **61.2 ms / 60.2 ms / 8.9 MiB** (810 particles); `pressure_layers_1/2/3` **72.7 / 146.9 / 218.0 ms** wall (772 / 1544 / 2316 particles); `motion_still/walk/turn_45` **52.4 / 52.4 / 52.9 ms** wall (585 particles). Same-VM before/after for the compact self-collision spatial hash on `pressure_layers_3`: 223.5 ms (legacy, 3 runs) -> 218.0 ms (5 runs), -5.5 ms (-2.5%). Import time on the same VM (release CLI, median of 10 runs): SVG 0.069 ms, DXF 0.048 ms. CPU is `/proc/self/stat` 100 Hz ticks; peak RSS is `/proc/self/status` VmHWM. Report JSON: `docs/benchmarks/v1.8.0.json`; commands and caveats are in [docs/PERFORMANCE.md](docs/PERFORMANCE.md). v1.7.0 benchmark numbers were measured on other VMs and are not compared as speedups.


These are local numbers from small runs, not a benchmark or a cross-machine claim. v1.3.0 numbers were measured on **2026-12-20** on the same **Freebuff cloud VM, host `67qoucsytw`** as v1.1.0 and v1.2.0 (Ubuntu 24.04.5, Linux 7.0.0-38-generic x86_64): an Intel Xeon E-2386G with **2 exposed vCPUs**, **3.8 GiB RAM**, Rust 1.100.1, **release profile** (`lto = "thin"`, `codegen-units = 1`, `strip = true`), and **llvmpipe (llvmpipe 17.0.6, 256 bits) software Vulkan** because no GPU is exposed. Each workload ran three times; wall time includes process startup, simulation where applicable, rendering, and PNG encoding. v1.2.0 numbers were measured on the same VM before the v1.3 features, so differences are standalone numbers with no speedup claim; earlier numbers are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

| Measurement (v1.3.0, release profile) | Result |
| --- | --- |
| `muslin export --obj-retopo` all-quad, T-shirt scene (451 source triangles -> 1,353 quads, 1,482 vertices) | 6 ms median (runs 5, 6, 8 ms) |
| `muslin export --obj-retopo --retopo-quads 600` (600 quads, 712 vertices) | 25 ms median (runs 29, 24, 25 ms) |
| `muslin simulate` T-shirt with a full dart, 20 steps, 60 mm, 1 substep, 6 iterations | 9 ms median (runs 9, 9, 10 ms) |
| `muslin simulate` baseline T-shirt, no dart (same flags) | 9 ms median (runs 9, 9, 9 ms; no timing difference claimed at this resolution) |
| `scripts/core-loop.sh` (full loop, 8 editor screenshots, 2 renders) | 9665 ms median (runs 9739, 9650, 9665 ms) |
| Showcase images (v1.3.0, headless llvmpipe, 1600 x 1000) | `v13-dart-light.png` 389,288; `v13-dart-dark.png` 412,983; `v13-sewing-timing-dark.png` 457,806; `v13-timeline-markers-dark.png` 622,031; `v13-export-retopo-light.png` 493,490 bytes |
| Existing v1.2.0, v1.1.0, v1.0.0, and older behaviour | still passes; the v1.2.0 numbers were light 1470 ms, dark 1512 ms, core-loop 9653 ms on the same VM and are kept in [docs/PERFORMANCE.md](docs/PERFORMANCE.md) |

No FPS value is derived from these numbers. Windowed frame rate and hardware GPU rendering were not measured; windowed captures under Xvfb from v1.2.0 prove the window renders in both modes but are not a timing benchmark. See [docs/DECISIONS.md](docs/DECISIONS.md) for D-68 to D-74 and [docs/PERFORMANCE.md](docs/PERFORMANCE.md) for commands, all runs, showcase sizes, and caveats.

## How it fits together

```text
crates/muslin-core   pattern model, SVG/DXF pattern import, layered pressure settings, trims, buttonholes, trim colliders, blocks/sew_block, pleats, rig, bench, validation, templates, design assistant (prompt/sketch/sewing/fit/pipeline), avatar sizes/custom measurements/pose blend, fabrics, meshing, solver (PBD/XPBD, direct/implicit pressure), regression runner, OBJ/SVG/glTF/GLB/retopo/animation-cache export
crates/muslin-render wgpu 3D studio renderer (avatar, cloth, procedural fabric materials, lighting/background/floor presets, camera presets/ortho/fit, overlays, turntable, PNG readback)
crates/muslin-app    muslin-editor binary: egui UI, 2D pattern canvas with seam hints, pin markers, drag handles and readout, 3D studio viewport with Studio inspector/toolbar, worker simulation, timeline, physics/avatar/trim/blocks/export + design assistant + AI Studio (eight real step previews, retopo overlay)
crates/muslin-mcp    stdio MCP server (JSON-RPC 2.0), state, 80 tools, protocol tests
crates/muslin-cli    muslin binary: new, open, design, sketch, generate, generate-sketch, sewing-proposal, design-to-mesh, simulate, auto-fit, export, render, render-3d, regression, bench, export-rig, pattern edits (including trims, buttonholes, blocks, sew-block, set-sewing-stage), batch, mcp
docs/                SPEC, AI, CLI, MCP, FABRIC, ROADMAP, CHANGELOG, DECISIONS, BRAND, PERFORMANCE
examples/            ready-to-run pattern files (tshirt, layered, pleated-skirt, drape, panel), patterns/ SVG and DXF samples, regression scene pack (8 scenes + README), sample sketches, pleated-skirt.spec.json, batch script, MCP config, quickstart
assets/showcase/     real app screenshots and wgpu studio renders, including v1.3.0 dart/timing/retopo UI states, v1.2.0 Primer light/dark window captures and UI states, v0.6 material previews, clean render, overlays, turntable frames, Studio panel, and v0.5 editor depth images
scripts/             release packaging helpers
```

Dependencies are deliberately small: `serde`/`serde_json` for files, `spade` for constrained Delaunay triangulation, `thiserror` in core, `clap` and `anyhow` in the CLI, `wgpu` 24 + `png` + `pollster` in the renderer, and `eframe`/`egui` 0.31 in the app. glTF/GLB and retopology are written by project code without new crates. There is no async runtime.

### Pattern file at a glance

`.muslin` files are pretty-printed JSON in millimetres, with `schema_version: 1`. New fields are optional with defaults, so v0.1/v0.2 files still load:

```json
{
  "schema_version": 1,
  "name": "Layered outfit",
  "units": "mm",
  "pieces": [
    {
      "id": "shirt_front",
      "name": "Shirt front",
      "layer": 0,
      "outline": { "start": [-480.0, 0.0], "segments": ["..."], "closed": true },
      "seam_lines": ["..."],
      "internal_lines": ["..."]
    }
  ],
  "sewing": ["..."],
  "pins": [],
  "tacks": [
    {
      "id": "tack-skirt-front-waist",
      "name": "Skirt front waist tack",
      "piece_a": "skirt_front",
      "at_a": [-240.0, 450.0],
      "target": { "kind": "line", "piece": "shirt_front", "start": [-420.0, 430.0], "end": [-60.0, 430.0] }
    }
  ],
  "pleats": [
    {
      "id": "skirt-front-pleat-1",
      "name": "Skirt front pleat 1",
      "piece": "skirt_front",
      "start": [-390.0, -120.0],
      "end": [-390.0, 430.0],
      "width_mm": 64.0,
      "depth_mm": 28.0
    }
  ]
}
```

The snippet is abridged. The full schema, validation rules, mesh algorithm, solver equations, export formats, and v0.3.0/v0.4.0/v0.5.0/v0.6.0 additions are in [docs/SPEC.md](docs/SPEC.md).

## Roadmap

- **Done, v0.1.0**: foundation, core solver, CLI, MCP server, docs, CI, release pipeline.
- **Done, v0.2.0**: desktop app, 2D pattern editor, 3D wgpu viewport, avatar mannequin and body collision, T-shirt example, sewing UI, timeline playback, headless 3D PNG rendering, real showcase images.
- **Done, v0.3.0**: self-collision, cloth-to-cloth friction, layering, fabric presets, wind/gusts, pressure, tacks, pleats, solver-driven internal lines/darts, avatar S/M/L sizes and poses, glTF/GLB/OBJ frames/animation cache/retopo+UV export, CLI/MCP parity, layered showcase, headless UI for the new physics.
- **Done, v0.4.0**: offline deterministic AI design workflow pulled forward from the old v0.7.0 slot — prompt/spec/sketch to validated pattern, automatic sewing proposal with mismatch report, editor Design assistant review panel, fit critique and ease/length retry loop with recorded iterations, one-command flow to retopo/UV and glTF/GLB/OBJ, 7 new MCP tools, `docs/AI.md`, sample sketch/spec, real showcase renders.
- **Done, v0.5.0**: solver hardening and editor depth — live seam-length hints, custom measurements and pose blend, per-piece fabric overrides, drag-edited tacks/pleats, multi-format UI export, implicit pressure, regression scene pack with deterministic hashes, XPBD evaluation (PBD kept), wind/grid/collider fixes, headless flags and tests.
- **Done, v0.6.0**: 3D studio — procedural fabric material previews, inspection overlays, camera presets with orthographic/focus/fit, studio lighting/background/floor presets, clean renders, turntable frames, measured performance, CLI/MCP/editor parity, real showcase images.
- **Done, v0.7.0**: retopology, UVs, and export — seam-aware UV unwrap with distortion stats and padded atlas, seam/boundary-preserving QEM decimation and uniform remesh with quality reports, ASCII FBX 7.4 export/import, OBJ and mesh JSON import, per-fabric PBR materials with `KHR_materials_sheen` in glTF/GLB, Blender 4.2.9 third-party load check, CLI/batch/MCP parity, real showcase images.
- **Done, v1.0.0**: core loop — task matrix and gap list (29 yes, 3 partial, 1 no), validation with piece/segment highlighting, dirty-state prompt, mm rulers and snapping, pattern library with save-as, layer controls, fit readout, CLI/batch/MCP parity for the full edit loop (MCP 25 tools), core-loop test and script, real showcase images.
- **Done, v1.1.0**: sewing order — sewing relation stages (0..=999) with staged activation in PBD/XPBD, editor Stage field/rows/controls, CLI/batch/MCP parity; auto-fit any pattern — `auto_fit_pattern` reuses the critique/retry loop, editor Auto-fit button with worker and undo, CLI `auto-fit`, MCP `auto_fit_pattern`; matrix 31 yes, 2 partial, 0 no (gap list: darts, retopology); MCP 27 tools; measured v1.1.0 run; real showcase images.
- **Done, v1.3.0**: full two-leg darts (apex/legs/intake, rest-shape wedge closure, Dart tool + drag handles + intake/rotate controls, CLI/MCP add/set/rotate/transfer), all-quad linear QEM + Catmull-Clark retopology with optional quad budget, explicit per-relation sewing start/release timing (CLI/MCP/UI/batch), OBJ `.mtl` material sidecars; matrix 33 yes, 0 partial, 0 no; MCP 28 tools; measured v1.3.0 run; real v1.3 showcase captures.
- **Done, v1.2.0**: GitHub Primer UI — real `@primer/primitives` 11.10.1 light/dark tokens, type scale, 4 px spacing, radii, and control sizes ported to `primer.rs`; every panel, menu, button, input, list, table, tab, toggle, slider, dialog, and modal restyled; 38 real `@primer/octicons` 19.44.0 SVG icons; System/Light/Dark theme setting saved to `~/.muslin/ui-theme` plus CLI `--theme`; real Xvfb + llvmpipe window captures in both modes; brand/UI docs rewritten; matrix unchanged at 31 yes, 2 partial, 0 no.
- **Done, v1.8.0**: real SVG/DXF pattern import (outlines, holes as closed cut lines, grain lines, matching-edge seam lines and sewing relations), layered garments with per-layer fabric and pressure 0..2x and inter-layer collision, walk/turn body motion in CLI/MCP/editor, compact spatial-hash self-collision broad phase with before/after timings on `k11fifbu5e`, finished Primer Pattern import dialog/Layer stack/playback UI in light and dark, real Xvfb + xdotool window drive of the new controls; MCP 50 tools; docs, showcase, and release.
- **Done, v1.7.0**: rigid trim bodies with collision/friction/cloth push-out, per-tooth zipper slider/pull animation, arbitrary seam sewing with CLI/MCP/editor, rig editor with joint editing/IK/retargeting and valid GLB export, live Xvfb+xdotool window drive of Trim/Blocks/Rig, Primer Rig panel and trim controls with Octicon SVGs only, measured benchmark on `rqsekr2v1k`; MCP 49 tools; docs, showcase, and release.
- **Done, v1.6.0**: trim physics and closures (colliders, buttonholes/fastening, opening zippers), sewn blocks, rigging and animation export with skin weights and baked walk/turn clips, benchmark harness with CPU and peak memory, Primer UI for the new controls; MCP 43 tools; docs, showcase, and release.
- **Next, beyond 60%**: collaboration and plugin surfaces, industry interchange, signed/notarised installers, further solver optimisation. See [docs/ROADMAP.md](docs/ROADMAP.md).

Tick boxes and exit criteria are in [docs/ROADMAP.md](docs/ROADMAP.md). The AI reorder is explained in [docs/DECISIONS.md](docs/DECISIONS.md#d-34-v040-pulls-the-ai-workflow-forward-and-renumbers-the-roadmap); v0.5.0 decisions are D-41 to D-46; v0.6.0 decisions are D-47 to D-52; v0.7.0 decisions are D-53 to D-57; v1.0.0 decisions are D-58 to D-61; v1.1.0 decisions are D-62 to D-64; v1.2.0 decisions are D-65 to D-67; v1.3.0 decisions are D-68 to D-72; v1.5.0 decisions are D-81 to D-85; v1.6.0 decisions are D-86 to D-91; v1.7.0 decisions are D-92 to D-97; v1.8.0 decisions are D-98 to D-103.

## Decisions, brand, and status

Choices made without Cudic are recorded in [docs/DECISIONS.md](docs/DECISIONS.md). Since v1.2.0 the interface follows GitHub Primer (light and dark) with real `@primer/primitives` tokens and `@primer/octicons` icons, as documented in [docs/BRAND.md](docs/BRAND.md). The earlier Meridian v1.1 guide was replaced by the Primer port (D-65).

- Changes: [docs/CHANGELOG.md](docs/CHANGELOG.md)
- Core-loop task matrix and gap list: [docs/MATRIX.md](docs/MATRIX.md)
- Core-loop verification and recorded output: [docs/CORE_LOOP.md](docs/CORE_LOOP.md)
- Export/import formats, UVs, decimation, and third-party check: [docs/EXPORT.md](docs/EXPORT.md)
- Design assistant, offline path, and limits: [docs/AI.md](docs/AI.md)
- Fabric values and honesty: [docs/FABRIC.md](docs/FABRIC.md)
- Contributing: [CONTRIBUTING.md](CONTRIBUTING.md)
- License: [MIT](LICENSE), copyright 2026 Cudic (opencodepers)
