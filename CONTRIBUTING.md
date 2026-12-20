# Contributing to Muslin

Muslin is an open-source (MIT) project for 3D clothing design and cloth simulation. v0.2.0 ships the desktop editor, avatar mannequin, T-shirt example, headless 3D renderer, CLI, and MCP server. Contributions toward the roadmap and fixes to the foundation are welcome.

## Ground rules

- Use Rust and keep the core headless. `muslin-core` must not require a GPU, a window system, or network access.
- Keep the MIT license. By contributing, you agree that your contribution is licensed under MIT.
- Do not claim unmeasured performance. If you report a speed or memory number, give the command, the machine, and the raw measurements.
- Do not describe features that do not exist yet. Update [docs/ROADMAP.md](docs/ROADMAP.md), [docs/CHANGELOG.md](docs/CHANGELOG.md), and [docs/SPEC.md](docs/SPEC.md) when behavior changes.
- Follow the brand rules in [docs/BRAND.md](docs/BRAND.md). Use GitHub Primer tokens and [docs/BRAND.md](docs/BRAND.md) component rules for UI work; icons are real Octicons from `crates/muslin-app/assets/octicons/`, never emoji or typed glyph icons. Both light and dark mode must stay legible.
- Be direct and civil in issues and reviews. Attack the code, not the person.

## Development setup

You need a stable Rust toolchain. The v0.2.0 release was built and tested with `rustc 1.100.1`. The core, CLI, and MCP server need no system libraries. Building the app and renderer needs the usual graphics development/runtime libraries for your platform; on Debian/Ubuntu install `libvulkan1 mesa-vulkan-drivers` for headless rendering (lavapipe) and the X11/Wayland libraries for a desktop window.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The test suite covers:

- `muslin-core`: Bezier flattening, pattern validation and round trips, template geometry (drape, panel, tshirt), avatar wrap/collision, meshing area and seam invariants, solver behavior (gravity, ground contact, stretch, bend, determinism, avatar T-shirt), pattern editing, OBJ and SVG export.
- `muslin-render`: offscreen wgpu rendering and PNG readback (skips only when no graphics adapter is available).
- `muslin-mcp`: protocol negotiation, tool schemas, a full pattern-edit-simulate-export-render flow, `edit_piece` actions and errors, T-shirt avatar simulation, `render_viewport`, error paths, and stdio streaming.
- `muslin-cli`: `new`/`open`, the full simulate/export/render pipeline, batch scripts, deterministic result files, T-shirt editing/avatar/render-3d workflow, and an end-to-end MCP subprocess session.
- `muslin-app`: compiles with the workspace; UI verification is through the headless `--screenshot` path.

If you touch the solver or mesher, keep the existing determinism test passing and add a focused test for the new behavior. If you change file formats or tool schemas, update the docs in the same pull request.

## How to help

1. Check [docs/ROADMAP.md](docs/ROADMAP.md) for work that is in scope.
2. Open a GitHub issue for a bug or a non-trivial proposal. Include the Muslin version, operating system, exact command, and expected versus actual behavior. For simulation issues, attach the `.muslin` file and the JSON summary if possible.
3. Keep pull requests focused. One feature or fix per pull request is easiest to review.
4. Include tests and doc updates.
5. Describe what you ran. Say what you could not verify.

## Code style

- Use `rustfmt` defaults and pass `clippy` with `-D warnings`.
- Avoid `unsafe`. The workspace forbids it.
- Keep the core deterministic: no hash-map iteration order, no thread races, no random numbers in solver paths, and sorted collections when order affects output.
- Prefer adding fields to `SimConfig` or new tool arguments over silently changing defaults. Changing a default is a user-visible change and belongs in the changelog.
- Keep comments about behavior, units, and invariants. Avoid narration that duplicates the code.

## Commit messages

Short imperative subject, then a body that says why when needed. Examples:

```text
feat(core): add panel bend constraints
fix(cli): reject non-finite friction values
docs(mcp): document the get_state staleness flag
```

## Reporting security issues

Do not open a public issue for a vulnerability. Use GitHub's private vulnerability reporting for `opencodepers/muslin` if available, or contact the repository owner through GitHub. The MCP server reads and writes files that a local client asks for; do not expose it to untrusted clients or networks.

## License

Muslin is released under the MIT License. See [LICENSE](LICENSE).
