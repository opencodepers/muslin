# Muslin design assistant (v0.4.0)

Muslin's design workflow turns a plain-text prompt, a structured garment spec, or an SVG/PNG sketch into a validated pattern, welds it with a proposed sewing plan, simulates it on the avatar, measures the fit, retries with adjusted ease or length, retopologises the result with UVs, and exports glTF, GLB, and OBJ.

This page explains what it is, how to use it from the CLI, MCP, and the editor, what data it touches, and what it cannot do.

## What it is (and what it is not)

- It is an **offline, deterministic design assistant / parametric pattern generator**. It is a rule-based garment-prompt grammar plus a library of parametric block templates, a contour tracer for sketches, a seam-matching heuristic, and a measured fit/retry loop.
- It is **not** a neural network, a language model, or an image-generation model. It does not call an LLM, a cloud API, or any network service. There is no model download, no token cost, and no API key.
- It is deterministic: the same input, options, and binary produce the same pattern, report, and mesh on the same machine.
- Every pattern it emits goes through the same core schema validation as hand-made patterns. Invalid pieces or references are repaired or dropped and the repair is recorded; an invalid pattern is never returned.

## Data handling and the offline path

- **Nothing leaves the machine.** The parser, generator, sketch decoder, sewing matcher, fit critique, and exporter are compiled into `muslin` / `muslin-editor`.
- No network sockets, telemetry, analytics, accounts, update checks, or remote model calls exist in the design path.
- Inputs are text prompts, JSON spec files, and SVG/PNG sketch files on local disk. Outputs are local files in the output directory or path you choose.
- The only optional third-party input is an external MCP agent calling the local `muslin mcp` stdio server, or pasting a JSON spec into `design --spec`. The agent chooses what it sends; Muslin itself still makes no network calls.
- There is no cost per design. Cost is local CPU time; measured timings are in [PERFORMANCE.md](PERFORMANCE.md).
- The manual path remains available: `muslin new`, the pattern editing commands, the 2D editor, and the existing simulation/export commands do not depend on the design assistant. You can edit any generated pattern by hand, from the CLI, or in the app.

## 1. Prompt to pattern

```sh
muslin design "pleated midi skirt in denim"
muslin design "fitted sleeveless mini dress in black silk" --json
muslin design "oversized hooded sweatshirt in charcoal wool" -o hoodie.muslin --accept
```

Without `--accept`, `muslin design` prints a preview (what was understood, the pattern summary, the sewing plan, and any mismatches) and writes nothing. With `--accept`, it writes the validated pattern to `-o`/`--output` (default `design.muslin`); `--force` allows overwriting. `--json` prints the full draft as JSON.

### What is parsed

The parser normalises the prompt, matches a small grammar with synonyms, and records each field's value and whether it was read from the prompt, inferred from a related word, or filled with a default. Unrecognised words are listed as ignored rather than silently discarded.

