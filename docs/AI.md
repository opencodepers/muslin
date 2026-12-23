# Muslin AI workflow (v2.0.0)

Muslin's v2.0.0 AI workflow turns a plain-text prompt, a structured garment spec, or a clean SVG/PNG sketch into a real garment end to end: validated pattern pieces, seams, a simulated drape on the avatar, target-edge quad retopology, seam-aware UV unwrapping with an overlap check, a baked fabric-paint texture, and textured OBJ, FBX, glTF, and GLB files.

Everything is local, offline, and deterministic. There is no cloud API, no API key, and no runtime model download.

## What it is, and what it is not

- It is an **offline procedural garment generator** driven by parsed intents: garment type, sleeve length, neckline, fit, length, and fabric, read by a rule-based prompt grammar. A library of parametric block templates builds the pieces.
- Sketch input is a **geometric contour tracer** for a clean line drawing. It reads up to two closed contours from an SVG or PNG sheet (left-to-right as front and back) and proposes seams. A single contour keeps the older mirrored-back behavior.
- The pipeline uses the same deterministic PBD cloth solver, fit critique loop, seam-aware UV code, and exporters as the rest of Muslin.
- It is **not a neural network, language model, or image model**. It does not understand arbitrary prose, photos, fashion sketches with shading and notes, or unseen garment families, and it does not generate images or textures from a text prompt. Texture patterns are procedural paint baked from the UV layout.
- The same input, options, and binary produce the same pattern, report, mesh, and texture on the same machine.
- Every emitted pattern passes the same schema validation as a hand-made pattern. Invalid pieces or references are repaired or dropped and logged; an invalid pattern is never returned.

## Data handling and the offline path

- **Nothing leaves the machine.** The prompt parser, generator, sketch tracer, sewing matcher, fit loop, remesher, UV unwrapper, texture painter, PNG encoder, and exporters are compiled into `muslin` and `muslin-editor`.
- No network sockets, telemetry, analytics, accounts, update checks, or remote model calls exist in this path.
- Inputs are local text prompts, JSON spec files, and SVG/PNG sketch files. Outputs are local files in the directory or path you choose.
- There is no cost per design. Cost is local CPU time; measured timings on the named Cloud VM are in [PERFORMANCE.md](PERFORMANCE.md) and `docs/benchmarks/v2.0.0-workflows.md`.
- The manual path still works: `muslin new`, pattern editing, the 2D/3D editor, and the existing simulation/export commands do not depend on the AI workflow.

## One command: `muslin generate` and `muslin generate-sketch`

```sh
# Prompt in, full garment out (14 files in muslin-generate/).
muslin generate "long sleeve wrap dress, relaxed fit, knee length, denim" \
  --texture-pattern denim_twill --out-dir dress-generate

# Structured spec instead of prose.
muslin generate --spec examples/pleated-skirt.spec.json --out-dir skirt-generate

# Clean two-contour front/back SVG or PNG sheet, or a single contour.
muslin generate-sketch examples/sketch-front-back.svg \
  --texture-pattern checks --out-dir sheet-generate

# Machine-readable report on stdout.
muslin generate "pleated midi skirt in denim" --json --out-dir skirt-json
```

Both commands run all eight steps and write the same outputs:

| Step | What happens |
| --- | --- |
| `input` | Parse the prompt or spec, or trace the sketch (format, contours, front/back sheet flag, measured dimensions). |
| `pattern` | Build validated parametric pattern pieces (or traced front/back pieces) with the existing design/repair gate. |
| `sew` | Propose matching seams (labels, sides, lengths) and apply the sewing plan. |
| `simulate` | Simulate on the avatar and run the fit critique/retry loop (default up to 2 retries). |
| `retopo` | Remesh to quads at the requested target edge length (default 25 mm) with seam vertices pinned. |
| `uv` | Seam-aware LSCM UV unwrap with a padded atlas and a real island-overlap check. |
| `texture` | Bake a fabric-paint texture (plain, stripes, checks, or denim twill) from the actual UV layout. |
| `export` | Report ready; the CLI writes the files below. |

Output files in `--out-dir` (default `muslin-generate`): `pattern.muslin`, `preview.svg`, `result`-free report `report.json`, textured `model.obj` + `model.mtl` + `model_texture.png`, textured quad retopo `retopo.obj` + `retopo.mtl` + `retopo_texture.png` (with UVs), `model.glb`, `model.gltf` (embedded PNG `baseColorTexture`), `model.fbx` (ASCII FBX with an external texture reference) + `muslin_fabric_texture.png`, and standalone `texture.png`.

