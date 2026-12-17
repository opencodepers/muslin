# Muslin examples

These files work with the v0.1.0 binary. Run commands from the repository root.

| File | What it is |
| --- | --- |
| `two-panel-drape.muslin` | Two 300 x 500 mm panels sewn along a centre seam. Both top edges are pinned; gravity makes the sewn sheet hang, fold, and pool on the ground. |
| `single-panel.muslin` | One 300 x 400 mm rectangular panel pinned along its top edge. |
| `batch.muslin-script` | A full batch: open, simulate, export OBJ, render SVG, print status. |
| `mcp-client-config.json` | Template for an MCP client that starts `muslin mcp --load ...`. Replace the absolute paths. |
| `quickstart.sh` | Shell script that runs the basic create, simulate, export, and render flow into `examples/out/quickstart/`. |

## Run the batch example

```sh
cargo build --release --locked -p muslin-cli
./target/release/muslin batch examples/batch.muslin-script
```

Outputs are written to `examples/out/` (ignored by git):

- `drape.sim.json` - full simulation result, accepted by `muslin export` and `muslin render`
- `drape.summary.json` - metrics, sewing stats, output paths, and local wall-clock timings
- `drape.obj` and `drape-export.obj` - the same cloth mesh exported directly and from the saved result
- `drape.svg` and `drape-render.svg` - the same software SVG preview rendered directly and from the saved result

## Run the create-to-render flow

```sh
muslin new out.muslin --name "My drape"
muslin open out.muslin
muslin simulate out.muslin --steps 180 --spacing 25 \
  --save-result out.sim.json --summary out.summary.json --obj out.obj --preview out.svg
muslin export out.sim.json --obj out-export.obj
muslin render out.sim.json --svg out-render.svg --width 1200 --height 800
```

`--steps`, `--spacing`, and the other numeric options are optional; the values above are the defaults.

## Try the MCP server

Start the server over stdio (do not expect a banner on stdout):

```sh
./target/release/muslin mcp --load examples/two-panel-drape.muslin
```

Point an MCP client at the absolute path of the binary and pass `["mcp", "--load", "<pattern>"]`.
See [docs/MCP.md](../docs/MCP.md) for the tool reference and a full client config.