| Field | Supported values and synonyms (not exhaustive) | Default when not stated |
| --- | --- | --- |
| Garment | T-shirt (`tshirt`, `tee`), shirt (`shirt`, `blouse`, `button-up`), dress (`dress`, `frock`, `gown`), skirt (`skirt`), trousers (`trousers`, `pants`, `jeans`, `slacks`), hoodie (`hoodie`, `hooded`, `fleece`, `sweatshirt`), jacket (`jacket`, `blazer`, `bomber`), coat (`coat`, `overcoat`, `parka`) | Required. A prompt with no supported garment is rejected with an error. |
| Length | `cropped`, `waist`, `hip`, `short`/`mini`, `knee`, `midi`/`mid-calf`, `long`, `ankle`, `maxi`/`floor` | Garment-specific sensible default (for example hip for tops, knee for skirts, midi for dresses) |
| Fit | `fitted`/`slim`/`tight`/`bodycon`, `regular`, `straight`/`pencil`/`column`, `relaxed`, `oversized`/`baggy`/`loose`, A-line (`a-line`/`aline`/`flared`), `pleated` | Regular, or A-line/pleated where the garment or another word implies it |
| Sleeves | `sleeveless`/`tank`/`vest`, `short`, `elbow`, three-quarter (`3/4`), `long`/`full` | Short for tops and dresses; sleeveless for skirts and trousers |
| Neckline | `crew`, `v-neck`, `scoop`, `boat`, `square`, `mock`, `halter`, `off-shoulder` | Crew for tops/dresses; not applicable for skirts/trousers |
| Collar | `none`, `shirt`/`button-down`, `stand`/`mandarin`, `lapel`/`notch`, `hood` | None, or shirt/lapel/hood when implied by garment or hoodie |
| Pleats | `pleated`, a number with `pleat`/`pleats` (for example `8 pleats`), otherwise 0; pleated skirt defaults to 8 | 0 |
| Fabric | `cotton`/`poplin`/`cotton poplin`, `denim`/`jeans`, `silk`/`satin`, `jersey`/`knit`/`cotton jersey`/`t-shirt`, `wool`/`tweed`, `leather`/`suede`, `organza`/`tulle`, `neoprene`/`scuba` | Knit jersey for T-shirt/hoodie, cotton poplin for shirt/dress/skirt, wool for jacket/coat, denim for trousers |
| Colour | Named colours with synonyms, stored as one of `white` (`white`/`ivory`/`cream`/`off-white`), `black`, `charcoal`, `grey`/`gray`, `navy`, `indigo`, `blue` (`blue`/`sky blue`/`royal blue`/`cobalt`/`azure`), `teal`, `green` (`green`/`emerald`/`forest`), `olive`/`khaki`, `yellow` (`yellow`/`gold`/`mustard`), `orange` (`orange`/`rust`/`terracotta`), `burgundy`/`maroon`, `red`, `pink`, `purple`/`lavender`/`lilac`, `brown`, `beige`/`tan`/`camel` | Fabric-specific, for example `indigo` for denim |

The output starts with `Understood: ...` plus one line per field and any assumptions or ignored words. For example, `pleated midi skirt in denim` is understood as an 8-pleat midi skirt in indigo denim with sleeveless/no-neckline/no-collar defaults.

### Parametric blocks and validation

- Supported families: T-shirt, shirt, dress (A-line and fitted), skirt (straight, A-line, pleated), trousers, hoodie, jacket, and coat. Each family builds front/back body pieces from the measured avatar block plus garment-specific pieces (sleeves for tops and dresses, legs for trousers, hood/collar/lapel where requested).
- Pleats are added as solver fold lines and pleat records on the body pieces.
- The spec is sanitised first (pleat counts clamped, ease and length scale clamped to supported ranges, irrelevant fields cleared for skirts/trousers), then the pattern is built, then `repair_and_validate` checks every piece and sewing reference against the core schema. If a generated piece or reference is invalid, the repair drops it and records the reason in `validation.repairs` / `repairs`.
- A draft is a review object: source, parsed spec, understanding fields, validated pattern, sewing plan, validation report, and repairs.

### Structured specs (MCP and CLI)

External agents can skip the prompt grammar and pass a structured `GarmentSpec` instead, through MCP `design_from_spec` or CLI `design --spec file.json` / `design-to-mesh --spec file.json`. The JSON object rejects unknown fields and accepts:

```json
{
  "garment": "skirt",
  "length": "midi",
  "fit": "pleated",
  "pleats": 8,
  "fabric": "denim",
  "colour": "indigo",
  "ease_mm": 150.0,
  "length_scale": 1.0,
  "sleeves": "sleeveless",
  "neckline": "not_applicable",
  "collar": "none"
}
```

