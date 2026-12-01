<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the routing view

Status: implemented (v1). Ledare's unified layout viewer
([`ledare/view/layout`](../../../ledare/view/layout/BUILD.bazel), backed by the
GDS/KLayout foundation crate in
[`ledare/view/layout/gds`](../../../ledare/view/layout/gds/BUILD.bazel)) powers
`<block>_<pdk>_view`, `<block>_<pdk>_gds_view`, and the standalone
`//ledare/view/layout:gds_view` CLI. It views; it doesn't edit. UI details
(spacing, palette polish, overlay typography) remain open to interactive
iteration.

## Why

- **A stick diagram or procedural layout can't be reviewed from text alone.**
  Relative placement, mirroring, constraints, and what remains free are hard to
  read in `.stk` or `.stk.star` source ([stick.md](stick.md), "Why").
- **`gds_view` shows finished silicon, not routing intent.** `gds_view` reads
  the GDS file alone — it knows nothing of tracks, columns, statements, device
  attribution, symmetry mates, or which coordinates were anchored vs. chosen by
  the lowering.
- **Showing how Logical maps into Proportional and Mask** lets a reviewer move
  seamlessly from topology and constraints to lowered proportions and finished
  silicon in one viewport.

## Architecture

### Three modes in one Canvas 2D viewport

The view shows one layout — a block's target on one PDK, whether authored as a
stick diagram (`.stk`) or a procedural layout (`.stk.star`) — across three modes
sharing one Canvas 2D viewport:

1. **Logical:** Rows, rails, tracks/lanes, columns, vias, passives (capacitors,
   resistors, diodes), and child cell instances placed by their declared orders
   and freedoms, independent of silicon scale. Multi-frame layouts stack each
   frame independently (bottom-aligned) with inter-frame gaps shown.
2. **Proportional:** The same schematic/routing geometry morphed smoothly (~0.45
   s) to lowered 1:1 silicon coordinates (`Drawn.points`, `Drawn.shapes`, and
   lowered `Rows` envelopes) — showing exact proportions, row gaps, and where
   free columns and tracks landed without duplicating full mask polygons.
3. **Mask (and Mask-only mode, when a GDS file is given):** Draws the finished
   filled GDS in the exact same canvas and pan/zoom viewport via
   `ledare/view/layout/gds/gds_render.mjs` (KLayout-accurate stipples, dashed
   frames, labels, rotated shapes, large arrays, and `.lyp` layer groups). With
   `--mask-only` (or when `--expanded`/`--rows` are omitted), the viewer starts
   in Mask mode, hides the mode bar and routing legend, tightens canvas margins
   to 10 px (matching the pixel-exact KLayout comparison suite), and
   progressively hides empty tabs and the inspector — powering every block's
   `<block>_<pdk>_gds_view` (with **Devices** and **Nets** highlighting from
   `cells.binpb` and `circuit.binpb`) as well as the standalone
   `//ledare/view/layout:gds_view` CLI for arbitrary GDS files.

### Shared KLayout rendering engine & orthogonal union

- **Shared `.lyp` engine:** Reuse
  [`lyp.rs`](../../../ledare/view/layout/gds/lyp.rs), `data::look`, `PdkLayers`,
  and JSON layer serialization from `//ledare/view/layout/gds:gds_view_library`,
  mapping Ledare's logical layer names (`diff`, `poly`, `m1`, `capm`,
  `resistor`, `nwell`, …) through the PDK descriptor's `LayoutRules.layers` to
  their GDS layer/datatype entries. No PDK name appears in code.
- **Constant screen-pixel patterns & strokes:** Draw Logical and Proportional
  geometry on Canvas 2D using `gds_view`'s KLayout stipple, `stipple-offset`,
  brightness, and bitwise-OR transparency primitives so zooming never magnifies
  stipple pixels. Keep stipple phase locked to pans and still during zooms so
  patterns never swim.
- **Orthogonal rectangle union in Rust:** Before emitting Logical and
  Proportional shapes, union touching/overlapping rectangles per
  `(layer, group)` so abutting segments (e.g. MOSFET channel + S/D diffusion,
  rail + strap + contact pad on one net) render as clean polygons with no
  spurious interior seam lines.
- **Screen-space labels & collision avoidance:** Draw text and active constraint
  badges in screen pixels (so zooming into dense vias creates room rather than
  enlarging text), with a screen-space 2D bounding-box repulsion pass and short
  leader ticks so dense via constraints never overlap.