Options: `--out-dir`, `--force`, `--json`, `--steps`, `--spacing`, `--substeps`, `--solver-iterations`, `--fit-iterations` (default 2, 0..=4), `--frames`, `--retopo-edge` (mm, default 25), `--uv-mode seam-aware|shelf`, `--texture-pattern plain|stripes|checks|denim_twill`, `--texture-color RRGGBB` (default `566e94`), `--texture-accent RRGGBB` (default `e8e2d4`), `--texture-size` (default 1024, 64..=4096). `generate-sketch` also takes `--target-mm` and `--no-back`. Full flag details are in [CLI.md](CLI.md).

## 1. Prompt to pattern

The parser normalises the prompt, matches a small grammar with synonyms, and records each field's value and whether it was read from the prompt, inferred, or filled with a default. Unrecognised words are listed as ignored.

| Field | Supported values and synonyms (not exhaustive) | Default when not stated |
| --- | --- | --- |
| Garment | T-shirt (`tshirt`, `tee`), shirt (`shirt`, `blouse`, `button-up`), dress (`dress`, `frock`, `gown`), skirt (`skirt`), trousers (`trousers`, `pants`, `jeans`, `slacks`), hoodie (`hoodie`, `hooded`, `fleece`, `sweatshirt`), jacket (`jacket`, `blazer`, `bomber`), coat (`coat`, `overcoat`, `parka`) | Required. A prompt with no supported garment is rejected. |
| Length | `cropped`, `waist`, `hip`, `short`/`mini`, `knee`, `midi`/`mid-calf`, `long`, `ankle`, `maxi`/`floor` | Garment-specific default (for example hip for tops, knee for skirts, midi for dresses). |
| Fit | `fitted`/`slim`/`tight`/`bodycon`, `regular`, `straight`/`pencil`/`column`, `relaxed`, `oversized`/`baggy`/`loose`, A-line (`a-line`/`aline`/`flared`), `pleated` | Regular, or A-line/pleated where the garment implies it. |
| Sleeves | `sleeveless`/`tank`/`vest`, `short`, `elbow`, three-quarter (`3/4`), `long`/`full` | Short for tops and dresses; sleeveless for skirts and trousers. |
| Neckline | `crew`, `v-neck`, `scoop`, `boat`, `square`, `mock`, `halter`, `off-shoulder` | Crew for tops/dresses; not applicable for skirts/trousers. |
| Collar | `none`, `shirt`/`button-down`, `stand`/`mandarin`, `lapel`/`notch`, `hood` | None, or shirt/lapel/hood when implied. |
| Pleats | `pleated`, a number with `pleat`/`pleats` (for example `8 pleats`), otherwise 0; pleated skirt defaults to 8 | 0 |
| Fabric | `cotton`/`poplin`/`cotton poplin`, `denim`/`jeans`, `silk`/`satin`, `jersey`/`knit`/`cotton jersey`/`t-shirt`, `wool`/`tweed`, `leather`/`suede`, `organza`/`tulle`, `neoprene`/`scuba` | Knit jersey for T-shirt/hoodie, cotton poplin for shirt/dress/skirt, wool for jacket/coat, denim for trousers. |
| Colour | Named colours with synonyms (`white`/`ivory`/`cream`, `black`, `charcoal`, `grey`/`gray`, `navy`, `indigo`, `blue`/`sky blue`/`royal blue`/`cobalt`/`azure`, `teal`, `green`/`emerald`/`forest`, `olive`/`khaki`, `yellow`/`gold`/`mustard`, `orange`/`rust`/`terracotta`, `burgundy`/`maroon`, `red`, `pink`, `purple`/`lavender`/`lilac`, `brown`, `beige`/`tan`/`camel`) | Fabric-specific, for example `indigo` for denim. |

The output starts with `Understood: ...` plus one line per field, assumptions, and ignored words. For example, `"long sleeve wrap dress, relaxed fit, knee length, denim"` is understood as a dress with long sleeves, crew neckline, relaxed fit, knee length, and denim. ("wrap" is not a supported construction; it is reported as ignored rather than faked.)

### Parametric blocks and validation