Serde ids are `snake_case`: garments `tshirt`, `shirt`, `dress`, `skirt`, `trousers`, `hoodie`, `jacket`, `coat`; fits `fitted`, `regular`, `straight`, `relaxed`, `oversized`, `aline`, `pleated`; lengths `cropped`, `waist`, `hip`, `short`, `knee`, `midi`, `long`, `ankle`, `maxi`; sleeves `sleeveless`, `short`, `elbow`, `three_quarter`, `long`; necklines `not_applicable`, `crew`, `v_neck`, `scoop`, `boat`, `square`, `mock`, `halter`; collars `none`, `shirt`, `stand`, `lapel`, `hood`; fabrics `cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`. Omitted fields use the defaults above. A ready-to-run example is [examples/pleated-skirt.spec.json](../examples/pleated-skirt.spec.json).

## 2. Sketch to pattern

```sh
muslin sketch examples/sketch-dress.png
muslin sketch examples/sketch-dress.svg -o dress.muslin --accept
muslin sketch my-sketch.png --target-mm 620 --no-back --json
```

- **SVG input:** reads `path`, `polygon`, `polyline`, `rect`, `circle`, and `ellipse` elements (including SVG path commands such as M/L/H/V/C/S/Q/T and relative forms). A single full-canvas background rectangle is ignored. Multiple subpaths are combined; the largest closed loop becomes the outline.
- **PNG input:** uses a built-in PNG decoder (no image crate dependency) with zlib inflate, then thresholding and Sobel edge detection with contour following along boundary edges. The largest enclosed loop is kept. The background must be plain and the garment silhouette must be a single closed shape.
- **Outline:** traced points are simplified (Ramer–Douglas–Peucker) and fitted with cubic Bezier curves using a Catmull–Rom style tangent fit, then closed into a pattern piece. The trace report gives source size, contour/simplified point counts, cubic and line segment counts, closed flag, area and bounding dimensions in millimetres.
- **Back piece:** when it makes sense, a second piece is proposed by mirroring the front outline, rotating it at its lowest-left vertex so seam lengths match, and adding sewing relations between matching front/back edges (side seams; waist/hem stay open). `--no-back` disables it. The trace report says whether a back piece was proposed.
- **Scaling:** the longest sketch side scales to `--target-mm` (default 560 mm; MCP `target_mm`).
- Drafts are validated and repaired by the same `repair_and_validate` path; preview is the default, `--accept` is required to save.

### How to make a sketch that traces well

1. Draw one closed garment silhouette (front or a single piece) in black or a dark colour on a plain white background, filling the canvas with a small margin.
2. Do not add text, labels, dimension lines, hatching, or multiple disconnected shapes. One connected silhouette gives the cleanest trace.
3. For SVG, one closed `<path>` (or polygon) is best; keep coordinates in the viewBox. For PNG, export at a reasonable resolution (for example 300 x 500 to 1200 x 1600) with hard anti-aliased edges and no drop shadow.
4. Run `muslin sketch file` first to read the trace report, then `--accept -o file.muslin` and edit in the app or CLI if needed.

The shipped samples are [examples/sketch-dress.svg](../examples/sketch-dress.svg) (a single closed SVG path on a white background) and [examples/sketch-dress.png](../examples/sketch-dress.png) (300 x 500 filled silhouette, 946 bytes). Both are traced by the test suite and produce a two-piece dress block with a mirrored back and sewing plan.

## 3. Review step and automatic sewing plan

A draft is never simulated automatically. Review it and then accept or edit it.

- **CLI:** `muslin design` and `muslin sketch` print a preview and write nothing without `--accept`. `muslin design-to-mesh` also previews without `--accept`. `muslin sewing-proposal pattern.muslin` prints the proposed seams and mismatch report without changing the file; `--apply` adds the relations and writes the pattern (use `-o FILE` to write to a new file instead of in place).
- **App:** the inspector's **Design assistant** panel takes a prompt and/or a sketch path. **Generate draft** replaces the canvas with a clearly labelled `DESIGN DRAFT` preview and lists the understanding fields, piece/seam/pleat counts, proposed seam pairs, and any mismatches. **Accept and simulate** commits the draft and starts the avatar simulation (with the fabric parsed from the prompt when available). **Edit first** commits the draft without simulating so you can edit pieces or points. **Discard** restores the previous pattern. Nothing simulates while the draft is unaccepted.
- **MCP:** `design_from_prompt`, `design_from_spec`, and `design_from_sketch` return a review object (`accepted: false`) and store it as a separate draft; the active pattern is untouched until `accept_design`. `review_design` repeats the draft review. This makes the acceptance step explicit for external agents.