### Chat-friendly zoom, pan, swatches, and responsive layout

- **Navigation:** Explicit `−` / `Fit` / `+` segmented control, pinch-to-zoom
  (`Ctrl`/`⌘` + wheel and two-finger touch pinch), drag-pan, strict
  design-bounds clamping (fit zoom floor), and a transparent native
  `overflow: auto` scroll overlay (`overscroll-behavior: contain auto`,
  collapsed at `Fit`). Trackpad inertia stops cleanly at viewport edges, while a
  fresh scroll gesture starting at an edge chains natively out to the host page
  or chat window.
- **Layer swatches & hover highlighting:** `22×14` SVG patterned KLayout
  swatches (matching stipple, frame width/dash, and X-fill) with an inline
  dimmed diagonal slash when hidden (no separate visible checkboxes), and a
  gentle `0.48` background veil on hover that lifts the hovered layer, device,
  net, or statement to the top at full brightness without blacking out context.
- **Responsive layout (`ResizeObserver` class toggle):**
  - *Wide / near-fullscreen (≥ 860 px):* Top mode/zoom bar → Diagram canvas on
    the left with the explanation panel docked *below* the diagram, and a right
    sidebar (~270 px) with four tabs (**Layers | Devices | Nets | Statements**)
    holding fixed-row-height vertical scrollable lists.
  - *Narrow / inline chat (< 860 px):* Top bar → compact tab/rail layout with
    fixed-height swatch rows and non-shifting overlays → Diagram canvas →
    Explanation panel *below* the diagram so hovering controls never pushes the
    diagram out of sight.