- Supported families: T-shirt, shirt, dress (A-line and fitted), skirt (straight, A-line, pleated), trousers, hoodie, jacket, and coat. Each family builds front/back body pieces from a measured block plus garment-specific pieces (sleeves for tops/dresses, legs for trousers, hood/collar/lapel where requested).
- Pleats become solver fold lines and pleat records on the body pieces.
- The spec is sanitised, the pattern is built, then `repair_and_validate` checks every piece and sewing reference. Invalid pieces or references are dropped with a recorded reason in `validation.repairs`.
- A draft is a review object: source, parsed spec, understanding fields, validated pattern, sewing plan, validation report, and repairs. `muslin design`, `muslin sketch`, and the app Design assistant keep the explicit review/accept flow from v0.4.0; `muslin generate` runs the accepted pipeline directly.

### Structured specs (CLI and MCP)

External tools can pass a structured `GarmentSpec` instead of prose (`muslin generate --spec`, MCP `generate_garment` `spec`). The JSON rejects unknown fields:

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

Serde ids are `snake_case`: garments `tshirt`, `shirt`, `dress`, `skirt`, `trousers`, `hoodie`, `jacket`, `coat`; fits `fitted`, `regular`, `straight`, `relaxed`, `oversized`, `aline`, `pleated`; lengths `cropped`, `waist`, `hip`, `short`, `knee`, `midi`, `long`, `ankle`, `maxi`; sleeves `sleeveless`, `short`, `elbow`, `three_quarter`, `long`; necklines `not_applicable`, `crew`, `v_neck`, `scoop`, `boat`, `square`, `mock`, `halter`; collars `none`, `shirt`, `stand`, `lapel`, `hood`; fabrics `cotton_poplin`, `denim`, `silk`, `knit_jersey`, `wool`, `leather`, `organza`, `neoprene`. Omitted fields use the defaults. Example: [examples/pleated-skirt.spec.json](../examples/pleated-skirt.spec.json).

## 2. Sketch to pattern

```sh
muslin sketch examples/sketch-dress.svg
muslin generate-sketch examples/sketch-front-back.svg --out-dir sheet-generate
muslin generate-sketch my-sketch.png --target-mm 620 --no-back --json --out-dir out
```

- **SVG input:** reads `path`, `polygon`, `polyline`, `rect`, `circle`, and `ellipse` (including common path commands and relative forms). A single full-canvas background rectangle is ignored.
- **PNG input:** built-in PNG decoder (no image crate), thresholding and Sobel edge detection, contour following along boundary edges, and connected-component handling.
- **Front + back sheet:** when a clean sheet contains two closed contours, the two largest are taken left-to-right as the front and back pieces, named `Front` and `Back` with ids `front` and `back`, scaled and placed side by side. Matching side seams are proposed so the two pieces sew. The trace report records `front_back_sheet: true`, `piece_count: 2`, `back_proposed: false`. The shipped example is [examples/sketch-front-back.svg](../examples/sketch-front-back.svg) (600 x 500, two closed paths).
- **Single contour:** kept for compatibility. One contour is traced as the front and a back piece is proposed by mirroring it, rotating it at its lowest-left vertex, and adding sewing relations (side seams; waist/hem stay open). `--no-back` disables the mirrored back. The trace report records `front_back_sheet: false`, `back_proposed: true`, `piece_count: 2`. Samples: [examples/sketch-dress.svg](../examples/sketch-dress.svg) and [examples/sketch-dress.png](../examples/sketch-dress.png).
- **Outline and fitting:** traced points are simplified (Ramer-Douglas-Peucker) and fitted to cubic Beziers with a Catmull-Rom style tangent fit, then closed into pieces. The longest side scales to `--target-mm` (default 560 mm).
- Drafts pass the same validation/repair path.

### How to make a sketch that traces well

1. Draw clean closed outlines in black or a dark colour on a plain white background, with a small margin. For a front/back sheet, draw two separate closed outlines side by side and do not let them touch.
2. Do not add text, labels, dimension lines, hatching, shading, pockets, or overlapping shapes. A photo or a noisy shaded sketch will fail or trace poorly.
3. For SVG, one closed path per piece is best (`<path>` or `<polygon>`). For PNG, use a hard-edged line drawing around 300-1600 px.
4. Run `muslin sketch file.svg` or `muslin generate-sketch file.svg` and read the trace report. Edit the saved pattern afterwards with the normal tools if needed.

## 3. Sewing, simulation, and fit loop

Sewing matching uses seam labels, sides, and lengths. Pairs outside the length tolerance are reported as mismatches rather than sewn; unpaired seams are listed. `apply_sewing_plan` adds matched relations with the correct direction.

`run_pipeline` (used by `generate`) runs the try-on loop:

1. Build the candidate pattern with current ease and length scale; apply proposed sewing.
2. Simulate on the avatar with the garment fabric preset. Defaults: `steps = 110`, `spacing_mm = 30`, `substeps = 2`, `iterations = 8`, avatar on, maximum 2 automatic re-runs (`--fit-iterations 0..=4`).
3. Measure fit with `critique`: mean/max cloth strain, body penetration and gap, collision pairs, silhouette coverage, stitch gap, and ground contact.
4. Fit score is a 0-100 heuristic: start at 100 and subtract bounded penalties; `fit_ok` requires low penetration, mean strain at most 2%, coverage at least 80%, and max stitch gap at most 8 mm. These are heuristics, not a tailoring standard.
5. If needed, retry with more ease, more length, or a closer fit (ease clamped 0..=420 mm, length scale 0.75..=1.35), keeping the highest score. Every iteration and the decision are recorded in the fit report.
6. For sketches, the loop widens/scales the traced pieces instead of rebuilding from a spec.

## 4. Retopology, UV, and textures

- **Target-edge retopology (`--retopo-edge`, default 25 mm; MCP `retopologize_mesh`):** the source simulation mesh is seam-preservingly uniformly remeshed toward the requested edge length, then converted to quads with one linear Catmull-Clark step. Output is quad-only on tested scenes with smooth normals and interpolated UVs. The target is a goal, not a hard guarantee; measured mean quad edge is often below it (for example 18.66 mm at a 25 mm target in the measured prompt workflow, and 19.54 mm in the default run). The report/OBJ header records the real mean edge and quad count.
- **Sem-aware UV + overlap check:** seam-aware LSCM flattening with padded atlas packing, as in v0.7.0. `uv_overlap_report` tests island pairs triangle-by-triangle with a separating-axis check; `overlap_free` must be true for the shipped workflows and is shown as a badge in the AI Studio step preview.
- **Fabric-paint textures (`texture.rs`):** bake a 1024 x 1024 (CLI/default) or 512 x 512 (MCP default) RGBA/PNG atlas from the actual UV triangles. Patterns: `plain`, `stripes`, `checks`, `denim_twill`, with base and accent colours. Paint covers the UV islands and leaves uncovered atlas texels dark; it is procedural atlas paint, not a hand-painted texture or a neural texture generator. Measured PNG size: 787,072 bytes at 512, 3,147,060 bytes at 1024.
- **Texture-aware exports:** textured OBJ + `.mtl` `map_Kd` + PNG, textured retopo OBJ + MTL + PNG, embedded PNG `baseColorTexture` in glTF/GLB, and an ASCII FBX texture block referencing `muslin_fabric_texture.png`.

## 5. MCP tools (64 total)

The six new v2.0.0 tools are:

| Tool | Purpose |
| --- | --- |
| `generate_garment` | Prompt or spec in; runs the whole pipeline, stores pattern/result/retopo/UV/texture, returns the 8-step report. |
| `generate_from_sketch` | SVG/PNG sketch (front+back sheet or single contour) through the same pipeline; returns trace fields. |
| `retopologize_mesh` | Re-run retopology on the current result with `target_edge_mm` (default 25) or `target_quads`, and an optional UV method. |
| `unwrap_uv` | Compute the seam-aware or shelf UV layout and overlap report on the current result. |
| `bake_fabric_texture` | Bake plain, stripes, checks, or denim twill from the current result/UV layout. |
| `export_textured_mesh` | Write textured OBJ/MTL/PNG, retopo OBJ/MTL/PNG, FBX + PNG, or glTF/GLB with embedded texture. |

The earlier design review/accept loop (`design_from_prompt`, `design_from_spec`, `design_from_sketch`, `review_design`, `accept_design`, `propose_sewing`, `simulate_design`) remains available. See [MCP.md](MCP.md).

## 6. Editor: AI Studio

`muslin-editor --mode ai` (or `--ui-demo generate`) opens the AI Studio workspace:

- **Inspector controls:** prompt, optional sketch path, retopo target edge, fit retries, UV method, texture pattern, texture size, base/accent colours, **Generate garment**, offline status, a pipeline row list, and a target folder plus **Export** that writes 11 real files (`pattern.muslin`, `retopo.obj/.mtl/_texture.png`, `garment.obj/.mtl/_texture.png`, `garment.fbx`, `garment.gltf`, `garment.glb`, `muslin_fabric_texture.png`). Live windows run generation on a worker thread and poll for completion; headless screenshots run it synchronously.
- **Eight steps with real previews:** input (understanding/trace), pattern (actual vector outlines and seams), sew (relations/stitch counts on the pattern), simulate (3D drape), retopo (real quad wireframe overlay in the 3D viewport), UV (actual atlas triangles + overlap badge), texture (actual baked image), export (package listing and export action).
- **Retopo overlay:** `ClothFrame`/`ClothFrame` renderer gained `RetopoOverlay`, drawing real quad edges as a cyan wgpu line overlay. The normal Studio 3D viewport also has a retopo overlay toggle.
- **Design system:** Primer tokens light/dark, existing Octicon SVGs only, no typed glyphs or emoji, no stub panels.
- **Screenshots:** `assets/showcase/v20-ai-{light,dark}.png` and `v20-retopo-{light,dark}.png`, 1440 x 900, captured with the release editor on llvmpipe Vulkan and inspected.

