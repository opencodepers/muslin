# Browser timeline playback

Date: 2026-12-29. Evidence: `web/scripts/check-web.mjs` (244/244 checks) and
`web/checks/report.json`.

## What runs

- wasm `tm_simulate` takes `frames: true` and `frameStride` (default 10) and calls
  `muslin_core::simulate_with_frames`, the same function the desktop timeline uses.
  Output frames carry `step`, `simulatedTimeS` and f32 positions.
- The web timeline bar uses the desktop state names and control labels:
  `frames`, `current_frame`, `playing`, `loop_playback`, `playback_speed`;
  Play timeline / Pause timeline, Previous frame, Next frame, Loop playback,
  0.5x/1x/2x and a scrub slider with the label `Frame X / Y | t s`.
- Desktop timeline buttons now call `timeline_toggle_play`, `timeline_step`,
  `timeline_toggle_loop` and `timeline_cycle_speed`; test
  `timeline_controls_use_the_shared_state_names_and_step_frames` checks the
  same state names and frame clamping.

## Measured browser run (T-shirt on avatar, imported OBJ, 60 steps)

| Item | Measured |
|---|---|
| Frames | 7 at steps 0, 10, 20, 30, 40, 50, 60 |
| Final frame | 7 / 7 at 0.50 s |
| Previous frame | 6 / 7 |
| Scrub to frame 1 | `current_frame` 0 at 0.00 s, label `Frame 1 / 7 | 0.00 s` |
| Cloth pixels, final vs frame 1 | mean 48.22 vs 48.43, bright 6795 vs 6805 |
| Play 1.0x for 500 ms | frame 1 -> 6, aria-label Pause timeline -> Play timeline |
| Speed cycle | 1 -> 2.0 -> 0.5 -> 1.0 |
| Loop playback | true -> false (aria-pressed false) -> true |

## Proof files

- `docs/measurements/web-timeline.png`
- `docs/measurements/workbench-web-timeline-1440-dark.png`
- `docs/measurements/workbench-web-timeline-1440-light.png`

## Limits

- Frame stride is 10 in the browser UI (desktop default is 30); the wasm input
  accepts 1 to 1,000.
- Frames add payload to the simulation result JSON; the result exports include
  them when recorded.
- Animation clips, rigs and body motion are still desktop-only.