### How seams are proposed

`propose_sewing` examines every pattern piece's seam lines (named seams, or labelled outline segments) and classifies them by name/id category and side:

- side seams pair opposite sides across adjacent pieces;
- shoulder seams pair left/right with front/back matching;
- armholes pair with sleeve caps using physical side and front/back matching (back pieces are mirrored, so their physical left/right is opposite their outline side);
- underarm seams pair opposite sides within a sleeve, and outseams pair opposite sides and close a leg tube;
- open edges (hem, waist, neckline, top, bottom, collar) are reported separately and not sewn.

Pairs are matched greedily by category compatibility and closest boundary length. Each pair carries both seam lengths and the signed length difference in percent. Pairs outside the tolerance (default 15%) are reported as `mismatches` rather than sewn; unmatched sewable seams are reported as `unpaired`. `apply_sewing_plan` adds the matched relations to the pattern with the correct `reverse_b` direction.

## 4. Simulate, critique, iterate

`muslin design-to-mesh --accept` (and MCP `simulate_design`) runs the try-on loop:

1. Build the candidate pattern from the draft with current ease and length scale; apply proposed sewing.
2. Simulate on the avatar with the garment's fabric preset. Default loop settings: `steps = 110`, `spacing_mm = 30`, `substeps = 2`, `iterations = 8`, avatar on, maximum automatic re-runs `2` (CLI `--fit-iterations 0..=4`, MCP `max_iterations`). CLI flags `--steps`, `--spacing`, `--substeps`, `--solver-iterations`, `--body-size`, `--body-pose` override the simulation settings.
3. Measure fit with `critique`:
   - **cloth strain**: mean and maximum relative stretch error over stretch constraints;
   - **body penetration and gap**: number/share of cloth particles inside the avatar body, deepest penetration in mm, mean and minimum distance from cloth to body surface in mm;
   - **collisions**: count of same-piece particle pairs that are close in 3D but far apart in the flat pattern (a proxy for fold interpenetration — not continuous triangle collision);
   - **silhouette coverage**: share of the avatar silhouette inside the garment's bounding box that is covered by cloth;
   - stitch gap max/mean and ground contact count from the simulation summary.
4. Compute a 0–100 fit score (higher is better): start at 100 and subtract bounded penalties for mean strain (up to 30), max strain (15), penetration share (30), penetration depth (10), missing silhouette coverage (30), stitch gap (10), and collision pairs (10). `fit_ok` is true when penetration is within a small allowance, mean strain is ≤ 2%, coverage ≥ 80%, and max stitch gap ≤ 8 mm. These thresholds and weights are heuristics chosen for this release, not a tailoring standard.
5. If the run needs work, choose one adjustment and re-run (at most `max_iterations` re-runs, default 2):
   - high mean strain or body penetration → add ease (12–60 mm, based on strain and penetration depth);
   - low silhouette coverage → +4% length and at least +8 mm ease;
   - large stitch gap with no ease increase yet → +6 mm ease;
   - otherwise if the run is already within target, try a slightly closer fit (8 mm less ease if ease > 12 mm, else 2% more length) to see if it scores higher;
   - otherwise (fit needs work, no collisions) → try 3% more length.
   - Ease is clamped to 0..=420 mm and length scale to 0.75..=1.35.
6. Keep the iteration with the highest score (a later run must beat the best by more than 0.001 to replace it). Ties keep the earlier run. Stop early when a selected iteration passes all fit checks.
7. Record every iteration in `report.json` (`fit_report.iterations`): iteration index, label, ease, length scale, nominal length mm, the adjustment and its reason, all fit metrics and notes, run time, and `selected_as_best`. `fit_report.best_iteration`, `best_fit_score`, `best_fit_ok`, and `decision` give the outcome.