Demo states: `--ui-demo generate`, `generate-input`, `generate-pattern`, `generate-sew`, `generate-sim`, `generate-retopo`, `generate-uv`, `generate-texture`, `generate-export`.

## What it cannot do

- **It is not intelligent in the neural sense.** It cannot understand arbitrary prose, poetic descriptions, or unseen garment types. A prompt needs a supported garment noun and recognised modifier words; the rest is ignored and filled with defaults. There is no neural image-to-pattern or text-to-image generation.
- **The blocks are simple parametric approximations, not tailored production patterns.** They lack set-in sleeve shaping, lining, facings, pockets, tailored darts, and closures in generated prompts. Use the manual pattern tools, blocks, dart/pleat editing, and grading for those.
- **Sketch tracing is geometric only.** It reads clean closed outlines: at most two contours as front/back, or one contour mirrored. It does not interpret darts, pockets, grainlines, internal seams, folds, or more than two pieces. Noisy photos, gradients, shadows, and low-contrast inputs fail or trace poorly.
- **Sewing matching is label- and length-based.** Unlabelled or oddly named seams are reported as unpaired rather than guessed.
- **The fit critique is a heuristic.** It measures simulated strain, penetration, stitch gap, collisions, and coverage; it cannot know real fabric hand or wearer comfort. The retry loop changes only ease and length.
- **Retopology is linear QEM + Catmull-Clark, not field-aligned.** The target edge is a goal; mean edges can land below it. There is no interactive retopology brush.
- **UVs are automatic only.** There is no manual seam placement or UV editor.
- **Textures are procedural atlas paint, not an image model.** Patterns are plain, stripes, checks, and denim twill with two colours; there is no photographic texture synthesis.
- **ASCII FBX only.** Blender rejects Muslin's ASCII FBX; use OBJ/GLB for Blender. Binary FBX is not supported.
- **No learning or memory between runs.** Nothing is trained or cached remotely.
- **Not a replacement for review.** Generated results can be edited with the full manual tool set after generation.

## Scope and assumptions

- No API keys, network, external services, or new dependencies were added for this feature. The PNG decoder/encoder, contour tracer, Bezier fit, prompt grammar, sewing matcher, fit critique, remesher, UV solver, texture painter, and exporters are project code.
- Validation cannot be bypassed.
- CLI, MCP, and the editor call the same `muslin-core` functions.
- Determinism is claimed on the same machine and build. The fit loop uses the same deterministic PBD solver as the rest of Muslin; v2.0.0 has no solver change and claims no speedup.
- Full measurements (workflow wall times, quads, UV islands, texture sizes, fixed scenes) are recorded in [PERFORMANCE.md](PERFORMANCE.md) and `docs/benchmarks/v2.0.0*.{json,md}`.

## v2.1.0 additions

The AI workflow now defaults to **field-aligned edge-loop retopology** (`--retopo-mode field-aligned`; `target-edge` remains as an option). The retopo step reports quad ratio, loop count, boundary edges, surface distance (mean/max), and field alignment; the editor exposes a retopo mode combo and *Field relax* control. The AI Studio editor also gains the *Manual UV seams & packing* panel (pick seams in the 3D viewport or 2D atlas, island move/rotate/scale/repack, overlap badge, undo/redo) and the *Notches & seam allowance* panel. MCP has 80 tools (16 new): ten `uv_*` tools, six notch/seam-allowance tools, and `retopologize_mesh` `mode`/`relax_iterations`. Benchmarks are in `docs/benchmarks/v2.1.0-workflows.{json,md}` on VM `w8f40yayit`: field-aligned lean prompt workflow 1,810.0 ms wall median with 4,575 quads (quad ratio 1.0000), 898 loops, 526 boundary edges, 23.8 deg field alignment; target-edge 948.1 ms. Field mode is slower because it solves and relaxes the curvature field; no speedup is claimed.
