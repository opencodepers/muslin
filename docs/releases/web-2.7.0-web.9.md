# Muslin Web 2.7.0-web.9

**3D handles for points, trims and buttonholes; multi-select of pins, tacks,
pleats and seam allowances; line and edge-target tacks; manual UV with
decimation and remesh; FBX and textured exports with round-trip import.**

Web tag: `web-v2.7.0-web.9`. Workspace version stays `2.4.0` (no desktop
version bump; the desktop app gained the same five items in the same turn).

## What changed

- **Core (`crates/muslin-core`):**
  - `SelectionItem` gains `Pin { pin }`, `Tack { tack }`, `Pleat { pleat }` and
    `SeamAllowance { piece }`; `transform_selection` and `delete_selection`
    handle them as one validated edit, and `selection_item_anchor` returns
    handle positions for the 2D editors.
  - `TackTarget::Edge { piece, segment, seam }` targets a whole outline edge
    or seam line of another piece; `tack_target_polyline`, `set_tack_edge_target`.
  - `decimate::process_manual_layout` runs QEM decimation or uniform remesh on
    the split manual-UV mesh, keeps manual and simulation seams, validates every
    UV finite in [0, 1] and reports UV stretch and area error. OBJ, FBX, glTF,
    GLB, textured exports and OBJ animation frames now accept a manual UV edit
    together with mesh processing.
- **Wasm (`crates/muslin-web/src/lib.rs`):** `tm_simulate` also returns
  `patternPositions`; `tm_attachments` returns pins, tacks (with target line),
  pleats and seam allowances; `tm_edit` handles the new selection kinds and
  edge-target tacks; `tm_export` takes a JSON request (format, mesh state,
  decimation/remesh options, manual UV edit) and returns files plus the core
  mesh report; new kinds `fbx`, `obj-textured`, `gltf-textured`, `glb-textured`;
  new `tm_import_mesh` parses OBJ/FBX exports through the core importers.
- **Web (`web/src/app.js`, `web/src/app.css`, `web/src/wasm.js`):**
  - 3D view: one drag handle per selected point, trim or buttonhole
    (`#drag3d-items .tm-drag3d-item`) on the cloth particle nearest the item's
    pattern anchor; a drag sends one `transform_selection` edit for that item
    only, one undo step, preview follows the pointer, result flagged stale.
  - 2D view: pin, tack, pleat and seam-allowance markers; shift+click toggles
    them; a rubber-band drag from empty canvas selects anchors inside the band;
    the existing centre handle, rotation knob and Delete/Backspace act on the
    group through the core.
  - Tacks: Add and Edit tack forms have a target kind Point / Line / Edge
    segment / Edge seam; a line-target tack stays `kind: line` when edited; edge
    targets store `TackTarget::Edge` (`set_tack_edge_target`); the 2D view draws
    the target line.
  - Export panel: decimate triangle target, remesh mode and target edge mm
    controls with the core report (triangles/vertices before and after, method,
    UV stretch and UV area error); a saved manual UV edit is kept through both;
    new FBX, textured OBJ (+ MTL + PNG), textured glTF and textured GLB
    downloads with fabric pattern (plain/stripes/checks/denim twill) and size
    pickers; round-trip OBJ/FBX import through `tm_import_mesh`.
  - Status dialog and limits text updated.
- **Desktop (`crates/muslin-app`):** the same five items: 3D item handles
  (`Drag3dKind::Item`); shift+click and rubber-band multi-select of the new
  kinds; Add/Edit tack modal with target kind Point/Line/Edge segment/Edge seam;
  Export dialog mesh-density controls with the report; FBX and textured
  OBJ/glTF/GLB formats with a fabric paint picker. Five new desktop tests.
- **Check:** 34 new assertions in `web/scripts/check-web.mjs`; total
  **228/228** pass. Workspace tests 295 -> 305 (0 failed).

## Numbers

- Local wasm: **1,987,161 bytes** (1,941 KB), SHA-256
  `fbbff4d1f6dab801d0a392b35615db85b7599b638abc20a0a9bd01e720f05ac9`
  (round 6 local was 1,795,590 bytes; +191,571 bytes).
- Live Pages build for 2.7.0-web.9 (CI toolchain, `build.json` at commit
  `d7dcc33`, verified after merge): **1,986,585 bytes**, SHA-256
  `b6baf09fb3ee7191464dc3334f23be12f81c786c7bd1ed95deac2eb19344f9fe`
  (+191,571 bytes vs the live 2.7.0-web.8 build; a separate figure from the
  local build). The follow-up docs/version commit sets `web/package.json` to
  2.7.0-web.9 and does not change Rust or the wasm; Pages rebuilds the same
  wasm with the new version label.
- Check run (local, headless Chromium, SwiftShader software GL, 1440x900 and
  390x844, dark and light, WebGL 1 fallback): 228/228 pass.
  - 3D item handles: trim drag offset 0 -> -30 mm (point unchanged); point drag
    +30.00 mm asked, (950.8, 541.2) -> (980.8, 541.2) mm (trim unchanged); one
    edit each; undo restores exactly; stale text shown.
  - Multi-select: shift+click selected a pin, tack, pleat and seam allowance;
    rubber-band selected 11 items including `pleat:skirt-front-box-pleat`;
    group move 41.73 mm asked and measured in one edit; Delete of 4 items
    removed the pin, tack, pleat and both seam-allowance rules in one edit;
    undo restored.
  - Tacks: line tack [0,0] -> [100,50] edited as a line to end [140,60], still
    `line`; converted to `segment: "hem"` then `seam: "hem"`; target line
    [[-510,0],[0,0]] matched the core endpoints.
  - Manual UV + decimation: 312 -> 156 triangles at target 156 with manual UV
    marker, 118 `vt` all in [0,1], UV stretch mean 0.0082, area error mean
    0.0035, seam kept; glTF 156 triangles with one in-range UV per vertex;
    uniform remesh 20 mm: 312 -> 327 triangles, method `uniform_remesh`.
  - Exports: FBX 46,022 bytes (`; FBX 7.4.0`, re-import 312 triangles with
    UVs); textured OBJ 26,854 bytes + MTL 202 bytes + PNG 196,947 bytes
    (256 x 256); textured glTF 282,224 bytes; textured GLB 212,172 bytes.
- Honest limits: 3D item handles move in the pattern XY plane only; no
  rotation handle inside the 3D view; seam pins and seam allowances have no
  2D position; edge-target tack endpoints are edited in the form; textured
  exports bake cloth fabric paint only and the OBJ set downloads three files;
  mesh density applies to the cloth mesh only; hardware GPU, Firefox, Safari,
  iOS and physical phones remain untested.