- **Fragment isolation & `maud`:** Compile-time typed HTML via `maud`, same
  `--fragment`, `--id`, explicit `--height`, zero globals, and flat `#<id>`
  scoped CSS rules as `gds_view`
  ([layout_library.md](../../internal/decisions/layout_library.md#gds-and-rendering),
  "A GDS file is shown by `gds_view`, ...").

### Full IR & lowering coverage (v1 target)

All inputs come from build outputs already written by Rust/Python build steps
(`Expanded`, `Rows` initial & lowered, `Drawn`, `Declarations`, `Statements`,
`Circuit`, `Library` cells, `Pdk`, `.lyp`, derived source, and optional filled
`.gds`):

- **Elements:** MOSFET rows (with per-finger device attribution and dummies),
  tap rails, capacitor rows & unit arrays, resistor rows (with turned bodies and
  embedded body rails), diode rows, child cell rows (`cells`, mirrored
  instances, `RAIL` pins, `.left_end`/`.right_end` anchors), multi-frame stacks
  & inter-frame gaps.
- **Freedom & constraints:** Each free item's nearest limit on each side, a hard
  limit or order only, by one meaning across and up and down
  ([layout_library.md](../../internal/decisions/layout_library.md#gds-and-rendering),
  "The layout view calls a free item's nearest limit a hard limit ..."), vs.
  unordered peers; `mirror_x`, `half_turn`, `mirror_y` / `top_to_bottom`;
  `Distance` (`at_most` across x); `Within` (edge-flush `LEFT`/`RIGHT` vs.
  points-only); `Spacing` multipliers; `Width`; `SameMetal` (`NONE` / `EQUAL`
  with `Decision.crossings`); `Shielded`; `Cleared`; `Alike` equal-gap groups;
  `exact_gap` / `at_least` gaps; `meet`; `pass_through`; `exclude_fill`;
  `leave_open` (`open_layers`); `abut`; `pins_at`; `unpaired` pin diagnostics;
  all six relaxations (`least_widths`, `no_end_pads`, `no_notch_fill`,
  `least_end_caps`, `least_enclosures`, `least_spaces`),
  `no_matched_enclosures`, and `allow_unrelated_conductors`; `guard_rings` and
  `tap_distance` reaches.
- **Lowering choices:** Via cut counts/axes (`rooms`), `cuts_kept` (why a via
  stayed 1-cut), `OrderTaken` (completed open orders), `SideTaken` (via pad
  sides), and `end_rooms` (invisible end-pad keepout rooms).
- **Provenance:** Source file and line numbers (including derived sources and
  Starlark `callers` stacks).

### Static output for agents

Besides interactive HTML, the binary supports a static output mode for agents
and MR descriptions: a deterministic rendered image (PNG via `@napi-rs/canvas`
or static SVG) paired with a concise structured plain-text summary of the facts
a static image cannot show cleanly (freedom counts, unordered pairs, statements
with `why` prose, solver choices, and unpaired diagnostics).

### Out of scope for v1

- Conflict/failure lowering UI (agents resolve conflicts from structured
  lowering diagnostics; adding a conflict overlay later fits the same scene
  model).
- Hierarchical subcell drill-down (clicking a child instance to open its view).
- Multi-variant or multi-PDK side-by-side comparison on one page.
- Editing.

## Package layout & testing

- **`ledare/view/layout/gds/`** owns the GDS/KLayout foundation crate
  (`gds_view_library`: `lyp.rs`, `data.rs`, `json.rs`, `PdkLayers`, shared HTML
  helpers, and `gds_render.mjs` with zero routing dependencies), plus the
  `gds_view_library_test` and `lyp_pdk_test` unit tests.
- **`ledare/view/layout/`** owns the single unified layout viewer Rust crate and
  binaries (`layout_view`, `gds_view`, `js/*.mjs` bundled via `esbuild`,
  `html.rs`), the headless PNG binary (`layout_view_png`), and the
  viewer/KLayout comparison tests (`layout_view_test`, `gds_view_test`,
  `gds_view_klayout_test`), depending strictly one-way on
  `//ledare/view/layout/gds:gds_view_library`, `//ledare/layout/gds`,
  `@view_crates//:maud`, and the existing `buffa` Rust proto targets.
- **`ledare/layout/layout.bzl` & `ledare/ledare.bzl`** expose the lowering
  snapshot (`Drawn` + lowered `Rows`) from both stick diagrams (`.stk`) and
  procedural layouts (`.stk.star`) and declare manual `<block>_<pdk>_view` (HTML
  \+ `summary` output group, falling back to Mask-only on blocks without routing
  IR) and `<block>_<pdk>_gds_view` (`mask_only = True`, with Devices and Nets
  from `cells` and `circuit`).
- **Tests:** Rust unit tests for logical placement, orthogonal rectangle union,
  constraint & choice coverage, summary & SVG output, `Mask` GDS embedding, and
  fragment isolation; Node `jsdom` + `@napi-rs/canvas` tests under `rules_js`
  (`node:test`) for rendering, morphing, label non-overlap, zoom/pan/pinch,
  keyboard shortcuts, and `Mask` toggle; ESLint and Prettier via `--config=lint`
  and `//:format`.

## Milestones

1. **Foundation in `ledare/view/layout/gds/` (done):** Extracted KLayout's
   `.lyp` engine (`data::look`, `PdkLayers::named`, shared layer/stipple JSON
   writers), shared `gds_render.mjs` Canvas 2D renderer and patterned SVG swatch
   builder, and `maud` HTML generation.
2. **Core `layout_view` (done):** Rust scene builder (single/multi-frame, `.stk`
   & `.stk.star`, passives, diodes, child cells, orthogonal rectangle union) +
   Canvas 2D viewer (Logical ↔ Proportional morph, responsive 4-tab sidebar +
   bottom inspector, collision-free screen-space labels) verified interactively
   on `ota`, `miller_ota`, `dac_comparator`, `voltage_divider`, and
   `double_tail_procedural`.
3. **Complete IR & solver-choice coverage (done):** All 19 `Statement` variants,
   `Graph.distances`,
   `Expanded.{abut, pins_at, open_layers, top_to_bottom, meets, passed, fill_exclusions, unpaired}`,
   `Origin.callers`, guard rings,
   `Rows.{reaches, stepped, matched_groups, Contact.no_cuts}`, and
   `Drawn.{cuts_kept, end_rooms, choices.{rooms, orders, sides, gaps, frame_gaps}}`.
4. **Unified viewer under `ledare/view/layout/`, `Mask` mode, Bazel wiring &
   agent static mode (done):** Retired the separate `gds_view.js` UI shell in
   favor of one unified HTML/JS viewer (`js/*.mjs` + `gds_render.mjs`) placed
   under top-level `ledare/view/layout/`, ported `gds_view_klayout_test` and
   `gds_view_test` onto it, added Mask-only progressive chrome +
   `cells`/`circuit`-driven **Devices** and **Nets** highlighting (including
   hierarchical child placements), wired `<block>_<pdk>_gds_view`
   (`mask_only = True`), `<block>_<pdk>_view` (with `summary` output group), and
   `//ledare/view/layout:gds_view`, and added static `--summary`, `--svg`, and
   `//ledare/view/layout:layout_view_png`.