For sketches, the fit loop transforms the traced pattern (ease widens it around its centre; length scale stretches it vertically) instead of rebuilding from a spec.

## 5. End to end

### CLI

```sh
# Preview only: prints understanding, sewing plan, and items; writes nothing.
muslin design-to-mesh "pleated midi skirt in denim"

# Full accepted flow: prompt -> pattern -> sew -> simulate -> critique/retry ->
# retopo + UVs -> export.
muslin design-to-mesh "pleated midi skirt in denim" \
  --out-dir skirt-flow --accept

# Same flow from a sketch (SVG or PNG) or a structured spec.
muslin design-to-mesh --sketch examples/sketch-dress.png --out-dir dress-flow --accept
muslin design-to-mesh --spec examples/pleated-skirt.spec.json --out-dir spec-flow --accept
```

The accepted flow writes into `--out-dir` (default `muslin-design`): `pattern.muslin`, `result.json`, `report.json`, `preview.svg`, `mesh.obj`, `mesh-retopo.obj` (quads + `vt` UVs), `mesh.gltf`, `mesh.glb`, and `animation.json` when `--frames N` is set. Existing output files are not overwritten unless `--force` is given. The console prints each iteration with fit score, strain, penetration, collisions and coverage, the adjustment reason, the selected iteration and decision, the output list, and timings.

Step commands are available for scripted control: `muslin design ... --accept`, `muslin sketch ... --accept`, `muslin sewing-proposal ... --apply`, `muslin simulate`, `muslin export`, and `muslin render-3d`. See [CLI.md](CLI.md) for every flag.

### MCP

Seven tools were added (20 total):

| Tool | Purpose |
| --- | --- |
| `design_from_prompt` | Parse a prompt and store a review draft (`accepted: false`) |
| `design_from_spec` | Store a review draft from a structured `GarmentSpec` |
| `design_from_sketch` | Trace an SVG/PNG sketch into a review draft; returns `trace` |
| `review_design` | Return the current draft (understanding, review lines, pattern, sewing plan, validation, repairs) |
| `accept_design` | Commit the draft as the active pattern (optional `name`), clear simulation |
| `propose_sewing` | Return the sewing proposal; `apply: true` adds relations to the active pattern |
| `simulate_design` | Run the fit/retry loop on the active accepted pattern; returns the fit report and simulation summary, and stores the result so `export_mesh` / `render_preview` / `render_viewport` work |

The draft is kept separately from the active pattern. If an agent edits the accepted pattern with `edit_piece` before calling `simulate_design`, the loop iterates on the edited geometry with `spec = null` instead of rebuilding the original prompt. `export_mesh` handles OBJ, retopo OBJ, glTF, GLB, frame sequence, and animation cache. See [MCP.md](MCP.md) for schemas and an example agent loop.

### Editor

The **Design assistant** panel is at the top of the inspector. It is covered in section 3. For headless screenshots, `muslin-editor --screenshot out.png --design-prompt "pleated midi skirt in denim" --mode 2d` (or `--design-sketch examples/sketch-dress.png`) generates the draft preview with the panel visible and skips simulation, showing exactly the review state an unaccepted draft starts in. The live window interaction was not manually tested in the cloud VM (no display server); the screenshot path runs the real egui UI through offscreen wgpu on llvmpipe.

## Tested examples and showcase renders

These examples are exercised by the test suite (`crates/muslin-core/tests/design.rs`, `crates/muslin-cli/tests/cli.rs` — `v04_design_prompt_sketch_and_full_pipeline_work`, `crates/muslin-mcp/tests/protocol.rs` — `v04_design_prompt_sketch_review_accept_loop_and_exports_work`):

- Prompt: `"pleated midi skirt in denim"` parses to a skirt, midi, pleated, 8 pleats, denim, indigo; builds two pieces with two seam pairs and eight pleats; validates; runs the fit loop and writes all outputs. Also tested: `"fitted sleeveless mini dress in black silk"`.
- Sketch: `examples/sketch-dress.png` and `examples/sketch-dress.svg` trace to a closed cubic-Bezier outline scaled to 560 mm, propose a mirrored back piece, and produce a two-piece pattern with a sewing plan; the sketch flow runs the fit loop and exports meshes.
- Spec: `examples/pleated-skirt.spec.json` produces the same validated family as the prompt example through the structured path.

Real showcase images generated from these runs are in `assets/showcase/`:

- `design-prompt-draft.png` — editor design panel with the pleated midi skirt draft preview (`muslin-editor --design-prompt ... --mode 2d`), before simulation.
- `design-prompt-render.png` — wgpu `render-3d` of the simulated pleated skirt on the avatar from `skirt-flow/result.json`.
- `design-sketch-draft.png` — editor design panel with the traced sketch draft (`--design-sketch examples/sketch-dress.png --mode 2d`).
- `design-sketch-render.png` — wgpu `render-3d` of the simulated sketch dress on the avatar from `dress-flow/result.json`.

Sizes, timings, particle counts, and hashes for those runs are recorded in [PERFORMANCE.md](PERFORMANCE.md) and the v0.4.0 release notes.

## What it cannot do

- **It is not intelligent in the neural sense.** It cannot understand arbitrary prose, poetic descriptions, or unseen garment types. A prompt must contain a supported garment noun and recognised modifier words; the rest is listed as ignored and filled with defaults.
- **The blocks are simple parametric garments, not tailored production patterns.** They use a shared body block with garment-specific pieces, not a full drafting system with darts, set-in sleeve shaping, ease charts for many sizes, grading, facing, lining, or closures (zippers, buttons, pockets). Complex garments (for example a lined trench coat or tailored jacket) are approximations.
- **Sketch tracing is geometric only.** It finds the largest closed contour; it does not interpret darts, seams, sleeves, pockets, grainlines, or multiple pieces, and it cannot separate garment pieces drawn in one image. Only a mirrored back piece is proposed automatically, and only for a roughly symmetric outline. PNG tracing expects a plain background and a single dark silhouette or outline; noisy photos, gradients, and low-contrast sketches will fail or trace poorly.
- **Sewing matching is label- and length-based.** It relies on seam naming conventions (`side_left`, `shoulder_right`, `armhole_left`, `sleeve_left_cap`, `outseam_left`, and similar). Unlabelled or oddly named seams are reported as unpaired rather than guessed. It does not do optimal global matching, grading, or ease distribution.
- **The fit critique is a heuristic on solver metrics.** It measures simulated cloth strain, penetration, stitch gap, collision pairs, and silhouette coverage; it cannot know real fabric hand, wearer comfort, or fashion fit. The score weights and thresholds are not validated against fitting standards, and the retry loop only changes ease and length (not pattern shape or size preset).
- **The mesh is a cloth mesh with shelf-packed UVs.** Retopology pairs triangles into quads and packs per-piece axis-aligned UV islands; it is not a seam-aware unwrap, does not decimate, and glTF has no materials or textures. Colour is recorded in the pattern/report name, not painted onto the mesh.
- **No photo or image generation.** There is no text-to-image, texture generation, or AI upscaling.
- **No learning or memory between runs.** Nothing is trained, cached remotely, or improved from your inputs.
- **Not a replacement for manual design.** Every draft is meant to be reviewed and can be edited in the app, CLI, or MCP before simulation.

## Scope and assumptions

- No API keys, network, external services, or new dependencies were added for this feature. The PNG decoder, contour tracer, Bezier fit, prompt grammar, sewing matcher, fit critique, and exporter are project code.
- Validation cannot be bypassed: every draft, accepted pattern, and iteration candidate runs core validation; repairs are reported, not hidden.
- CLI and MCP expose the same stages and validations through the same `muslin-core` functions. The app panel uses those functions directly.
- The design assistant is deterministic; the fit loop simulation uses the same deterministic PBD solver as the rest of Muslin. Determinism is claimed on the same machine/build only.
