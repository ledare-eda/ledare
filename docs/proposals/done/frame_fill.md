<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: each frame's fill mirrored about its own axes

Status: done on 2026-12-10. Steps 1 to 23 are built and merged on main, step 17
dropped, and the durable decisions are recorded in `docs/internal/decisions/`
(layout_library.md, routing.md, rows.md, signoff.md, specs.md, blocks.md and
netlists_and_simulation.md) and in `ledare/toolbox/ngspice/docs/decisions.md`.
The point left to discuss, a loop closed inside a block, gets a proposal of its
own (the user's decision 33). The switch model's simplification, which step 23
allows, is left for later (the user's decision 34). The downstream charge pump
is expected to drop its three fill violations when it moves its Ledare pin,
which is unverified until it does. The sections below keep the proposal's text
as written before and during the work, its citations of the code as they stood
then.

Built across these pull requests, in step order:

- **#260 (`64d584f41`):** the proposal.

- **#271 (step 1, `2d3e33d7c`):** the fill reads strips: `Cell.strips`
  (cell.proto's `FillStrip`) beside `Cell.top_to_bottom`, refused together; each
  strip's mirrored parts filled about its own axes, left to right, with a last
  run beside them (ledare/toolbox/fill/mirrored.rs's `strips_filled`); each
  strip run's frame kept by pruning; and the count's comparison with every
  strip's mirror top to bottom dropped, naming the frames
  (`FillMirrored.frames`, `MirroredFill.frames`). No layout wrote the list until
  step 2.

- **#277 (step 2, `4a60c1b08`):** the drawing writes each frame's strip. Stick's
  expansion says what each frame asks of its fill (`Expanded.frame_fills`), and
  a script's frame states `top_to_bottom = True` with its `axis`. The drawing
  program writes `Cell.strips` for every layout of several frames: each seam
  where a frame mirrored left to right keeps its strip as wide on each side of
  its axis as the gaps allow (draw_rows/strip_edges.rs), and each axis height
  from the placed rows and the lowering, refused where nothing establishes it.
  The Python `Cell` and the cell fingerprint carry the strips. The fixtures in
  ledare/tests/frame_fill_test pass on both PDKs. The Miller OTA's and
  `beside`'s fill changed; every layout of one frame fills as before, to the
  byte. Built without the `c1, tie, c2` fixture with equal gaps (step 2 below).

- **#274 (step 3, `daaa9e8dd`):** Stick's `capacitor_units`: the word in the
  front end, the expansion, the formatter and `stick_edit`; its feet taken by a
  wire of a track in the channel on the legs' side, each by a stub to a via
  beyond the row's bound that an order of its own holds, as is every other via
  on that wire whose stack reaches the plates' metal; two rows' facing feet
  sharing one via where nothing written parts them; every wire's column in
  brackets held against the joins written outside its brackets, which a diagram
  drew on the wrong side before; the feet's rule moved to the graph
  (ledare/layout/routing/unit_feet.rs), which holds a script and a diagram
  alike; rows of units as row images and in the centroid guard;
  procedural_comparisons_test holding diagrams of `pair_single` and `two_bit` to
  their scripts; and fixtures of diagrams of rows of units through DRC, LVS and
  symmetry on both PDKs.

- **#269 (step 4's block, before layout, `a54ae604f`):** `fd_ota`'s schematic,
  requirements, spec and sizing on both PDKs, without a layout.

- **#282 (`7e53d1a7e`):** `fd_ota`'s slewing activity steps the stage from its
  reset, as its use does; a sky130A input overshoot of 1.03 of Ledare's estimate
  of |V_GB| remains a known violation at the highest supply, with two ways to
  clear it in the block's README.

- **#396 (step 4a, `6ee5699d2`), top to bottom, `fd_ota_top_to_bottom`:**
  `blocks/fd_ota/fd_ota_top_to_bottom.stk` draws eight frames side by side
  aligned at one shared horizontal axis with
  `align_axes(ground_b, input, loads, output, resistors, cmfb, cmfb_loads, compensation)`
  (step 11): `bias` unmirrored directly in the parent frame with `ground_b` on
  the axis (`M10` `dummies = 1` on `sky130A`, R3), beside seven `mirror_y`-only
  subcells with no `|` (step 9) — `input_stage` (`M5`/`M16` with `dummies = 1`
  per half + 2D `M1/M2` quad), `loads_stage` (2D `M3/M4` quad), `output_stage`
  (`M6a/M6b` + `M7a/M7b`), `resistors_stage` (`RCa/RCb`, `RZa/RZb` with opposite
  `tap = "up"`/`"down"`, step 8), `cmfb_stage` (`M15` + 2D `M11/M12` quad),
  `cmfb_loads_stage` (`M13`/`M14` with `dummies = 2` in one well matching
  `M16`'s `SA`/`SB`), and `compensation_stage` (`CCa`/`CCb` `capacitors` rows
  above/below `tie_cc`, `10 × 30.4 µm` MP.9 plates with `exclude_fill` on
  gf180mcuD) — using `mirror_y(columns = {...})` (step 10) for all differential
  subcell and gap columns (including flush `m3` pin straps for `xa`/`xb` on
  `input_c`, step 19; R2, R4). Placing `cmfb`/`cmfb_loads` beside `resistors`
  and `compensation` at the far right (shortening `t_cm_u` to the
  `resistors`–`cmfb` gap and taking `t_cmfb_u` off `compensation`, with local
  `t_vss_sh`/`t_vdd_sh` supply shields from `bias` through `output`, outermost
  `t_xa`/`t_xb`, and mirrored `t_cm_l`/`t_cmfb_l` stubs) resolved `sky130A`
  post-layout CMFB settling (`58.03 → 48.28 ns`), and sharing
  `rz_length = 2.7 µm` resolved the `[sf, ll, 125 °C, 1.95 V]` phase margin
  (`59.42° → 60.90°`). On both PDKs, pre-layout specs (all 30 checked
  expectations; `area` runs only after layout), DRC (0 rule violations), LVS,
  matching, symmetry (0 parasitic mismatches, 0 fill-caused exceptions),
  sign-off, `fd_ota_top_to_bottom_strips_test` (all seven mirrored strips
  sharing one `twice_axis_y` tied to their placed subcells, no `axis_x`),
  `max_area`, and `fd_ota_top_to_bottom_layout_golden.txtpb` (`14,106.1 µm²`
  sky130A, `21,764.5 µm²` gf180mcuD) pass. `gf180mcuD`'s full 225-condition
  post-layout spec passes all 31/31 expectations (`common_mode_settling`
  `36.93 / 36.23 ns`, `phase_margin` `61.91°`), and `sky130A`'s post-layout spec
  passes all 31/31 expectations (`Spec: OK`,
  `"after layout, 25 of 225 conditions"`, `phase_margin` `60.96°` idle /
  `60.90°` swing, `common_mode_settling` `48.28 / 47.48 ns`) with step 22's
  ngspice patch (#372), which landed before it.

- **#370 (step 4b, `d7337c242`), left to right, `fd_ota`:**
  `blocks/fd_ota/fd_ota.stk` draws the five frames side by side with one subcell
  per frame (`bias_cell`, `input_stage`, `output_stage`, `compensation_stage`,
  `cmfb_stage`), `bias` unmirrored (R3), each symmetric frame mirrored about its
  own vertical axis with `CCa`/`CCb` as a mirrored `capacitor_units` row (R1),
  inter-frame routing verified by symmetry (R4), both step-13 workarounds
  (`left_of(cm_ccr, nb_cl)` and `left_of(vss_pin, vss_b)`) and 13 redundant
  same-frame `above(...)` orders removed, and `gf180mcuD`'s Miller capacitors
  sized at `10 × 30.4 µm` to meet MP.9 with no `non_minimum_size` decline.
  `blocks/fd_ota/fd_ota.spec` applies decision 25's 25-condition `after_layout`
  subset to `slewing` and `common_mode_loop` on `sky130A` while keeping all 225
  conditions on `gf180mcuD`. On both PDKs, pre-layout specs, DRC (0 rule
  violations), LVS, matching, symmetry (0 parasitic mismatches, 0 fill-caused
  exceptions), sign-off (with all source-on-body rows butted on gf180mcuD except
  1-finger `M10`'s drain end), `fd_ota_strips_test` (tying each strip's axis to
  its placed subcell), `max_area`, and `fd_ota_layout_golden.txtpb`
  (`11,806.9 µm²` sky130A, `15,010.6 µm²` gf180mcuD after step 14 `#351`, MP.9
  plates, and the post-layout fix) pass. Initial `sky130A` post-layout testing
  with step 22's patch found two layout-induced failures — `phase_margin`
  `49.65 deg` from `633.1 Ω` of compensation-path wiring resistance (`M1`/`M2`
  drain→`RZ`→`CC`→`M6` drain) and `output_range` (`1.3016 V` mean, `45.37 mV`
  3σ) from `SA`/`SB` LOD skew between `M16` (16f) vs `M13` (8f) and `M3`/`M4`
  (dummies) vs `M10` (no dummies) driving the CMFB pair to an 82/18 % split —
  resolved by splitting `M16` into two rows matching `M13 | M14` (8 fingers per
  row on `sky130A`, 4 per row on `gf180mcuD`), adding `dummies = 1` on `M10`
  (`sky130A`), and setting `rz_multiplier = 4`, `rz_length = 2.7 µm` on
  `sky130A` (keeping all 30 pre-layout expectations passing on both PDKs —
  `sky130A` worst pre-layout phase margin `61.45°` — while balancing
  `ff/hl/-40 °C` and `sf/ll/125 °C` against the top-to-bottom layout in its
  original frame order (`rz_length = 2.5 µm`), whose tied-terminal Miller-path
  wiring resistance (`M1` drain → `RZa` → `CCa` → `M6a` drain) was `289.5 Ω`
  lower (`340.6` vs `630.1 Ω`), bringing step 4a's reordered layout to 31/31
  passing with `60.90°` worst phase margin). Pre-layout specs pass all 30
  checked expectations on both PDKs (`area` runs only after layout);
  `gf180mcuD`'s full 225-condition post-layout spec passes all 31/31
  expectations (`outp_at_output_low_3sigma` improved `45.72 → 40.51 mV`), and
  `sky130A`'s post-layout spec passes all 31/31 expectations (`Spec: OK`,
  `"after layout, 25 of 225 conditions"`) with step 22's ngspice patch (#372),
  which landed before it.

- **#301 (step 5, `438f69081`):** diagnosability of frames side by side. (a) The
  drawing gives each lowering request its diagram's frames and items
  (lowering.proto's `Parts`, draw/drawing_parts.rs). A conflict's narrowing
  drops them whole, by plain solves within 32 trials a level and half of its
  budget, before rows, and names those that it kept (`Conflict.parts`). A
  narrowing that stops says its rows by them, not its first 30. Its solves get a
  fifth of the work limit asked for, 10 at a build's. On `a_three_frames.stk` it
  now ends with 8 rows where it stopped at 199,510. (b) A strap that lands on a
  rail's end beyond which the rail lists a column that the strap doesn't: the
  front end refuses it where nothing can part them (the column at or above the
  strap's layer, the strap on another rail too, the rail of its PDK's height),
  and elsewhere the lowering's failure that names them says what to write. Both
  say to move the join to the strap. No layout moved.

- **#298 (step 6, `0e95915f8`):** subcells hold rows of capacitor units: a
  diagram's subcell may draw some of a capacitor's units, its part counting its
  share and the pairs that it pictures as a script's does; the front end's
  refusal is gone. `diagram_paired` and `diagram_paired_through` in
  ledare/tests/ paired_tiles_test pass DRC, LVS and the symmetry test on both
  PDKs.

- **#302 (step 7, `ca3ce26c5`):** frames side by side place rows of cells, and
  so subcells: a frame's facing reads its rows of cells' cells' shapes by the
  rules that cells side by side and a row of cells stacked with others keep, one
  implementation shared with the rows' placement (layout/rows/cell_rules.rs), an
  `exclude_fill`'s members in one frame, and its boxes over two rows as a band
  across; the lowering moves each frame's cells and faces them alike; a frame of
  rows of cells aligns at a tap row or its top or bottom; a meet across frames
  stays refused, saying why; and a subcell's own top-to-bottom axis, recorded in
  its cell, is a fourth axis source that a frame relies on by naming the row.
  The fixtures `cells_pairs` and `cells_axis` pass on both PDKs; no layout
  golden moved.

- **#306 (step 8, `a9a6620b1`):** resistor rows as top-to-bottom images with
  required `tap = "down" | "up"` (no default) across Stick, procedural scripts,
  the rows crate, and Python's `passives.resistors`. Drawing `tap = "up"`
  reflects the canonical `tap = "down"` geometry across y = 0 while keeping
  `flipped`/`turned` terminal ends unchanged; paired resistor rows draw from
  their partner's image (`passives::resistors_as_image` and
  `resistor_image_partners`) so off-midpoint contact arrays (including 1,005 nm
  wide `gf180mcuD` resistors under `half_turn`) reflect onto the grid while
  keeping terminal names and `Sized` cut ownership. A `mirror_y` (or `half_turn`
  without `about`) pairing two resistor rows always makes them each other's
  images with opposite `tap` sides and establishes a multi-frame `mirror_y`
  strip's horizontal axis height. Fixtures in ledare/tests/resistor_images_test
  pass DRC, LVS, matching, symmetry and `strips_test` on both PDKs (plus
  `half_turn_odd_width` at 1,005 nm on `gf180mcuD`).

- **#325 (step 9, `74ad0aeaa`):** subcells mirrored top to bottom:
  `Part.top_to_bottom` (strictly the subcell's own fill/axis declaration, never
  inherited from callees and conferring no pair credit by itself),
  `Part.top_to_bottom_devices` (strictly verified whole-owned horizontal
  `mirror_y` paired devices — never `half_turn`, never non-subcell instance rows
  — from checked whole-frame `mirror_y` passive rows and placed-geometry-checked
  transistor rows in Stick, and placement-checked `mirror_y` passive row
  `images` in scripts, composed device-by-device across lone 0°/180° callees),
  and `Part.left_to_right_devices` (owned pairs where every own occurrence
  mirrors across vertical `|` and every callee drawing either member stands
  alone, turned 0°/180°, with `axis` and both members in its own
  `left_to_right_devices`) keep vertical and horizontal pair evidence apart with
  no empty-list fallback; `stick/expansion/declarations.rs::images` emits
  transistor `RowImage { a, b, across: false }` in `DeclaredFrame.images` solely
  for subcells claiming top-to-bottom transistor credit (leaving flat layouts
  unchanged), `rows/native.rs::check_transistor_images` verifies their placed
  geometry (`kind`, reflected `shapes`, and per-slot `fingers` — deciding
  diffusion sharing and contact equivalence authoritatively without a syntactic
  mark pre-check in Stick), and `rows/inputs.rs::statement_transistor_images`
  credits them locally after `let axis = ...` (while schematic child-block
  instance pairs keep their vertical `|` rule); `cuts::Tree::rules` adds
  `Cut.left_to_right_devices` alongside `Cut.top_to_bottom_devices` and requires
  explicit vertical (`axis && left_to_right_devices`) or horizontal
  (`top_to_bottom_devices`) evidence for every whole-owned pair (refusing a
  borrowed unpaired vertical axis such as `M5 | M5` beside unmirrored `M1 / M2`,
  while keeping quarter-turn refusals for both axes);
  `stick/frontend/symmetry.rs::subcell_capacitor_pairs` refuses passive pairs in
  multi-frame subcells or single-frame subcells lacking a whole-frame `mirror_y`
  (only whole-frame `mirror_y` earns `Part.top_to_bottom_devices` credit) and
  `procedural/frames.rs::images_in` lifts subcell refusals under
  `top_to_bottom(...)` before single-frame `place_rows(...)` while refusing
  `half_turn` in subcells (keeping flat multi-frame
  `frame(..., top_to_bottom = True, images = [(_, _, "half_turn")])` midpoint
  behavior intact); `stick/frontend/checks.rs::axis_cells` and
  `procedural/frames.rs::check` refuse `axis = row` at the front end / host when
  a callee wrapper declares no top-to-bottom axis of its own;
  `recorder.rs::top_to_bottom_axes` includes only `mirror_y` (`!across`)
  `images` for subcells alongside any explicit `axis`, and `draw/strips.rs`'s
  `own_axis` refuses actively disagreeing sources before writing
  `Geometry.twice_axis_y`; `rows/inputs.rs::check_pairs_for` and
  `frames_mirroring_pairs` require explicit `left_to_right_devices` separate
  from `top_to_bottom_devices` so dual-axis pairs keep left-to-right fill and
  `|` checking while top-to-bottom-only pairs and borrowed vertical axes never
  turn on `|` or left-to-right fill. Fixtures in `ledare/tests/frame_fill_test`
  (`subcell_mirror_y_mos`, `subcell_mirror_y_equivalent_diffusion`,
  `subcell_mirror_y_caps`, `subcell_mirror_y_caps_script`,
  `subcell_mirror_y_both_axes_caps`, `subcell_mirror_y_nested_caps_script`,
  `subcell_mirror_y_res`, and `flat_half_turn_script`) pass DRC, LVS, matching,
  symmetry (zero waivers) and `strips_test` on both PDKs, and `refusals_test`
  covers all eight probe refusals on both PDKs; no block layout golden moved.

- **#310 (step 10, `a58076515`):** `mirror_y(columns = {a: b})` in Stick's front
  end and expansion to pair two distinct columns at one x while unwritten
  columns stay their own images, with `{c: c}` refusal, effective
  bound/order/transitive checks, `unordered_alike` for distinct pairs,
  `over_parts`, unpaired-column hints, matched top/bottom boundary pairs for
  distinct paired columns, free-`y` `about = track` anchoring, and emitted-graph
  x-equality checking (`check_x_equalities`). Fixtures in
  ledare/tests/mirror_y_columns_test pass DRC, LVS, matching, symmetry, and
  `columns_test` on both PDKs.

- **#327 (step 11, `499e2a14b`):** aligning frames side by side at their
  horizontal axes via `AlignLink`, Stick's `align_axes(...)` (decision 18),
  single-row placement anchors (rail, subcell's recorded
  `Geometry.twice_axis_y`, or self-image passive row; decision 19), and
  procedural `place_rows(..., align = (...))` (decision 20). Fixtures in
  `ledare/tests/frame_fill_test` (`different_net_rails`, `self_image_cap_axis`,
  `subcells_axes_bottom`, `subcells_axes_rail`, `subcells_aligned_script`) and
  step 11 refusals pass on both PDKs.

- **#329 (step 12, `c17ef0acf`):** sign-off's `butted_taps` partitions the
  cell's own fingers (including flattened subcells) within each finger's drawing
  scope by that drawing's recorded transistor rows (`own_transistor_rows` in
  `ledare/signoff/cells/cells.rs`), filtering planned fingers by device and
  direction before spatial candidate generation, resolving overlapping `active`
  boxes within a scope by row plan, and recording unresolved ambiguity (with
  sorted record boxes) as a `butted_taps` sign-off error where checked (skipping
  row measurement when unchecked), falls back to connected diffusion built from
  the scope's drawn `"diff"` shapes for unrecorded fingers (accepting only one
  clean row per diffusion component and reporting `butted_taps` ambiguity naming
  the devices on branched components), and follows connected diffusion within
  the row through any connected outer dummies while keeping the live device as
  the finding's owner, eliminating the cross-frame false positive on `fd_ota`'s
  `M14` and holding interior frames' row ends.

- **#331 (step 13, `5d8a45b12`):** frame span and orders for columns whose
  landings are all in other frames in Stick's front end (`checks.rs`,
  `shield.rs`, `symmetry.rs`) and expansion (`orders.rs`). A column declared in
  frame `f` with no own-frame landings and at least one foreign landing falls
  back to full-frame span `(-1, lines[f].len())` in `f` regardless of `to`
  wherever heights remain unresolved, while authored vertical relations
  (`above`, frame band/track order, and horizontal wire/strap run membership)
  rule out proven disjoint column and band pairs and two such columns landing
  solely in one shared foreign frame `lf` compare in `lf`; explicit `left_of`
  checks bound relations and run membership across all frames including foreign
  via endpoints (backed by expansion's emitted-graph conflict check); `most_gap`
  stays on proven `span_in_frame` spans; `shield` evaluates a foreign-only
  signal column landing solely in one neighbouring frame `lf` across `lf`'s
  heights (using proven `span_in_frame(..., lf)` for candidate shields while
  still checking any in-between metal whose height can't be ruled out); and
  `ColumnMetal` carries height spans on runs, joins, and pins so
  `Bound::Columns`, `Bound::End`, and `withins` emit for multi-frame drops,
  single-`to` foreign-only columns, and single-station foreign-only columns.
  Covered by front-end, expansion, and dual-PDK drawn lowering tests
  (`foreign_column_orders.stk`, `foreign_column_probes.stk`,
  `foreign_column_drop.stk`, `expansion_e5.rs`), with zero block layout goldens
  moved.

- **#351 (step 14, `f18893637`):** native access lanes (`lane_metal`,
  `lane_bounds`) take
  `tech.drawn_space(&terminal.layer, None, LeastRows::default())` instead of the
  graph-wide maximum segment space (removing `default_space` from `Lanes` /
  `OwnedLanes`, Candidate A), and layerless-object orders in `order_gap` and
  `order_differences` (`graph_rows.rs`, `spacings.rs`) use per-layer spacing
  against layered items (Option 1: `order.layers` when scoped, and the largest
  drawn space computed once across the layered item's selected footprints when
  unscoped), keeping `OrderSpaces.default_space` solely for unscoped
  `(None, None)` orders between two layerless objects; minimal diagram
  adjustments in `current_dac.stk`, `double_tail.stk`, and `inverter.stk`
  (`y_pin` exporting its whole `m3` column with `pin = True`, keeping
  `to = "top"`, so `buffer` joins narrow `sky130A` step-down stages down to
  `0.35×` without widening any cell); regression tests showing `m1` lanes and
  `m1`-to-layerless orders unaffected by an `m5` segment elsewhere; and updated
  goldens, baselines, and docs (`docs/lowering.md`, `routing.md`, `blocks.md`,
  `netlists_and_simulation.md`).

- **#332 (step 15, `ecf7a6f23`):** ngspice's KLU interface
  (`third_party/ngspice/klu_refactor_rgrowth.patch`) checks `klu_rgrowth` after
  `klu_refactor` and `SMPreorder` outside active `klu_refine` real DC solves,
  factors anew with `klu_factor` while keeping the prior `Numeric` object until
  a replacement succeeds (escalating `Common->tol` through `{0.1, 0.5, 1.0}`
  until `rgrowth >= 1e-2` and restoring `Common->tol`) where `rgrowth` falls
  below `max(1e-4, 1e-2 * rg_initial)`, verifies the power-of-two row-normalized
  linear residual if severe growth remains after exhausting the ladder, and
  returns solve status from `SMPsolve` (before modifying `RHS` on any rejected
  non-empty solve) to every KLU real-solve caller (`NIiter` and `TFanal`, plus
  `TFanal`'s `CKTop`), leaving `CKTop`/`DCtran` retry/fallback drivers and
  SPARSE failure handling unchanged (driver error reporting left for a separate
  future patch). Unblocks `fd_ota`'s post-layout transients while leaving the
  measured healthy decks (60 sampled extracted post-layout decks across 9 blocks
  and 3 full Bazel post-layout specs) bit-identical with zero trips. Regressed
  by `//third_party/ngspice:klu_refactor_rgrowth_test` (with standalone
  reproducer `third_party/ngspice/klu_refactor_rgrowth_repro.cir`) and recorded
  in `ledare/toolbox/ngspice/docs/decisions.md`.

- **#354 (step 16, `d46cbbefe`):** sky130A's extracted netlists. The extraction
  prunes weak parallel fill-in paths at 0.1 % (`extresist prune 1e-3`, in
  ledare/toolbox/extraction/extract.rs) and sets sky130A's well taps at 0 mΩ/sq
  (`third_party/pdk/sky130_magic_extraction.patch`), keeping transistor
  diffusion at 1 mΩ/sq, as zeroing it too moved the node on which Magic lumps
  the StrongARM's `tail` coupling, and with it the block's offset (step 21's
  cause). `fd_ota`'s sky130A extraction fell from 18,301 to 6,228 resistors and
  from 5,933 to 2,027 nodes, its largest resistor from 551 GΩ to 788 kΩ. Across
  all 173 block symmetry and post-layout tests on both PDKs no pass or fail
  changed and no symmetry mismatch appeared, and summed elapsed action time fell
  38.9 % on sky130A. Recorded in
  [decisions/signoff.md](../../internal/decisions/signoff.md#extraction).

- **Step 17, dropped:** a per-test transient solver, dropped after step 16's
  measurements (the user's decision 22); see Not chosen.

- **#353 (step 18, `cf51a1f25`):** fewer conditions or samples after layout than
  before. A `.spec` test's
  `after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`
  runs a strict subset of its pre-layout conditions, or fewer Monte Carlo
  samples, in the post-layout spec, validated on both checks and recorded in
  `SpecReport.postlayout_subsets`. The sign-off table keeps `Spec` rated `OK`
  with a post-layout subset clause after its rating, and the report, table and
  views state the coverage left out.

- **#347 (step 19, `fc4454f4f`):** cell-pin height overlap for paired `mirror_y`
  columns. `ledare/layout/stick/expansion/orders.rs`'s `facing_on` compares
  columns that meet only at pins of one `Def::Cells` row by their placed pin
  y-ranges (extending runs from `made.chain` endpoints, including cross-frame
  columns, across flush `Pin` stations, `Via.at`, `Via.on`, and gap vias
  directly between two pins of that row), so columns landing on disjoint top and
  bottom pins of the same row of cells no longer emit a conflicting
  `left_of(a, b)` under `mirror_y(columns = {a: b})`, while overlapping,
  touching, crossed, same-direction, and passing-through runs remain refused.
  `ledare/layout/stick/frontend/checks.rs` agrees by deferring pairs whose
  line-index overlap meets only at bracketed `Def::Cells` pin landings (without
  passing strictly through that row) to expansion while keeping `Bound::Columns`
  intact, and step 13's `check_explicit_left_of_conflicts` in `orders.rs`
  catches deferred `left_of` statements that contradict emitted bound orders at
  the authored statement even without `mirror_y`. Drawn two-PDK fixture
  `flush_cell_pins` in `ledare/tests/mirror_y_columns_test` passes DRC, LVS,
  matching, symmetry, and `columns_test` on both PDKs; no existing block layout
  golden moved.

- **#355 (step 20, `6ba3544a4`):** KLU's escalation steps skip the marginal
  `0.1` tolerance (`tol_ladder` narrowed from `{0.1, 0.5, 1.0}` to `{0.5, 1.0}`,
  keeping `KLU_RGROWTH_FACTOR_TARGET = 1e-2`). Eliminates the marginal
  `tol = 0.1` Newton stalls on `fd_ota`'s smaller `sky130A` extracted netlists
  (`prune1e-3_tap0` solves all four corners in 45.4–49.1 s at exact SPARSE
  iteration counts `9,045`–`9,087` with 0 rejected timepoints and `<= 4.98e-8 V`
  vs SPARSE, down from 66–184 s and a >900 s timeout on `fs_hl`, taking 4
  `klu_factor` evaluations against 5 on step 15's ladder for `tt` and 7 under
  alternatives (b)/(c1); `prune1e-4_tap0` solves all four corners in 68.6–80.0
  s, down from 86–486 s), trades 22–27 % more LU non-zeros on six cached
  extracted `gf180mcuD` `fd_ota` decks (in a replay of the 800-equation `ff`
  deck, total non-zeros rose from `24,158` to `29,909` while Newton iterations
  fell from `10,768` to `9,038` and total analysis time stayed ~`4.72 s`),
  leaves the 60-deck non-tripping sample and `strongarm_four_tracks` `sky130A`
  post-layout (160/160 decks) bit-identical to step 15, leaves
  `klu_refactor_rgrowth_repro.cir` digit-for-digit identical with 4 factor
  evaluations instead of 5, and moves only the `fd_ota` pre-layout transient
  subset that previously stopped at `0.1` (`<= 2.58e-11 V`, unchanged fill-in).
  Regressed by `//third_party/ngspice:klu_refactor_rgrowth_test` and recorded in
  `ledare/toolbox/ngspice/docs/decisions.md`.

- **#363 (step 21, `69940a00b`):** a net's coupling capacitance lumped on one
  node. The extraction moves single-attachment inter-net and floating-fill
  coupling on port-less multi-node resistive nets from Magic's one attachment
  node to the net's electrical 1-median, weighted by device terminals and
  splitting near-ties within 1 % equally
  (ledare/toolbox/extraction/coupling_center.rs), conserving each net pair's
  capacitance; ported nets stay lumped. `named.rs` breaks near-tied largest
  capacitances by node name, and the symmetry report, the sign-off table and its
  view add a non-gating `Coupling placement` note across mirrored terminals.
  Every centred `tail` bus now sits at 0–0.011 Ω, and across the symmetry,
  post-layout and framework suites no pass or fail changed and no new symmetry
  mismatch appeared. Recorded in
  [decisions/signoff.md](../../internal/decisions/signoff.md#extraction).

- **#372 (step 22, `b66c0cfa3`):** ngspice defers B-source parse-tree arithmetic
  range errors (`E_PARMVAL` in `PTeval` / `ASRCload`,
  `third_party/ngspice/ifeval_discarded_errors.patch`) inside retryable Newton
  solves (`NIiter`, `CKTop`, `DCtran` timepoint retry loop, `DCtrCurv` and
  `EVTop` continuation + fallback), discarding buffered errors whenever any
  deferred scope ends successfully (at any nesting depth, so a recovered
  attempt's overflow is not flushed on a later unrelated failure) and flushing
  them to `stderr` (with `ft_stricterror` preserved) when failure reaches depth
  `0` or `CKTop` exhausts stepping, while keeping non-iterative
  `MODETRANOP && MODEUIC` (`.ic`), `MODEINITSMSIG`, `ASRCpzLoad`,
  `inp_evaluate_temper`, and `E_PANIC` immediate. Unblocks step 4b's
  `fd_ota_sky130A_postlayout` pool (`287 / 287` requests pass `solver/kernel`,
  `0` failures; both named decks `04b52f10…` and `fd6c050f…` drop from `16` to
  `0` `Error:` lines with `9/9` `.show` files bit-identical and `18/18` `.raw`
  files byte-identical after stripping their `Date:` header timestamp) while
  leaving all `45 / 45` sampled healthy extracted post-layout decks across `12`
  pools / `8` blocks on both PDKs (including all four `sky130A` `res_high_po`
  blocks) bit-identical (`session.binpb`, `.arrow`, `.show`, and
  timestamp-stripped `.raw`) with identical messages. Regressed by
  `//third_party/ngspice:ifeval_discarded_errors_test` (with standalone
  reproducer `third_party/ngspice/ifeval_discarded_errors_repro.cir`) and
  recorded in `ledare/toolbox/ngspice/docs/decisions.md`.

- **#390 (step 23, `c5199f7d2`):** KLU's block triangular form matches a circuit
  matrix's columns as an MNA preorder does, by a structural heuristic, before it
  searches any augmenting path
  (`third_party/ngspice/klu_btf_mna_matching.patch`), with the circuit matrix
  unchanged. On `fd_ota`, the spread of KLU's non-zeros across 7 card orderings
  falls from 1.48–1.67 times to 1.02, no ordering escalates to
  `Common->tol = 0.5`, and four 225 ns transients take 0.64 of the CPU on
  `gf180mcuD` and 0.21 on `sky130A`; 94 of 102 sampled decks of every block stay
  bit-identical (`fd_ota`'s within `5.7e-9 V`), and 115 of 121 spec reports
  byte-identical. That card order then moves KLU's ordering no more than AMD's
  own tie-breaking was measured on those decks, not shown for every circuit.
  Regressed by `//third_party/ngspice:klu_btf_mna_matching_test` (with
  reproducer `third_party/ngspice/klu_btf_mna_matching_repro.cir`) and recorded
  in `ledare/toolbox/ngspice/docs/decisions.md`. Its first version, a zero
  diagonal on every node equation, was reworked into this matching (the user's
  decision 32), and #383, which tightened step 21's tie tolerance instead, was
  closed (the user's decision 31).

Proposed on 2026-12-06, from a downstream project's bug report on its
comparator's charge pump, and its open points decided by the user on that day
([The user's decisions](#the-users-decisions)). Figures are of main `3733461ca`
and of the reports cited.

A block's fill follows its symmetry where the symmetry is stated: a frame of a
layout of frames side by side gets fill mirrored about its own axes, left to
right where its rows have an axis and top to bottom where its symmetry
statements turn the whole frame over, as the layout of one frame gets today. The
rest of the cell keeps the generator's own fill. A layout of one frame fills
exactly as it does now. A new block, drawn in frames both ways, exercises it,
and Stick gains `capacitor_units` so that both of its layouts are diagrams.

## Why

A block's symmetry statements speak of their frame, but its fill has one mirror
for the whole cell. The fill is mirrored left to right about x = 0, which is the
first frame's axis, and top to bottom only in a layout of one frame
([layout.md](../../layout.md#fill)). So in a layout of several frames:

- **A left-right pair in any frame but the first gets fill that ignores its
  axis.** stick_format.md says so: "The block keeps one axis, its first frame's,
  about which its one fill is mirrored; a pair about another frame's axis ...
  gets no fill of its own mirrored so." This is the common analog case, a
  differential stage in a frame beside another.
- **A frame that is its own image top to bottom gets no fill mirrored so**, even
  where every frame is mirrored about one height. The downstream charge pump is
  three frames side by side, two of them `mirror_y` with their axes at one
  height, and its symmetry test refuses supply couplings of nets whose drawn
  shapes are mirror images: a and b to vss 2.281 against 2.325 fF, uN and uP to
  vss 0.3171 against 0.2966 fF, vbn and vbp to vdd 2.457 against 2.505 fF. The
  block lists them as known violations.

Fill causes such failures; Ledare has measured it twice. The mirror bank, drawn
from its diagram with its fill mirrored across the axis alone, failed sky130A's
symmetry check at C(outa,vss)/C(outb,vss) 1.047/1.132 fF, and read 1.038/1.038
with the fill mirrored top to bottom too. The two-frame capacitor pair fixture
coupled its outputs to ground 3.774 and 3.907 fF on sky130A until one
`exclude_fill` covered both capacitors.

The failure gives no hint of its cause: a user sees couplings 2 % to 7 % apart
and must find layout.md's sentence to learn why. The one remedy, `exclude_fill`,
takes passive rows, so mismatched wiring and transistors can only be listed as
known violations, and GF180MCU's 10.8 asks for minimal NDMY over active
transistors anyway.

Ledare's own blocks never meet it. Only the Miller OTA has several frames, and
its pairs are all in its first frame (`core`); its `second` and `compensation`
frames hold no pair. The limit surfaced first downstream, on a block of the kind
a user would draw.

The limit was never weighed on its own. It came from the meaning that
`Cell.top_to_bottom` had when blocks got their own fill (`1093b3351`): a claim
that the whole drawing is its own image top to bottom, which only a statement of
the whole layout could make, and no statement in a frame among several speaks of
the whole layout. Stick kept the rule when it took over from pictures
(`b10995d33`). The capacitor pairs proposal accepted it as a stated limit
([Several frames](capacitor_pairs.md#several-frames)). Then #82 narrowed the
flag to a request for mirrored fill, with no claim about the drawing and no
check of it, which removed the reason for the limit. The rule stayed.

## Where the code stands

- **The cell's flag.** `Cell.top_to_bottom` (ledare/layout/cell.proto) asks for
  fill mirrored across the drawn box's middle row. Stick's expansion sets
  `Expanded.top_to_bottom` for a layout of one frame with a `mirror_y` without
  `within` (`top_to_bottom` and `marks_fill` in
  ledare/layout/stick/expansion/symmetry.rs). A script sets it by
  `top_to_bottom()` (ledare/layout/procedural/holds.rs), which
  ledare/layout/procedural/frames.rs refuses of frames side by side. The drawing
  program copies it to the cell (`mark` in ledare/layout/draw/applied.rs).
- **The fill.** ledare/toolbox/fill/fill.rs gives each cell a `Plan`: `mirrored`
  where the PDK asks for mirrored fill and the module declares pairs, and
  `across_middle` where the cell's flag is set too. mirrored.rs's `filled` runs
  the generator twice at most: once over the part left of x = 0 (and below the
  middle row where `across_middle`) inside the band `[-half, +half]`, with the
  images of every shape right of the axis (and above the row) beside it, then
  mirrors those squares; and once beyond the band, with the band's squares
  beside it. It keeps half the generator's space between squares from the axis
  and the row, and blocks the parts of boundary rings that images hide.
- **The count.** A separate action (`count_mirrored` in fill.rs, run by
  fill_mirrored_main.rs) counts the top cell's own fill against the axis-only
  fill where `across_middle`, for the sign-off table's ungraded `Note` line
  "Fill mirrored across the middle".
- **The frames as placed.** rows/placed.proto's `Frame` gives each frame's
  `offset`, how far right it moved, which places its axis, since its rows align
  on its own x = 0; its `envelope`, the box of its rows; and its `extent`.
  Frames side by side don't overlap: each stands at least its stated gap from
  the one before, between their envelopes. The drawing program has them after
  placement (`placed` in applied.rs).
- **A frame's axes.** Left to right, a frame's rows stand on its axis, and
  `finish` checks the schematic's pairs per frame, each frame's rows mirrored
  about its own axis. A `|` alone proves no pair, as `M0 | M0` is its own image.
  Frames side by side place no row of cells yet (`place_frames` in
  ledare/layout/rows/native.rs refuses one), so no lone cell or subcell stands
  on a frame's axis there. Up and down, a `mirror_y`'s centre is free only where
  its lines hold no band (frontend/symmetry.rs). Otherwise it is the midpoint of
  two pins that are each other's images, a written `about` or the first of its
  candidate sets, which the lowering reads from the pins' windows (graph.proto's
  `Correspondence.about`). A statement that pairs no placed node writes no
  correspondence at all.

## The design

### Each frame's strip

In a layout of several frames, the drawn box is cut across into strips, one per
frame, over the box's full height. The first frame's strip starts at the box's
left edge, and the last frame's ends at its right edge, of the cell's box as
finally written, which `finish` may draw past. Between two neighbours, the seam
stands in the gap between their envelopes, never inside a frame's rows:

- **A frame mirrored left to right needs its strip as wide on each side of its
  axis** `a`, so that the fill mirrors all of it. Its strip's left edge `L`, the
  box's edge or the seam before, needs the seam on its right at `2a - L`; the
  box's right edge `R` needs the last frame's seam on its left at `2a - R`; and
  a frame between two seams needs the first where the next gap can mirror it.
- **The seam is the gap's middle, rounded down to the grid, clamped into what
  both neighbours' needs allow, then into the gap**, so that a need the gap
  can't meet is met as nearly as it allows. Where the two neighbours' needs
  conflict, the seam is the gap's middle clamped into the gap. A frame mirrored
  top to bottom alone needs nothing across.
- **One pass left to right settles the seams.** A seam's needs read the seam on
  its left, settled already, and of its right only the envelopes and the box,
  which nothing moves. It looks one gap ahead, so before two frames mirrored
  left to right in a row, a seam that no frame on its left fixes stands where
  the first can mirror it, though perhaps not where the second can then mirror
  that.

A seam at the gap's middle alone would leave a mirrored frame's strip lopsided
where its other edge stands farther out, unmirrored beyond its band. The Miller
OTA's `core` on gf180mcuD shows it: its box edge stands 12315 nm left of its
axis and its gap's middle 11770 nm right, which left 545 nm of its strip
unmirrored and moved C(inn,vss) and C(inp,vss) from 0.45 to 0.66 of their limit
apart. With the seam at 12315 nm, they stand 0.47 of it apart.

The envelopes order the strips; the frames' shapes and the routing may cross a
seam, and the fill reads them wherever they stand. A strip spans its gaps rather
than its frame's envelope alone, so that a frame's end columns and the tracks
that reach past its rows are mirrored with it.

### A strip's mirrors

A strip of a layout of several frames is mirrored:

- **Left to right** about its frame's axis, x = its `offset`, where the pairs
  check finds a pair of the schematic's, two different devices, mirrored about
  that axis in the frame's rows; or where the frame's statements include a
  `mirror_x` without `within`, which states its wiring mirrored about that axis
  though it may hold no pair of devices.
- **Top to bottom** about its frame's axis height, where the frame's statements
  include a `mirror_y` without `within`, or where a script's frame states
  `top_to_bottom`.
- **Both**, inside both bands, where both hold, so that the fill there is
  invariant under a half turn about the frame's centre too, as one frame's is
  now.

Both stay gated as today: the PDK's `Fill.mirrored`, and a module that declares
pairs or mirrored devices (`pairs(module) or mirrored(module)` in fill.rs). A
frame's left-right axis is its placed `offset`, as Stick's `mirror_x` takes it
(expansion/contacts.rs's `axis`). A frame that holds no pair and no statement,
such as a bias frame or the charge pump's logic, mirrors nothing and keeps the
generator's own fill.

A layout of one frame keeps today's rule and today's record exactly: the drawn
box is mirrored left to right about x = 0 wherever the module declares pairs,
and top to bottom about its middle row where its `mirror_y` without `within` or
a script's `top_to_bottom()` asks (`Cell.top_to_bottom`).

### A frame's axis height

A strip is mirrored top to bottom about an axis height that the layout
establishes, from up to three sources of the frame's qualifying statement (its
`mirror_y` without `within`), each read from the drawing as finally placed and
lowered:

- **Its correspondence**, where it writes one: the midpoint of its resolved
  `about` pins' windows, or, where its lines hold no band and its centre is
  free, the height about which the lowering placed its pairs, read from the
  lowering's final points (`Drawn.points`). A pair with a boundary at the top or
  bottom edge stands at the edge and gives none, but one at the left or right
  edge is held about the centre in height as any node is, and gives it. This is
  what the frame's wiring is mirrored about, and so what the symmetry test
  compares.
- **Its pairs of rows of a capacitor, of capacitor units or of resistors** (its
  own entries of `DeclaredFrame.images`): the midpoint of each pair's netted
  shapes as placed. The placement holds each pair's two rows to be mirror images
  of each other, but not about one height for several pairs, so each pair gives
  its own.
- **A rail or a tap row that it makes its own image**, the middle band of an odd
  number of its lines: the centre of the rail's placed window. `Judged.lines`
  pairs such a band with itself, but `DeclaredFrame.images` holds rows of a
  capacitor, of capacitor units or of resistors alone, so the expansion carries
  the rail's name to the drawing for this.

The drawing program's `mark` reads the lowering's result for the first source
and the placed rows for the other two; today it reads the expansion alone. Every
source that the statement has must give exactly the same height, compared twice
over so that a centre halfway between two points of the grid is exact; two
sources 2.5 nm apart on a 5 nm grid disagree. Otherwise the frame is refused,
naming each source and its height: a capacitor or resistor pair whose gaps to
its tie differ, which nothing ties equal where the statement pairs no node
(gaps.rs's `together`), stands off the tie, and its fill would be wrong either
way. A frame whose statement has none of the three is refused, naming the frame
and saying to pair something under the statement, or to draw a rail or a pair of
capacitor or resistor rows on its axis. A frame whose `mirror_y` statements
stand about two heights is refused, naming both.

A script's frame names its source, as a script names its pins, since a script's
correspondence belongs to no frame (graph.proto's `Correspondence` has no frame)
and its wiring may cross a seam: `frame(..., top_to_bottom = True, axis = ...)`
names a rail of the frame, or a `mirror_y` correspondence by its name. Without
`axis`, the frame takes its `images`, each pair's midpoint, which must agree.
With neither, it is refused.

None of this guesses the middle of the frame's rows: a wrong axis would mirror
the fill about the wrong line, and the symmetry test would then fail with no
hint of why.

### A strip's bands

A strip's left-right band is the part of its width symmetric about its frame's
axis, `[x - h, x + h]` with `h` the nearer of the strip's left and right edges.
Its top-bottom band is the part of the drawn box's height symmetric about the
axis height, `[a - v, a + v]` with `v` the nearer of the box's top and bottom.
Inside both bands the strip is mirrored both ways; inside one alone, that one
way; beyond both, it gets the last run's fill, as a part that no strip mirrors.

### What the fill does

A strip mirrored both ways has up to three mirrored parts, each with its own
transform: inside both bands, mirrored both ways; inside the left-right band
beyond the top-bottom one, mirrored left to right alone; and the other way
round. The fill program fills each part as `filled` fills the band today, about
the strip's own axes: one generator run over the part's share left of the axis
and below the row, with the images of every shape beside it, then mirrored. The
strips are filled left to right, and each run has beside it every square placed
so far and their images about its axes, so that a mirrored square keeps the
generator's space from earlier fill. A last run fills everything that no strip
mirrors (unmirrored strips, and strips' parts beyond both bands) with every
mirrored square beside it.

Every square stands wholly inside its strip and keeps half the generator's space
from a seam with another strip, as squares keep it from an axis, so two mirrored
neighbours' squares keep the space. The box's edge keeps its ring, as now. The
boundary rings that images hide are found from the cell's whole connected
boundary regions, before anything is cut to a strip, so that a seam makes no
false edge, and blocked per strip about its axes. The refusal of a boundary that
reaches across a mirror line without being sure of it (`unsure`) applies to each
strip's enabled axes.

A placed block's pruning runs (pruned.rs) keep each strip run's frame, as they
keep the block's own run's now, so that the generator's lattice doesn't move
under the placer's metal.

### The cell's record

A cell of a layout of several frames gets a list of its strips, each with its
frame's name, its span across, and its left-right axis and top-bottom axis where
it has them. `Cell.top_to_bottom` stays as it is for a layout of one frame, and
a cell with both is refused. A cell with neither fills as today. The drawing
program writes the list after the lowering, from the placed frames, the pairs
check, the expansion's or the host's statement of which frames are mirrored top
to bottom, and the lowered correspondences. A layout of several frames always
writes its strips, mirrored or not. A placed block's fill reads its own cell's
record, as it reads its flag now.

Stick's expansion says per frame what it says today for one frame
(`Expanded.top_to_bottom` becomes a set of frames). A script's frame states
`frame(..., top_to_bottom = True)`; `top_to_bottom()` stays for a layout of one
frame, and frames.rs's refusal goes.

A statement is refused at two stages when it holds nothing. The front end
refuses one whose text gives none of its points an image, and that stays. The
expansion refuses one whose correspondence comes out empty as the rows are
placed, unless something else of it shows, and a `mirror_y` without `within` in
a layout of one frame shows, as it asks for fill. That exemption now holds in
any frame, as such a statement asks for its frame's fill. One with `within`
still marks nothing.

### The count

The counting action runs where any strip of the top cell is mirrored top to
bottom. It compares two complete fills of the top cell's own squares: as drawn,
and with every one of the top cell's strips' top-to-bottom mirrors dropped,
placed children's plans unchanged. It keeps today's empty record for a cell that
mirrors nothing top to bottom and today's degraded report where the comparison
can't be made. The `Note` line keeps its key and its place outside the Rules
tally, and names the frames whose strips are so mirrored.

## A block that needs it

A new block under `blocks/` makes the case concrete and keeps it tested. It
needs:

- **R1.** A left-right pair in a frame other than the first, about that frame's
  own axis.
- **R2.** A frame among several mirrored top to bottom, its axis at the height
  of another such frame's, beside a frame that isn't mirrored.
- **R3.** A frame with no pair and no statement, which keeps the generator's own
  fill.
- **R4.** Wires between frames, which the symmetry test alone judges.

It must pass DRC, LVS and its symmetry test on both PDKs with no known violation
that the fill causes.

The candidate is a fully differential two-stage Miller OTA with a resistive
common-mode sense and a CMFB amplifier, `fd_ota`: the single-ended
`miller_ota`'s fully differential sibling, the amplifier of a switched-capacitor
stage or a fully differential SAR's front end. It has a pair in every stage, two
compensation capacitors that must match, and a bias mirror that holds no pair.
Its frames: the input stage, the output stage, the CMFB amplifier and its sense,
the compensation capacitors, and the bias.

Two stick diagrams give both directions, as `ota` and `ota_low_offset` are two
layouts in one package:

- **Drawn top to bottom.** Each stage's two halves stand above and below one
  horizontal axis, every frame but the bias `mirror_y`, the capacitors above and
  below a tie as the capacitor pairs proposal draws them (R2, R3, R4). This is
  the charge pump's arrangement. Frames align at named rows' rails, one per
  frame, of one net and of compatible grid parity, and a strap joining two
  frames' rails needs them of one net too. So every frame, the bias frame
  included, has a vss rail on the shared axis for alignment and strapping, as
  the capacitors' tie already is; the tail, supply and common-mode nodes are
  routed symmetrically as the schematic needs. This keeps the layout clear of
  the downstream report on frames that can't share an axis on rails of two nets,
  which is fixed on its own, and gives each `mirror_y` frame a self-image rail
  to establish its axis.
- **Drawn left to right.** Each stage's pair about its own frame's `|`, the
  capacitors as one row of capacitor units with an axis,
  `capacitor_units("CCa | CCb", legs = "down")`, which only a script draws today
  ([Stick's `capacitor_units`](#sticks-capacitor_units)) (R1, R3, R4). Frames
  side by side count capacitor units across them; step 3 confirms they place a
  row of units in a frame among several.

Each layout names the nets that cross between frames, whose couplings R4
compares. On gf180mcuD the capacitors keep their `exclude_fill` where the
matching's proximity needs their exclusions merged.

Its schematic, spec and sizing can start at once, as they need nothing of this
proposal. Its layouts land after steps 2 and 3. The block shows the feature in
use; step 2's fixtures, drawn with and without their strips, isolate the fill's
effect.

## Stick's `capacitor_units`

A diagram can't draw two of the schematic's capacitors as a left-right pair in
one frame today. A diagram that needs one must become a script, which is the
kind of rough edge this proposal files down. routing.md set the trigger for the
word: "a diagram's word waits for the first block with a fixed array of units
drawn from a diagram". `fd_ota`'s left-to-right layout is that block.

### The word

```
capacitor_units(pattern: F<Pattern>, *, legs: F<Side>, turned: F<List[Device]>? | {Device: F<Int>} = []) -> CapacitorUnits
```

It is the script's word in a diagram's form, as `resistors` and `capacitors` are
the rows' words in theirs:

- `pattern` is the script's, unchanged: one unit of the named capacitor at each
  place, `-` at an empty place, and at most one `|`, with the script's rules for
  halves.
- `legs` is `"down"` or `"up"`, and must be written, as a row's `sd` and a row
  of a capacitor's `contacts` must: the side is the channel where the bottom
  plates' tracks stand, which the diagram writes.
- `turned` is the passive rows' `turned`.
- `contacts(units, net)` names every terminal of the net in the row, left to
  right: the pads over the top plates, `a`, or the legs' feet, `b`. A net may be
  pads' or feet's in a row, not both: each variant refuses a row where one net
  has both, as the two are routed differently and may stand at one x. A later
  step can add a selector of the terminal if a block needs it.
- `left(units)`, `right(units)`, `inner` and `outer` name halves and parts of a
  row of units as of a row of transistors, and parts stay a wire's joins alone.
- `exclude_fill` takes rows of units, as it takes rows of a capacitor.
- A layout with subcells refused the word at first: the cuts' builder counted
  every passive device whole and read no unit row's axis (parts.rs), so a
  subcell's share of a capacitor's units needed those paths first. Step 6 gives
  them.

### Joining it

The pads are joined by straps on the metal above the plates, as any passive
row's terminals are.

The feet are joined by a wire of a track in the channel on the `legs` side of
the row, which is the one place where a wire of a passive row's own frame takes
its terminals. The wire stands on the metal above the plates, or on another
whose via stack takes the plates' metal. For each foot, the expansion draws a
stub on the plates' metal from the foot to a via onto the wire's layer, beyond
the row's bound.

The channel's order can't hold that via off the plate. Stick orders a track by
its first piece, with its pads left out (`own`), but the host's check needs the
bound next to the via itself, or to a segment that ends at it, pads included, on
every layer or on the plates' metal. So the expansion writes an order of two
items for each foot, the bound and the foot's via, the via below the bound where
the legs leave down, beside the channel's ordinary order, as units.stk.star
writes `above(bound(row), track)` per piece. This holds a via on a track farther
out in the channel too. The host's check (procedural/feet.rs) reads a script's
`Recorder`, so step 3 moves its rule to the graph, where it holds a diagram's
expansion and a script alike.

Each variant refuses, at its place, a wire that takes feet from a track on the
other side, and a strap that takes feet: a strap stands at its terminals'
height, within the bound, where the plates' space keeps metal off.

The symmetry statements read the units' pads and feet as a row's contacts, and
the stubs and vias follow them. A unit terminal with no image is listed with the
statement's unpaired points, as a cell's pin is. A `mirror_y`, or a `half_turn`
about the frame's axis, pairs two rows of units whose legs face opposite ways as
row images (`DeclaredFrame.images`, whose producer takes only rows of a
capacitor today), as it pairs two rows of a capacitor. A `half_turn` with a
written `about` pairs points alone, as it does for rows of a capacitor. The
rows' pairs check already credits a unit row's `|`, so the expansion keeps the
row's axis (`CapacitorUnits.right`). Stick's centroid guard counts each occupied
place of a row of units, as the script host's guard does, not the capacitor's
whole multiplier per row.

`fd_ota`'s compensation frame, abridged. Its columns stand beyond the
capacitors' ends, as `pair_units.stk.star`'s do, so that their lower metal
crosses no plate:

```python
above_plate = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]

compensation := frame(
    columns = [
        xa_col := column("xa", to = "top"),
        outa_col := column("outa", to = "top"),
        left_end(cc, ground),
        right_end(cc, ground),
        outb_col := column("outb", to = "top"),
        xb_col := column("xb", to = "top"),
    ],
    rows = [
        cc := capacitor_units("CCa | CCb", legs = "down"),
        feet := track(
            wire("outa", outa_col, contacts(cc, "outa"), layer = above_plate),
            wire("outb", contacts(cc, "outb"), outb_col, layer = above_plate),
        ),
        ground := rail("vss"),
    ],
    straps = [
        strap("xa", xa_col, contacts(cc, "xa"), layer = above_plate),
        strap("xb", contacts(cc, "xb"), xb_col, layer = above_plate),
    ],
    symmetry = [
        mirror_x(
            nets = schematic(),
            columns = {xa_col: xb_col, outa_col: outb_col},
        ),
    ],
),
```

The enclosing layout states, on gf180mcuD,
`exclude_fill(cc, why = "the pair's units' exclusions, merged across the row (DE.4)")`
in its `statements`.

### Against the script and today's diagrams

A script declares the same row in one call, but then routes every unit by hand:
each foot's via and stub (`via`, `segment`), each piece of the channel's track,
the columns, the right half as the image of the left (`image`), and every order
(`above(bound(row), track, ...)`, `left_of`). capacitor_units_test's
`pair_units.stk.star` routes its one mirrored row so in about 80 lines. The
diagram above writes one track and two straps, and the expansion writes the
stubs, vias and orders.

The nearest a diagram comes today:

- **`capacitors("C1", contacts = "left")`**, one capacitor per row. A matched
  pair is two such rows under a `mirror_y`, one above the other
  (capacitor_pairs_test's `beside`), so it pairs top to bottom only.
- **`resistors("R1 | R2", body)`**, the only passive row with a `|`. It is the
  model for the new word's pattern and halves, but it holds resistors.
- **Two frames side by side, each with a row of one capacitor**, which would
  stand left and right. The pairs check refuses them: a pair is one frame's
  image, and two capacitors in two frames are no pair.

What stays a script's: an array whose rows are computed, how many rows and what
each holds following from its bits, as stick_hierarchy.md's decision 06 keeps
arrays and buses. A diagram's pattern is a formula, so a parameter may choose
it, but the diagram's rows and tracks are fixed in its text.

## Steps

01. **The fill reads strips.** The cell's list, the fill program's strips and
    their pass order, pruning with each strip run's frame, and the count. No
    layout writes a list yet, so every block's and fixture's filled GDS stays
    byte-identical. Tests in fill_pattern_test.rs, fill_generators_test.rs,
    mirrored_tests.rs and pruned_tests.rs on synthetic cells with several
    strips, on both PDKs' generators: squares in each strip's parts are images
    about its axes, none stand within half the space of a seam, and each strip's
    rings are blocked; with shapes and boundaries that cross a seam, unequal
    bands, a strip narrower than a square, and a placed block pruned under its
    placer's metal. The fill action's time on the largest specimen is reported.

02. **The drawing writes each frame's strip.** Stick's expansion per frame,
    carrying each qualifying statement's self-image rail and row images; the
    script's `frame(..., top_to_bottom = True, axis = ...)`; the drawing
    program's list, its `mark` reading the lowering's result and the placed rows
    for the axis sources and refusing where they disagree or are missing; the
    expansion's exemption of a whole-frame `mirror_y` whose correspondence comes
    out empty, now in any frame; and docs and decisions. A fixture package,
    `ledare/tests/frame_fill_test`, through DRC, LVS, extraction and the
    symmetry test on both PDKs, of: two frames each with a left-right pair (R1);
    two `mirror_y` frames aligned at rails on their axes beside an unmirrored
    frame (R2, R3); two `mirror_y` frames of different heights aligned at their
    tops, each mirrored about its own axis; a frame whose wiring a whole-frame
    `mirror_x` states mirrored though it holds no pair of devices, in a module
    that passes the fill's gate; a frame of capacitors beside transistors, as
    capacitor_pairs_test's `beside` draws them; a `mirror_y` frame whose axis a
    self-image rail alone establishes, with no correspondence; and a
    `c1, tie, c2` frame whose statement pairs no routing, its gaps equal.
    Refusal tests cover a frame whose `mirror_y` has no axis source, a
    `c1, tie, c2` frame whose gaps differ so that its sources disagree, a
    script's frame stating `top_to_bottom` with neither `axis` nor `images`, and
    two `mirror_y` statements of one frame about two heights. Script fixtures
    state `frame(..., top_to_bottom = True)` with `axis` naming a rail and
    naming a correspondence, as no block's layout does. Each fixture is first
    run on step 1's fill, and the pull request gives its couplings before and
    after. The Miller OTA and `beside` run again, and the pull request gives how
    much of the Miller OTA's whole fill moved. As built, the `c1, tie, c2` frame
    with equal gaps was dropped: neither PDK can draw it, as the wires between
    its frames conflict with the capacitors' terminals. Nor can a frame whose
    sources disagree be drawn, or one whose statements stand about two heights:
    the lowering refuses the first as contradictory constraints before the
    drawing reads a height, and the refusal fixture asserts that, so the
    drawing's own two refusals are unit-tested.

03. **Stick's `capacitor_units`.** The word, its terminals, halves and
    `exclude_fill`, its refusals (a net that is both pads' and feet's, a layout
    with subcells), the feet's stubs, vias and per-foot orders, the feet's rule
    moved from feet.rs's `Recorder` to the graph, the symmetry statements'
    points and unpaired list, row images of rows of units, the row's axis kept,
    and the centroid guard's count of units, in the front end, the expansion,
    the formatter and `stick_edit`; docs and decisions.
    `procedural_comparisons_test` compares diagrams to capacitor_units_test's
    scripts of the same rows: `pair_units.stk.star`'s `pair_single`, and
    `units.stk.star`, whose channel holds several tracks with feet. It compares
    their rows, their connectivity, their correspondences, and the clearances
    that the per-foot orders hold, with the generated names normalized, rather
    than the graphs' lists as they stand. Further fixtures cover rows of units
    with opposite legs paired by a `mirror_y`, and members in unequal shares
    across a derived gap, which the centroid guard pins. Each passes DRC, LVS
    and its symmetry test on both PDKs. It needs nothing of steps 1 and 2 and
    can land beside them.

04. **The block.** `fd_ota` with both layouts, passing with no known violation
    that the fill causes. Each layout met a gap of Ledare's:

    - **4a, top to bottom, was held until steps 8–11 landed.** Rows of resistors
      couldn't be top-to-bottom images while each drew its tap on one side, and
      `mirror_y`-only subcells, `mirror_y(columns = {...})`, and `align_axes`
      were needed to cut the layout cleanly across one shared horizontal axis.
      With steps 8–12, 14, 18, 19, and 21 on `main`,
      `blocks/fd_ota/fd_ota_top_to_bottom.stk` (#396) draws eight frames side by
      side (`bias` unmirrored directly on `ground_b` beside seven
      `mirror_y`-only subcells with no `|`, aligned via
      `align_axes(ground_b, input, loads, output, resistors, cmfb, cmfb_loads, compensation)`,
      with opposite resistor taps, `mirror_y(columns = {...})` differential
      columns including flush `m3` pin straps for `xa`/`xb` on `input_c`,
      `SA`/`SB` dummy matching on `M10`/`M16`/`M13`/`M14`, shortened
      `resistors`–`cmfb` routing with local `bias`–`output` supply shields) and
      passes pre-layout specs (all 30 checked expectations on both PDKs; `area`
      runs only after layout), DRC, LVS, matching (with `10 × 30.4 µm` MP.9
      plates on gf180mcuD), symmetry (0 mismatches, 0 fill-caused exceptions),
      sign-off, `fd_ota_top_to_bottom_strips_test`, and its layout golden on
      both PDKs (`14,106.1 µm²` on sky130A, `21,764.5 µm²` on gf180mcuD).
      `gf180mcuD` passes its full 225-condition post-layout spec (all 31/31
      expectations); `sky130A` applies decision 25's 25-condition `after_layout`
      subset on `slewing` and `common_mode_loop` and passes all 31/31
      expectations (`phase_margin` `60.96°` idle / `60.90°` swing,
      `common_mode_settling` `48.28 / 47.48 ns`) with step 22's ngspice patch
      (#372).
    - **4b, left to right, exceeded the lowering's limits drawn flat.** Each of
      its five frames lowers alone, but two together exhaust the decide pass's
      budget, and the full diagram left thousands of choices open, mostly tracks
      and columns of neighbouring frames in the gaps, after two hours of raised
      limits per PDK. Subcells, the remedy for a large layout, can't help yet:
      frames side by side place no row of cells (layout/rows/native.rs,
      `place_frames`), which step 7 addresses. A simpler diagram, joining the
      frames only in the gaps rather than by a bus under every frame, is tried
      first. It didn't fit either: each frame lowers alone, and so do three of
      the four pairs of neighbouring frames, but the input and output frames
      together leave about 990 open orders, against about 600 for the pairs that
      lower, and every three frames together fail on both PDKs
      (notes/fd_ota_lowering/README.md on branch `t3/fd-ota-left-to-right-wip`).
      So both layouts are drawn with a subcell per frame once step 7 lands. With
      steps 7, 12, 14, 18, and 21 on `main`, the five-subcell left-to-right
      diagram (`blocks/fd_ota/fd_ota.stk`, #370) lowers and passes pre-layout
      specs (all 30 checked expectations on both PDKs; `area` runs only after
      layout; `sky130A` worst pre-layout phase margin `61.45°`), DRC, LVS,
      matching (with `10 × 30.4 µm` MP.9 plates on gf180mcuD), symmetry (0
      mismatches, 0 fill-caused exceptions), sign-off, `fd_ota_strips_test`, and
      its layout golden on both PDKs (`11,806.9 µm²` on sky130A, `15,010.6 µm²`
      on gf180mcuD, after splitting `M16` into two rows matching `M13 | M14` — 8
      fingers per row on sky130A, 4 per row on gf180mcuD — adding `dummies = 1`
      on `M10` on sky130A, and setting `rz_multiplier = 4`, `rz_length = 2.7 µm`
      on sky130A to resolve post-layout `SA`/`SB` mirror skew and balance
      `ff/hl/-40 °C` against `sf/ll/125 °C` for both 4b and the top-to-bottom
      layout in its original frame order (`rz_length = 2.5 µm`), whose
      tied-terminal Miller-path wiring resistance (`M1` drain → `RZa` → `CCa` →
      `M6a` drain) was `289.5 Ω` lower (`340.6` vs `630.1 Ω`) and whose
      reordered layout at `2.7 µm` passes 31/31 with `60.90°` worst phase
      margin). `gf180mcuD` passes its full 225-condition post-layout spec (all
      31/31 expectations); `sky130A` applies decision 25's 25-condition
      `after_layout` subset on `slewing` and `common_mode_loop` and passes all
      31/31 expectations with step 22's ngspice patch (#372).

05. **Diagnosability of frames side by side.** Two problems that step 4b met,
    reproduced on branch `t3/fd-ota-left-to-right-wip` (its
    notes/fd_ota_lowering/README.md and the two diagrams beside it):

    - **(a) A contradiction that names nothing.** Where the lowering's narrowing
      of a contradiction stops at its work limit, the message lists the kept
      rows' first 30 in their native order: of three frames, 30 of 199,510 rows
      of an unrelated pin's via pads. The narrowing's own limit
      (`NARROW_WORK_LIMIT`, solve/metric.rs) doesn't follow the work limit asked
      for. The message names the conflicting items in the diagram's words where
      it finds them, and otherwise the frames and items that most kept rows
      belong to; a narrowing by whole frames and items first finds a two-frame
      form cheaply, as a bisection by hand did.
    - **(b) A rail's end and a strap left unjoined.** A strap lands at a bottom
      rail's end as the rows place it, while the rail's metal 1 runs on past
      that end to a column in the gap. The two are one net, joined only through
      the strap's metal 2, so the proof finds them within metal 1's space and
      unjoined, and no order parts them. Its message names both shapes but not
      why they meet or what to write. The diagram is told so where it writes it,
      with the fix (list the column in the strap, or don't take the rail on to
      it), or the routing joins them.

06. **Subcells hold rows of capacitor units.** A diagram's subcell may draw some
    of a capacitor's units, as a script's may, so that subcells, the remedy for
    a layout too large to lower flat, may hold a capacitor pair drawn as one row
    of units with an axis, as `fd_ota`'s compensation pair is drawn left to
    right (the user's decision 12). Stick's front end counts each subcell's
    share of each capacitor that rows of units draw in part, its own rows'
    occupied places and its callees' counts, where they are fewer than the
    multiplier (`Part.units`), and the pairs that it pictures about its axis so
    (`Part.pictured`), as the host's plan counts a script's
    (procedural/plan.rs); the capacitor stands outside the cut too, so both of
    its nets cross it. A row of units' `|` gives a subcell of one frame its
    axis, which the front end read already. The summary that it gives the crate
    `cuts` carries each diagram's rows of units, their counts, turns and places,
    and the block's capacitors, so that the tree's rules hold a diagram's units
    as a script's: every diagram's count together the multiplier, one quarter
    turn's parity of a capacitor that isn't square, no capacitor whole in one
    diagram and in units in another, and a pair in tiles of as many units of
    each member in each. The parent's pairs check credits a tile with the pairs
    that its part pictures, and Stick's centroid guard counts a row of cells by
    its subcell's part's count of a capacitor drawn in part, as the host's guard
    does. The front end's refusal of a row of units in a diagram with subcells
    goes; a `mirror_y`, or a `half_turn` without `about`, that makes two rows of
    units images in a subcell is refused, as two rows of a capacitor are there
    and as a script's subcell's `images` is. The units' feet, stubs, vias and
    orders work inside a subcell as at the top level (step 3). Fixtures in
    ledare/tests/paired_tiles_test, diagrams of the script's `paired` and
    `paired_through`: two tiles, each a subcell of one unit of each member of a
    symmetric pair in a mirrored row of units, standing on the block's axis, and
    placed by a subcell that does, through DRC, LVS and the symmetry test, which
    compares the pair's parasitics, on both PDKs (the schematic asks for no
    matched group); procedural_comparisons_test holds their parts byte for byte,
    and each tile's rows, to the script's on gf180mcuD, the script's `tile(g)`
    named by the diagram's def at its place. Each tile's pins are one of each
    net, bn's and bp's columns at its sides and its pads' strap, top's, and its
    placer stands a column of each net on its pins in both tiles, on their own
    layers, as the script joins its tiles' columns straight down. A first draft
    joined each tile by tracks below it on m4, which neither PDK lowered: m4 is
    gf180mcuD's bottom plates' layer and sky130A's pads', and a tile's pins
    reach no farther than its box. Front-end tests cover the parts' counts and
    what stays refused, and an expansion test the centroid guard's count. Frames
    side by side still place no row of cells (`place_frames`), so a tile still
    stands in no frame among several.

07. **Frames side by side place rows of cells, and so subcells.** Today
    `place_frames` (layout/rows/native.rs) refuses a frame that holds a row of
    cells, as the frames' facing (layout/rows/facing.rs) reads the rows' shapes
    and a row of cells has none; so subcells, which rows of cells place, stand
    in one frame alone, each alone in its row on the block's one axis. This step
    lets a large layout of frames side by side be cut into subcells, each frame
    holding one, each lowered apart, and keep its per-frame fill.

    - **Placement reuses what places blocks and cells today.** A frame's facing
      reads a row of cells' cells' shapes as the row's own stacking and
      `beside_cells` read them (layout/rows/instances.rs, stacking.rs), owned by
      the row of cells, with the rules that the rows' placement keeps already:
      where a frame's cells face another frame's, what `beside_cells` keeps
      between two cells side by side (the seams' table and the via arrays'
      reach), and where they face another frame's rows, what the stacking keeps
      between a row of cells and other rows (`stacked_shapes` and its rules);
      one implementation that both share, no new spacing rule. The fill markers'
      grouping waiver stays within a frame: an `exclude_fill`'s members stand in
      one frame, and a group's areas in two rows of a frame are a band across,
      which the other frames' fill exclusions keep their space from, as what box
      a statement draws would turn on gaps and heights that the lowering moves,
      which the placement, its replay, the lowering and `finish` would each read
      apart (#302's reviews). They read every shape at every depth, so the step
      first measures how many frame-clearance pairs a layout like `fd_ota`'s
      cells make, and merges shapes per layer only if the count is what costs.
    - **The lowering moves each frame's cells with it**, their objects and pins
      as a frame's rows' are, and its frame-clearance pairs include the cells'
      shapes that face a neighbouring frame.
    - **A frame that holds only cells** aligns at a tap row that it holds, as a
      frame of rows of cells may hold today, or at its top or bottom.
    - **Still refused:** a meet across frames, and cells abutting across frames.
      A script's frames get the same, as the refusal is the shared rows
      engine's.
    - **Pairs and symmetry across a cut, per frame.** The expansion's statements
      already take each row's frame's axis, a row of cells' pins among its
      contacts (stick/expansion/contacts.rs, `axis`, `select`), and the pairs
      check mirrors each frame's rows about its own axis and credits a subcell's
      part with its pairs where its axis stands on its row's
      (layout/rows/inputs.rs, `check_pairs_for`). So a frame's statement pairs
      its subcell's pins about that frame's axis, and the subcell's own
      statements hold its pins at the cut as images, as in one frame. What this
      step adds is coverage of paths that no layout could reach, and step 2's
      `frames_mirroring_pairs` counting a subcell's pairs credited to its axis,
      so that its frame's strip is mirrored left to right.
    - **A subcell's own top-to-bottom axis is a fourth axis source.** A subcell
      whose diagram is its own image top to bottom (a whole-frame `mirror_y`)
      records the height it is mirrored about in its cell, which its placement
      moves into the parent (a quarter turn lays it across, which no height can
      use, so the parent refuses it). A parent frame's `mirror_y` that relies on
      it says so, naming the row of cells (a diagram's statement; a script's
      `frame(..., axis = ...)`), in keeping with the user's decision 6: the
      height is established, never guessed. It must agree with the frame's other
      sources, as they agree with each other.
    - **Fixtures:** two frames side by side each holding a subcell with a pair
      about its own axis; a frame of a subcell beside a frame of plain rows; a
      frame relying on its subcell's top-to-bottom axis; each through DRC, LVS,
      the symmetry test and the strips' check on both PDKs, with refusals for a
      meet across frames, a quarter-turned subcell's axis, and an axis that
      disagrees.

08. **Resistor rows as top-to-bottom images.** A row of resistors draws its
    substrate tap on the side named by required `tap = "down" | "up"` (with no
    default), and a frame's `mirror_y` (or `half_turn` without `about`), or a
    script's `images`, pairs two resistor rows top to bottom as each other's
    images with opposite `tap` sides — just as it pairs rows of a capacitor or
    of capacitor units — without turning on the left-to-right `|` pairs check
    for transistor rows or left-to-right frame fill.

    - **Syntax in diagrams, scripts, and Python: required
      `tap = "down" | "up"`.** In Stick, `resistors` requires a `Side` keyword
      with no default: `resistors(pattern, body, *, tap: F<Side>, turned = [])`.
      In a procedural script, `resistors` requires the same keyword:
      `resistors(name, pattern, *, tap, turned = [])`. In Python,
      `passives.resistors` and `rows.resistors` require `tap` (`"down"` or
      `"up"`). `tap` names the physical feature whose side moves (matching
      `row`'s `sd`, `capacitors`' `contacts`, and `capacitor_units`' `legs`) and
      shares one word across diagrams, scripts, and Python. Missing `tap` is
      refused in Stick (`read.rs`), scripts (`procedural/rows.rs`), and the rows
      crate (`declarations.rs`, `from_message.rs`) with a message that says what
      to write (`tap = "down"` for a tap below or `tap = "up"` for a tap above).
      `tap` moves the tap alone and leaves `turned`'s terminal meaning
      unchanged, as `capacitor_units`' `legs` leaves its `turned` unchanged:
      unturned (`0`) puts `a` at the top and `b` at the bottom, `180`
      (`flipped`) puts `b` at the top and `a` at the bottom, `90` puts `a` at
      the left and `b` at the right, and `270` puts `a` at the right and `b` at
      the left.
    - **Mechanical migration to `tap = "down"`.** Existing resistor rows add
      `tap = "down"` across `.stk`, `.stk.star`, `.py`, `.rs`, goldens, and
      living docs examples (`docs/proposals/done/` stays historical).
    - **Device drawing and PDK rules.** `passives::resistors`
      (ledare/layout/devices/passives.rs; Python bridge in
      ledare/layout/core_extension.rs and ledare/layout/devices/passives.py)
      takes `tap: &str` (`"down"` or `"up"`, required, refusing anything else).
      For `"up"`, it inverts `flipped` on upright units (those not in `turned`),
      calls `draw_resistors`, and reflects every `Shape`, `Terminal`, and
      `Sized` cut across `y = 0` (`Rect::new(r.x0, -r.y1, r.x1, -r.y0)`), just
      as `passives::capacitor` reflects across `x = 0` for `contacts == "left"`.
      For two resistor rows paired in `DeclaredFrame.images`,
      `passives::resistors_as_image` draws the paired row from its partner's
      canonical strip order and quarter-turn bias before reflecting across `x`
      (`half_turn`) and/or `y` (`tap == "up"`), keeping the row's own terminal
      names, nets, and `Sized` cut ownership so off-midpoint contact arrays
      (such as 1,005 nm wide `gf180mcuD` resistors turned 90/270 under
      `half_turn`) mirror onto the grid without an odd-grid shift.
      `passives::with_matched_heads` grows symmetrically on all four sides and
      commutes with reflection. No new PDK rule is needed on either PDK: on
      `sky130A` (`sky130_fd_pr__res_high_po_0p35`), `poly.9`
      (`tap_space_nm: 480`), `polyres`, `rpm`, `pplus`, `npc`, and the `pplus`
      bridges are vertically symmetric; on `gf180mcuD` (`ppolyf_u_1k` and
      `ppolyf_u`), a tap above faces the top head's `pplus` just as a tap below
      faces the bottom head's (never the body's `sab`, which is why
      layout_library.md rejected side taps under HRES.10), so HRES.4/6/7/9/10
      and PRES.3/5/6/7 hold identically; and quarter-turned units already pass
      DRC and LVS with a tap below and reflect by an exact isometry.
      `rows/stacking.rs` reads each passive row's `bbox`, `shapes`, and
      `clearance` symmetrically above and below.
    - **Rows declarations, placement, and pairs check.**
      - *Declarations and messages:* `Resistors` gains `Value tap = 8` in
        ledare/layout/rows/declarations.proto (and `DeclaredFrame.images` notes
        resistor rows beside capacitor rows); `declarations.rs` (`Resistors`,
        `check_resistors`, `resistors_repr`, `resistors_call`), `messages.rs`
        (`row_from_message`, `row_message`), `from_message.rs` (`native`,
        validating `r.tap` via `one_of(&["down", "up"])` with no default, as
        `contacts` and `legs` are validated), `native.py` (`Resistors`,
        `resistors` with required keyword `tap`), and `placement_extension.rs`
        (`read_resistors`, `resistors`) carry and validate it. `resistors_repr`
        and `resistors_call` always write `tap=...`, matching `capacitors_repr`
        and `capacitor_units_repr`.
      - *Placement (`ledare/layout/rows/native.rs`):* `resistor_row` draws
        paired resistor rows via `passives::resistors_as_image` (with mirrored
        horizontal centering under `half_turn`) and unpaired rows via
        `passives::resistors`. `check_mirrored` excludes the tap's own shapes on
        the tap side (`s.rect.y1 < rail.y0` when `tap == "up"`,
        `s.rect.y0 > rail.y1` when `tap == "down"`), even when a resistor
        terminal shares the body net. `check_images` accepts two
        `Native::Resistors(_)`, refuses mismatched row kinds (such as a resistor
        row paired with a capacitor row) and a resistor row paired with itself
        (`image.a == image.b`), compares their netted shapes together with their
        resistor `body` layer and cell, and names which row's `tap` to flip when
        both stand on the same side or says how counts, sizes, multipliers, or
        turns differ.
      - *Pairs check (`ledare/layout/rows/inputs.rs`):* `check_pairs_for` adds a
        resistor-image pass (analogous to `capacitor_images`) over
        `DeclaredFrame.images` where both rows are `Native::Resistors(_)`: place
        `i` pairs with place `i` under `mirror_y` (`!across`) and with
        `n - 1 - i` under `half_turn` (`across`), refusing different row
        lengths, self-imaged resistor rows, and a resistor row with `|` paired
        top to bottom (each resistor is drawn once and can't have two distinct
        partners). These statement-pictured pairs join `pictured` *after*
        `let axis = ...` (beside `capacitor_images`'s `stated`), so they never
        turn on the `|` pairs check for transistor rows. Missing-pair hints for
        `Native::Resistors(_)` suggest either one row with `|` or two rows in
        one frame with opposite `tap` sides paired top to bottom. `turned`
        checks both `|` pairs and `DeclaredFrame.images` pairs: it refuses a
        pair where one resistor is quarter-turned and the other is upright;
        checks mirrored ends by axis swap (left-right `|`: upright top with top
        and quarter-turned left with right; `mirror_y`: upright top with bottom
        and quarter-turned left with left; `half_turn`: upright top with bottom
        and quarter-turned left with right); checks that the two rows' `body`
        nets are mirror images where `symmetry::partial` maps them; and keeps
        exact fix hints (`flipped`/`turned`, or `90` and `270`).
        `frames_mirroring_pairs` keeps reading `resistor_images` (`|` only) so
        top-to-bottom resistor pairs don't mirror a frame's fill left to right.
    - **Stick front end and expansion.**
      - *Front end (`ledare/layout/stick/frontend/`):* `document.rs`
        (`Resistors.tap: Formula<types::Side>`), `read.rs` (`resistors` requires
        `("tap", true)`, refusing a missing `tap` with what to write),
        `print.rs` (`resistors` writes `.required("tap", &row.tap)`),
        `evaluate.rs` (`self.formula(&row.tap)`), and `variant.rs`
        (`Resistors.tap: Side`) carry the option (`edit.rs` preserves it through
        `print.rs`). In `resolve.rs`, a resistor row pushes `[body, id]` into
        `frame.rows` when `tap == Side::Up` and `[id, body]` when
        `tap == Side::Down`. Because `checks.rs`'s `Index::new` builds `lines`
        and `bands` straight from `frame.rows`, `nameable`, column spans,
        vertical rail-point directions, and `symmetry.rs::line_images` all see
        `body` on its physical side: `[rza, rza_body, mid, rzb_body, rzb]`
        reverses to pair `rza` with `rzb` and `rza_body` with `rzb_body`. In
        `symmetry.rs::line_images`, under a `mirror_y`, or a `half_turn` without
        `about`, `within = [first, last]` carries an outer `body` rail with its
        resistor row (`above = 1` if `first` is `Resistors` with `tap == Up`;
        `below = 1` if `last` is `Resistors` with `tap == Down`), matching
        `above`/`below` tracks while leaving `mirror_x`, `half_turn` with
        `about`, and `Diodes` with their existing scope.
        `symmetry.rs::resistor_images` (called from `resolve.rs::checked` beside
        `unit_images`) holds any `mirror_y` (or `half_turn` without `about`)
        pairing resistor rows to valid images, refusing a resistor row paired
        with itself, two resistor rows with the same `tap` side (naming which
        row's `tap` to flip, including when the shared `tap` shifts `body` bands
        so a resistor row pairs with its partner's `body` rail), a `|` resistor
        row paired top to bottom, and a resistor row paired with a row of
        another kind.
      - *Expansion (`ledare/layout/stick/expansion/`):* `lines.rs` records each
        body rail's side and updates `Lines::height` to return `(f, at, 0)` for
        an upper body rail, `(f, at, 1)` for a non-body line, and `(f, at, 2)`
        for a lower body rail (keeping `lines.at[body] == lines.at[row]` so
        `orders.rs::place_in` still treats a resistor row and its body rail as
        overlapping in height). `joins.rs::rail` compares `lines.height` rather
        than `lines.at` so a strap between a resistor row and its own `body`
        rail gets the right direction either way. `declarations.rs::resistors`
        writes `tap`, and `declarations.rs::images` includes
        `Native::Resistors(_)` in `DeclaredFrame.images`.
        `symmetry.rs::imaged_row` includes `Def::Resistors(_)` (and
        `Def::CapacitorUnits(_)`) so `AxisHeight.images` carries paired resistor
        rows for multi-frame strips and step 7's `top_to_bottom_axes`.
    - **Procedural scripts and drawing.** `procedural/rows.rs::resistors`
      requires `tap = "down" | "up"` with no default, refusing a missing `tap`
      with what to write (matching `capacitors`' `contacts` and
      `capacitor_units`' `legs`). `procedural/frames.rs::images_in` accepts two
      `Native::Resistors(_)` and refuses mismatched kinds, a resistor row paired
      with itself, two resistor rows with the same `tap` side (naming which
      row's `tap` to flip), and a resistor row with `|`.
      `procedural/frames.rs::axis_in` accepts `images` as the axis source for
      `top_to_bottom = True` (naming resistor rows beside capacitor rows in its
      error). In `draw/strips.rs`, `sources` and `netted` compute
      `upper.y0 + lower.y1` from each row's netted shapes, which equals
      `2 * axis_y` for both inward and outward resistor taps, and `height`'s
      unsettled-axis wording names rows of resistors beside rows of a capacitor.
      `draw/finishing_records.rs` needs no change because `tap` leaves each
      resistor's `turned`/`flipped` angle unchanged.
    - **Diodes stay as they are for now.** `diodes(...)` draws one diode with no
      `|` and no `turned` (`rows/inputs.rs` refuses paired diodes), no block
      pairs diodes, and diodes have polarized junctions (needing a `plates`-like
      polarity check and both-PDK ring-tap and well-tap fixtures). Leaving
      `diodes` for later keeps the scope tight while reserving the exact same
      `tap = "down" | "up"` keyword for when a block needs paired diodes.
    - **Refusals and fixtures.** Refusal unit tests cover: missing or invalid
      `tap` in Stick (`read.rs`), scripts (`procedural/rows.rs`), Python
      (`passives_test.py`), and the rows crate (`declarations.rs`,
      `from_message.rs`); resistor row paired with itself, two resistor rows
      with the same `tap` side (including the shifted `body`-rail hint), a `|`
      resistor row paired top to bottom, and a resistor row paired with a
      capacitor row (in both Stick front end and script `images`); and differing
      resistor counts, sizes, strip counts, quarter-turn parity, wrong
      `turned`/flipped ends, and mismatched body nets (in `rows/native.rs` and
      `rows/inputs.rs`). End-to-end fixtures in
      `ledare/tests/resistor_images_test`, each checked through DRC, LVS,
      matching, the symmetry test, and the fill strips' check on both `sky130A`
      and `gf180mcuD`:
      - single-frame `mirror_y` diagrams of two resistor pairs above and below a
        `vss` rail (`mirror_y_inward`, `mirror_y_outward`, `mirror_y_quarter`);
      - single-frame `half_turn` diagrams of upright (`0`/`180`) and
        quarter-turned (`90`/`270`) resistor rows (`half_turn_pairs` on both
        PDKs, and `half_turn_odd_width` at 1,005 nm wide on `gf180mcuD`);
      - multi-frame diagrams (`framed_images`, `framed_rail`) and a matching
        `.stk.star` script (`framed_images_script`) with a `mirror_y` resistor
        frame (establishing its strip axis from its resistor row images alone,
        and with a middle rail) beside an unmirrored frame, verifying
        `Cell.strips` and fill symmetry (`strips_test`).

09. **Subcells mirrored top to bottom.** Lands after steps 7 and 8. Step 7 lets
    frames side by side place subcells and records a subcell's own top-to-bottom
    axis height in its drawn cell (`Geometry.twice_axis_y` and `axis_unsettled`
    in `cell.proto`, populated from `Expanded.top_to_bottom_axes` by
    `draw/strips.rs::own_axis`, and relied on by a parent frame's
    `mirror_y(..., axis = row)` or a script's `frame(..., axis = row)` /
    `top_to_bottom(axis = row)` via `draw/strips.rs::subcells`). Step 7's
    fixture `ledare/tests/frame_fill_test/cells_axis.stk` sidestepped the cuts
    refusal because its subcell `quad` has `M1 | M2` and `M3 | M4`, so it is
    mirrored both ways and carries vertical `Part.axis`. `fd_ota`'s
    top-to-bottom layout puts each stage in a `mirror_y` subcell with no `|`
    axis (transistor stages, capacitors, and step 8's resistors), which three
    checks refuse today because they assume every paired subcell carries
    vertical `Part.axis`: `cuts::Tree::rules` (ledare/layout/model/cuts.rs),
    `stick/frontend/symmetry.rs::subcell_capacitor_pairs` and
    `procedural/frames.rs::images_in`, and the parent's
    `rows/inputs.rs::check_pairs_for`.

    - **How `Part.top_to_bottom` and `Part.top_to_bottom_devices` relate to step
      7's recorded axis.** They are complementary records at two build phases,
      with clear, separate responsibilities:
      - Step 7's `Expanded.top_to_bottom_axes` and `Geometry.twice_axis_y` live
        in the drawn cell (computed after placement and lowering in
        `draw/strips.rs::own_axis`) and carry the exact y coordinate for the
        parent frame's fill strip. They don't exist yet when
        `stick_declarations` or `procedural::plan` checks the cut tree or when
        `rows/inputs.rs` checks pairs before lowering.
      - This step's `Part.top_to_bottom` lives in the subcell's part
        (`part.binpb`, computed before drawing in `stick/frontend/parts.rs` and
        `procedural/plan.rs::parts_of`) and records strictly whether the
        subcell's *own* single-frame layout declares top-to-bottom fill / an
        axis height (whole-frame `mirror_y` without `within` in Stick;
        `top_to_bottom(...)` before single-frame `place_rows(...)` with an
        explicit `axis` or `mirror_y` passive `images` in scripts). It is never
        inherited from callees and carries no pair credit by itself — a parent
        relying on `axis = row` requires the callee's own declaration, while cut
        validation and pair checking read `Part.top_to_bottom_devices` and
        `Part.left_to_right_devices` instead.
      - Pair credits are tracked and composed separately by axis:
        `Part.top_to_bottom_devices` holds owned devices verified as horizontal
        `mirror_y` pairs (never `half_turn`, never non-subcell instance rows —
        schematic child-block instance pairs keep their vertical `|` rule),
        composed device-by-device across lone 0°/180° callees;
        `Part.left_to_right_devices` holds owned devices and instances mirrored
        about vertical `|`, composed alike. Keeping vertical and horizontal
        evidence apart ensures a pair mirrored both ways (such as `C1 | C2` over
        `C2 | C1` with `images`) keeps its parent's left-to-right fill and `|`
        checking while a top-to-bottom-only pair never triggers them.
      - In scripts, `Mode::Plan` stops at `place_rows(...)`
        (`procedural/rows.rs`), whereas `holds.rs::top_to_bottom` can be called
        before `place_rows(...)` and `frames::placing` parses
        `place_rows(..., images = ...)` before `Mode::Plan` stops. Storing
        single-frame `images` with `across` (`(a, b, across)`) on `Recorder`
        before the `Mode::Plan` return lets `plan.rs::cut_of` read both
        `recorder.top_to_bottom` and `mirror_y` (`!across`) passive pairs while
        excluding `half_turn`; if a paired script subcell calls
        `top_to_bottom(...)` after `place_rows`, `cuts.rs` tells the author to
        place it before `place_rows`. In addition,
        `procedural/recorder.rs::top_to_bottom_axes` includes only `mirror_y`
        (`!across`) `images` for subcells alongside any explicit `axis` (or
        alone when `axis` is omitted), so a script subcell of paired passive
        rows with no middle rail records `Geometry.twice_axis_y`, `half_turn`
        never supplies subcell horizontal-reflection credit, and an explicit
        `axis` disagreeing with passive row midpoints is refused by
        `draw/strips.rs::own_axis` before writing `Geometry.twice_axis_y`; flat
        multi-frame layouts keep
        `frame(..., top_to_bottom = True, images = [(_, _, "half_turn")])`
        midpoint behavior intact in `frames.rs::axis_in` and
        `recorder.rs::frame_fills`.
    - **Covering transistor, capacitor, and resistor pairs without conflating
      axes.**
      - `ledare/layout/model/part.proto` (`Part`) adds `bool top_to_bottom = 11`
        (strictly the subcell's own single-frame top-to-bottom fill / explicit
        axis declaration, never inherited from callees and conferring no pair
        credit by itself), `repeated string top_to_bottom_devices = 12`
        (strictly verified whole-owned devices paired top to bottom under
        `mirror_y` — never `half_turn`, never non-subcell instance rows —
        composed device-by-device across lone 0°/180° callees, sorted), and
        `repeated string left_to_right_devices = 13` (owned devices and
        instances where every own occurrence mirrors across vertical `|` and
        every callee drawing either member stands alone, turned 0°/180°, with
        `axis` and both members in its own `left_to_right_devices`, sorted),
        keeping `Part.axis` strictly the vertical axis at `x = 0`.
        `ledare/layout/stick/frontend/parts.rs` (finalized bottom-up in
        `resolve.rs` from `symmetry.rs::top_to_bottom_devices`) and
        `ledare/layout/procedural/plan.rs` (`cut_of`, `parts_of`) populate them.
      - **Placed-geometry verification for subcell transistor pairs (Stick).**
        In Stick, `symmetry.rs::top_to_bottom_devices` pre-checks transistor
        rows under whole-frame `mirror_y` for opposite `sd`, matching
        `dummies`/`butted`, matching device slots, and paired terminal sets, and
        excludes non-subcell instance rows (keeping their vertical `|` rule); it
        drops any syntactic diffusion-mark pre-check so placed geometry decides
        diffusion sharing and contact equivalence authoritatively
        (`L1 . M1 . R1` over `L2 M2 R2` passes while `L1 . M1 . R1` over
        `L2 / M2 / R2` is refused). Authoritative verification happens on placed
        geometry: `stick/expansion/declarations.rs::images` emits
        `RowImage { a, b, across: false }` in `DeclaredFrame.images` for
        distinct transistor row pairs in subcells (`variant.part.is_some()`)
        claiming `top_to_bottom_devices` credit (never for flat layouts),
        `rows/native.rs::check_transistor_images` verifies their placed
        `mos::Row` geometry (`kind`, reflected `shapes`, and per-slot
        `fingers`), and `rows/inputs.rs::statement_transistor_images` feeds
        those verified local pairs into `pictured` after `let axis = ...` so a
        subcell combining a local top-to-bottom transistor pair with a local `|`
        pair passes without switching on `axis` when alone.
      - `ledare/layout/model/cuts.rs` adds `Cut.left_to_right_devices` and
        `Cut.top_to_bottom_devices` and accepts each pair `(a, b)` owned whole
        by a subcell only when
        `(cut.axis && left_to_right_devices.contains(a) && left_to_right_devices.contains(b)) || (top_to_bottom_devices.contains(a) && top_to_bottom_devices.contains(b))`
        (refusing a wrapper that borrows an unpaired vertical axis like
        `M5 | M5` beside unmirrored `M1 / M2`, while partial-unit pairs still
        require `cut.axis` and `Part.pictured`), updating the refusal messages
        and keeping `PAIRED_TURN` for both axes.
      - `stick/frontend/symmetry.rs::subcell_capacitor_pairs` lifts its subcell
        refusal whenever the single-frame subcell states a whole-frame
        `mirror_y` (refusing multi-frame subcells or passive pairs scoped only
        to `within` or `half_turn` with no whole-frame `mirror_y`; only
        whole-frame `mirror_y` earns `Part.top_to_bottom_devices` credit), and
        `procedural/frames.rs::images_in` lifts its subcell refusal for passive
        rows (`capacitors`, `capacitor_units`, and step 8's `resistors`) paired
        under `mirror_y` with `top_to_bottom(...)` before `place_rows(...)`
        while refusing `"half_turn"` in any subcell (leaving flat multi-frame
        `frame(..., top_to_bottom = True, images = [(_, _, "half_turn")])`
        untouched). Partial-unit capacitor pairs split across subcells keep step
        6's `Part.pictured` / `|` rules; this step covers pairs whose members
        the subcell owns whole.
      - `stick/frontend/checks.rs::axis_cells` and `procedural/frames.rs::check`
        refuse `axis = row` at the front end / host when the callee's own layout
        declares no top-to-bottom axis (for example, a wrapper placing a
        `top_to_bottom` callee without its own `mirror_y(axis = ...)` or
        `top_to_bottom(axis = ...)`).
      - `rows/inputs.rs::check_pairs_for` and `frames_mirroring_pairs` require
        explicit `left_to_right_devices` (with no empty-list fallback) separate
        from `top_to_bottom_devices`: pairs in `left_to_right_devices` (with
        `part.axis`) credit left-to-right before `let axis = ...` and mirror the
        parent frame left to right (even when also in `top_to_bottom_devices`,
        such as `C1 | C2` over `C2 | C1` with `images`), while pairs only in
        `top_to_bottom_devices` credit *after* `let axis = ...` (never turning
        on the parent's `|` transistor check or left-to-right fill, and leaving
        both unmirrored devices beside a rail-only `top_to_bottom` declaration
        and unmirrored devices beside a borrowed unpaired vertical axis
        uncredited). `rows/instances.rs` keeps `Subcell.axis` strictly vertical
        while `Subcell.member` already holds any paired subcell alone in its
        row.
    - **Refusals and fixtures.** Refusal unit tests and `refusals_test` cover: a
      paired subcell with neither explicit vertical `left_to_right_devices` nor
      verified `top_to_bottom_devices` credit (including a Stick subcell whose
      transistor rows differ in diffusion sharing `L1 . M1 . R1` vs
      `L2 / M2 / R2` refused on placed geometry by `check_transistor_images`, a
      Stick subcell whose paired transistor rows share `.` marks while differing
      in placed finger geometry refused by `check_transistor_images`, a script
      subcell calling `top_to_bottom(axis = "top")` over unmirrored `M1 / M2`, a
      wrapper placing a rail-only `top_to_bottom` callee beside unmirrored
      `M1 / M2`, a wrapper placing a `M5 | M5` callee beside unmirrored
      `M1 / M2` (`subcell_mirror_y_borrowed_vertical_axis`), a script subcell
      calling `top_to_bottom()` after `place_rows`, a script subcell pairing
      rows under `half_turn`, and a Stick subcell pairing passive rows only
      under `mirror_y(within = ...)` or `half_turn`); local non-subcell instance
      rows without `|` refused while local top-to-bottom transistor
      `DeclaredFrame.images` satisfy `check_pairs_for` beside `|` without
      turning on `axis` when alone; a wrapper around a `top_to_bottom` callee
      without its own `top_to_bottom(axis = ...)` / `mirror_y(axis = ...)`
      refused at the host / front end when named as `axis`; an explicit `axis`
      disagreeing with passive row `images` refused before writing
      `Geometry.twice_axis_y`; a paired `mirror_y`-only subcell turned 90 or
      270; and a subcell with `M0 | M0` plus a top-to-bottom passive pair
      (verifying `frames_mirroring_pairs` doesn't mirror the parent strip left
      to right). End-to-end fixtures (in `ledare/tests/frame_fill_test`), each
      through DRC, LVS, the symmetry test, and the fill strips' check on both
      `sky130A` and `gf180mcuD`:
      - a multi-frame diagram with a `mirror_y`-only transistor-pair subcell (no
        `|`) beside an unmirrored bias frame, using step 7's
        `mirror_y(axis = ...)`, recording `twice_axis_y` and no `axis_x`
        (`subcell_mirror_y_mos`), plus `subcell_mirror_y_equivalent_diffusion`
        verifying `L1 . M1 . R1` over `L2 M2 R2` passes placed-geometry checks
        on both PDKs;
      - a multi-frame diagram and matching `.stk.star` scripts (depth-1
        `subcell_mirror_y_caps_script` and depth-2 nested wrapper
        `subcell_mirror_y_nested_caps_script` with explicit
        `top_to_bottom(axis = "inner")`) with a `mirror_y`-only capacitor-pair
        subcell (two `capacitors` rows, no `|`; the script calling
        `top_to_bottom()` before `place_rows` with `images` and no middle rail)
        beside an unmirrored frame, recording `twice_axis_y` and no `axis_x`;
      - a dual-axis `.stk.star` script (`subcell_mirror_y_both_axes_caps`) whose
        capacitor subcell mirrors `C1 | C2` over `C2 | C1` both left to right
        and top to bottom (`top_to_bottom()` + `images`), verifying its parent
        strip keeps BOTH `axis_x` and `twice_axis_y` on both PDKs;
      - a flat multi-frame `.stk.star` script (`flat_half_turn_script`) whose
        `left` frame uses `top_to_bottom = True` with
        `images = [("c1", "c2", "half_turn")]` and no `axis`, verifying flat
        frames keep their midpoint axis height behavior on both PDKs;
      - a multi-frame diagram with a `mirror_y`-only resistor-pair subcell (step
        8's `tap = "down"` and `tap = "up"` rows, no `|`) beside an unmirrored
        frame, exercising the exact `fd_ota` resistor structure.

10. **`mirror_y(columns = {a: b})`.** Today `mirror_y` takes no `columns`: every
    column is its own image. In a top-to-bottom stage (`fd_ota` in step 4a, and
    the downstream report), each half has its own columns on its own nets above
    and below the horizontal axis (`op_c` on `op` above, `on_c` on `on` below,
    edge pins `fp` and `fn`). A column bracketed on a single contact
    (`[contacts(n_p, "op"), op_c]`) happened to pair through that contact's via
    (`expansion/run.rs` makes the contact's via the column's station), while a
    column beside or between contacts (`wire("op", contacts(n_p, "op"), op_c)`)
    had no image: the front end looked for `op_c` on `on`, listed it unpaired,
    and left the lowering free to place `op_c` and `on_c` at different x,
    breaking capacitance symmetry. Authors fell back on one
    `most_gap(op_c, on_c, 0)` per pair (five in one downstream block, seven in
    another). This step adds `columns` to `mirror_y` so a diagram states the
    pair directly.

    - **Syntax and meaning.** `mirror_y`'s signature becomes
      `mirror_y(*, nets = {}, columns = {}, within = None, about = None) -> Symmetry`,
      with `columns` right after `nets`, as `mirror_x` and `half_turn` take
      (`stick/frontend/document.rs`, `read.rs`, `resolve.rs`, `print.rs`;
      `variant::Symmetry` already carries `columns` and `Symmetry::column`).
      Empty `columns` prints nothing, so existing diagrams format unchanged. A
      pair `{a: b}` makes two distinct columns of the statement's frame each
      other's images (`b` for `a`, `a` for `b`); a column appears in at most one
      pair of a statement's `columns`, as `resolve.rs` already enforces. Two
      distinct columns of a self-partner net (such as `vss_top` above the axis
      and `vss_bot` below) are accepted too, since the net is its own partner.
      - *Unwritten columns stay their own image.* Under `mirror_y`, a column not
        named in `columns` maps to itself (`s.column(c).unwrap_or(c)`), as
        today. This differs from `mirror_x` and `half_turn`, where an unwritten
        column has no image, and the difference is right: `mirror_y` preserves
        x, so a vertical column spanning the axis (a supply or bias trunk) is
        naturally its own image, just as unwritten nets are their own partners
        and lines under `mirror_x` are their own images. Under `mirror_x` and
        `half_turn`, x is reflected, so defaulting an unwritten column to its
        own image would pin every unlisted column to x = 0; conversely,
        defaulting an unwritten column under `mirror_y` to no image would break
        every existing `mirror_y` diagram and force every spanning trunk to be
        listed with itself.
      - *Self-pairs `{c: c}` are refused.* Under `mirror_y`, an unwritten column
        is already its own image, and `mirror_y` has no vertical axis to hold
        `c` on. Accepting `{c: c}` would be a silent no-op and a hazard for
        authors expecting `mirror_x(columns = {c: c})` (which holds `c` on the
        frame's vertical axis). `resolve` refuses `{c: c}` on `mirror_y`,
        telling the author that unwritten columns are already their own images
        and that holding a column on the frame's vertical axis is
        `mirror_x(columns = {c: c})`.
      - *Interaction with `within`, `about`, `nets`, `end()` and `over`.* With
        `within`, only points on lines between `first` and `last` are compared,
        and cell edges are compared only when `within` is omitted; `marks_fill`
        remains `MirrorY && within.is_none()`. With `about = track`, tracks pair
        outward from `about`, so `{a: b}` pairs `a`'s joins above `about` with
        `b`'s joins on the image tracks below; `a` and `b` cannot both join
        `about` itself, which the bound-order check below refuses. `nets` pairs
        nets independently of `columns` (as under `mirror_x` and `half_turn`),
        so mirror-net columns need both `nets` (explicit or `schematic()`) and
        `columns`. In `frontend/symmetry.rs`'s `end_image`, a column paired in
        `mirror_y`'s `columns` does not fall back to `end_image` (only an
        unlisted column keeps that fallback, preserving `mirror_y_ends.stk`),
        `end()` never pairs with a column paired in `mirror_y`'s `columns`
        (`s.column(c).is_some()` regardless of `swaps_x`), and `images_of` maps
        `Place::Column(c)` through `s.column(c).unwrap_or(c)` so a wire holding
        `a` finds its image wire holding `b`. Once two distinct columns pair,
        `widths_alike`, via `cuts`, `released_alike` (`no_end_pads`) and
        `strap_widths_alike` engage automatically; `checks.rs`'s `over_parts` is
        enabled for `mirror_y` too (keeping only `half_turn` with off-axis
        `about` exempt, since `mirror_y` preserves x and `inner`/`outer` count
        from the frame's vertical axis, as `part_cuts` already checks).
    - **Which points pair.** For `{a: b}` in `mirror_y`'s `columns`, every join
      of `a` on a track, rail or side-by-side strap pairs with `b`'s join on the
      image line when partner net, layers, mirrored directions (`Left` and
      `Right` kept, `Up` and `Down` swapped) and `pin_end`
      (`!point.pin_end || other.pin_end`) match. When `within` is omitted, a
      column end at a cell edge (`to = "top"` with `to = "bottom"`) pairs in the
      front end, and `column_pin_ends` matches `pin = True`, `pin = "top"`
      against `pin = "bottom"`, and `pin = [l1, l2]` against
      `[image(l1), image(l2)]`. In expansion, `node_at` emits matched top and
      bottom column boundary nodes (`col.top` / `col.bottom`) in
      `Correspondence.pairs` for explicit, distinct pairs of
      `mirror_y(columns = {a: b})` (leaving `mirror_x`, `half_turn`, and
      unlisted `mirror_y` columns unchanged); `lowering/passes/graph_rows.rs`
      skips `y` across top/bottom edges while equating `x`, so paired columns
      matched only at their cell edges still stand at one `x`. A join on `a`
      whose image line has no matching join on `b` (an extra join, different
      layer or direction, or missing pin end) is listed as unpaired, not
      refused, unless the statement compares points and pairs none at all
      (`pairs_none`); all other matching joins on `a` and `b` still pair and
      hold the two at one x. Where `a` and `b` stand in brackets on single
      contacts, both the `Column` point and the `Set` point now pair cleanly (no
      longer listing the column point as unpaired), and expansion deduplicates
      their shared station node.
    - **Orders against bands and columns.** Three rules govern `a` and `b` held
      at one x:
      - *`unordered_alike` for distinct paired columns.* Today `mirror_y` asks
        nothing of `unordered` (routing.md, "A column's `unordered` names the
        bands..."), so that a single column spanning a wide band and a narrow
        image band may be ordered against one and unordered against the other.
        Single unlisted columns (`a == b`) keep that exemption. For two distinct
        paired columns (`a != b`), `resolve` enforces `unordered_alike` across
        bands within the statement's lines whose image the partner column
        reaches (`ix.reaches(y, image)`), matching `mirror_x` and `half_turn`:
        equating `a.x == b.x` carries `b`'s bound order against the image band
        onto `a`, so leaving `b` bound silently defeats `a`'s `unordered` on
        equal-width image bands. Guarding by `ix.reaches` avoids demanding an
        illegal `unordered` on a band the partner column does not reach (and
        against which it has no bound order).
      - *Bound-order conflicts in `resolve`.* `resolve` checks only effective
        pairs of a `mirror_y`'s `columns` — pairs that actually match at least
        one point pair (interior join or top/bottom edge) in `s.judged.images` —
        and refuses when the bound partial order (`ix.order.forced`) or an
        effective `left_of` statement (one whose two items are guaranteed to
        emit orderable metal on a selected layer) forces `a` left of `b` or `b`
        left of `a`: direct metal overlap in height on one layer (including both
        joining an `about` track or middle rail), an intervening column whose
        metal overlaps both, incompatible sides of a shared band, or an explicit
        `left_of`. It also contracts all effective `mirror_y` x-equality pairs
        across statements in a frame into equivalence classes and refuses any
        strict-order cycle within or across classes (such as `a == mid`,
        `mid == c`, and `left_of(a, c)`). Two single-station columns that each
        stand only on a row of cells' pins on the same row are excluded from the
        direct overlap check (`expansion/orders.rs`, `columns_order`), and flush
        cell-pin landings or columns that a continued upright cell rail pin may
        split into separate runs are left to the expansion's emitted-graph
        check.
      - *Emitted x-equalities and placed band ends in expansion.* Because
        `resolve` knows neither band widths nor placed pins' layers and
        `mirror_y` permits image bands of different widths,
        `expansion/orders.rs`'s `check_x_equalities` runs after `correspond()`
        over the actual emitted graph: it unions single-`x` nodes and vertical
        runs linked by vertical segments, `Via.at`, and emitted `MIRROR_Y`
        correspondence pairs (keeping separate runs of a continued-rail-split
        column distinct), then checks emitted `LEFT_TO_RIGHT` orders and placed
        band-end bounds (`Bound::End` via `end_items`) across those equivalence
        classes. That refuses effective direct or transitive strict-order cycles
        and placed band-end conflicts (`Left(upper)` with `Right(lower)` or
        equal-width `Left(upper)` with `Within(lower)`) while accepting
        ineffective declared column pairs, absent-metal flush-pin `left_of`
        statements, and valid unequal-width cases (`Within(wide_upper)` with
        `Right(narrow_lower)`).
    - **What the expansion emits and the lowering holds.** Expansion
      (`stick/expansion/symmetry.rs`) emits `(a@line, b@image(line))` and
      matched top/bottom column boundaries for explicit, distinct
      `mirror_y(columns = {a: b})` pairs inside the statement's existing
      `Correspondence` (`transform = MIRROR_Y`), alongside row-contact and
      unlisted-column pairs. Lowering needs no change:
      `lowering/passes/graph_rows.rs` already equates `a.x == b.x` and reflects
      `y` about the axis for `Transform::MIRROR_Y` (skipping `y` across
      top/bottom boundaries), and `rules/via_choices.rs` (`mirror_groups`),
      `rules/cuts.rs` (`contact_cuts`) and `passes/open_orders.rs`
      (`order_terms`) automatically mirror both columns' vias, cuts and open
      orders, which `most_gap(a, b, 0)` never did. Two track-only expansion
      cases are handled cleanly: for a track-only
      `mirror_y(columns = {a: b}, within = [t_p, t_n])` (or `about = t_mid`,
      where `free == true`) in a frame whose rows have no `|`, `graph_rows.rs`
      still expects `Correspondence.about` to name two native pins even though
      `MIRROR_Y` with `free = [Y]` reads `about` for neither axis, so expansion
      falls back to any taken native pin of the frame paired with itself
      `(pin, pin)` (as `edge_axis.stk.star` does); and when a free-`y`
      `mirror_y` names `about = t_mid` whose track holds no matched point in
      `pairs`, expansion anchors the free centre `$centre.<name>.y` to `t_mid`'s
      drawn height when all wire nodes on `t_mid` belong to one y-connected
      component in the graph (horizontal segments, `Via.at`/`Via.on`, and
      same-source rail pins), and refuses when `t_mid` draws no wire or several
      separate horizontal runs that Stick does not hold at one height. Column
      pairs add no new axis-height source for step 2's fill: they join the
      statement's `Correspondence`, which is already step 2's first source
      (`AxisHeight.correspondence`). If a whole-frame `mirror_y` previously
      paired no nodes and now pairs columns while its frame's rows supply a
      mirrored contact centre, `self.paired` becomes true, supplying
      `AxisHeight.correspondence` and activating `Alike` gap equalities for
      mirrored bands (a whole-frame `mirror_y` with no mirrored contacts at all
      is still refused as having no centre, matching `no_centre.stk`). It agrees
      with the other sources (self-image rail, capacitor row images, and any
      later subcell axis source) because the lowering reflects every pair of the
      correspondence about one axis height and `Alike` keeps mirrored gaps
      equal; any real geometric disagreement is caught by the lowering or
      `draw/strips.rs`'s `height`, as step 2 requires.
    - **Refusals and messages.**
      - Reading (`read.rs`): `columns` on `mirror_y` is a literal dict of column
        labels, matching `mirror_x` and `half_turn`.
      - Resolve (`resolve.rs`): a column in two pairs of one statement's
        `columns` (existing); a self-pair `{c: c}` on `mirror_y`, explaining
        that unwritten columns are already their own images and that holding a
        column on the vertical axis is `mirror_x(columns = {c: c})`.
      - Checks (`checks.rs`, `symmetry.rs`): a column in `symmetry.columns`
        belonging to another frame (checked for all three symmetry statements
        alongside `within` and `about_track`); a bound-order or `left_of`
        conflict between paired columns of a `mirror_y`; `unordered_alike` for
        two distinct paired columns of a `mirror_y` where the partner reaches
        the image band; `over_parts` mismatch on paired columns of a `mirror_y`;
        and the existing paired-column checks (`widths_alike`, via `cuts`,
        `released_alike`, `strap_widths_alike`, `pairs_none`).
      - Expansion (`expansion/orders.rs`, `expansion/symmetry.rs`):
        `check_x_equalities` refusing effective `mirror_y` x-equality groups
        whose emitted `LEFT_TO_RIGHT` orders or placed band ends contradict each
        other (directly or transitively); and `anchor_about_track` refusing a
        free-`y` `mirror_y(..., about = track)` whose unmatched `about` track
        draws zero or multiple separate horizontal runs.
      - *Hint on unpaired column points.* When a `mirror_y` leaves a point
        `(line, Column(c))` unpaired, `c` is not in `s.columns`, and on
        `image(line)` there is an unpaired column point
        `(image(line), Column(d))` with `d != c`, `d` not in `s.columns`, on
        `s.partner(net(c))`, matching layers, mirrored directions and `pin_end`,
        and compatible under all pair checks (`columns_forced_apart`, transitive
        and multi-class order checks against the frame's effective `mirror_y`
        equalities, `widths_alike`, `unordered_alike`, `over_parts`, via `cuts`,
        and `no_end_pads`), `variant::Unpaired` carries an optional `hint`
        (printed by `report.rs` in `stick_check`) suggesting `columns = {c: d}`
        in that `mirror_y`. When a `mirror_y` triggers `pairs_none` solely over
        such column points, the refusal appends the same suggestion. Scoping the
        hint to `mirror_y` and applying the full compatibility checks keeps all
        existing `mirror_x` and `half_turn` unpaired goldens (`miller_ota`,
        `mirror_bank`, `current_dac`), overlapping columns, and incompatible
        column pairs free of false hints.
    - **Docs and decisions.** Update `docs/stick_format.md` in: Symmetry
      (signature, "Places", `end()`, `over` parts, and `unordered` bullets),
      "The symmetry statements and their listed points" (the `stick_check`
      hint), and "Each variant checks" (`Symmetry` and `Drawing`). Record the
      decision in `docs/internal/decisions/routing.md` beside "A point that is
      its own image is held on the axis" (with the rejected alternatives from
      [Not chosen](#not-chosen)) and update the "Symmetry" bullet of "A column's
      `unordered` names the bands..." to distinguish single self-image columns
      from distinct columns paired by `mirror_y`.
    - **Fixtures.**
      - *Front-end check fixtures* (`stick/frontend/check_fixtures/`): a passing
        diagram exercising
        `mirror_y(nets = schematic(), columns = {op_c: on_c})` with columns
        beside contacts, edge pins (`to = "top", pin = "top"` /
        `to = "bottom", pin = "bottom"`), `pin = [l1, l2]`, an unlisted
        self-image `vss_col`, `about`, `within`, and an extra unmatched join
        listed unpaired while matching joins still pair; an unpaired-column hint
        fixture (both `stick_check` list and `pairs_none`) verifying existing
        goldens stay unchanged; and refusal fixtures for `{c: c}`, duplicate
        column, cross-frame column, bound-order conflicts (direct overlap,
        shared `about` track, intervening column, shared band, `left_of`),
        `unordered_alike` (plus passing partner-does-not-reach and single-column
        cases), `over_parts`, `widths_alike`/`cuts`/`no_end_pads`, and `end()`
        not pairing with a column in `mirror_y`'s `columns`.
      - *Expansion and formatter tests:* `stick_fmt` round-trip with non-empty
        and empty `columns`; emitted `MIRROR_Y` correspondence pairs and
        deduplication of bracketed-contact stations; track-only `within` in a
        frame without `|` via the free-`y` `about` fallback; whole-frame
        `mirror_y(columns = {a: b})` supplying `AxisHeight.correspondence` when
        columns are the only paired nodes; and `ends_as_placed` refusing
        conflicting sides of separate equal-width bands while accepting valid
        unequal-width bands.
      - *Drawn two-PDK fixture* (on both `sky130A` and `gf180mcuD`, in
        `ledare/tests/mirror_y_columns_test`, leaving
        `capacitor_pairs_test/one_frame.stk` and its golden untouched): a
        single-frame top-to-bottom differential stage (`M1` over a `vss` tie
        over `M2`, `symmetric("M1", "M2")`, `parasitic_symmetry()`), with an
        unlisted self-image `vss_col` right of the rows, paired columns
        `op_c := column("outp", to = "top", pin = "top")` and
        `on_c := column("outn", to = "bottom", pin = "bottom")` standing beside
        their drain contacts (`wire("outp", contacts(upper, "outp"), op_c)`)
        right of `vss_col`, and a one-sided
        `spacing(["outp"], ["vss"], times = 30)` (which scales with each PDK's
        design rules without PDK-specific coordinates). With
        `mirror_y(nets = schematic(), columns = {op_c: on_c})` and no
        `most_gap`, `on_c` follows `op_c` to 30× spacing right of `vss_col`: the
        cell passes DRC, LVS, extraction and the symmetry test on both PDKs with
        zero known violations, and a test reading the drawn pin boxes asserts
        `outp`'s and `outn`'s pins stand at one x. Without
        `columns = {op_c: on_c}`, `on_c` drops to 1× spacing right of `vss_col`:
        a companion test on both PDKs asserts `outp`'s pin stands strictly right
        of `outn`'s and the symmetry check reports mismatches
        (`capacitance between outn and vss` and
        `resistance on outn between M2.d and the pin`).
    - **Scripts.** Procedural layouts (`.stk.star`) need nothing: they already
      pair columns of mirror-image nets under `mirror_y` with
      `image(..., kind = "mirror_y")` (as in `frame_fill_test/axis.stk.star` and
      `capacitor_units_test/imaged_units.stk.star`) or
      `correspondence(..., kind = "mirror_y")`, emitting the same
      `Transform::MIRROR_Y` correspondence in the IR.
    - **Orchestrator's choices.** Three design points were settled by the
      orchestrator before implementation: refuse `{c: c}` on `mirror_y`; enforce
      `unordered_alike` for distinct pairs (`a != b`), guarded by `ix.reaches`,
      while keeping unlisted columns exempt; and leave
      `capacitor_pairs_test/one_frame.stk` unchanged, placing the drawn two-PDK
      fixture in its own target (`ledare/tests/mirror_y_columns_test`).

11. **Aligning frames at their top-to-bottom axes.** Frames side by side can
    stand with their horizontal (`mirror_y`) axes at one height, including an
    axis that a frame takes from the subcell it holds (`Geometry.twice_axis_y`,
    step 7), a self-image rail (even where two frames' axis rails are of
    different nets), or a self-image passive row (`DeclaredFrame.images` with
    `a == b`: a row of a capacitor or of capacitor units). This lets a block
    mirrored top to bottom be cut into subcells — one per frame, side by side,
    each standing on one shared horizontal axis — with mirrored wiring between
    them (step 10's `mirror_y(columns = {a: b})` pairs differential columns in
    the gap between frames), unblocking both `fd_ota`'s top-to-bottom layout
    with subcells and the downstream comparator whose 80 paired transistors
    could not be cut into subcells because frames holding only subcells had no
    rail on the axis to strap.

    - **Relation to `composition.md`'s decision 6 ("One axis across frames").**
      This step is separate from `composition.md`'s decision 6
      ([Symmetry within and across frames](composition.md#symmetry-within-and-across-frames)).
      Decision 6 is about left-to-right (`mirror_x`) symmetry of two distinct
      frames placed as mirror images of each other about a third frame's
      vertical `x` axis (`place_frames(..., mirrored=("left", "right"))`), with
      equal frame gaps, cross-frame pair checking, cross-frame `mirror_x`
      routing, and strips mirrored across that central vertical axis. Step 11 is
      vertical alignment of frames' horizontal (`mirror_y`) axes at one height
      `y`: each frame still owns its own pairs, states its own `mirror_y`, and
      mirrors its own fill strip about that shared `y`, with no frame reflected
      left to right onto another. Decision 6 stays in
      [Left for later](#left-for-later), clarified as one vertical axis across
      frames.
    - **Syntax and meaning.**
      - *Stick diagrams (`.stk`).* One spelling (the user's decision 18): add a
        layout statement in `layout(statements = [...])`, with no
        `layout(align = "axis")` shorthand:

        ```python
        align_axes(*items: Ref<Frame | Rail>) -> Statement  # with when and why
        ```

        Each `Frame` argument names a frame whose whole-frame `mirror_y`
        (without `within`) supplies a single-row placement-time axis source
        (below); each `Rail` argument names a tap row (or a resistor or diode
        row's `body` rail) of an unmirrored frame whose middle stands level with
        the named frames' axes, so an unmirrored frame such as `fd_ota`'s `bias`
        can stand its `vss` rail on the shared axis without a strap when its
        neighbours' rails live inside subcells. In a frame with a whole-frame
        `mirror_y`, naming an off-axis rail is refused (telling the author to
        name the frame itself so a rail cannot bypass the mirrored frame's
        axis), while naming that frame's own axis rail is accepted as an alias.
        `align_axes` takes at least two items from distinct frames. It carries
        `when` and `why` like every Stick statement, so conditional frames
        (`frame(..., when = ...)`, as in `miller_ota.stk`) stay aligned by
        variant: multiple `align_axes` statements that share a frame merge into
        one shared axis group (for example, `align_axes(left, right)` with
        `align_axes(left, extra, when = gf180)`), while disjoint `align_axes`
        groups with no shared frame are refused so a layout has one shared
        horizontal axis.

        - *Combining with `align`, unmirrored frames, and `straps`.* Where
          `align_axes` covers every frame of the variant, `layout(align = ...)`
          must be omitted (writing `"top"` or `"bottom"` beside it is refused as
          redundant and contradictory); any `layout(straps = [...])` straps
          between frames still route electrically as today (just as straps work
          beside `align = "top"`). Where some frames are not in `align_axes` (an
          unmirrored `bias` frame, or the downstream comparator's frame of
          unpaired devices and a child cell), either
          `layout(align = "top" | "bottom")` places those frames and anchors the
          `align_axes` group at that edge, or `layout(align = ...)` is omitted
          and `layout(straps = [...])` links the remaining frames' rails to the
          `align_axes` group as one spanning tree without a conflicting cycle on
          different rows of the same frames. When no `align_axes` statement is
          active in the variant, `align` and rail-strap alignment behave
          unchanged.

      - *Procedural scripts (`.stk.star`).* One mechanism (the user's decision
        20): widen the existing per-frame tuple
        `place_rows(..., align = (r_0, r_1, ...))` only, with no
        `align = "axis"` and no `align_axes = [...]`. Every entry in the tuple
        stays strictly a row name (so rails named `"top"` or `"bottom"`, as in
        `frames_mirror_y.stk.star`, never collide with edge keywords), and
        beside a tap rail or resistor/diode body rail an entry may now also name
        a single-subcell `cells` row (aligning at its subcell's recorded
        `Geometry.twice_axis_y`) or a self-image passive row in the frame's
        `images` (`a == b`). An unmirrored frame beside axis-aligned subcell
        frames stands level at one of its rails (for example,
        `align = ("stage1", "stage2", "ground_b")`).

      - *Single-row axis sources only (the user's decision 19).* A frame's
        alignment anchor is always one row, read from the single-row
        placement-time sources that step 2 and step 7 already define for
        top-to-bottom fill:

        1. a self-image tap rail (`s.judged.lines` contains `(r, r)` for a
           `Rail` that is not a resistor/diode body rail, or a rail row named in
           a script's `align = (...)`) -> `(rail.y0 + rail.y1) / 2`;
        2. a single-subcell `cells` row (Stick's `mirror_y(..., axis = row)`, or
           a `cells` row named in a script's `align = (...)`) ->
           `Geometry.twice_axis_y` transformed by the subcell's placement (not
           turned 90°/270°);
        3. a self-image passive row (`DeclaredFrame.images` with `a == b`:
           `capacitors` or `capacitor_units`) -> the midpoint of its netted
           shapes `(netted.y0 + netted.y1) / 2`.

        Where a frame has both a single-row source (such as a middle rail) and
        paired passive rows (as in `capacitors_beside.stk`), the single-row
        source anchors the frame in placement and lowering, while
        `draw/strips.rs` continues to check that every source of the frame's
        `mirror_y` agrees after lowering. Two kinds of source have no single
        placement-time row anchor and are refused for axis alignment:

        - *A pair of passive rows with no single-row source*
          (`DeclaredFrame.images` with `a != b`: two `capacitors`,
          `capacitor_units`, or step 8 `resistors` rows, and no middle rail or
          subcell): its midpoint depends on two rows whose gap can widen during
          lowering. Refuse it with the remedy: add a rail on the axis, or wrap
          the frame in a subcell (whose own layout records
          `Geometry.twice_axis_y`). Two-row midpoint anchors wait in
          [Left for later](#left-for-later).
        - *Correspondences* — both free (`Axis::Y` in `Correspondence.free`,
          decided only by the lowering) and pin-anchored (whose `about` pins are
          chosen only when expansion builds the routing graph, after
          `place_frames`): not known at placement time. Refuse them with the
          same remedy: add a rail on the axis or wrap the rows in a subcell.
    - **Where it acts: `place_frames`, preserved through lowering and
      `place_again`.** Alignment must act in the rows engine's `place_frames`
      (`ledare/layout/rows/native.rs`) and be preserved by the lowering and
      `place_again`, rather than acting only in the lowering: `place_frames`
      computes cross-frame DRC clearances at the frames' placed heights,
      expansion reads placed pin and contact coordinates before lowering, a
      layout with pinned gaps (or after `stick_pin`) runs with no free row
      movement, `placed::centroids` checks matched-group centroids before
      lowering, and `draw/lowering.rs::place_again` re-runs `place_frames` with
      the decided gaps (`at`, `apart`) and expects every row offset to match the
      lowering's `$row.<name>` ("decided is drawn"). Because every anchor is a
      single row, every alignment relation stays a plain 2-variable row offset
      equality `$row.a - $row.b == const`.
      - *Proto and IR (`declarations.proto`, `placed.proto`, `rows/placed.rs`).*
        Keep `Declarations.align` (`Value`) and `placed.proto`'s `Align.side`
        (`TOP`/`BOTTOM`) and `Align.rows` (`Named`) unchanged so every existing
        layout produces identical bytes, descriptions, and golden hashes.
        - When every frame stands on one shared horizontal level (every script
          `place_rows(..., align = (...))` call and every Stick layout whose
          `align_axes` covers all frames), `Declarations.align` already carries
          the per-frame row-name tuple and `placed::Align::Named` already holds
          the one aligned row per frame — requiring no lowering, room,
          `apart_in_solve`, or centroid changes for that case.
        - For mixed Stick layouts (where `align_axes` aligns a subset of frames
          while unmirrored frames align by `layout(align = "top" | "bottom")` or
          rail straps on another row), add a typed single-row link tree:
          - `declarations.proto`: `AlignAnchor` (`TOP`, `BOTTOM`, or `ROW` with
            one `string row`), `AlignLink` (`frame` index `1..n-1`, `reference`
            parent index in a spanning tree rooted at frame `0`, `anchor`,
            `ref_anchor`), and `repeated AlignLink align_links = 7` on
            `Declarations`.
          - `placed.proto` & `rows/placed.rs`: add `Align::Links(Vec<Link>)`
            where each `Link` is two single rows
            `(frame, reference, row, ref_row)` forming a spanning tree rooted at
            frame `0` (`row` in `frames[frame]`, `ref_row` in
            `frames[reference]`), validated acyclic and yielded in topological
            order (parent before child) by `placed::align_links`.
          - How the `n - 1` link tree is built for a shared axis group `S`
            (first frame `s_0`) and fallback edge `E` (`TOP` or `BOTTOM`): if
            `s_0 == 0`, each other `k` in `S` links `(k, row_k)` to `(0, row_0)`
            and each `k` not in `S` links `(k, E)` to `(0, E)`; if `s_0 > 0` (an
            unmirrored frame stands first, as in `[bias, left, right]`), `s_0`
            links `(s_0, E)` to `(0, E)`, each later `k` in `S` links
            `(k, row_k)` to `(s_0, row_{s_0})`, and each other uncovered `k`
            links `(k, E)` to `(0, E)`. When combined with inter-frame rail
            straps instead of an edge, union-find builds one undirected spanning
            tree (deduplicating identical rail links and refusing cycles on
            different rows or unreached frames) and BFS from frame `0` orients
            the `n - 1` links in topological order — handling non-monotone trees
            like `[bias (0), left (1), right (2)]` with
            `align_axes(left, right)` and a strap between `bias` and `right`.
      - *Row placement (`ledare/layout/rows/native.rs`, `rows/messages.rs`).*
        `place_frames_linked` validates `align_links` as a spanning tree rooted
        at frame `0`, resolves each single-row anchor in topological order from
        frame `0` (computing every frame's vertical offset `dy_by_frame` before
        the left-to-right horizontal facing loop), and handles `TOP`, `BOTTOM`,
        rails, single-subcell `cells` rows
        (`(high - low) * twice_axis_y + 2 * low` from `Row.placements` and
        `given.children.cells`), and self-image passive rows
        (`netted.y0 + netted.y1` from `native.owners` and `native.shapes` where
        `a == b` in `frame.images`). For each link, `place_frames` checks grid
        parity `(twice_ref - twice_own).rem_euclid(2 * tech.grid()) == 0`,
        shifts frame `k` by `dy = (twice_ref - twice_own) / 2`, keeps `merged`'s
        rail description unchanged when every named row has a rail, and
        describes non-rail rows and `Align::Links` accurately.
      - *Lowering, room reporting, `place_again`, centroids, and logical view.*
        - `routing/lowering/passes/row_places.rs::frame_rows`: for each link in
          `Align::Links`, emit the same 2-variable equality as `Named` —
          `$row.row - $row.ref_row == offset_row - offset_ref_row` via
          `constraints.add` (no `Constraints::summed`).
        - `draw/lowering.rs::place_again`: copy `original.align_links` and each
          frame's `original.frames[i].images` alongside `original.align`,
          `meets`, and `fill_groups` (today `place_again` omits `frame.images`,
          which self-image passive row validation needs on re-placement).
        - `routing/lowering/passes/least_gaps.rs`: for `Align::Links`, pin only
          frame `0`'s anchor row and add the `n - 1` 2-variable link equalities
          in `lowest_room`, so widening a gap inside an intermediate frame
          carries its linked subtree cleanly without artificially pinning
          intermediate rows.
        - `routing/lowering/passes/graph_rows.rs::apart_in_solve`: treat two
          rows as held at fixed vertical separation where they lie in the same
          connected component of the `n - 1` single-row links in `Align::Links`.
        - `routing/lowering/values/` (`lowered_rows.rs`, `messages.rs`,
          `rows_messages.rs`): decode and validate every link's frame indices
          (forming a cycle-free spanning tree rooted at frame `0`) and row names
          (belonging to their frame).
        - `rows/centroids.rs` (plus `stick/expansion/symmetry.rs` and
          `procedural/centroids.rs`): widening a gap `g = (upper, lower)` in
          frame `f` splits the `n - 1` single-row link tree into two rigid
          components (every row moves by `0` or `1`, keeping today's exact
          integer share test): walk the link tree from frame `0`'s root so any
          frames attached to `f` on the side of `g` away from the root move with
          those rows of `f`. For `Top`, `Bottom`, and `Named`, this reduces
          identically to today's calculation.
        - `view/layout/logical/mod.rs` and `layout/core_extension.rs`: decode
          `Align::Links` for the logical layout view and Python rows API.
      - *Stick front end and expansion.* `stick/frontend/` (`document.rs`,
        `read.rs`, `print.rs`, `evaluate.rs`, `resolve.rs`, `variant.rs`,
        `checks.rs`) add `StatementKind::AlignAxes` (and `edit.rs` preserves it
        through `print.rs`). `resolve.rs` checks argument count (>= 2), distinct
        frames, and item kinds (`Frame` or `Rail`), and merges shared-frame
        groups; `expansion/declarations.rs` resolves each frame's single-row
        placement-time axis source from its whole-frame `mirror_y`, combines
        with `variant.align` and `variant.straps`, and emits
        `Declarations.align` (when all frames stand on one level) or
        `Declarations.align_links` (for mixed layouts).
    - **Refusals and messages.**
      - *Syntax and frame checks (Stick front end / `declarations.rs`,
        procedural `frames.rs`):*
        - fewer than two items in `align_axes`, a repeated frame/item, or two
          items from the same frame;
        - two `align_axes` statements with no shared frame (disjoint axis
          groups);
        - a frame named in `align_axes` that has no whole-frame `mirror_y`,
          telling the author to add `mirror_y(...)`, drop the frame from
          `align_axes` and align it with `align = "top" | "bottom"`, or name a
          rail of the frame if it stands on the axis;
        - an off-axis rail of a frame with a whole-frame `mirror_y` named in
          `align_axes`, telling the author to name the frame itself instead
          (only that frame's axis rail is accepted as an alias);
        - a frame whose only placement-time axis source is a pair of passive
          rows (`DeclaredFrame.images` with `a != b`, no middle rail or
          subcell), explaining that axis alignment anchors a single row per
          frame and giving the remedy: draw a rail on the axis, or wrap the
          frame in a subcell (`mirror_y(..., axis = row)`);
        - a frame whose `mirror_y` establishes its axis only from a
          correspondence (free or pin-anchored), explaining that frames align
          before routing where a correspondence's height is not yet known, and
          giving the same remedy: draw a rail on the axis or wrap the frame in a
          subcell;
        - `layout(align = "top" | "bottom")` written when `align_axes` already
          covers every frame, or omitted when an uncovered frame has no strap
          joining its rail across frames;
        - rail straps and `align_axes` forming a cycle on different rows of the
          same frames (over-constraining two frames at two heights);
        - in scripts: a row name in `align = (...)` that is neither a rail, a
          single-subcell `cells` row, nor a self-image passive row in `images`
          (`a == b`).
      - *Placement checks (`rows/native.rs::place_frames`):*
        - a `ROW` anchor naming a `cells` row that places no subcell or places
          multiple cells;
        - a subcell turned 90° or 270° (laying its horizontal axis vertical,
          matching step 7's wording);
        - a subcell whose drawn cell records no `Geometry.twice_axis_y`, quoting
          `Geometry.axis_unsettled` where set or explaining that the subcell's
          layout recorded no top-to-bottom axis;
        - grid parity mismatch where
          `(twice_ref - twice_own).rem_euclid(2 * tech.grid()) != 0`: name both
          frames, their anchors, their axis heights (using `halved`), the PDK's
          grid step, and the concrete fix by anchor kind — adjust a tap row's
          `width` / `rail_width` or a subcell's middle rail or symmetric middle
          gap by one grid step (`tech.grid()` nm) so both axes share grid
          parity.
    - **Documentation.**
      - [stick_format.md](../../stick_format.md#subcells) ("Subcells",
        [The layout and its frames](../../stick_format.md#the-layout-and-its-frames),
        and [Other statements](../../stick_format.md#other-statements)):
        document `align_axes(*items)` and explain how to cut a block mirrored
        top to bottom — one subcell per frame, side by side, each mirrored top
        to bottom, aligned at their shared horizontal axis with `align_axes`,
        with any unmirrored frame placed by `align = "top" | "bottom"` (or its
        rail in `align_axes`), and cross-reference step 10's
        `mirror_y(columns = {a: b})` for pairing differential columns in the gap
        between frames.
      - [layout.md](../../layout.md#subcells) ("Subcells" and
        [Frames side by side](../../layout.md#frames-side-by-side)): replace
        step 7's statement that a frame holding only cells aligns only at a tap
        row or its top/bottom, and explain cutting a top-to-bottom mirrored
        block into subcells side by side aligned at their axes.
      - [procedural_layouts.md](../../procedural_layouts.md#the-rows) ("The
        rows" and [Subcells](../../procedural_layouts.md#subcells)): document
        that `place_rows(..., align = (...))` accepts single-subcell `cells`
        rows and self-image passive rows beside rails.
    - **Fixtures** (in `ledare/tests/frame_fill_test` or a sibling package, on
      both `sky130A` and `gf180mcuD`, checked through DRC, LVS, the symmetry
      test, and the fill strips' check; no fixture today covers a cut of a block
      mirrored about a horizontal axis):
      - a block mirrored top to bottom with `parasitic_symmetry()` cut into two
        subcells, each owning pairs, with deliberately different distances from
        bottom to axis and from top to axis (so neither `"top"` nor `"bottom"`
        would align their axes), in frames side by side aligned by `align_axes`,
        with mirrored wires between the frames (using step 10's
        `mirror_y(columns = {a: b})` for differential gap columns once step 10
        has landed; `mirror_y`-only subcells without `|` once step 9 has landed,
        and dual-axis `|` + `mirror_y` subcells before then) and a matching
        `.stk.star` procedural script
        (`place_rows(..., align = ("stage1", "stage2"))`), verifying
        `Cell.strips` records one shared `twice_axis_y`;
      - a third unmirrored frame holding unpaired rows (and/or a child block)
        beside the two axis-aligned subcell frames, exercising both Stick's
        `align = "bottom"` + `align_axes(left, right)` and aligning an
        unmirrored frame's rail with the shared axis
        (`align_axes(left, right, ground_b)`, and the script equivalent
        `align = ("stage1", "stage2", "ground_b")`), plus fixtures aligning two
        `mirror_y` frames whose axis rails are of different nets and a
        self-image passive row (`a == b`) beside a subcell or rail frame;
      - refusal unit tests and fixture refusals covering every refusal above:
        grid parity mismatch between two subcells (and between a subcell and a
        rail), passive-row-pair-only frame (`a != b`, no middle rail or
        subcell), correspondence-only `mirror_y` frame, unsettled subcell axis,
        quarter-turned subcell, `align` written beside full-coverage
        `align_axes`, uncovered frame with no `align` or strap, disjoint
        `align_axes` groups, conflicting strap/axis cycle, and script invalid
        `align = (...)` row entries.
    - **Dependencies and landing order.**
      - Hard dependency on **step 7** (`place_frames` supporting `cells` and
        subcells, `Geometry.twice_axis_y` / `axis_unsettled`, Stick's
        `mirror_y(..., axis = row)`, and scripts' `frame(..., axis = row)`).
      - **Step 8** (top-to-bottom resistor row images) is orthogonal: paired
        resistor rows (`a != b`) are not single-row anchors directly, and
        wrapping a step-8 resistor pair in a step-9 subcell gives a single-row
        `cells` anchor.
      - **Step 9** (`mirror_y`-only subcells owning pairs without `|`) is
        required for the `mirror_y`-only paired-subcell fixture and for
        `fd_ota`'s top-to-bottom layout (step 4a).
      - **Step 10** (`mirror_y(columns = {a: b})`) is independent of step 11's
        implementation; landing step 10 before or alongside step 11 lets the
        mirrored-gap-wire fixture pair its differential gap columns explicitly.
      - Recommended landing order: step 7 -> step 8 -> step 9 -> step 10 -> step
        11 -> step 4a (`fd_ota`). If step 11 lands right after step 7 in
        parallel with steps 9 and 10, its implementation, refusals,
        rail/self-image fixtures, and dual-axis (`|` + `mirror_y`) subcell
        fixture can land first, and the `mirror_y`-only (no `|`) paired-subcell
        fixture lands once steps 9 and 11 are on `main`.

12. **Sign-off's butted taps in frames side by side.** Step 4b's left-to-right
    `fd_ota` layout on `gf180mcuD` failed `butted_taps` with a false positive on
    `M14`: `butted_taps.rs`'s `rows` clustered all of the flattened cell's own
    fingers by transitive 1D overlap across the row, ignoring x separation,
    diffusion connectivity, polarity and the recorded transistor rows. That
    chained CMFB's PMOS `loads_c` (`M13 | M14`, `butted = True`) with its NMOS
    `pair_c1` (`M11 | M12`) 12 µm below through rows in other frames, swallowed
    interior frames' outer row ends (hiding unbutted ends on `M5`, `M7a`, `M7b`,
    `M10`, `M15` and `M16`), and let `ends` test `M14` against the bridged NMOS
    dummy's diffusion (`own[order[0]]`) instead of `M14`'s. `butted_taps` now
    partitions the cell's own fingers (including flattened subcells) within each
    finger's drawing scope by that drawing's recorded transistor rows
    (`Geometry.transistor_rows` and each flattened subcell's
    `SubcellScope.transistor_rows`), resolving overlapping boxes within a scope
    by row plan and refusing unresolved ambiguity, falls back to connected
    diffusion built from the scope's drawn `"diff"` shapes for unrecorded
    fingers, and follows connected diffusion within the row through any
    connected outer dummies while keeping the live device as the end's owner.

13. **A column in a frame whose landings are all in other frames keeps its frame
    span and orders.** A problem met in step 4b on `fd_ota`: a column declared
    in frame `f` whose landings are all in other frames — whether a no-`to` drop
    column spanning two neighbouring frames (such as `cm_ccr`) or a single-`to`
    pin column landing in another frame (such as `vss_pin`, `to = "bottom"`) —
    had no own-frame landings in `checks.rs::Index::new`, so `index.span` either
    stayed empty or collapsed to the single-edge degenerate span `(-1, -1)` /
    `(len, len)`. That silently dropped every `Bound::End` against frame `f`'s
    bands, every `Bound::Columns` against frame `f`'s same-layer columns, and
    `clear`, `left_of`, and `most_gap` checks; in the expansion, `column_metal`,
    `facing_on`, and `end_items` likewise left single-station and single-`to`
    foreign-only columns without emitted orders.

    - **Front end (`ledare/layout/stick/frontend/checks.rs`, `shield.rs`,
      `symmetry.rs`).** Give a column declared in frame `f` with no own-frame
      landings and at least one landing in another frame
      (`Index::foreign_only_frame`) the conservative full-frame fallback span
      `(-1, lines[f].len())` in `f` regardless of `to` for unresolved heights,
      while building a lazy, linear-sized vertical partial order
      (`VerticalOrder`, constructed only on the first cross-frame query with
      per-(track, layer) entry/exit hub chains and anchor-memoized forward and
      reverse reachability so single-frame diagrams pay nothing and large
      multi-frame diagrams stay linear) from each frame's band/track order,
      horizontal wire/strap run membership, and authored `above` statements so
      proven vertical separation rules out overlap before emitting
      `Bound::Columns`, `Bound::End`, or `unordered` checks, and `clear` skips
      its horizontal proof only when a column is proven entirely above or
      entirely below the whole cleared interval (`Index::reaches_interval`).
      Where two columns of `f` are both foreign-only in the same single foreign
      frame `lf`, compare their overlap (`Index::columns_overlap`) and
      `most_gap` vertical spans in `lf` rather than treating both as spanning
      all of `f`, so vertically disjoint columns in `lf` do not gain false
      `Bound::Columns` constraints. Check single explicit `left_of` statements
      against the bound relation and run membership across all frames, including
      foreign via endpoints (`orderable_layers_of`, `bound_columns_forced`),
      leaving multi-statement cycles to expansion's exact emitted-graph check so
      columns joined at one shared cell pin (`runs_meet_joined`) do not trigger
      false front-end cycles. Keep mixed columns (landing in both `f` and
      another frame) on their own-frame span `span_in_frame(id, f)`, keep
      `most_gap` on proven `span_in_frame` spans so a foreign-only column does
      not trigger false `most_gap` refusals against unrelated heights, evaluate
      `shield` in a signal column's shared foreign landing frame `lf` (requiring
      proven `span_in_frame(other, lf)` for candidate shields while still
      checking any in-between column or via whose height against `lf` can't be
      ruled out), align `column_has_vertical_segment` with the expansion's
      `!made.pieces.is_empty()` (`distinct_lines + to.len() >= 2`), and include
      non-flush foreign landing vias in `orderable_layers_of` /
      `guaranteed_orderable_layers`.
    - **Expansion (`ledare/layout/stick/expansion/orders.rs`).** Mirror the
      front end in `Expander::column_metal_in`: a foreign-only column's runs,
      joins, and pins span `(-1, isize::MAX / 2)` in `f` (even with a single
      `to` edge), and `columns_order` compares two columns that share one
      foreign frame `lf` via `column_metal_in(..., lf)`. `ColumnMetal`'s `joins`
      and `pins` carry `(top, bottom)` spans so `runs_meet_joined`, `facing_on`,
      and `end_items` match by interval overlap (`t1 <= b2 && t2 <= b1`),
      emitting `Bound::Columns`, `Bound::End`, and `withins` for multi-frame
      drops, single-`to` foreign-only columns, and single-station foreign-only
      columns, backed by `check_explicit_left_of_conflicts` finding cycles in
      the combined graph of bound orders, `withins`, horizontal segments, and
      explicit `left_of` statements and reporting every authored statement on
      the cycle.
    - **Fixtures and tests.** Update
      `check_fixtures/clear_strap_frames_unbound.stk` (giving `v` an own-frame
      track above `top` so it stays genuinely unbound against `pair` rather than
      relying on the missing foreign-only span) and the expansion goldens for
      `part_left_of_frames.stk` (which now emits `left_of(pair, c)` and
      `left_of(ground, c)`) and `wire_pin_landed.stk` (which now emits `withins`
      holding `a` and `b` within `row.chain`). Add front-end unit and check
      fixtures (`foreign_column_orders.stk`, `foreign_column_probes.stk`),
      expansion unit and golden fixtures (`foreign_column_drop.stk`), and a
      dual-PDK drawn lowering test in `expansion_e5.rs` verifying drawn
      coordinates follow `columns` order with no manual `left_of`. No existing
      block layout golden moves.

14. **Native access lanes and layerless-object orders keep their own layers'
    drawn space.** In `ledare/layout/routing/lowering/passes/graph_rows.rs`,
    `lane_metal` and `lane_bounds` take
    `tech.drawn_space(&terminal.layer, None, LeastRows::default())` rather than
    the graph-wide maximum segment space `default_space` (removing
    `default_space` from `Lanes` and `OwnedLanes`, Candidate A), and `order_gap`
    / `order_differences` (with `spacings::between_nets` and
    `spacings::from_unknown_net` in
    `ledare/layout/routing/lowering/rules/spacings.rs`) space orders against a
    layerless placed object (`Object` with neither `layers` nor `no_layers`,
    such as a rail, contact support, or direct `lower` client's `floor`) by
    `order.layers` (`layer_space(l, l)` raised by `spacings` to `drawn_space(l)`
    for different or unknown nets, honoring `least_spaces`, `spacing`, and
    `own_space == 0`) when the order names layers, or by the maximum
    `drawn_space(l)` (or `layer_space(l, l)` on non-metal layers) computed once
    across the layered item's selected footprints when unscoped (Option 1).
    `OrderSpaces.default_space` remains solely for an unscoped order
    (`order.is_empty()`) between two layerless objects (`(None, None)`), used
    only by direct `lower` API clients and never by stick diagrams or completed
    orders. This stops unrelated higher-metal routing (such as `m5` at
    `1,600 nm` on `sky130A` or `510 nm` on `gf180mcuD`) from inflating `m1` or
    `m3` native access lanes and `m1`–`m4` orders against rails elsewhere in the
    graph. Updates two block diagrams where tighter spacing uncovered
    pre-existing marginal layouts (`blocks/current_dac/current_dac.stk` pinning
    `cuts = "two_y"` on `M0`'s `ibias` drain contacts on `gf180mcuD` for
    `equal_metal_coverage`; `blocks/double_tail/double_tail.stk` adding
    `above(t_inputs, t_clk, layers = ["m2"])` on `sky130A` to keep `t_clk` past
    Magic's `8 µm` `sidehalo`), updates `current_dac_bits.stk.star`'s
    `REFERENCE_GAP["gf180mcuD"]` (`2250 -> 2260`) and
    `gates_reached_exceptions.txtpb`'s `DMF.1` decline, updates
    `docs/lowering.md` and all moved goldens and tests, and adds regression
    tests showing `m1` lanes and `m1`-to-layerless orders unaffected by an `m5`
    segment elsewhere.

15. **ngspice's KLU refactors anew where pivots grow.** Carries
    `third_party/ngspice/klu_refactor_rgrowth.patch` on ngspice 47 so `SMPluFac`
    and `SMPreorder` check KLU's reciprocal pivot growth (`klu_rgrowth`) outside
    active `klu_refine` real DC solves and call `klu_factor` anew with fresh
    pivoting (allocating each candidate before freeing the prior `Numeric`
    object) whenever `rgrowth` falls below a per-matrix floor initialized by
    `SMPreorder` to `max(1e-4, 1e-2 * rg_initial)`. Where the fresh
    factorization at the saved `Common->tol` still has `rgrowth < 1e-2`, it
    escalates `Common->tol` through `{0.1, 0.5, 1.0}` (skipping values
    `<= saved_tol`) until `rgrowth >= 1e-2` or the ladder is exhausted, always
    restores `Common->tol`, updates the floor from the best positive post-factor
    `rgrowth`, verifies the power-of-two row-normalized linear residual in
    `SMPsolve` (rejecting corrupted solves with `E_BADMATRIX` before modifying
    `RHS`) if severe growth (`< 1e-4`) remains after exhausting the ladder, and
    returns `SMPsolve` status to `NIiter` and `TFanal` (plus `TFanal`'s `CKTop`)
    while leaving `CKTop`/`DCtran` retry/fallback drivers and SPARSE unchanged
    (driver error reporting left for a separate future patch). Unblocks
    `fd_ota`'s post-layout transients (step 4b), where stock KLU stalled on
    `gf180mcuD` (~1,527–1,774 s for 225 ns; now 2.97–3.30 s across 6 full 225 ns
    corners, within 6.2e-8 V of SPARSE) and aborted with `Timestep too small` on
    `sky130A` (now 6/6 corners solve the 2 ns comparison cleanly within 1.33e-6
    V of SPARSE, and 1 full 225 ns corner, `sf_ll 27 °C 1.8 V`, solves in ~425 s
    within 1.23e-6 V of SPARSE; that runtime — because `tol = 0.5` expands LU
    fill-in to ~1.1 M non-zeros — is a separate concern). Across the measured
    healthy decks (60 sampled extracted post-layout decks from 9 existing blocks
    and 3 full Bazel post-layout specs: `miller_ota` on both PDKs and
    `mirror_bank` on `sky130A`), it took zero trips and produced bit-identical
    outputs. Regressed by `//third_party/ngspice:klu_refactor_rgrowth_test` and
    recorded in `ledare/toolbox/ngspice/docs/decisions.md`.

16. **sky130A's extracted netlists.** Step 4b's left-to-right `fd_ota` layout
    (`origin/t3/fd-ota-left-to-right`) runs 900 post-layout 225 ns transients
    per PDK. In the compiled transient decks (`0092d404...binpb` on `sky130A`
    against `ffcefc11...binpb` on `gf180mcuD`), `sky130A` extracts 20.9× more
    DUT resistors (`15,046` vs `719`), 5.8× more DUT capacitors (`2,986` vs
    `518`; `2,994` vs `526` including the bench), 9.8× more extracted nodes
    (`4,983` vs `508`), and 8.3× more ngspice equations (`6,625` vs `800`). Of
    `sky130A`'s `6,625` equations, `4,137` (`62.4%`) are purely internal `.n`
    resistor-network nodes (`828` `.t` device terminals and `18` bare/port nodes
    add `12.8%`; BSIM4 internal and bench equations are the remaining `~1,642`,
    `24.8%`), compared with only `141` internal `.n` nodes on `gf180mcuD`.
    Resistor values span 14 decades (`0.002 Ω` to `220.07 GΩ`) against 6.5
    decades (`0.153 Ω` to `493.1 kΩ`) on `gf180mcuD`. That size and stiffness
    push each 225 ns transient on `sky130A` to ~425 s on KLU (with step 15's
    patch, where pivot growth escalates `Common->tol` to `0.5` and expands LU
    fill-in to ~1.1 M non-zeros) or ~80 s on SPARSE, against ~3 s on
    `gf180mcuD`. A newer WIP extraction of `fd_ota` on `sky130A` in the same
    worktree is larger still (`18,301` R, `3,682` C, `5,933` nodes with `5,087`
    `.n`, max `550.85 GΩ`), and `fd_ota`'s top-to-bottom layout on `sky130A` is
    similar (`13,537` R, `2,690` C, `4,293` nodes with `3,427` `.n`, max
    `25.42 GΩ`).

    - **Where the resistors come from.**

      - *By net.* `91.1%` of DUT resistors (`13,706 / 15,046`) and `87.9%` of
        extracted nodes (`4,379 / 4,983`) sit on three nets:

        - `vss`: `7,017` R (`46.6%`), `2,091` nodes (`1,988` `.n`, `103`
          terminal/port of which `50` are bulk-only; `1,787` `.n` nodes touch
          only other `.n` nodes), `0.002 Ω` to `220.073 GΩ` (`539` resistors
          `≥ 1 MΩ`).
        - `vdd`: `4,206` R (`28.0%`), `1,572` nodes (`1,365` `.n`, `207`
          terminal/port of which `94` are bulk-only; `1,036` `.n` nodes touch
          only other `.n` nodes), `0.002 Ω` to `673.6 MΩ` (`64` resistors
          `≥ 1 MΩ`).
        - `ibias`: `2,483` R (`16.5%`), `716` nodes (`535` `.n`, `181`
          terminal/port including `176` PMOS gate fingers), `0.157 Ω` to
          `33.96 kΩ` (`0` below `0.1 Ω` and `0` at or above `1 MΩ`).
        - All remaining nets together account for `1,340` R (`8.9%`): `nbias`
          (`363`), `cmfb` (`190`), `xa` (`175`), `xb` (`155`), `outp` and `outn`
          (`96` each, max `44.3` and `37.9 MΩ`), `tail` (`79`), `inp` / `inn`
          (`49` / `47`), and smaller nets.

      - *By value decade and inferred layer.* Magic's `R<n>` cards do not record
        layer names; layers are identified from `sky130A-extract.tech` sheet and
        contact values and exact populations in `0092d404`:

        | Decade | `vss` | `vdd` | `ibias` | Other | Total | Primary layer / source |
        | -- | -: | -: | -: | -: | -: | -- |
        | `1–10 mΩ` | 750 | 465 | 0 | 3 | 1,218 | `psd`/`nsd` tap bars (`0.002 Ω`: 626 `vss`, 442 `vdd`; `0.004 Ω`: 103 `vss`) |
        | `10–100 mΩ` | 5 | 2 | 0 | 1 | 8 | Tap / low-R combinations |
        | `0.1–1 Ω` | 347 | 245 | 125 | 38 | 755 | `met1` (`0.125 Ω/sq`, `widthbias -39 nm`) |
        | `1–10 Ω` | 290 | 189 | 164 | 123 | 766 | `mcon` (`9.3 Ω`) and `met1`/`li1` |
        | `10–100 Ω` | 1,264 | 909 | 692 | 455 | 3,320 | `li1` (`12.8 Ω/sq`, `widthbias +17 nm`), `poly` (`48.2 Ω/sq`) |
        | `100 Ω–1 kΩ` | 2,021 | 1,680 | 1,004 | 510 | 5,215 | `psc` (`600 Ω`, 673 exact `vss`), `nsc` (`182 Ω`, 551 exact `vdd`), `pc` (`145.28 Ω`) |
        | `1–10 kΩ` | 1,554 | 580 | 451 | 177 | 2,762 | `2×psc` (`1,200 Ω`), `pwell`/`nwell` (`4,400`/`950 Ω/sq`), star-mesh sums |
        | `10–100 kΩ` | 216 | 68 | 47 | 25 | 356 | Well and star-mesh fill-in |
        | `100 kΩ–1 MΩ` | 31 | 4 | 0 | 4 | 39 | Star-mesh fill-in |
        | `≥ 1 MΩ` | 539 | 64 | 0 | 4 | 607 | Star-mesh fill-in (`1–10 MΩ`: 16; `10–100 MΩ`: 93; `0.1–1 GΩ`: 283; `1–10 GΩ`: 199; `10–100 GΩ`: 10; `100–220 GΩ`: 6) |

      - *What the `220 GΩ` resistors are (and why fill is not the cause).* They
        are pure star-mesh (`resEliminateNode`) arithmetic artifacts, not fill,
        substrate leakage, or nearly disjoint geometry. Eliminating an internal
        node bridging a `0.002 Ω` tap-bar segment and two `600 Ω` `psc` contacts
        (or `1,200 Ω` after one pass) creates
        `R_new = R_1 * R_2 / R_tap = 600^2 / 0.002 = 180 MΩ` (and
        `1,200^2 / 0.004 = 360.001 MΩ`, seen verbatim on `vss.n3` and in
        `current_mirror_sky130A`). A second elimination multiplies that across a
        `~0.5 Ω` `met1` segment into `10^10–2.201e11 Ω` (five `220.073 GΩ` and
        one `125.089 GΩ` resistors, all on `vss`). Every outlier is bypassed by
        a low-resistance parallel path: `R6788` (`vss.n318` to `vss.n379`,
        `220.073 GΩ`) shares six common neighbors with a `1,039.8 Ω` two-hop
        path (carrying 1 part in `2.1e8` of current), `R7016` (`125.089 GΩ`) has
        five common neighbors (`108.9 kΩ` two-hop), and `R11325` (`outp`,
        `44.30 MΩ`) has a `586 Ω` two-hop bypass. Fill is not the cause:
        zero-fill `sky130A` blocks show the same blowup (`current_mirror`
        `2.81 GΩ`, `strongarm` `2.36 GΩ`, `double_tail` `266 GΩ`), and in
        `fd_ota` eliminating `4,357` fill squares via `floating.rs` leaves `0`
        resistors and only `15` `Cf` cards. Instead, `2,892` of the `2,986`
        capacitors are single-node substrate capacitances (`1,572` on `vdd`,
        `716` on `ibias`, etc.) — one per non-`vss` resistor-network node — so
        node inflation directly inflates the capacitor count too.

    - **Why `sky130A` explodes while `gf180mcuD` does not.** Four interlocking
      factors produce the 20.9× resistor ratio:

      1. *An extra routing plane (`li1` + `mcon`).* `sky130A` stacks `active`
         (`tap`/`diff`/`poly`) -> `licon` (`7,204` cuts in `fd_ota`) -> `li1` ->
         `mcon` (`6,406` cuts) -> `met1` (three planes on poly straps such as
         `ibias`; four planes with `pwell`/`nwell` on `vss`/`vdd` tap bars).
         `gf180mcuD` has no local interconnect: `active` -> `Contact` (`3,206`
         cuts) -> `Metal1`.
      2. *Uncollapsed `0.002 Ω` tap bars on `sky130A` against `< 1 mΩ` collapsed
         taps on `gf180mcuD` (and diffusion on `sky130A`).* Ledare's `SR.diff.1`
         patches set diffusion and tap sheet resistance to `1 mΩ/sq` on both
         PDKs (`third_party/drc/upstream_bugs.txtpb`). `sky130A` draws `tap`
         `170 nm` wide at `340 nm` contact pitch (`2.0 sq × 1 mΩ/sq = 0.002 Ω`,
         above `extresist minres 1`), keeping `1,104` `vss` and `1,568` `vdd`
         tap `licon`s uncollapsed. By contrast, `sky130A` transistor diffusion
         is `265–280 nm` wide (`< 1 mΩ` between cuts), so `ResScrunchNet`
         collapses it (`outp`'s `500` diffusion `licon`s collapse to `96` R and
         `tail`'s `352` to `79` R), and `gf180mcuD` draws `tap` `360–445 nm`
         wide (`0.56–0.69 mΩ < 1 mΩ`), so `ResScrunchNet` collapses both taps
         and diffusion on `gf180mcuD`. On `sky130A`'s `ibias` (`654` poly
         `licon`, `614` `mcon`, `176` intermediate gate terminals), `poly`
         (`48.2 Ω/sq`) and `pc` (`145.28 Ω`) also sit well above `1 mΩ`, leaving
         all `535` `.n` nodes stuck at degree `5–12`.
      3. *`extresist prune 0` deadlocks Magic's `ResEliminateNodes`
         (`resis/ResSimple.c`).* `resEliminateNode` eliminates an internal node
         only when `d <= 8` (`RES_ELIM_MAXDEG`) and `newcount <= d` (the
         resistor count does not grow). Magic 8.3.703 interleaves elimination
         with `resPruneResistors(prune)` (default `1%`) to drop negligible
         fill-in edges and unblock further eliminations. With
         `extresist prune 0`, fill-in edges accumulate, driving all `4,137` `.n`
         nodes to degree `3–15` (`0` of degree `≤ 2`) and stalling elimination.
         A synthetic 20-contact ladder reproduces this exactly: `gf180mcuD`'s
         2-plane and collapsed-tap+well ladders collapse completely at
         `prune = 0` (`41 -> 6` N, `8` R); `sky130A`'s 4-plane tap ladder
         freezes at `prune = 0` (`28` N, `126` R, max `192.5 GΩ`) and collapses
         7× at `prune = 1e-4` (`8` N, `18` R, max `29.8 MΩ`) and `prune = 1e-2`
         (`8` N, `16` R, max `104 kΩ`); `ibias`'s 3-plane poly ladder freezes at
         `prune = 0` (`12` N, `39` R, max `1.58 MΩ`) and drops to `7` N, `16` R
         (`0.32%` DC error) at `prune = 1e-2`.
      4. *Device-count multiplier and KLU conditioning.* `fd_ota` on `sky130A`
         has 2.44× more devices than on `gf180mcuD` (`334` vs `137`; `176` vs
         `60` `ibias` PMOS fingers) times 8.6× higher `R/dev` (`45.0` vs `5.2`)
         = 20.9× resistors, while the 14-decade dynamic range triggers step 15's
         KLU `tol = 0.5` escalation (`~1.1 M` LU non-zeros).

    - **Comparison across other blocks (`fd_ota` is not unusual).** `sky130A`
      extraction is systematically large across every transistor block
      (`20.8–132.5` R/dev and `1.11–5.02` R/µm², max `187 MΩ–2.32 TΩ`), whereas
      `gf180mcuD` stays at `5.1–8.3` R/dev and `0.04–0.46` R/µm² (max
      `7.8 kΩ–38 MΩ`). `cdac` (MIM capacitors only, with no `tap`/`li1`/`mcon`
      stack) extracts identically (`121` R, `98` nodes) on both PDKs:

      | Block | PDK | Dev | Nodes (`.n`) | R | C (DUT) | R/dev | Area (µm²) | R/µm² | `<10 mΩ` | `≥1 MΩ` | Max R |
      | -- | -- | -: | -: | -: | -: | -: | -: | -: | -: | -: | -: |
      | `fd_ota` (`0092d404`) | sky130A | 334 | 4,983 (4,137) | 15,046 | 2,986 | 45.0 | 11,702 | 1.29 | 1,218 | 607 | 220 GΩ |
      | `fd_ota` (latest ext) | sky130A | 334 | 5,933 (5,087) | 18,301 | 3,682 | 54.8 | 11,702 | 1.56 | 1,652 | 723 | 551 GΩ |
      | `fd_ota` (`ffcefc11`) | gf180mcuD | 137 | 508 (141) | 719 | 518 | 5.2 | 17,282 | 0.04 | 0 | 0 | 493 kΩ |
      | `fd_ota_top_to_bottom` | sky130A | 334 | 4,293 (3,427) | 13,537 | 2,690 | 40.5 | 12,229 | 1.11 | 947 | 686 | 25.4 GΩ |
      | `miller_ota` | sky130A | 83 | 645 (437) | 1,726 | 521 | 20.8 | 1,211 | 1.43 | 118 | 55 | 1.95 GΩ |
      | `miller_ota` | gf180mcuD | 102 | 393 (108) | 535 | 362 | 5.2 | 3,219 | 0.17 | 0 | 1 | 37.9 MΩ |
      | `ota_low_offset` | sky130A | 70 | 1,360 (1,170) | 5,681 | 955 | 81.2 | 3,417 | 1.66 | 234 | 723 | 232 GΩ |
      | `ota_low_offset` | gf180mcuD | 30 | 123 (32) | 163 | 122 | 5.4 | 1,051 | 0.16 | 0 | 0 | 7.78 kΩ |
      | `mirror_bank` | sky130A | 48 | 1,195 (1,079) | 3,557 | 194 | 74.1 | 1,476 | 2.41 | 349 | 65 | 2.32 TΩ |
      | `mirror_bank` | gf180mcuD | 48 | 174 (58) | 260 | 89 | 5.4 | 2,127 | 0.12 | 0 | 0 | 38.9 kΩ |
      | `current_dac` | sky130A | 78 | 3,121 (2,918) | 10,332 | 361 | 132.5 | 2,598 | 3.98 | 1,245 | 153 | 3.25 GΩ |
      | `current_dac` | gf180mcuD | 78 | 290 (87) | 398 | 257 | 5.1 | 4,129 | 0.10 | 0 | 0 | 14.0 kΩ |
      | `buck_stage` | sky130A | 650 | 6,048 (4,365) | 15,477 | 5,865 | 23.8 | 3,083 | 5.02 | 1,016 | 130 | 187 MΩ |
      | `buck_stage` | gf180mcuD | 256 | 1,091 (405) | 2,120 | 943 | 8.3 | 4,649 | 0.46 | 75 | 0 | 80.5 kΩ |
      | `cdac` (MIM only) | sky130A | 32 | 98 (26) | 121 | 118 | 3.8 | 1,768 | 0.07 | 0 | 0 | 66.6 Ω |
      | `cdac` (MIM only) | gf180mcuD | 32 | 98 (26) | 121 | 118 | 3.8 | 4,334 | 0.03 | 0 | 0 | 92.8 Ω |

      `fd_ota` (`45.0` R/dev, `1.29` R/µm²) is less dense than `miller_ota`
      (`1.43` R/µm²) and far below `ota_low_offset`, `mirror_bank`, and
      `current_dac`; it hurts most on `fd_ota` only because `fd_ota` combines
      `334` devices with 900 long transients.

    - **How Ledare runs Magic extraction on `sky130A` against `gf180mcuD`.**

      - *Magic Tcl commands (`ledare/toolbox/extraction/extract.rs`,
        `parasitics_script`).* Identical on both PDKs: default nominal
        `ngspice()` extraction style, `extract do capacitance`, `coupling`, and
        `resistance`, `extresist threshold 0`, `extresist mindelay 0`,
        `extresist prune 0`, `extresist minres 1` (`1 mΩ`),
        `extresist modelheads <resistors>`, `ext2spice extresist on`,
        `format ngspice`, `scale off`, `subcircuit top on`, and `cthresh 0`.
        `extresist tolerance` is deprecated and unused in Magic 8.3.703
        (`resis/ResRex.c`).
      - *PDK extraction-only tech copies (`third_party/pdk/`).*
        `sky130_magic_extraction.patch` and `gf180mcu_magic_extraction.patch`
        both set diffusion/tap resistance to `1 mΩ/sq` and populate model-head
        contact resistances (`sky130A`: `nsc = 182 Ω`, `psc = 600 Ω`,
        `pc = 145.28 Ω`; `gf180mcuD`: `6.3`, `5.2`, `5.9 Ω`). `sky130A` also
        carries `widthbias` (`li +17 nm`, `m1/m2 -39 nm`, `m3/m4 -25 nm`,
        `m5 -90 nm`), a `55 nm` `li`-to-gate fringe cutoff, and `xpolyhead`.
      - *Fill and node merging.* `ledare/toolbox/extraction/flat.rs` flattens
        fill onto drawn metal layers; Magic extracts fill as floating metal and
        `ledare/toolbox/extraction/floating.rs` eliminates each floating body by
        exact Schur complement (pruning `< 1e-21 F` pairs when endpoints are
        covered). `ledare/toolbox/extraction/small_resistors.rs` then contracts
        any edge under `1 mΩ` that Magic left behind, refusing pin-to-pin merges
        ([decisions/signoff.md](../../internal/decisions/signoff.md#extraction)).

    - **Options for shrinking extracted netlists safely.** Each option below is
      evaluated on `fd_ota` (`0092d404`: `4,983` nodes, `6,625` equations,
      `15,046` R, `2,986` DUT C, max `220 GΩ`) using exact grounded-Laplacian
      terminal-to-terminal DC effective resistances, net-to-net capacitance
      conservation, and `fd_ota`'s mirror-pair resistance differences (against
      `decisions/signoff.md`'s `1 Ω + 2%` symmetry tolerance). Crucially, every
      one of `fd_ota`'s `4,137` internal `.n` nodes has self-time-constant
      `tau = C/G <= 0.0412 ps` (`f_pole >= 3.87 THz`; `99.9%` above `11.5 THz`,
      `90%` above `567 THz`), so eliminating `.n` nodes while proportionally
      transferring their capacitance (`C_j += C_u * g_j / G_tot`, matching
      Magic's `resEliminateNode`) conserves `100.000%` of capacitance with
      `O(omega * tau) < 1e-5` transient error at `100 MHz`.

      | Option (on `0092d404`) | Nodes (`~eq`) | R (`vss`/`vdd`/`ibias`) | C (DUT) | Max R | Max DC err (rel / abs) | Symmetry / decision impact |
      | -- | -: | -: | -: | -: | -: | -- |
      | Baseline (`prune 0`, `minres 1`) | 4,983 (6,625) | 15,046 (7,017 / 4,206 / 2,483) | 2,986 | 220 GΩ | 0% / 0 Ω | Baseline |
      | A. Merge series R (`deg <= 2`) | 4,983 (6,625) | 15,046 | 2,986 | 220 GΩ | 0% / 0 Ω | 0 candidates (`0` on 10/11 blocks) |
      | B1. Drop `R > 1 GΩ` | 4,983 (6,625) | 14,831 (-1.4%) | 2,986 | 963 MΩ | 0.000% / 30 µΩ | Too small; unsafe without bypass check |
      | B2. Drop `R > 10 MΩ` | 4,983 (6,625) | 14,455 (-3.9%) | 2,986 | 9.95 MΩ | 0.001% / 1.6 mΩ | Too small; unsafe without bypass check |
      | C1. Raise `minres` to `1 Ω` | — | shorts 1,981 R (`755` `met1`) | — | — | 15.3% / 16 Ω (`vss`) | Rejected in `signoff.md` (port merge + error) |
      | C2. Collapse `< 5 mΩ` + exact SM | 2,236 (~3,878) | 7,606 (2,239 / 1,546 / 2,483) | — | 2.16e17 Ω | 0.316% / 0.116 Ω | Removes artificial tap R; `ibias` + outliers stay |
      | D. Magic `prune 1e-4` (post-hoc) | 4,485 (~6,127) | 12,881 (-14.4%) | — | — | 0.006% / 0.011 Ω | Fresh Magic run predicts ~7× on tap ladders |
      | E1. Prune-aware SM `1e-4`, `d<=14`, `delta=0` | 2,050 (~3,692) | 7,214 (-52.1%) | 1,845 | 833 MΩ | 0.026% / 0.049 Ω | No shorting; sym drift `< 0.0005 Ω`, 0% C err |
      | E2. Prune-aware SM `1e-3`, `d<=14`, `delta=2` + `< 5 mΩ` | **1,119 (~2,761)** | **3,413 (466 / 776 / 1,130)** | **1,074** | **2.43 MΩ** | **0.316% / 0.71 Ω** | Sym drift `<= 0.017 Ω`, 0.0000% C err, 7.3 decades |
      | E3. Prune-aware SM `1e-2`, `d<=14`, `delta=2` + `< 5 mΩ` | 917 (~2,559) | 2,272 (-84.9%) | 909 | 2.34 MΩ | 3.7% / 12 Ω (`nbias`) | **Too loose:** `xa`/`xb` mismatch jumps 5× (`1.35 Ω`) |
      | F. Omit `vss`/`vdd` resistance | 1,322 (~2,964) | 3,823 (0 / 0 / 2,483) | 1,414 | 44.3 MΩ | 100% (`30–82 Ω` lost) | Breaks `signoff.md`, `symmetry`, and `drops` |

      - *A. Series merging (`deg <= 2`).* Zero effect: Magic already merges
        degree-2 internal nodes (`0` candidates on `0092d404` and 10 of 11
        `sky130A` blocks; `1` on `fd_ota_top_to_bottom`).
      - *B. Dropping high-R artifacts (`> 1 TΩ`, `> 1 GΩ`, `> 10 MΩ`).* `> 1 TΩ`
        drops `0` resistors on `fd_ota` (only `mirror_bank` has any); `> 1 GΩ`
        and `> 10 MΩ` drop only `1.4%` and `3.9%` of resistors and zero nodes
        alone (`58` and `229` nodes if followed by exact star-mesh). While
        negligible in DC error on `fd_ota`, a bare absolute threshold lacks a
        topological guarantee on genuine high-resistance paths unless paired
        with a parallel-bypass test.
      - *C. Collapsing `0.002 Ω` tap bars (`resist ... 0` or `< 5 mΩ`) vs
        `minres 1000`.* Raising `minres` to `1 Ω` shorts `755` real `met1`
        resistors (`0.1–1 Ω`), causing `15.3%` (`16 Ω`) DC error on `vss` and
        risking Magic's port-merge bug;
        [decisions/signoff.md](../../internal/decisions/signoff.md#extraction)
        already rejected it. Contracting only `< 5 mΩ` (`< 10 mΩ` and `< 100 mΩ`
        are virtually identical since only `8` resistors lie in `10–100 mΩ`)
        removes only the artificial `1 mΩ/sq` tap resistance (`0.316%` /
        `0.116 Ω` max shift) and cuts `vss`/`vdd` by two-thirds, but leaves
        `ibias` untouched (`2,483` R) and, without pruning, still lets exact
        star-mesh synthesize `2.16e17 Ω` outliers. Setting
        `resist (*ndiff,nsd,*pdiff,*psd)/active 0` in
        `third_party/pdk/sky130_magic_extraction.patch` lets Magic's
        `ResDoneWithNode` (`resis/ResMerge.c`) collapse zero-ohm tap tiles
        before `ResEliminateNodes` runs, avoiding post-hoc shorting if Magic's
        zero-ohm path passes port-preservation and `extraction_rules_test`.
      - *D. Re-enabling Magic's `extresist prune` (`1e-4`–`1e-2`).*
        [decisions/signoff.md](../../internal/decisions/signoff.md#extraction)
        set `extresist prune 0` to keep the Magic 8.3.703 upgrade separate from
        a new accuracy policy, not because a small prune tolerance failed
        qualification. Post-hoc on `0092d404`, Magic's unmodified
        `ResEliminateNodes + resPruneResistors` loop removes only `14%` because
        it enforces `newcount <= d` before pruning new fill-ins and caps
        `d <= 8`. Inside a fresh Magic run, however, the synthetic 4-plane tap
        ladder shows `extresist prune 1e-4` breaking the deadlock early (`7×`
        fewer resistors, max R down `6,500×`), so real-GDS shrinkage inside
        Magic must be measured directly. (`extresist tolerance` is deprecated
        and ignored.)
      - *E. Prune-aware sparse star-mesh reduction (TICER-style) + tap-bar
        collapse.* Skipping fill-in resistors bypassed by a `< tol` parallel
        path *before* checking `newcount <= d + delta` (with `d <= 14`, exact
        proportional capacitance redistribution, and deterministic node
        ordering) breaks the deadlock on both tap meshes and `ibias`'s 3-plane
        poly mesh. At `tol = 1e-3`, `delta = 2` plus `< 5 mΩ` tap collapse
        (`E2`), `fd_ota` shrinks by `58%` in total equations (`93.4%` of `.n`
        nodes), `77.3%` in resistors, `64.0%` in capacitors (`0.0000%` C error),
        and `14 -> 7.3` resistance decades (`0.13 Ω` to `2.43 MΩ`), while
        `fd_ota`'s mirror-pair resistance mismatches shift by at most `0.017 Ω`
        (worst increase `+0.0016 Ω`: `outp`/`outn` `0.0616 -> 0.0620 Ω`,
        `xa`/`xb` `0.2695 -> 0.2711 Ω`, `inp`/`inn` `0.1075 -> 0.0910 Ω`, far
        inside Ledare's `1 Ω + 2%` limit). Across all 11 `sky130A` blocks, `E2`
        cuts resistors by `44–91%` (`fd_ota` latest `18,301 -> 3,614`,
        `mirror_bank` `3,557 -> 319` and `2.32 TΩ -> 151 kΩ`, `ota_low_offset`
        `5,681 -> 730`, `current_dac` `10,332 -> 2,046`, `miller_ota`
        `1,726 -> 701`, `buck_stage` `15,477 -> 8,674`) with `0.0000%`
        capacitance error on every block. `tol = 1e-2` (`E3`, Magic's 1%
        default) is too loose: DC error hits `3.7%` (`12 Ω` on `nbias`) and
        `xa`/`xb` symmetry mismatch jumps 5× (`0.27 -> 1.35 Ω`), threatening
        `symmetry` and `drops`. This pass can sit in
        `ledare/toolbox/extraction/` beside `small_resistors.rs` and
        `floating.rs` (simplest to unit-test, keep deterministic for symmetry,
        and verify capacitance conservation) or as a small patch to Magic's
        `resis/ResSimple.c` (which also shrinks `.res.ext` output).
      - *F. Omitting or coarsening supply rails (`vss`, `vdd`).* Full omission
        (`extresist ignore vss vdd`) removes `74.6%` of resistors and `3,661`
        nodes, leaving `ibias` untouched (`2,483` R), but conflicts directly
        with
        [decisions/signoff.md](../../internal/decisions/signoff.md#the-symmetry-test):
        `fd_ota` has `29.7–64.5 Ω` pin-to-source/drain on `vss` and
        `65.3–81.7 Ω` on `vdd` (`180 µA` per second-stage driver and `~540 µA`
        total bias current, producing tens of millivolts of real IR drop), and
        both `symmetry` and `drops` (`WIRING_DROP_MATCH`) rely on supply-rail
        terminal resistances. As a narrower optional knob, `50` `vss` and `94`
        `vdd` terminals are bulk-only (zero DC current, already skipped by
        `ledare/signoff/symmetry/mirror.py`), though option `E2` already cuts
        `vss`/`vdd` by `87%` while preserving every source and bulk resistance.

    - **Recommendation (for the user to decide).**

      1. *First, qualify Magic's native knobs (`C` + `D`):* set
         `extresist prune 1e-3` (`0.1%`, or `1e-4` for stricter DC fidelity —
         well below Magic's `1%` default and Ledare's `1 Ω + 2%` symmetry
         tolerance) and collapse `sky130A`'s artificial `0.002 Ω` tap bars
         (`resist (*ndiff,nsd,*pdiff,*psd)/active 0` in
         `third_party/pdk/sky130_magic_extraction.patch`, falling back to
         contracting `< 5 mΩ` tap edges if Magic's zero-ohm path has caveats).
         Measure real-GDS netlist sizes, KLU/SPARSE transient wall-clock time,
         post-layout waveform agreement, and `symmetry`/`drops` on `fd_ota` and
         the `sky130A` block corpus.
      2. *Second, if Magic's built-in `extresist prune` still leaves high-degree
         meshes on `ibias` or supply rails (as the `newcount <= d` deadlock
         predicts), add prune-aware sparse star-mesh reduction (`E2`:
         `tol = 1e-3`, `d <= 14`, `delta = 2`, proportional capacitance
         transfer, deterministic ordering)* in `ledare/toolbox/extraction/`
         beside `small_resistors.rs` and `floating.rs` (or in `ResSimple.c`),
         and record the qualified approximation policy in
         [decisions/signoff.md](../../internal/decisions/signoff.md#extraction).
      3. *Reject:* omitting `vss`/`vdd` resistance (`F`), raising `minres` to
         `1 Ω` (`C1`), degree-2 series merging (`A`, zero effect), `1%` pruning
         (`E3`, breaks symmetry margins), and unguarded absolute-threshold
         high-R dropping (`B`).

    - **Measured Magic knobs — prototype sweep (runs 1–3, branch
      `t3/frame-fill-step16-magic-knobs`, all active layers at `0`).** Before
      adopting Ledare-side reduction (`E2`) and before narrowing the `sky130A`
      patch to taps-only below, Magic's own knobs were first measured in a
      prototype sweep with `ledare/toolbox/extraction/extract.rs`
      (`extresist prune` at `0`, `1e-4`, `1e-3`) and
      `third_party/pdk/sky130_magic_extraction.patch` setting *all* active
      layers (`*ndiff,nsd`, `*pdiff,*psd`, and `mv*`) to `0` (`tap0`), using
      step 15's patched KLU (`ecf7a6f23`) and SPARSE 1.3.

      - *Sanity checks and `resist ... 0` viability.* All four sanity tests
        passed on the first run with `extresist prune 1e-3` and `resist ... 0`
        (`//ledare/layout:extraction_rules_test_sky130A`,
        `extraction_rules_test_gf180mcuD`,
        `//ledare/toolbox/extraction:extract_program_test`, and
        `extraction_test`). Across all 156 sweep extractions (17 `sky130A`
        blocks × 6 settings + 18 `gf180mcuD` blocks × 3 settings, including
        `fd_ota` left-to-right `dd36518e4`), there were **zero** extraction
        failures and **zero** `naming_problem` reports — Magic's zero-ohm tap
        path works cleanly without needing the `< 5 mΩ` post-hoc fallback.

      - *Prototype extracted netlist sizes (`sky130A`, all 17 blocks).*
        `extresist prune` alone (`tap = 1`) only shrinks `fd_ota` by `11–14%`
        (`18,301 -> 15,723 / 16,341` R) and still leaves `71 GΩ` at `1e-3`.
        `resist ... 0` alone (`prune = 0`) shrinks `fd_ota` `3×`
        (`18,301 -> 6,364` R, `5,933 -> 2,062` nodes) but still synthesizes a
        `212.92 TΩ` outlier (`16.7` decades). Combining both (`prune1e-3_tap0`)
        collapses `vss` by `93.4%` (`7,753 -> 512` R, `1,988 -> 51` `.n` nodes)
        and `vdd` by `71.5%` (`6,753 -> 1,925` R, `349` `.n`), eliminates every
        `≥ 1 MΩ` resistor on `fd_ota` (`723 -> 0`, max `787.95 kΩ`, `8.3`
        decades), cuts capacitors `46.6%` (`3,682 -> 1,968`), and preserves
        capacitance to `0.000%` (total `≤ 0.0002%` across all 17 blocks). The
        last column below reports the initial **sampled reference-to-terminal**
        metric from `measure_extractions.py` (up to `64` terminals per net,
        sorted resistance lists, skipping nets whose terminal counts changed);
        see the exact **matched terminal-pair** audit for the shipped taps-only
        setting in the run 4 section below. Crucially, Magic's `extresist prune`
        leaves `fd_ota`'s `ibias` poly mesh **100% unchanged** (`2,455` R, `532`
        `.n` nodes — `39.4%` of all remaining resistors and `45.0%` of remaining
        `.n` nodes) and `vdd` at `1,925` R (`349` `.n`):

        | Block (`sky130A`) | Baseline (`prune0_tap1`): N (`.n`) / R / C / max R (dec) | Prototype `prune1e-4_tap0`: N (`.n`) / R / C / max R (dec) | Prototype `prune1e-3_tap0`: N (`.n`) / R / C / max R (dec) | Sampled ref-to-term DC / C (`1e-3_tap0`) |
        | -- | -: | -: | -: | -: |
        | `fd_ota` (`dd36518e4`) | 5,933 (5,087) / 18,301 / 3,682 / 551 GΩ (14.4) | 2,059 (1,213) / 6,341 / 1,992 / 42.4 MΩ (10.0) | **2,027 (1,181) / 6,228 / 1,968 / 788 kΩ (8.3)** | 0.074% (0.057 Ω) / 0.000% |
        | `buck_stage` | 6,048 (4,365) / 15,477 / 5,865 / 187 MΩ (11.0) | 4,009 (2,326) / 9,818 / 3,834 / 1.32 MΩ (8.4) | 4,008 (2,325) / 9,751 / 3,833 / 313 kΩ (7.7) | 0.447% (0.086 Ω) / 0.000% |
        | `current_dac` | 3,121 (2,918) / 10,332 / 361 / 3.25 GΩ (12.2) | 588 (385) / 2,551 / 361 / 178 kΩ (6.0) | 588 (385) / 2,551 / 361 / 178 kΩ (6.0) | 0.041% (0.013 Ω) / 0.000% |
        | `ota_low_offset` | 1,360 (1,170) / 5,681 / 955 / 232 GΩ (14.1) | 625 (435) / 2,028 / 608 / 894 kΩ (7.2) | 600 (410) / 1,934 / 584 / 359 kΩ (6.8) | 0.299% (0.094 Ω) / 0.000% |
        | `mirror_bank` | 1,195 (1,079) / 3,557 / 194 / 2.32 TΩ (15.1) | 285 (169) / 804 / 194 / 714 kΩ (7.1) | 285 (169) / 803 / 194 / 246 kΩ (6.6) | 0.082% (0.067 Ω) / 0.000% |
        | `power_switch` | 1,145 (839) / 3,002 / 1,058 / 176 MΩ (10.9) | 730 (424) / 1,826 / 643 / 2.10 MΩ (8.0) | 729 (423) / 1,804 / 642 / 205 kΩ (6.9) | 0.070% (0.017 Ω) / 0.000% |
        | `miller_ota` | 645 (437) / 1,726 / 521 / 1.95 GΩ (12.0) | 338 (130) / 842 / 233 / 357 kΩ (6.7) | 337 (129) / 840 / 233 / 357 kΩ (6.7) | 0.038% (0.008 Ω) / 0.000% |
        | `resistor_preamp` | 576 (393) / 1,607 / 198 / 423 GΩ (14.3) | 268 (85) / 673 / 198 / 1.63 MΩ (7.5) | 268 (85) / 673 / 198 / 1.63 MΩ (7.5) | 0.010% (0.006 Ω) / 0.000% |
        | `ota` | 303 (214) / 1,014 / 214 / 5.11 GΩ (12.4) | 133 (44) / 351 / 130 / 224 kΩ (6.0) | 133 (44) / 351 / 130 / 224 kΩ (6.0) | 0.047% (0.047 Ω) / 0.000% |
        | `strongarm` | 297 (175) / 712 / 192 / 2.36 GΩ (12.4) | 145 (27) / 268 / 159 / 116 kΩ (5.7) | 145 (27) / 268 / 159 / 116 kΩ (5.7) | 0.008% (0.009 Ω) / 0.000% |
        | `double_tail` | 206 (78) / 475 / 205 / 266 GΩ (14.1) | 144 (16) / 247 / 173 / 801 kΩ (7.5) | 144 (16) / 244 / 173 / 40.9 kΩ (6.2) | 0.017% (0.027 Ω) / 0.000% |
        | `current_mirror` | 49 (27) / 144 / 16 / 2.81 GΩ (12.1) | 28 (6) / 63 / 16 / 26.3 kΩ (5.5) | 28 (6) / 63 / 16 / 26.3 kΩ (5.5) | 0.003% (0.008 Ω) / 0.000% |
        | `cdac` / `buffer` / `inverter` / `rc_lowpass` / `voltage_divider` | 121 / 25 / 12 / 7 / 15 R | unchanged (–1 R on `inverter`, `voltage_divider`) | –1 R on `buffer`, `inverter`, `voltage_divider` | `≤ 0.025%` / 0.000% |

      - *`gf180mcuD` impact (all 18 blocks).* `16` of `18` blocks are
        **bit-for-bit identical** in resistor/node/capacitor counts and matched
        terminal-pair DC/C values at both `prune 1e-4` and `prune 1e-3`. Only
        two blocks change at all: `fd_ota` drops two `~1 GΩ` outliers
        (`771 -> 769` R, `999.7 MΩ -> 493.1 kΩ`, `9.8 -> 6.5` dec, matched
        terminal-pair max DC shift `2.74e-7 Ω`) at both `1e-4` and `1e-3`, and
        `buck_stage` drops two resistors (`2,120 -> 2,118` R, matched
        terminal-pair max DC shift `4.49e-11 Ω`) at `1e-3`.

      - *Prototype `fd_ota` 225 ns transient runtimes and KLU `tol` escalation
        (`tap0`, 4 corners: `fs_hl -40°C 1.62V`, `sf_ll 27°C 1.8V`,
        `ss_ll 125°C 1.62V`, `tt 27°C 1.8V`).* On **SPARSE 1.3**, `tap = 0` +
        `prune` cuts equations from `7,575` to `3,669–3,701` (`-51.6%`),
        non-zeros from `205k` to `76–77k` (`-63%`), and elapsed runtime by
        **4.5×–4.8×** with `0` rejected steps on every corner. On **default
        patched KLU (step 15)**, however, Magic's knobs do **not** stop
        escalation past `tol = 0.001` — the remaining dense `ibias` (`2,455` R)
        and `vdd` (`1,925` R) meshes still trigger pivot growth. Worse, they
        expose a **`tol = 0.1` trap** in step 15's escalation ladder: whereas
        baseline (`prune0_tap1`) failed `rgrowth >= 1e-2` at `tol = 0.1`
        immediately and jumped straight to `tol = 0.5` (`681k–803k` nnz,
        `~9,200–9,800` iter, `0` rej, mean `289 s`), prototype `prune1e-3_tap0`
        and `prune1e-4_tap0` marginally pass `rgrowth >= 1e-2` at `tol = 0.1`,
        where remaining solve inaccuracy balloons Newton iterations **2×–6.6×**
        (`16,955–60,022` iter, `356` rejected timepoints on `tt` `1e-4_tap0`
        taking `486 s`, and a **`>900 s` timeout** on `fs_hl` `1e-3_tap0`).
        Setting `pivrel = 0.5` bypassed the `tol = 0.1` trap on all 4 prototype
        corners, taking **`41.9–43.6 s` (mean `42.9 s`, 6.7× faster than
        baseline KLU)** on `prune1e-3_tap0` (and `72.4–86.4 s`, mean `78.3 s`,
        on `prune1e-4_tap0`, where `13` remaining `≥ 1 MΩ` resistors up to
        `42.4 MΩ` expand LU fill-in from `236k` to `300k`):

        | Setting & solver (`fd_ota` 225 ns, prototype `tap0`) | Eq | `lnz+unz` | `fs_hl -40°C 1.62V` | `sf_ll 27°C 1.8V` | `ss_ll 125°C 1.62V` | `tt 27°C 1.8V` | Mean (4c) | 900 tran summed elapsed (16-job wall) |
        | -- | -: | -: | -: | -: | -: | -: | -: | -: |
        | `prune0_tap1` KLU (default) | 7,575 | 681k–803k | 215.8 s | 314.0 s | 332.6 s | 293.7 s | 289.0 s | 72.3 h (4.5 h) |
        | `prune0_tap1` SPARSE | 7,575 | 205k | 234.5 s | 389.9 s | 341.0 s | 255.2 s | 305.1 s | 76.3 h (4.8 h) |
        | `prune1e-4_tap0` SPARSE | 3,701 | 75.8k | **47.6 s** | **81.6 s** | **69.0 s** | **55.6 s** | **63.4 s** | **15.9 h (59 min)** |
        | `prune1e-3_tap0` SPARSE | 3,669 | 76.9k | 55.4 s | 95.8 s | 72.8 s | 49.3 s | 68.3 s | 17.1 h (64 min) |
        | `prune1e-4_tap0` KLU (default) | 3,701 | 246k–330k | 103.1 s | 86.3 s | 208.5 s (`19k` it) | 486.0 s (`60k` it, 356 rej) | 221.0 s | 55.2 h (3.5 h) |
        | `prune1e-3_tap0` KLU (default) | 3,669 | 194k–285k | **>900 s timeout** | 184.3 s (`20k` it) | 130.7 s (`17k` it) | 66.0 s | — | stalled at `tol=0.1` |
        | `prune1e-4_tap0` KLU (`pivrel=0.5`) | 3,701 | 292k–314k | 72.7 s | 86.4 s | 81.6 s | 72.4 s | 78.3 s | 19.6 h (73 min) |
        | **`prune1e-3_tap0` KLU (`pivrel=0.5`)** | **3,669** | **232k–240k** | **41.9 s** | **43.0 s** | **43.3 s** | **43.6 s** | **42.9 s** | **10.7 h (40 min)** |

      - *Prototype waveform accuracy (`tap0` vs baseline `prune0_tap1`).*
        Sub-microvolt across every corner tested (repeated with the shipped
        taps-only setting below):

        - `fd_ota` (4 corners, 225 ns): prototype `prune1e-4_tap0` moved
          `v(diff)` by at most `0.4 µV` (`0.1 µV` RMS), `v(cm)` by `≤ 0.1 µV`,
          and `i(vvdd)` by `≤ 0.2 nA`. Prototype `prune1e-3_tap0` moved
          `v(diff)` by at most `0.4 µV` (`0.1 µV` RMS), `v(outp)`/`v(cm)` by
          `≤ 0.9 µV` (`≤ 0.7 µV` RMS), and `i(vvdd)` by `≤ 1.4 nA`.
        - `miller_ota` (4 slewing corners: `tt`, `ss_ll`, `ss_hh`, `ss`):
          prototype `prune1e-4_tap0` moved `v(out)` by `≤ 0.1 µV` (`≤ 0.3 nA`
          `i(vvdd)`); prototype `prune1e-3_tap0` moved `v(out)` by `≤ 0.6 µV`
          (`≤ 0.1 µV` RMS, `≤ 0.3 nA` `i(vvdd)`), while cutting Miller OTA
          slewing elapsed time nearly `2×` (`6.5–7.0 s -> 3.6–4.9 s`, equations
          `1,048 -> 740`, `lnz+unz` `22.0k -> 11.7k`).

    - **Full-corpus verification and switch to taps-only (run 4,
      `extresist prune 1e-3` + `sky130A` taps at `0`, diffusion at `1` vs
      `origin/main` `03c214b5c`).** Tested across all `//blocks:symmetry_tests`
      (`59` reports: `29` `sky130A`, `30` `gf180mcuD`) and
      `//blocks:postlayout_tests` (`57` spec reports: `28` `sky130A`, `29`
      `gf180mcuD`; `173` Bazel tests total) on `main`'s patched ngspice at
      `--jobs=6`. `fd_ota` has no layout on `main` yet and its `sky130A`
      post-layout (`900` transients) is excluded here pending the separate
      step-15 KLU escalation-ladder fix; Ledare-side reduction (`E2`, formerly
      step 17) is dropped.

      - *StrongARM lumped-coupling-capacitance finding and why taps-only won.*
        An initial run 4 with *all* active layers (`*ndiff`, `*pdiff`, and `mv*`
        alongside taps) set to `0` passed all `173` tests but moved `strongarm`
        (`sky130A`) `test_systematic_offset.threshold_upper` from `+0.100` to
        `+0.644 mV` (`46.7%` of its `1.5 mV` limit), `threshold_lower` from
        `-0.156` to `+0.075 mV`, `offset_mean` from `2.488` to `1.776 mV`, and
        `decision_time` from `529.7` to `547.1 ps` (`+3.2%`), while
        `strongarm_four_tracks` moved by only `0.0017%` (`1 fs`). Root-cause
        inspection showed **zero** resistors on `strongarm`'s `tail` net changed
        (`19 -> 19` R, identical to 5+ digits) and `extresist prune 1e-3` alone
        caused zero shift. Instead, Magic lumps all inter-net coupling
        capacitance of an unported net (`8.6 fF` on `tail`: `3.07 fF` each to
        `M1.d` and `M10.d`, `1.00 fF` to `clk`, `0.72 fF` each to `inp` and
        `inn`) onto a single arbitrary bare-name root node (`tail`) rather than
        splitting it symmetrically across the two branches of the `4.38 Ω`
        (`2 × 2.19 Ω`) tail bus. Zeroing `*ndiff` flipped Magic's tie-break for
        `tail` from `.n0` (`x = -464`, `t7–t10`) to its mirror image `.n1`
        (`x = +464`, `t3–t6`), flipping the coupling asymmetry to add to rather
        than cancel `outp`/`outn`'s intrinsic offset. (A separate agent
        investigates this lumped-coupling-capacitance issue as step 21.)
        Switching `third_party/pdk/sky130_magic_extraction.patch` to zero **only
        well taps** (`nsd`, `*psd`, `mvnsd`, `*mvpsd` at `0`) while keeping
        transistor diffusion (`*ndiff`, `*pdiff`, `*mvndiff`, `*mvpdiff`) at
        `1 mΩ/sq`:

        - restores `strongarm`'s `tail` bare node to `t7–t10` identically to
          `main`, returning `test_systematic_offset` and `test_offset` to
          `0.0000%` (bit-identical) and `decision_time` to `0.0001%`
          (`-0.59 fs`), with worst move `0.0022%` (`energy_budget`);
        - keeps **100%** of `fd_ota`'s reduction (`2,027` nodes / `1,181` `.n` /
          `3,669` equations, `6,228` R, `1,968` C, `787.95 kΩ` max R, `8.3`
          decades, `0` `≥ 1 MΩ`, `0.000%` C err) and identical node/R/C counts
          across all `15` other `sky130A` blocks (only `strongarm` retains `+4`
          `1.01 mΩ` diffusion bridges: `272` vs `268` R, `149` vs `145` nodes);
        - reduces `resistor_preamp` `systematic_offset` shift from `4.04%` to
          `0.0082%`, returns every `M1/M2@tail` IR drop across all blocks to
          `+0 V` bit-identical, and brings every mirror capacitance shift across
          all `59` symmetry reports to `0 fF`.

      - *Exact matched terminal-pair DC effective-resistance audit (shipped
        taps-only vs `prune0_tap1`, all `17` `sky130A` blocks, `1,227,737`
        matched pairs).* Every port and device terminal `(device, terminal_idx)`
        is matched 1-to-1 between the baseline and taps-only extracts, and exact
        effective resistance $R\_{\\mathrm{eff}}(u, v)$ is evaluated across
        **every** unordered terminal pair in every net via sparse LU on the
        net's resistor Laplacian (no sampling, no sorted-list heuristic, no
        skipped nets). Across all `17` `sky130A` blocks, `fd_ota`'s worst
        matched-pair move is **`0.231%`** on `vdd` (`25.771 -> 25.711 Ω`,
        `X117.3 <-> X160.3`) and **`0.248 Ω`** on `vss` (`139.70 -> 139.46 Ω`,
        `X232.2 <-> X277.2`; signal nets `outn`/`outp` `≤ 0.0028%` /
        `≤ 0.0073 Ω`); the largest shift across all `17` blocks is `buck_stage`
        `vdd` at `0.652%` / `0.239 Ω`:

        | Block (`sky130A`, taps-only vs `main`) | Matched pairs | Max `\|ΔR\|` (Ω) / net | Max rel `\|ΔR\|/R` / net | Max port-to-term rel |
        | -- | -: | -: | -: | -: |
        | `buck_stage` | 993,800 | 0.2393 Ω (`vdd`, 123.03→122.79) | 0.6523% (`vdd`, 35.39→35.16) | 0.4640% |
        | `ota_low_offset` | 6,552 | 0.1351 Ω (`vss`, 200.91→200.78) | 0.2990% (`vdd`, 31.29→31.20) | 0.2990% |
        | `fd_ota` (`dd36518e4`) | 145,065 | 0.2475 Ω (`vss`, 139.70→139.46) | 0.2314% (`vdd`, 25.77→25.71) | 0.1570% |
        | `power_switch` | 43,440 | 0.0500 Ω (`vdd`, 50.54→50.49) | 0.1351% (`vdd`, 34.93→34.89) | 0.0730% |
        | `mirror_bank` | 8,272 | 0.1640 Ω (`vss`, 148.07→147.91) | 0.1108% (`vss`, 148.07→147.91) | 0.0822% |
        | `miller_ota` | 9,386 | 0.0253 Ω (`vdd`) | 0.0765% (`vdd`) | 0.0381% |
        | `current_dac` | 13,146 | 0.0474 Ω (`vss`) | 0.0754% (`vss`) | 0.0562% |
        | `ota` | 842 | 0.1342 Ω (`vss`, 358.26→358.12) | 0.0500% (`vdd`, 155.97→155.89) | 0.0469% |
        | `buffer` | 32 | 0.0386 Ω (`vss`) | 0.0367% (`vss`) | 0.0247% |
        | `double_tail` | 1,255 | 0.1070 Ω (`vss`, 321.91→322.01) | 0.0332% (`vss`, 321.91→322.01) | 0.0170% |
        | `strongarm` | 1,079 | 0.0315 Ω (`vdd`) | 0.0156% (`vdd`) | 0.0085% |
        | `resistor_preamp` | 9,136 | 0.0075 Ω (`vss`) | 0.0110% (`vss`) | 0.0055% |
        | `inverter` | 12 | 0.0114 Ω (`y`) | 0.0065% (`y`) | 0.0040% |
        | `current_mirror` | 124 | 0.0286 Ω (`vss`) | 0.0051% (`vss`) | 0.0026% |
        | `voltage_divider` | 15 | 0.0066 Ω (`vss`) | 0.0032% (`vss`) | 0.0032% |
        | `rc_lowpass` | 7 | 0.0010 Ω (`vss`) | 0.0006% (`vss`) | 0.0006% |
        | `cdac` | 715 | 0 Ω | 0.0000% | 0.0000% |

      - *Shipped taps-only waveform accuracy (`fd_ota` and `miller_ota` vs
        baseline `prune0_tap1`).* Repeated directly with the final taps-only
        extracts (which differ slightly in resistor rounding/ordering from the
        prototype `tap0` extracts):

        - `fd_ota` (same 4 corners, 225 ns):
          - **SPARSE vs SPARSE** (`48.4–53.4 s` elapsed, `0` rejected steps):
            `v(diff)` `≤ 0.370 µV` (`≤ 0.062 µV` RMS; `0.007–0.370 µV`), `v(cm)`
            `≤ 0.776 µV` (`≤ 0.713 µV` RMS), `v(outp)`/`v(outn)` `≤ 0.894 µV`
            (`≤ 0.715 µV` RMS, worst on `tt 27°C 1.8V`), `i(vvdd)` `≤ 1.344 nA`.
          - **KLU (`pivrel=0.5`) vs KLU (default baseline)**: `v(diff)`
            `≤ 0.372 µV` (`≤ 0.062 µV` RMS), `v(cm)` `≤ 0.776 µV` (`≤ 0.713 µV`
            RMS), `v(outp)`/`v(outn)` `≤ 0.895 µV` (`≤ 0.713 µV` RMS, worst on
            `tt 27°C 1.8V`), `i(vvdd)` `≤ 1.335 nA`. (Baseline KLU-vs-SPARSE
            solver difference is `≤ 0.054 µV`.)
        - `miller_ota` (4 slewing corners: `tt 27°C 1.8V`, `ss 125°C 1.62V`,
          `ss_hh 125°C 1.62V`, `ss_ll 125°C 1.62V`, **KLU vs KLU**, `3.9–4.8 s`
          elapsed, `740` equations): `v(out)`/`v(fb)` `≤ 0.385 µV` (`≤ 0.063 µV`
          RMS; `0.253–0.385 µV`), `i(vvdd)` `≤ 0.288 nA`.

      - *Pass/fail and symmetry mismatches (taps-only run 4).* **`173 / 173`
        tests passed** on both baseline and candidate (`0` pass/fail flips, `0`
        measurement or requirement flips, `0` stale `known_violations`).
        Symmetry mismatch counts stayed **`0 -> 0`** across all `59` reports
        (`current_dac` `sky130A`'s known `equal_coupling_per_unit` shortfalls
        stayed `12 -> 12`, `0 fF` shift). Largest mirror resistance shift is
        `0.0134 Ω` (`ota_low_offset`, asymmetry change `0 Ω`), largest mirror
        resistance asymmetry change is `0.0104 Ω` (`double_tail`, worst
        asymmetry unchanged at `0.0978 Ω`), and largest mirror capacitance shift
        is **`0 fF`** across all `59` reports.

      - *IR-drop (`wiring_drop_match`) differences (taps-only run 4).*
        **`0 -> 0` shortfalls** across every matched group on both PDKs. Every
        `gf180mcuD` IR drop and every `sky130A` `M1/M2@tail` IR drop is
        bit-identical (`+0 V`). Across all `sky130A` blocks, the largest IR-drop
        difference is **`-63.0 nV`** (`ota` `M3/M4@vdd`: `21.463 -> 21.400 µV`,
        `0.0289%` of its `218.1 µV` limit), followed by `+2.76 nV` (`ota_fast`
        `M3/M4@vdd`, `0.0002%` of limit), and `≤ 0.28 nV` (`≤ 0.0004%` of limit)
        on every other block (`current_mirror*`, `current_dac`,
        `ota_low_offset`, `mirror_bank`, `miller_ota`; `voltage_divider*` ratio
        shifts `≤ 1.7e-10`).

      - *Post-layout spec report moves (taps-only run 4; `57` reports; `29 / 57`
        bit-identical).* `28 / 29` `gf180mcuD` reports are bit-identical; the
        only `gf180mcuD` move is `buck_stage` `test_switching.inductor_drift`
        (`0.0001%`, `-2.99e-11`). On `sky130A`, `cdac` is bit-identical and
        **every block except `buck_stage` moves by `≤ 0.059%` of its spec
        limit** (and `24 / 28` `sky130A` blocks move by `≤ 0.054%` relative):

        - `buck_stage` (`sky130A`, removing artificial tap resistance up to
          `0.652%` / `0.239 Ω` matched-pair on `vdd` on a `5 mA` power stage):
          `test_switching.inductor_drift` worst `2.13e-4 -> 2.44e-4` (`≤ 1e-3`,
          `3.0%` of limit; `12.7%` relative on a `6.6 ppm` corner), `undershoot`
          `0.6411 -> 0.6395 V` (`0.25%` / `0.16%` of limit), `energy_budget`
          `81.15 -> 81.28 pJ` (`0.15%`), `high_side_drop` `20.078 -> 20.066 mV`
          (`-0.064%`).
        - Near-zero-value relative moves with negligible limit impact:
          `current_dac` `sampled_error` (`1.8e-10 -> 3.8e-9 LSB`, `0.0000%` of
          `0.05 LSB` limit; `transfer.offset` `0.23%` on `0.87 µLSB`, all other
          requirements `≤ 0.016%`), `double_tail_procedural` `residual`
          (`319 -> 306 nV`, `4.04%` / `0.0013%` of limit), `miller_ota`
          `systematic_offset` (`25.4 -> 25.0 nV`, `1.80%` / `0.0000%` of limit).
        - All remaining `24` `sky130A` reports (`strongarm` `≤ 0.0022%`,
          `strongarm_four_tracks` `≤ 0.0009%`, `resistor_preamp` `≤ 0.0082%`,
          `double_tail` `≤ 0.054%`, `ota_low_offset` `≤ 0.010%`, `ota`
          `≤ 0.0054%`, `ota_fast` `≤ 0.0004%`, `buffer` `≤ 0.0042%`,
          `inverter_x3` `≤ 0.0021%`, `mirror_bank` `≤ 0.0017%`, `inverter`
          `≤ 0.0009%`, `power_switch` `≤ 0.0003%`, `current_mirror*`,
          `voltage_divider*`, `rc_lowpass`, `cdac`): `≤ 0.054%` relative and
          `≤ 0.059%` of limit.

      - *Summed elapsed action time saved (taps-only run 4; Bazel
        `execution_wall_time` summed across all `4,621` deduplicated
        `LedareSimulate` sessions + `59` `LedareExtract` actions, `0` missing;
        not CPU time).* Across `sky130A` alone, summed elapsed action time drops
        from `13,129.9 s` (`218.8 min`) to `8,023.2 s` (`133.7 min`), saving
        **`5,106.8 s` (`85.1 min`, `38.9%`, `1.64×` reduction in summed elapsed
        action time)** (`+5,108.9 s` simulation saved less `2.2 s` extraction).
        Across `gf180mcuD`, `28 / 29` spec blocks share identical sessions
        (`0 s` delta) and `buck_stage` plus extraction add `25.2 s`
        (`3,432.7 -> 3,457.9 s`, `-0.7%`, within live-vs-cached load jitter).
        Combined across both PDKs, Run 4 saves **`5,081.6 s` (`84.7 min` /
        `1.41 h`, `30.7%`, `1.44×` reduction in summed elapsed action time)**:

        | Scope / top `sky130A` blocks | Baseline elapsed (sim + ext) | Candidate elapsed (sim + ext) | Elapsed saved | Ratio |
        | -- | -: | -: | -: | -: |
        | **All `sky130A` (`2,268` sim + `29` ext)** | **13,129.9 s (218.8 m)** | **8,023.2 s (133.7 m)** | **+5,106.8 s (38.9%)** | **1.64×** |
        | All `gf180mcuD` (`2,353` sim + `30` ext) | 3,432.7 s (57.2 m) | 3,457.9 s (57.6 m) | -25.2 s (-0.7%) | 0.99× |
        | **Combined total (`4,621` sim + `59` ext)** | **16,562.6 s (276.0 m)** | **11,481.0 s (191.4 m)** | **+5,081.6 s (30.7%)** | **1.44×** |
        | `current_dac` (`sky130A`) | 2,147.7 s | 717.7 s | +1,429.9 s | 2.99× |
        | `buck_stage` (`sky130A`) | 1,050.0 s | 511.2 s | +538.8 s | 2.05× |
        | `ota_low_offset` (`sky130A`) | 878.2 s | 378.1 s | +500.1 s | 2.32× |
        | `resistor_preamp` (`sky130A`) | 1,540.7 s | 1,117.6 s | +423.1 s | 1.38× |
        | `miller_ota` (`sky130A`) | 1,474.0 s | 1,099.1 s | +374.8 s | 1.34× |
        | `mirror_bank` (`sky130A`) | 644.6 s | 288.4 s | +356.3 s | 2.24× |
        | `double_tail` (`sky130A`) | 1,555.6 s | 1,217.5 s | +338.1 s | 1.28× |
        | `strongarm` (`sky130A`) | 1,058.2 s | 782.8 s | +275.4 s | 1.35× |
        | `strongarm_four_tracks` (`sky130A`) | 690.6 s | 428.4 s | +262.2 s | 1.61× |
        | `ota` (`sky130A`) | 468.0 s | 246.0 s | +222.0 s | 1.90× |
        | `ota_fast` (`sky130A`) | 470.0 s | 340.3 s | +129.7 s | 1.38× |

      Adopted and recorded in
      [decisions/signoff.md](../../internal/decisions/signoff.md#extraction).

<!-- Step 17 (per-test transient_solver) was dropped after step 16's
     measurements — see Not chosen. -->

18. **Fewer conditions or samples after layout than before.** Today a spec runs
    every test at its full declared conditions and Monte Carlo sample counts
    both before and after layout (`docs/internal/decisions/signoff.md`,
    "Post-layout specs run the same spec on the extracted netlist").

    - **How `fd_ota` reaches 900 transients per PDK.** In
      `blocks/fd_ota/fd_ota.spec`:

      - `pvt = corners() * temperatures(-40, 27, 125) * supplies(0.9, 1.0, 1.1)`
        expands to 5 MOSFET corners (`tt`, `ff`, `ss`, `fs`, `sf`) × 3
        temperatures × 3 supplies = 45 conditions (on `sky130A`, `supply_cap`
        lowers `1.1` to `1.95 / 1.8 ≈ 1.0833`, still 3 distinct supplies; on
        `gf180mcuD`, `1.1 × 3.3 = 3.63 V`, exact cap, 3 supplies).
      - `passive_corners()` adds 5 passive corners (`tt`, `ll`, `hh`, `hl`,
        `lh`), so `pvt * passive_corners()` = **225 conditions**.
      - `slewing` (`fd_ota.spec:197–243`) runs 2 `SwitchedCapacitorStep`
        measures (`step_up`, `step_down`) across all 225 conditions = **450
        transients** (`tran 50 ps 225 ns`, 4.5 × `max_settling_time` of 50 ns).
      - `common_mode_loop` (`fd_ota.spec:244–284`) runs 2
        `SwitchedCapacitorStep` measures (`kick_down`, `kick_up`) across all 225
        conditions = **450 transients** (same 225 ns).
      - Together: **900 extracted transients per PDK**. On `sky130A`, even after
        step 16's Magic pruning and tuned KLU steps bring each deck down to
        about 43 s on KLU (faster than SPARSE's ~68 s), all 900 extracted
        transients still take **~10.8 CPU-hours**; on `gf180mcuD` (~3.2 s each)
        all 900 take **~0.80 CPU-hours** (~48 CPU-minutes). `fd_ota`'s other
        tests are AC or DC operating points (`frequency_response` 225 AC,
        `output_swing` 450 AC, `operating_point` 45 OP + 45 offset OP,
        `output_range` 45 × 2 × 50 = 4,500 MC OP samples, `offset` 50 MC OP
        samples, `area` 0 sims), all fast on KLU and kept at full coverage.

    - **Existing decisions that bear on post-layout subsets.**

      - `docs/internal/decisions/signoff.md` ("Post-layout specs run the same
        spec on the extracted netlist") requires pre- and post-layout checks to
        judge the same expectations; step 18 keeps expectations and limits
        identical and narrows only which conditions (or Monte Carlo sample
        count) execute on `EXTRACTED`, always explicitly stated and reported.
      - `docs/internal/decisions/specs.md` (`unsimulated`) already rejected
        silently dropping whole Monte Carlo or gradient tests: `unsimulated`
        omits them both before and after layout, rates the Spec line `UNCHECKED`
        and marks the block **unfinished** (no parent can depend on it; GDS
        refuses to build). Step 18 differs in that pre-layout still verifies the
        full 225-condition grid and post-layout still runs a non-empty stated
        subset of each test.
      - `docs/internal/decisions/specs.md` (`left_to_layout`) established
        pre-/post-layout asymmetry in the opposite direction (skipping `area`
        and `gradients` before layout without marking the block unfinished), but
        the risk is asymmetric: skipping `area` before layout misses nothing,
        whereas skipping corners after layout can miss a parasitic-induced
        failure.
      - `docs/internal/decisions/blocks.md` (`miller_ota`, "The Miller OTA's
        `frequency_response`, `output_swing` and `slewing` run at
        `pvt * passive_corners()`") rejected subsetting `miller_ota`'s passive
        corners because `ll` or `hl` can ring after a future edit and all 225
        transients only took ~33 CPU-minutes total on KLU (3.3 s each).
        `miller_ota` stays full; `fd_ota` `sky130A` has 4× as many transients at
        ~13× the time per transient (~10.8 CPU-hours vs 33 CPU-minutes), and
        `fd_ota`'s post-layout AC tests (`frequency_response`, `output_swing`)
        still check open-loop gain, unity-gain frequency and phase margin across
        all 225 conditions (`pvt * passive_corners()`, including `ll`, `hl` and
        `lh`).
      - `docs/proposals/done/spec_reductions.md` sets the rule "what is implicit
        may only make a check stricter, and what can weaken it is written". Any
        post-layout subset weakens post-layout coverage and must be written out
        with `why`.

    - **Options compared for choosing the subset.**

      1. *Chosen: an explicit stated subset of conditions (and optional reduced
         Monte Carlo sample count) per `test(...)` in `.spec`, with mandatory
         `why`.* Reuses `.spec`'s existing condition-set algebra (\`corners(...)
         - temperatures(...) * supplies(...) * passive_corners(...) +
           ...`, `points(...)`, and top-level condition formulas) — zero new condition language. Validated statically and after `supply_cap` resolution to be a **non-empty strict subset** of the test's full resolved conditions (no duplicates, no condition absent from pre-layout, and not equal to the full set). Preserves Bazel build parallelism (`postlayout_simulations`stays independent of the pre-layout`SpecReport`), keeps simulation caches stable across minor pre-layout margin shifts, is fully auditable by reading `.spec`, and lets the designer deliberately include corners sensitive to layout parasitics (such as fast/cold/high-supply/low-C ringing and `hl`/`lh\`
           nulling-zero shifts) that were *not* worst before layout.
      2. *Dynamic worst-K corners from the pre-layout report* (e.g.,
         `worst_prelayout(count = 10)`). Rejected; see
         [Not chosen](#not-chosen).
      3. *Seeded random sampling of the condition grid ("nominal plus N sampled
         conditions").* Rejected; see [Not chosen](#not-chosen).
      4. *Spec-wide post-layout condition override.* Rejected; see
         [Not chosen](#not-chosen).
      5. *Monte Carlo after layout: fewer samples vs no Monte Carlo.* Note an
         important statistical property of Ledare's specs
         (`blocks/double_tail/double_tail.spec:250`): `mean(...)` and
         `3 * sigma(...)` are judged at their **95% upper confidence bound**.
         Reducing `samples` (e.g. from 100 to 30, using seeds `1..=N` so cached
         seeds still align) actually makes the bound *wider* (stricter, harder
         to pass unless margin is comfortable) while reducing simulation work.
         Dropping a Monte Carlo test entirely after layout (`samples = 0` or
         `omit`) leaves layout-induced mismatch and parasitic-amplified offset
         completely unchecked (`UNCHECKED`). Chosen: allow reduced `samples`
         (`2 <= N < prelayout_samples`) on `after_layout(...)`, and leave
         complete post-layout omission (`samples = 0`) in
         [Left for later](#left-for-later).

    - **Chosen syntax (user decision 23; orchestrator choice on `samples`).**
      One `after_layout(...)` on `test(...)` carries optional `conditions`,
      optional `samples` (`2 <= N <` pre-layout samples; omitting Monte Carlo
      with `samples = 0` is not allowed in this step and stays in
      [Left for later](#left-for-later)), optional `pdks = [...]`, and required
      `why`:

      ```python
      postlayout_transient = (
          corners("tt") * temperatures(27) * supplies(1.0) * passive_corners("tt")
          + corners("ss", "fs") * temperatures(-40, 125) * supplies(0.9) * passive_corners("hh", "hl", "lh")
          + corners("ff", "sf") * temperatures(-40, 125) * supplies(1.1) * passive_corners("ll", "hl", "lh")
      )
      ```

      ```python
      "slewing": test(
          conditions = pvt * passive_corners(),
          measures = [up := bench().step_up, down := bench().step_down],
          after_layout = after_layout(
              conditions = postlayout_transient,
              pdks = ["sky130A"],
              why = """
                  On sky130A's extracted netlist, full 225-condition transients
                  exceed the post-layout budget. Post-layout checks nominal plus
                  skewed extreme PVT and passive corners (including hl/lh for
                  nulling-zero shifts) while frequency_response and output_swing
                  check all 225 conditions in AC after layout.
              """,
          ),
          expect = [...],
      ),
      ```

      When `pdks` is given, the subset applies only to those PDKs (leaving
      omitted PDKs such as `gf180mcuD` on all conditions), and
      `spec_runner plan` validates every name in `pdks` against the block's
      configured PDKs (`--block-pdk`) so typos fail at plan time. When `pdks` is
      omitted, the subset applies to every PDK. Other syntax options (flat
      `postlayout_*` keywords, `subset(...)` on `conditions`, per-measure
      `monte_carlo(..., after_layout = N)`) are in [Not chosen](#not-chosen).

    - **Implementation, validation and interaction with `spec_reductions.md`.**

      - `ledare/spec/format/{format.proto, read.rs, structure.rs, check.rs, print.rs, walk.rs, formulas.rs}`:
        add `AfterLayout` (`after_layout = 8`) on `Test`, require non-blank
        `why`, require at least one of `conditions` or `samples`, refuse empty
        or duplicate `pdks`, check `conditions` uses valid axes/formulas
        (including `points(...)`), check `samples` only appears on tests with
        `monte_carlo` and satisfies `2 <= samples < measure.samples` for every
        Monte Carlo measure in the test, and refuse `after_layout` on
        layout-only tests (`gradients` or `layout().area`/`width`).
      - `ledare/spec/runner/{plan.rs, evaluation.rs, report.rs, main.rs}` and
        `ledare/spec/simulation.bzl`: pass `--block-pdk` to `spec_runner plan`,
        validate `pdks` against the block's PDKs, and validate the resolved
        subset on **both** `SCHEMATIC` and `EXTRACTED` checks whenever `pdks`
        matches (so a non-subset or typo fails fast before layout runs): every
        resolved post-layout condition must belong to the resolved full set,
        with no duplicates, `>= 1` condition, and strictly fewer than the full
        set. On `EXTRACTED` (and matching PDK), plan and evaluate only the
        subset conditions — preserving each condition's index in the full
        resolved list as the call ID's `<index>` so `view/spec` joins curves,
        returned fields, figures and samples directly — and seeds
        `1..=subset_samples`. `evaluation.rs` reads each measure's effective
        sample count.
      - Interaction with `docs/proposals/done/spec_reductions.md`: when
        cross-condition reductions (`over` / `per`, such as `peak_to_peak` over
        temperature per corner and supply) land, `after_layout.conditions` must
        keep the complete `over` slice for every `per` group it includes (it may
        drop whole `per` points, never partial `over` points), or be refused at
        plan time so a reduction is never silently understated.

    - **Risk, report visibility, and rating policy (user decision 24).** A
      post-layout subset can miss a failure at an omitted corner (for example, a
      parasitic-induced pole shift or asymmetric coupling that trips only at an
      intermediate supply, temperature or passive corner). Therefore no report,
      table or view may make a subsetted post-layout pass look like a full-grid
      pass, while keeping the block **finished** (GDS builds and parents can
      depend on it):

      - `SpecReport` (`ledare/spec/spec_report.proto`, leaving
        `measurement.proto` untouched): add
        `repeated PostlayoutSubset postlayout_subsets = 15;` recording `test`
        (`"test_slewing"`), `full_conditions` (resolved count on this PDK after
        `supply_cap`, e.g. 225), `subset_conditions` (e.g. 25),
        `repeated SampleSubset samples` (`measure`, `full_samples`,
        `subset_samples`), and `why`. `report.rs` computes both resolved counts
        on `EXTRACTED` checks; `merges.rs` verifies all shards agree.
      - Spec test summary (`ledare/spec/words.rs` / `reading.py`): prints the
        subset counts on each affected expectation line (`25/225 conditions`)
        and a dedicated summary line naming every subsetted test, its coverage
        and `why`.
      - Qualification table (`ledare/spec/datasheet.py`): renders
        `25/225 conditions` (and `20/50 samples` where samples were reduced)
        inside affected post-layout cells with a footnote mark (`†`) explaining
        the column, omitted coverage and `why`.
      - Sign-off table (`ledare/signoff/table/signoff_table.proto`, `spec.rs`,
        `gate.rs`, `ledare/view/signoff/model.rs`): keeps `Spec` rated `OK`
        (finished, no `Unfinishing`), adds a `Resting` clause of kind
        `POSTLAYOUT_SUBSET` right after the rating (e.g.
        `after layout, 25 of 225 conditions` — naming tests when they differ),
        and adds a `parts` sentence giving the exact counts and `why`.
      - Verification view
        (`ledare/view/spec/{results.rs, fill.rs, js/context.mjs, js/model.mjs, js/conditions.mjs}`)
        and sweep renderer (`ledare/sweep/render.rs`): render omitted
        post-layout grid cells calmly as `"not run after layout"` / `—` (never
        red error cells, never silently blank), exclude them from error counts
        and `tightest_first`'s error group, skip omitted conditions in
        `returned`/`samples`, and list the subset and `why` under "What the
        results rest on" / sweep notes.

    - **Expected `fd_ota` transient counts and CPU-hours (user decision 25).**
      Using step 16's measured post-pruning / tuned-KLU runtimes (~43 s on KLU
      for `sky130A`; ~3.2 s on `gf180mcuD`), across both `slewing` and
      `common_mode_loop` (4 transients per condition):

      | Post-layout set (per test) | Conditions / test | Total transients | `sky130A` KLU | `gf180mcuD` KLU |
      | -- | -: | -: | -: | -: |
      | Full grid (`pvt * passive_corners()`) | 225 | 900 | 10.8 CPU-h | 48.0 CPU-min |
      | Nominal + 4 corners × extreme T/V × `{ll, hh}` | 33 | 132 | 1.58 CPU-h | 7.0 CPU-min |
      | **Nominal + skewed extreme T/V × `{hh/ll, hl, lh}` (chosen)** | **25** | **100** | **1.19 CPU-h** | **5.3 CPU-min** |
      | Nominal + 4 corners × extreme T/V × `{hh@0.9, ll@1.1}` | 17 | 68 | 0.81 CPU-h | 3.6 CPU-min |

      Step 18's 25-condition subset on `pdks = ["sky130A"]` cuts `fd_ota`'s
      `sky130A` post-layout transient compute by 9× (from ~10.8 CPU-hours to
      ~1.2 CPU-hours), while `gf180mcuD` keeps all 900 transients (48
      CPU-minutes total) with zero subset risk, and all 675 post-layout AC
      simulations (`frequency_response`, `output_swing`) and all DC/MC OP
      simulations continue to run at full coverage on both PDKs. Step 18's
      framework PR lands without modifying `blocks/fd_ota`; `fd_ota` adopts its
      `after_layout` in step 4b's PR.

19. **Cell-pin height overlap for paired `mirror_y` columns.** While drawing
    `fd_ota`'s top-to-bottom layout (step 4a), pairing two columns with
    `mirror_y(columns = {a: b})` where both landed by flush `strap` on top and
    bottom pins of the same row of cells was refused in expansion
    (`ledare/layout/stick/expansion/orders.rs`): `facing_on` judged column
    overlap by line index at the `Def::Cells` band alone, treating disjoint top
    and bottom pins as overlapping and emitting `left_of(a, b)` in conflict with
    `mirror_y`. Step 4a had to work around it by routing those pins through
    `cells(..., above = [...], below = [...])` to paired columns in the gaps
    between frames. `facing_on` now compares the placed pin y-ranges on that
    `Def::Cells` row (for flush `Pin` stations, `Via.at` pin vias, `Via.on`
    landings, and gap vias joined directly between two pins of the row),
    extending each run upward or downward from its `made.chain` endpoints so
    runs leaving top and bottom pins in opposite directions (including
    cross-frame columns) are not ordered apart, while crossed, same-direction,
    passing-through, touching, and same-height pins still face each other and
    are refused under `mirror_y`. The front end (`frontend/checks.rs`) matches
    by deferring pairs whose line-index overlap meets only at bracketed
    `Def::Cells` pin landings (with neither column passing strictly through that
    row) to expansion while keeping `Bound::Columns` intact, and step 13's
    `check_explicit_left_of_conflicts` refuses any deferred explicit `left_of`
    statement that contradicts emitted bound orders at the authored statement
    whether or not `mirror_y` is present.

20. **KLU's escalation steps skip the marginal tolerance.** Drops the `0.1` step
    from `klu_escalate_factor`'s ladder in
    `third_party/ngspice/klu_refactor_rgrowth.patch` so escalation runs through
    `{0.5, 1.0}` while keeping `KLU_RGROWTH_FACTOR_TARGET = 1e-2` and fresh
    factorization at `saved_tol` unchanged. On step 16's smaller `fd_ota`
    `sky130A` extracted netlists (`extresist prune 1e-3` / `1e-4` with tap
    resistance 0, `3,669`–`3,701` equations), `tol = 0.1` marginally cleared
    `1e-2` (`rgrowth = 1.5e-2`–`3.8e-2`) while admitting `L` multipliers up to
    `1/tol = 10`, causing 2–6.6× SPARSE's Newton iterations (`16,955`–`60,022`,
    up to `356` rejected timepoints) and a >900 s timeout on
    `fs_hl -40 °C 1.62 V`. Stepping directly to `0.5` solves all four
    `prune1e-3_tap0` corners in 45.4–49.1 s (faster than SPARSE's 49.3–95.8 s)
    and all four `prune1e-4_tap0` corners in 68.6–80.0 s (down from 86.3–486.0
    s) with exact SPARSE iteration counts (`9,045`–`9,087`, 0 rejected),
    `<= 5.22e-8 V` vs SPARSE, and 4 `klu_factor` evaluations per deck — against
    5 on step 15's original ladder (measured on `sky130A` `tt` `prune1e-3_tap0`)
    and 7 under alternatives (b) and (c1). The trade-off is more LU fill-in on
    some decks that previously completed at `0.1`, with about the same analysis
    time: across six cached extracted `gf180mcuD` `fd_ota` decks (800 equations)
    that complete with both ladders, factors at `0.5` hold 22–27 % more
    non-zeros (in a replay of the `ff` deck, total non-zeros rose from `24,158`
    to `29,909` while Newton iterations fell from `10,768` to `9,038` and total
    analysis time stayed ~`4.72 s`), and on `sky130A` `ss_ll` `prune1e-3_tap0`
    total non-zeros rose from `194,012` to `239,736` while wall time fell
    `130.7 s -> 46.3 s` (while total non-zeros fell on `sf_ll` `prune1e-3_tap0`
    and `fs_hl` `prune1e-4_tap0` and stayed unchanged on `tt` `prune1e-3_tap0`).
    Compared with step 15 (`{0.1, 0.5, 1.0}`): all 60 non-tripping sampled
    extracted post-layout decks across 13 block–PDK pools and all 160
    `strongarm_four_tracks` `sky130A` post-layout decks stay bit-identical
    (`strongarm_four_tracks`'s 93 trips stop at `tol = 1e-3` with
    `rgrowth >= 0.9991`, `lunz = 7,615`–`7,921` unchanged);
    `klu_refactor_rgrowth_repro.cir` stays digit-for-digit identical (`62` rows,
    `lunz = 59` unchanged, 4 evaluations vs 5); and pre-layout `fd_ota` passes
    on both PDKs (`//blocks/fd_ota:fd_ota_gf180mcuD` and
    `//blocks/fd_ota:fd_ota_sky130A`) with only the subset of transients that
    previously landed on `0.1` moving to `0.5` (`max|ΔV| = 7.56e-13 V` on
    `gf180mcuD`, `2.58e-11 V` on `sky130A`, with unchanged `lunz = 174`–`177`
    and `414`–`419`). Preferred over raising `KLU_RGROWTH_FACTOR_TARGET` to
    `0.1` globally (which forces healthy `saved_tol` recoveries on `fd_ota`
    pre-layout to escalate unnecessarily and takes 7 vs 4 `klu_factor`
    evaluations on `sky130A` extracted decks), a two-tier `1e-2`/`0.1` target
    (which adds an asymmetric threshold, takes 7 vs 4 `klu_factor` evaluations
    on `sky130A` extracted decks, also escalates `gf180mcuD` extracted decks at
    `rgrowth ≈ 0.06` to `0.5`, and leaves `0.1` as a future trap), and
    convergence-based escalation (which misses `sf_ll`/`ss_ll` with 0 rejected
    timepoints or risks false triggers on healthy switching edges). Regressed by
    `//third_party/ngspice:klu_refactor_rgrowth_test` and recorded in
    `ledare/toolbox/ngspice/docs/decisions.md`.

21. **A net's coupling capacitance lumped on one node.** Investigation, design,
    implementation, and qualification prompted by step 16's initial all-active-
    layer run-4 prototype (`extresist prune 1e-3` with `*ndiff`/`*pdiff`/
    `*mvndiff`/`*mvpdiff` and well taps all at `0 mΩ/sq`), where
    `blocks/strongarm` on `sky130A` moved its worst-corner post-layout
    systematic-offset threshold from `+0.100 mV` to `+0.644 mV` (limit
    `≤ 1.5 mV`; `threshold_lower` `-0.156 -> +0.075 mV`, `offset_mean`
    `2.488 -> 1.776 mV`, `decision_time` `529.7 -> 547.1 ps`) while **zero**
    resistors on `tail` changed (`19 -> 19` R, matching to 5+ digits),
    `strongarm_four_tracks` moved by `≤ 0.0017%` (`0` offset shift), and
    `strongarm`'s symmetry report stayed `0 -> 0` mismatches
    (`max C asym Δ = 2e-7 fF`). Step 16's shipped taps-only setting (`*ndiff`/
    `*pdiff`/`*mvndiff`/`*mvpdiff` at `1 mΩ/sq`, well taps `nsd`/`*psd`/
    `mvnsd`/`*mvpsd` at `0 mΩ/sq`) restored the original threshold on
    `origin/main` `d46cbbefe`. Step 21 is implemented and qualified against
    `origin/main` `d46cbbefe` (which carries step 16) and rebased onto
    `origin/main` `85aa8a53a`.

    - **The mechanism (Magic 8.3.703 and Ledare, identical on both PDKs).**

      - *Whole-net coupling before resistance extraction.* In Magic's
        `extract all` (`extract/ExtMain.c:1126-1133`), `extFindCoupling`
        (`extract/ExtCouple.c:192`) accumulates overlap, fringe, and sidewall
        coupling into a hash table keyed only by whole-net
        `(NodeRegion*, NodeRegion*)` pairs, discarding all tile geometry and
        coordinates. `extRelocateSubstrateCoupling` (`ExtCouple.c:234`) folds
        coupling to the global substrate (`vss`) into each net's `node`
        substrate capacitance (`nreg_cap`), and `extOutputCoupling`
        (`ExtCouple.c:291`) writes scalar `cap "<net1>" "<net2>" <total>`
        records to `.ext` (including to every floating fill square, each a
        single-node net).
      - *What Ledare's extraction script asks.*
        `ledare/toolbox/extraction/extract.rs:179-206` runs
        `extract do capacitance`, `extract do coupling`,
        `extract do resistance`, `extresist threshold 0`, `mindelay 0`,
        `prune 0`, `minres 1`, `extract all`, then `ext2spice extresist on`,
        `format ngspice`, `scale off`, `subcircuit top on`, `cthresh 0`. No
        Magic option distributes coupling over a resistive network:
        `ext2spice cthresh` only sets an output threshold, `ext2spice rthresh`
        affects legacy `.ext` lumped resistance (ignored under `extresist`), and
        `extresist` (`resis/ResRex.c:305-331`) has no coupling-placement flag.
      - *Substrate capacitance is distributed (to one ground node); inter-net
        coupling is lumped on one node.* `ExtResisForDef` processes one net at a
        time and frees its `ResNodeList` (`ResCleanUpEverything`) before moving
        to the next net. Each `resNode` accumulates tile area in float32
        `rn_float.rn_area`, redistributed by conductance ratios `g_i / Σg`
        during series and star-mesh reduction (`resis/ResSimple.c:267,800`),
        then scaled by `totalcap / totalarea` (`ResSimple.c:1256`).
        `ResPrintExtNode` (`resis/ResPrint.c:213-348`) spreads substrate
        capacitance (`node->nodecap`) across every subnode via `rnode` records
        (with `-nodecap` compensation on a kept port node), though `ext2spice`
        (`spcnodeVisit`, `ext2spice/ext2spice.c:4375`) ties the other terminal
        of every substrate capacitor to the single bare global substrate node
        `esSpiceCapNode` (`vss`), not to local `vss` subnodes. Inter-net
        coupling, by contrast, always lands 100% on one node per net:
        - *Ported nets (`DoKillNode == FALSE`, `ResPrint.c:231-239`):*
          `resMakePortBreakpoints` (`resis/ResBasic.c:71`) names port subnodes
          with the bare net name, so the original node is retained
          (`node->capnode == NULL`) and `.ext`'s `cap` records stay on the bare
          port pin.
        - *Unported nets (`DoKillNode == TRUE`, `ResPrint.c:282-289, 327-328`):*
          Magic writes `killnode "<net>"` (causing `efFlatSingleCap` in
          `extflat/EFflat.c:1109` to skip `.ext` `cap` lines for that net),
          picks a single subnode `capsnode` with the strictly largest float32
          `rn_area` (`>` rather than `>=`, breaking exact ties by first in
          `ResNodeList`), and `ResPrintExtCaps` (`ResPrint.c:369-388`) re-emits
          one `cap` per net pair onto `node->capnode`. Ledare's
          `ledare/toolbox/extraction/named.rs:106-118` then assigns the bare
          `<net>` name to the subnode with maximum total capacitance, which is
          always `capsnode` because it holds both the largest substrate share
          and 100% of inter-net coupling.
      - *Why `strongarm` flipped on `sky130A`.* In raw `.res.ext`, `tail`
        (`a_n953_758`) has two mirror-image bus nodes `.n0` (`x = -464`, `M1`
        side) and `.n1` (`x = +464`, `M2` side) tied at `596.257 aF` (center
        node `.n2` at `x = -37` has `424.818 aF`; `M0` node `.n3` has
        `342.408 aF`). Zeroing `*ndiff` shifted diffusion endpoints slightly
        (`97.6686 -> 97.6704 aF`, `R(n0, t7): 38.5543 -> 38.5546 Ω`), nudging
        float32 `rn_area` on `.n1` above `.n0` by at least 1 ULP while `.n0`
        still preceded `.n1` in `.res.ext` (`596.256` vs `596.256` to six
        digits). All `8.60 fF` of `tail` coupling (`M1.d` `3.07 fF`, `M10.d`
        `3.07 fF`, `clk` `1.00 fF`, `inp` `0.72 fF`, `inn` `0.72 fF`, `clkb`
        `11.7 aF`, `outp`/`outn` `2.7 aF` each, `vdd` `0.6 aF`) jumped across
        the `4.318 Ω` bus (`dR = 3.222 Ω` between `M1` and `M2` sources). In
        baseline `tap = 1`, that arbitrary `-0.318 mV` bias fortuitously
        cancelled `+0.210 mV` of underlying systematic offset (from ported-pin
        and `M1.d`/`M10.d` lumping) down to `-0.108 mV`; flipping `tail`
        reversed its sign to `+0.318 mV` and added to `+0.210 mV`, producing
        `+0.528 mV` (bracket upper `+0.644 mV`).
      - *Floating-fill amplification.* Each fill square's `.ext` `cap` records
        also redirect to that same single `capsnode`/port node. When
        `ledare/toolbox/extraction/floating.rs` eliminates fill squares via the
        Schur complement, all fill-mediated inter-net coupling **and**
        fill-to-substrate (`vss`) capacitance land on that same node, making
        even substrate capacitance asymmetric on unported nets with fill (e.g.,
        `ota` `sky130A` `tail`: an exact `409.068 == 409.068 aF` tie in
        `.res.ext` becomes `574.10 vs 409.07 aF` in final SPICE from
        `+165.03 aF` fill-to-`vss`; `dac_comparator` `sky130A` `XXC.tail`
        becomes `664.76 vs 582.91 aF`).
      - *Symmetry check blindness.* `ledare/signoff/symmetry/parasitics.rs`
        (`capacitances::of_cards`) strips `.n`/`.t` suffixes and sums total
        capacitance per unordered net pair, while `networks.rs` compares only DC
        terminal-to-terminal effective resistances. The check never inspects
        where coupling attaches inside a resistor network.
      - *GF180MCU parity.* The mechanism is identical on `gf180mcuD`:
        `strongarm` `gf180mcuD` `tail` (`a_n1260_890`) has the exact same
        off-axis tie (`205.719 == 205.719 aF` at `x = -346` and `+408`, center
        `168.823 aF`), lumping all `4.59 fF` on the `M1` side. The electrical
        error is `4×–6×` smaller solely because `gf180mcuD` routes on `metal1`
        (`~0.09 Ω/sq`) rather than `sky130A`'s `li1` (`12.8 Ω/sq`), giving
        `0.825 Ω` vs `4.318 Ω` on StrongARM `tail`, `2.567 Ω` vs `10.507 Ω` on
        OTA `tail`, and `0.819 Ω` vs `4.553 Ω` on Double-Tail `tail2`.

    - **Prevalence across the corpus.** Audited across all `59` `origin/main`
      extractions (`29` `sky130A`, `30` `gf180mcuD`; `23` with declared
      parasitic symmetry: `11` `sky130A`, `12` `gf180mcuD`) plus step 16's two
      left-to-right `fd_ota` extractions (`61` layouts, `25` with symmetry):

      - *Whole-corpus counts.* On `origin/main`, **`416 / 416` (`100%`)** of
        multi-node resistive networks (`200` `sky130A` = `160` ported + `40`
        unported; `216` `gf180mcuD` = `166` ported + `50` unported; the `4`
        single-node nets of `420` total are `vss` on `cdac` and `power_switch`)
        have 100% of their inter-net coupling lumped onto one node — always the
        bare-name node (`0` exceptions). Including `fd_ota` L2R: **`452 / 452`
        (`100%`)** multi-node nets (`342` ported, `110` unported) of `456`
        total.

      - *Symmetric multi-node nets.* On `origin/main`: `116` self-symmetric nets
        (`54` `sky130A`, `62` `gf180mcuD`; `33` unported, `83` ported) and `118`
        mirror-pair nets (`59` pairs: `56` `sky130A`, `62` `gf180mcuD`; `24`
        unported, `94` ported). With `fd_ota` L2R: `128` self-symmetric (`39`
        unported, `89` ported) and `134` mirror-pair (`67` pairs; `32` unported,
        `102` ported).

      - *Four root-cause classes of asymmetric lumped coupling* (measuring
        `dR = |mean R_eff(bare, side A) - mean R_eff(bare, side B)|` and
        `dτ = C_couple · dR`):

        | Class | Block / net (PDK) | `C_cpl` | `dR` | `dτ` | Root cause in `.res.ext` |
        | -- | -- | -: | -: | -: | -- |
        | Unported self-sym tie | `ota` `tail` (`sky130A`) | 5.12 fF | 8.756 Ω | 44.8 fs | Exact tie `409.068 == 409.068 aF` (`R_tie = 10.51 Ω`) + `165 aF` fill |
        | Unported self-sym tie | `strongarm` `tail`, `dac_comparator` `XXC.tail` (`sky130A`) | 8.60 fF | 3.222 Ω | 27.7 fs | Exact tie `596.257 == 596.257 aF` (`R_tie = 4.32 Ω`), flipped in step 16's all-active-layer `0` prototype |
        | Unported self-sym tie | `ota` `tail` (`gf180mcuD`) | 4.54 fF | 2.139 Ω | 9.71 fs | Exact tie `257.999 == 257.999 aF` (`R_tie = 2.57 Ω`) |
        | Unported self-sym tie | `double_tail` / `_procedural` `tail2` (`sky130A`) | 9.91–9.94 fF | 0.742 Ω | 7.35–7.38 fs | 1-ULP tie `96.7963 vs 96.7964 aF` (`R_tie = 4.55 Ω`), no center node |
        | Unported self-sym tie | `strongarm` / `_4t` / `dac_comparator` `tail` (`gf180mcuD`) | 4.59 fF | 0.687 Ω | 3.15 fs | Exact tie `205.719 == 205.719 aF` (`R_tie = 0.83 Ω`) |
        | Unported self-sym tie | `double_tail` / `_procedural` `tail2` (`gf180mcuD`) | 3.26–3.28 fF | 0.409 Ω | 1.34 fs | Exact tie `30.648 == 30.648 aF` (`R_tie = 0.82 Ω`) |
        | Asymmetric simplification | `ota_low_offset` `tail` (`sky130A` / `gf180mcuD`) | 31.2 / 9.81 fF | 0.585 / 0.241 Ω | 18.25 / 2.36 fs | Asymmetric `ResSimple` weights (no tie) |
        | Asymmetric simplification | `double_tail` / `_procedural` `tail1` (`sky130A` / `gf180mcuD`) | 6.75–6.79 / 3.70–3.84 fF | 1.757 / 0.541 Ω | 11.9 / 2.0–2.1 fs | 1 left node (`-220`) vs 2 right nodes (`+116`/`+392`) |
        | Unported mirror-pair | `strongarm` & `dac_comparator` `M1.d`/`M10.d` (`sky130A`) | 5.41 fF each | 1.196 Ω | 6.47 fs | `M1.d` picked `-812` (`235.6 aF`), `M10.d` picked `+580` (`216.4 aF` > `+812` `197.3 aF`) |
        | Ported off-axis pin | `double_tail` `vss` (`sky130A` / `gf180mcuD`) | 19.7 / 23.8 fF | 1.087 / 0.411 Ω | 21.4 / 9.8 fs | Port pin sits off symmetry axis |
        | Ported off-axis pin | `double_tail` `clkb` (`gf180mcuD` / `sky130A`) | 5.3 / 6.0 fF | 1.464 / 0.596 Ω | 7.8 / 3.6 fs | Port pin sits off symmetry axis |
        | Ported off-axis pin | `strongarm` `vdd` (`gf180mcuD` / `sky130A`) | 6.2 / 4.7 fF | 1.25 / 1.10–1.24 Ω | 7.6–7.8 / 5.3–5.8 fs | Port pin sits on left edge (`x = -1116`) |

        `strongarm_four_tracks` on `sky130A` avoided a `tail` tie only because
        its center node (`0.566 fF`) happened to exceed its two mirror side
        nodes (`0.384 == 0.384 fF`). Across all step-16 extraction settings
        (`prune` × `tap` on both PDKs), only `strongarm` `sky130A` `tail`
        flipped. On ported nets, edge-pin lumping also places coupling
        `200–730 Ω` away from internal devices (`outp`/`outn` `214–416 Ω`,
        `clkb` `258–688 Ω`, `resistor_preamp` `inp`/`inn` `729 Ω`) and shorts
        coupling on voltage-source-driven pins (`clk`, `clkb`, `inp`, `inn`,
        `vdd`, `vss`) directly to AC ground at the testbench source; on large
        unported nets, single-node lumping similarly places coupling `128–388 Ω`
        from far terminals (`fd_ota` `xa`/`xb` `128–175 Ω`, `nbias` `388 Ω`).

      - *Spec sensitivity.* Clocked comparators (`strongarm`,
        `strongarm_four_tracks`, `double_tail`, `double_tail_procedural`,
        `dac_comparator`) are most exposed because regeneration kickback turns
        `C · dR` directly into mV systematic offset and decision-time shifts.
        AC/slewing amplifiers (`ota`, `ota_low_offset`, `fd_ota`, `miller_ota`,
        `folded_cascode`, `preamp`, `resistor_preamp`) can shift in CMRR, PSRR,
        GBW, phase margin, and settling, whereas pure-DC specs (`ota` DC
        systematic offset, `current_mirror`, `voltage_divider`, `mirror_bank`)
        are unaffected at DC.

    - **Options, prior rejected decisions, and measured trade-offs.**
      `docs/internal/decisions/signoff.md` ("Each net keeps the capacitance
      Magic extracts for it, spread over its resistor network", commit
      `0100b3cba`) already replaced Ledare's earlier Python
      `parasitics.py::spread` (1-sided area-weighted onto the smaller net to the
      nearest node of the larger net) with Magic's single-`capsnode` lumping
      because Python spreading parsed undocumented `.ext`/`.res.ext` formats,
      moved GF180MCU StrongARM decision time by only `0.2%`, and **doubled
      (`2×`) simulation time** (`~3×` for full `|A| × |B|` two-sided spreading);
      that decision never checked systematic offset and predated floating-fill
      elimination. Re-evaluating all four families with controlled experiments
      on `strongarm` (`sky130A`, 2-stage PWL sweeps to `±2.5 µV` across
      `fs -40 °C`, `fs 125 °C`, `ss -40 °C` at `cm = 0.8`), raw
      `.ext`/`.res.ext` Schur-complement fill elimination, `fd_ota` (`sky130A`,
      2 ns `tt 27 °C 1.8 V` on KLU default, KLU `pivrel = 0.5`, and SPARSE), and
      all `61` layouts' capacitor counts:

      - *StrongARM (`sky130A`) systematic offset and KLU runtime (28-cycle
        coarse sweep, `84 ns` `fs -40 °C` timing):*

        | Variant | Total `C` (`C_cpl`) | `fs -40 °C` | `fs 125 °C` | `ss -40 °C` | KLU `orig / totnz` | `tran` (vs `V0`) |
        | -- | -: | -: | -: | -: | -: | -: |
        | `V0` baseline (`tap = 1`, `tail` left `n0`) | 192 (45) | `-0.1075 mV` | `+0.0375 mV` | `-0.0925 mV` | `3,008 / 8,228` | `2.82 s` (`1.00×`) |
        | `V1` step-16 all-active prototype (`prune 1e-3`, `diff=0, tap=0`, `tail` right `n1`) | 159 (45) | `+0.5275 mV` | `+0.4575 mV` | `+0.5575 mV` | `1,960 / 4,058` | `1.90 s` (`0.67×`) |
        | `V2` `tap = 1` + flip `tail` `n0 -> n1` only | 192 (45) | `+0.5275 mV` | `+0.4575 mV` | `+0.5575 mV` | `3,008 / 8,236` | `2.64 s` (`0.93×`) |
        | `V3` `tail` 1-median (`tail.n2`, 0 extra C) | 192 (45) | `+0.2075 mV` | `+0.2475 mV` | `+0.2325 mV` | `3,008 / 8,028` | `2.79 s` (`0.99×`) |
        | `V3b` `tail` 50/50 tie-split (`n0`, `n1`) | 201 (54) | `+0.2075 mV` | `+0.2475 mV` | `+0.2325 mV` | `3,026 / 8,238` | `3.38 s` (`1.20×`) |
        | `V4` **unported 1-median (1% tie-split)** | **201 (54)** | **`+0.1975 mV`** | **`+0.2375 mV`** | **`+0.2175 mV`** | **`3,026 / 8,028`** | **`2.61 s` (`0.92×`)** |
        | `V5` `tail` centered + `M10.d` mirrored (`+812`) | 192 (45) | `+0.1825 mV` | `+0.2225 mV` | `+0.2025 mV` | `3,008 / 7,988` | `2.64 s` (`0.93×`) |
        | `V8` hand-placed physical ground truth on unported | 192 (45) | `+0.1825 mV` | `+0.2225 mV` | `+0.2025 mV` | `3,008 / 7,988` | `3.23 s` (`1.14×`) |
        | `V8b` all-nets 1-median (1% tie-split) | 438 (291) | `+0.1975 mV` | `+0.2325 mV` | `+0.2175 mV` | `3,500 / 8,974` | `2.88 s` (`1.02×`) |
        | `V6` unported `C_sub`-weighted split | 878 (731) | `+0.1825 mV` | `+0.2225 mV` | `+0.2025 mV` | `4,380 / 10,107` | `4.01 s` (`1.42×`) |
        | `V7a` unported 2-sided nearest-`rnode` | 497 (350) | `+0.1875 mV` | `+0.2275 mV` | `+0.2075 mV` | `3,618 / 9,674` | `3.85 s` (`1.36×`) |
        | `V7b` all-nets 1-sided nearest-`rnode` (2026 rejected algo) | 670 (523) | `+0.1275 mV` | `+0.1875 mV` | `+0.1225 mV` | `3,964 / 11,157` | `4.82 s` (`1.71×`) |
        | `V7c` all-nets 2-sided nearest-`rnode` | 1,381 (1,234) | `+0.0325 mV` | `+0.1325 mV` | `-0.0175 mV` | `5,386 / 14,576` | `6.84 s` (`2.42×`) |
        | `V7e` all-nets closest-pairs | 1,825 (1,678) | `+0.0775 mV` | `+0.1575 mV` | `+0.1025 mV` | `6,274 / 15,429` | `7.50 s` (`2.66×`) |

        Two key findings stand out: (i) `V8` (exact physical placement on
        `tail`: `M1.d`/`inp` on left `n0`, `M10.d`/`inn` on right `n1`, `clk` on
        `M0` drain `n3`, `M10.d` mirrored to `+812`) matches centered `V5` to
        `< 5 µV`, and `V4` (unported 1-median) stays within `15 µV` (`1%` of the
        `1.5 mV` limit) while adding only `+9` capacitors and zero fill-in; (ii)
        the remaining `+0.18 mV` offset in `V5`/`V8` comes from ported-net
        edge-pin lumping (`vdd`, `clkb`, `outp`, `outn`), which drops to
        `+0.03 mV` under `V7c` (`2.42×` slower) and is not removed by `V8b`
        (`all_1median`, `+0.1975 mV`).

      - *`fd_ota` (`sky130A`) KLU and SPARSE matrix fill-in (2 ns
        `tt 27 °C 1.8 V`; topological `|A| + |B|` sparsity analogs for
        distributed options) and 61-layout capacitor counts:*

        | Policy | 61-layout `C_cpl` (total `C`) | `fd_ota` `prune0_tap1` KLU `piv=0.5` `totnz` / `tran` | `fd_ota` `prune1e-3_tap0` KLU `piv=0.5` `totnz` / `tran` | `fd_ota` `prune1e-3_tap0` SPARSE `totnz` / `tran` |
        | -- | -: | -: | -: | -: |
        | Baseline (lumped) | `1,440` (`19,127`, `1.00×`) | `674,253` / `2.52 s` | `269,160` / `0.67 s` (def: >35 s) | `76,935` / `0.49 s` |
        | **Unported 1-median (1% tie-split)** | **`1,799` (`19,486`, `1.02×`)** | **`584,922` / `2.00 s` (`0.79×`)** | **`271,894` / `0.63 s` (def: `0.59 s`)** | **`76,360` / `0.39 s`** |
        | All-nets 1-median (1% tie-split) | `7,582` (`25,269`, `1.32×`) | — | `327,979` / `2.08 s` (def: `0.53 s`) | `75,916` / `0.60 s` |
        | Unported 2-sided (`\|A\|+\|B\|`) | `20,533` (`38,220`, `2.00×`) | `1,033,691` / `4.16 s` (def/SP: >35 s) | `418,435` / `1.26 s` (def: >25 s) | `175,431` / `4.58 s` |
        | All-nets 1-sided (`min(\|A\|,\|B\|)`) | `22,135` (`39,822`, `2.08×`) | **timeout >35 s** (def & `piv=0.5`) | `509,960` / `1.92 s` (def: `1.36 s`) | `87,810` / `0.49 s` |
        | All-nets 2-sided (`\|A\|+\|B\|`) | `127,577` (`145,264`, `7.59×`) | — | **timeout >25 s** (def & `piv=0.5`) | **timeout >25 s** |
        | All-nets outer product (`\|A\|×\|B\|`) | `15,106,434` (`791×`) | infeasible | infeasible | infeasible |

        Under raw `.ext`/`.res.ext` Schur-complement fill elimination, attaching
        fill squares to their nearest `rnode` cuts `ota` `sky130A` `tail`
        fill-induced substrate asymmetry `22×` (`165.0 -> 7.4 aF`), but combined
        with 2-sided nearest-`rnode` signal coupling multiplies post-elimination
        coupling capacitors `23×–67×` (`strongarm` `sky130A`: `45 -> 1,109`,
        `double_tail` `sky130A`: `54 -> 1,255`, `ota` `sky130A`: `21 -> 1,405`).
        `all_1median`'s `+6,142` corpus cap jump comes mostly from
        `buck_stage_gf180mcuD` (`+2,385` caps) due to large near-tied power-grid
        medians.

      - *Summary of candidate options:*

        1. **Option A — True per-segment geometric coupling during extraction
           (Magic `extract`/`extresist` rewrite or external RCX):** Highest
           physical accuracy on both ported and unported nets, but requires a
           deep, non-upstreamable Magic rewrite (retaining tile-to-`resNode`
           maps across all nets and pushing tile weights through `ResSimple`'s
           conductance splits) or external RCX decks absent from the open PDKs,
           and creates dense cross-net coupling that triggers the `1.7×–2.4×`
           StrongARM slowdown and `fd_ota` KLU fill-in blowup measured above.
        2. **Option B — Distribute whole-net `.ext` coupling over subnodes (in
           Magic `ResPrintExtCaps` or Ledare):** Retaining
           `(rn_name, x, y, rn_area)` per net inside Magic avoids Ledare parsing
           undocumented `.ext`/`.res.ext` files (rejected in `signoff.md`) and
           can even redistribute ported nets by cancelling `.ext` caps with `-C`
           (`efFlatSingleCap` sums additively and `spccapVisit` drops `<= 0` at
           `cthresh 0`). Pre-fill `rn_area` weighting also preserves conductance
           moments through `ResSimple` (reducing `double_tail` `tail1` asymmetry
           to `0.0004 Ω` on `sky130A` and `0.0000 Ω` on `gf180mcuD`). However,
           distributing across all subnodes — even on unported nets alone
           (`5,284` cpl on `fd_ota`) — blows up KLU fill-in (`+53%` to `+89%`),
           slows StrongARM `1.36×–2.42×`, and causes KLU/SPARSE timeouts on
           `fd_ota`, confirming `signoff.md`'s 2026 rejection.
        3. **Option C1 — Deterministic tie-break on `max rn_area`:** Cheap (`0`
           extra caps), but **fails both requirements**: on `strongarm` `tail`,
           `ota` `tail`, and `double_tail` `tail2` the tied nodes are off-axis
           mirror twins (any deterministic pick permanently biases one branch),
           and `strongarm`'s all-active `0` prototype plus `double_tail` `tail2`
           (`96.7963 vs 96.7964 aF`) differ by `≥ 1` float32 ULP, so an
           exact-equality tie-breaker does not even prevent flips.
        4. **Option C2 — Electrical 1-median with near-tie splitting (minimizing
           `Σ_j w_j R_eff(i, j)`, splitting ties within relative tolerance
           `ε ≈ 1%` equally):** Across all 14 unported symmetric
           `tail`/`tail1`/`tail2` nets on both PDKs, device-terminal-weighted
           1-median drives `dR` to `0.0000 Ω` on `strongarm`, `ota`,
           `double_tail` `tail2`, and `ota_low_offset` (`gf180mcuD`), reduces
           `ota_low_offset` `sky130A` `52×` (`0.585 -> 0.011 Ω`), and reduces
           asymmetric-simplification `double_tail` `tail1` `5.5×–7.5×`
           (`1.757 -> 0.322 Ω` on `sky130A`, `0.541 -> 0.072 Ω` on `gf180mcuD`).
           Implemented in Ledare (`ledare/toolbox/extraction/extract.rs`)
           **between `small_resistors::join` and `floating::eliminate`**, it
           also redirects every fill square's coupling onto the 1-median before
           Schur elimination — eliminating `ota`'s `165 aF` fill-induced
           substrate asymmetry (`0` extra caps) without patching Magic or
           parsing `.ext`/`.res.ext`. Cost: `+359` caps across all `61` layouts
           (`+1.9%`), `0.92×` StrongARM runtime, `0.79×–0.94×` `fd_ota` KLU
           runtime, and `< 1 ms` per net in extraction (largest unported net
           across all `61` layouts has `388` nodes: `ota_low_offset` `x`; `112`
           on `fd_ota` `nbias`). Its limits: leaves ported nets lumped at their
           pins (`+0.18 mV` on StrongARM) and leaves small residuals where
           Magic's `ResSimple` creates asymmetric internal graphs (`0.32 Ω` on
           `double_tail` `tail1`, `~10–15 µV` on StrongARM `M1.d`/`M10.d`).

    - **Implementation, weighting measurement, and qualification (baseline
      `d46cbbefe`).**

      - *Weighting choice by measurement (raw pre-`floating::eliminate` netlists
        on `d46cbbefe`).* Across all `20` symmetric layouts (`19` block layouts
        plus `strongarm_sky130A` with `tap = 1`), all `67` port-less multi-node
        resistive nets satisfied the single-attachment guard (`0` nets with
        `attached != 1`, `0` with zero device terminals, `0` with zero pre-fill
        `C_sub`). Comparing **device-terminal multiplicity** (`dev_mult`),
        unique terminal subnodes (`dev_uniq`), **pre-fill `C_sub`** (`csub`),
        and uniform node weights (`unif`) with `1%` near-tie splitting:

        | Weighting | Self-mirror `Σ dR` (25 nets) | `preamp_gf180` `tail` `dR` | `resistor_preamp_sky130` `tail` `dR` | Mirrored-pair `\|M\|` mismatches (11 pairs) | Post-fill-elim `C` (20 layouts) |
        | -- | -: | -: | -: | -: | -: |
        | Baseline (Magic `capsnode`) | `30.38 Ω` | `0.0213 Ω` | `0.0105 Ω` | `0 / 11` | `4,895` (`1.00×`) |
        | **`dev_mult` (chosen)** | **`0.804 Ω`** | **`0.0010 Ω`** | **`0.0042 Ω`** | **`0 / 11`** | **`5,438` (`+11.1%`)** |
        | `dev_uniq` | `0.814 Ω` | `0.0106 Ω` | `0.0042 Ω` | `0 / 11` | — |
        | `csub` (pre-fill `C_sub`) | `0.835 Ω` | `0.0106 Ω` | `0.0254 Ω` (worse than base) | `2 / 11` (`strongarm` `M1.d`/`M10.d`: `2` vs `1`) | `5,231` (`+6.9%`) |
        | `unif` | `1.479 Ω` | `0.0213 Ω` | `0.0085 Ω` | `0 / 11` | — |

        Device-terminal multiplicity (`dev_mult`) won cleanly: it gave strictly
        better or equal self-mirror symmetry on every net (on
        `resistor_preamp_sky130A` `tail`, asymmetric internal-tile substrate
        capacitance `0.456` vs `0.684 fF` pulled `csub` off-axis to `2.4×` worse
        than baseline), preserved `0/11` tie-set cardinality mismatches on
        mirrored net pairs (`csub` split `strongarm` `M10.d` into 2 nodes while
        leaving `M1.d` at 1), and directly optimizes `R_eff` to the active
        device terminals (falling back to pre-fill `C_sub` and then uniform
        weights if a net has zero device terminals).

      - *Code changes and corpus-measured bounds.*

        - `ledare/toolbox/extraction/coupling_center.rs` (wired in `extract.rs`
          between `small_resistors::fold` and `floating::eliminate`): computes
          each guarded port-less multi-node resistive component's electrical
          1-median via in-place dense Cholesky on the grounded Laplacian,
          relocates all inter-net and floating-fill coupling capacitors onto the
          1-median set (splitting near-ties within `1%` equally, conserving
          capacitance per net pair to the printed precision of nine significant
          digits, using `BTreeMap`s and sorted summation throughout for
          determinism), and leaves ported nets, substrate nets, intra-net caps,
          and already-distributed nets untouched. Measured across all `59`
          repository blocks (`90` port-less multi-node resistive nets, `0` with
          zero device terminals): the largest port-less resistive net is
          `ota_low_offset_sky130A`'s `x` (`N = 375` subnodes, `E = 1,399`,
          `|M| = 3`; `fd_ota` `nbias` is `112`), and the largest tie set is
          `folded_cascode_gf180mcuD`'s `tail` (`|M| = 9`, `N = 83`, largest
          split product `18` on `bnc`–`tail`, followed by
          `resistor_preamp_sky130A` `tail` at `|M| = 6`). The pass caps the
          dense solve at `MAX_CENTER_NODES = 1024` (~8 MiB; larger nets stay as
          Magic lumped them, counted in `Centered::skipped_large` and logged on
          stderr by `extract_main.rs`) and caps the tie set at
          `MAX_TIE_SET = 16` (bounding any pair to `≤ 256` split cards; primary
          tie sets above `16` are narrowed by the symmetric secondary unweighted
          `Σ R_eff` over all subnodes — within `1%`, then `1e-9` — and if more
          than `16` subnodes remain tied, the net stays as Magic lumped it,
          counted in `Centered::skipped_ties` and logged on stderr). Both caps
          leave all `59` repository blocks' extracted netlists bit-identical
          (`59/59` identical `*_extraction.binpb` SHA-256 hashes).
        - `ledare/toolbox/extraction/named.rs`: breaks near-tied maximum
          capacitances within `1e-12` relative tolerance deterministically by
          lexicographic node name so tied 1-medians with equal split coupling do
          not depend on floating-point summation order.
        - `ledare/signoff/symmetry/{symmetry_report.proto, networks.rs, compare.rs, report.rs}`,
          `ledare/signoff/layout_reading.rs`,
          `ledare/signoff/table/{signoff_table.proto, symmetry.rs, lines.rs}`,
          and `ledare/view/signoff/model.rs`: adds the non-gating
          coupling-placement diagnostic `Σ (C_ab / C_tot) · R_eff(a, t)` across
          mirrored terminals `t` and `t'` (summing attachment capacitances,
          solver distributions, and parallel-finger values in sorted `BTreeMap`
          order, so serialized `SymmetryReport` bytes repeat exactly across runs
          on identical inputs, verified by 10/10 identical hashes on both
          `strongarm_sky130A` and `ota_sky130A`, and the coupling-placement
          entries don't depend on the order of capacitor cards; reordering
          resistor cards can still move the diagnostic's values by rounding, at
          most `7.8e-9 Ω` on those two blocks), reported in
          `SymmetryReport.coupling_placements`, `layout_reading::summary`, and
          the sign-off table/view's `Coupling placement` line
          (`Family::COUPLING_PLACEMENT`, `Rating::NOTE`, excluded from pass/fail
          counts, unlisted when empty) so asymmetric lumping stays visible on
          both port-less nets and off-axis ports.
        - `framework_tests/private/python_baselines.txtpb`: re-recorded the 6
          moved `*_symmetry_readings` SHA-256 hashes (`ota`, `voltage_divider`,
          `double_tail` on both PDKs; all 6 verified `0.000 fF` max capacitance
          shift, `0.000 Ω` max resistance shift, `0` mismatches; `cdac` stayed
          bit-identical).

      - *Qualification against `origin/main` `d46cbbefe` (step 16).*

        - **Test suites:** `//blocks:symmetry_tests` `59/59` PASS,
          `//blocks:postlayout_tests` `114/114` PASS, `//framework_tests/...`
          `646/646` PASS, `//ledare/toolbox/extraction/...`,
          `//ledare/signoff/...`, `//ledare/view/signoff/...` `193/193` PASS,
          real-block sign-off table consistency tests (`strongarm`, `ota`,
          `double_tail`) `3/3` PASS. **Zero pass/fail flips** (`0` expectation
          flips, `0` measurement flips) and **zero new symmetry mismatches**
          (two symmetric intra-net fill-induced self-capacitance comparisons
          added on `|M| = 2` mirror pairs: `dac_comparator_sky130A`
          `XXC.M1.d`/`XXC.M10.d` `0.789 aF` and `folded_cascode_gf180mcuD`
          `p1`/`p2` `11.96 vs 11.89 aF`, both passing cleanly).

        - **Single-CPU action timing (vs `d46cbbefe`):**

          - `LedareExtract` (59 blocks): `32.0 s -> 31.9 s` (`-0.25%`, zero
            extraction overhead).
          - `LedareSymmetryReport` (59 blocks): `1.7 s -> 0.5 s`.
          - `LedareSimulate` (full corpus, all `4,621` actions):
            `11,448.5 s -> 10,677.0 s` (**`-771.5 s`, `-6.74%` faster**; on the
            `3,527` re-simulated actions of moved blocks:
            `9,836.0 s -> 9,064.4 s`, **`-7.84%` faster**).

        - **`strongarm` `sky130A` paired active/tap resistance sweep** (5 µV
          fine PWL sweep across 3 corners × 2 common-mode levels, comparing
          three exact `sky130A-extract.tech` `variants (),(orig),(si)` settings
          under `extresist prune 1e-3`):

          - **Shipped step-16 taps-only (`diff = 1, tap = 0`)**:
            `*ndiff`/`*pdiff`/`*mvndiff`/`*mvpdiff` at `1 mΩ/sq`,
            `nsd`/`*psd`/`mvnsd`/`*mvpsd` at `0 mΩ/sq` (`R = 272`, `C = 182`;
            raw Magic `tail` `capsnode` on `.n0`).
          - **Step-16 all-active-layer prototype (`diff = 0, tap = 0`)**: all 8
            active and tap layers at `0 mΩ/sq` (`R = 268`, `C = 178`; raw Magic
            `tail` `capsnode` flips to `.n1`, which before step 21 moved step
            16's worst-corner `threshold_upper` from `+0.100` to `+0.644 mV`
            (`544 µV`), and the coarse sweep's `fs -40 °C` threshold from
            `-0.1075` to `+0.5275 mV` (`635 µV`)).
          - **Pre-step-16 all-at-1 (`diff = 1, tap = 1`)**: all 8 active and tap
            layers at `1 mΩ/sq` (`R = 657`, `C = 209`; raw Magic `tail`
            `capsnode` on `.n0`).

          Under step 21, at all six measured points, all three extraction
          settings land in the exact same 5 µV threshold bracket, so flipping
          Magic's lumped `tail` node no longer moves the threshold by more than
          the sweep resolves:

          - `cm = 0.5`: `ss 125 °C 1.62 V = [+20, +25] µV`,
            `tt 27 °C 1.8 V = [+30, +35] µV`,
            `ff -40 °C 1.98 V = [+45, +50] µV`.
          - `cm = 0.8`: `ss 125 °C 1.62 V = [+175, +180] µV`,
            `tt 27 °C 1.8 V = [+210, +215] µV`,
            `ff -40 °C 1.98 V = [+245, +250] µV`.

        - **Post-layout spec deltas (`57` blocks: `27` moved, `30`
          bit-identical):**

          - `strongarm_sky130A`: `threshold_upper` worst `+0.100 -> +0.281 mV`
            (`limit <= 1.5 mV`, max corner shift `+0.300 mV` at
            `tt -40 °C 1.8 V cm=0.8`, removing the `-0.3 mV` left-lump bias),
            `threshold_lower` `-0.156 -> -0.006 mV`, `offset_mean` improved
            `2.488 -> 2.186 mV` (`-0.302 mV`), `offset_3sigma` improved
            `17.37 -> 16.98 mV`, `decision_time` `529.7 -> 533.2 ps` (`+0.55%`
            of limit).
          - `strongarm_gf180mcuD`: `threshold_upper` worst `0.725 -> 0.725 mV`
            (max corner delta `+18.8 µV`), `threshold_lower` `0.131 -> 0.138 mV`
            (`+25.0 µV`).
          - `strongarm_four_tracks` (both PDKs): `threshold_upper/lower`
            `≤ 25 µV` (`1.67%` of limit), `decision_time` `+0.36 ps`.
          - `double_tail` / `double_tail_procedural` (both PDKs):
            `systematic_offset` `+0.21–0.23 µV` (`0.01%` of limit), `kickback`
            `-4.3 µV` (`0.43%` of limit on `sky130A`), `decision_time` `+2.6 ps`
            (`0.34%` of limit), `offset_mean` `+25 µV` (`0.50%` of limit on
            `double_tail_sky130A`).
          - `resistor_preamp_sky130A`: `tail_voltage` `17.14 -> 17.80 mV`
            (`+0.77 mV`, `0.05%` of limit, reflecting the centred bare `tail`
            probe point).
          - `current_dac` (`gf180mcuD` / `sky130A`): `settling` worst
            `2.032 -> 2.032 ns` / `2.604 -> 2.604 ns` (max single-transition
            delta `+0.68 / +1.20 ns` against `500 ns` limit, `≤ 0.24%` of
            limit).
          - `folded_cascode_gf180mcuD`, `miller_ota` (both PDKs): settling time
            deltas `≤ 50 ps` (`0.10%` of `50 ns` limit).
          - `ota`, `ota_fast`, `ota_low_offset`, `preamp`, `voltage_divider`
            (with internal series nodes): all moves `≤ 0.01%` of limit (e.g.
            `ota_low_offset_gf180mcuD` `systematic_offset` `-83.8 nV`).
          - Bit-identical (`30` blocks): `buck_stage`, `buffer`, `inverter`,
            `inverter_x3`, `cdac`, `current_mirror` (all 12 variants),
            `mirror_bank`, `power_switch`, `rc_lowpass`, `voltage_divider` /
            `voltage_divider_procedural` (`sky130A`).

        - **Coupling-placement diagnostic values across all `23` symmetric
          blocks (post-step-21, non-gating):**

          | Block | Pairs | Worst internal `\|ΔR_cpl\|` (`C`, pair) | Worst port `\|ΔR_cpl\|` (`C`, pair) |
          | -- | -: | -- | -- |
          | `dac_comparator_gf180mcuD` | 445 | `0.0872 Ω` (`0.029 fF`, `XXC.M1.d`–`XXC.M10.d`) | `1.000 Ω` (`0.188 fF`, `vdd`–`XXC.M1.d`) |
          | `dac_comparator_sky130A` | 480 | `0.610 Ω` (`0.027 fF`, `XXC.M1.d`–`XXC.M10.d`) | `0.964 Ω` (`0.458 fF`, `vdd`–`XXC.M1.d`) |
          | `double_tail_gf180mcuD` | 209 | `0.0720 Ω` (`0.306 fF`, `tail1`–`clk`) | `1.464 Ω` (`1.43 fF`, `clkb`–`clk`) |
          | `double_tail_procedural_gf180mcuD` | 209 | `0.0720 Ω` (`0.251 fF`, `tail1`–`clk`) | `1.464 Ω` (`1.54 fF`, `clkb`–`clk`) |
          | `double_tail_procedural_sky130A` | 209 | `0.322 Ω` (`0.284 fF`, `tail1`–`clk`) | `0.594 Ω` (`1.44 fF`, `clkb`–`clk`) |
          | `double_tail_sky130A` | 209 | `0.322 Ω` (`0.289 fF`, `tail1`–`clk`) | `1.098 Ω` (`1.57 fF`, `vss`–`clk`) |
          | `folded_cascode_gf180mcuD` | 249 | `2.424 Ω` (`0.302 fF`, `bpc`–`bnc`) | `0.0315 Ω` (`0.128 fF`, `inn`–`bnc`) |
          | `miller_ota_gf180mcuD` | 32 | `0 Ω` (`1.8e-15 Ω`, `tail`–`vss`) | `0.0353 Ω` (`0.615 fF`, `inn`–`ibias`) |
          | `miller_ota_sky130A` | 36 | `0 Ω` (`1.4e-14 Ω`, `tail`–`ibias`) | `0.145 Ω` (`0.619 fF`, `inn`–`vss`) |
          | `mirror_bank_gf180mcuD` | 24 | — | `0.0138 Ω` (`120 fF`, `vss`–`ibias`) |
          | `mirror_bank_sky130A` | 24 | — | `0.00331 Ω` (`134 fF`, `vss`–`ibias`) |
          | `ota_fast_gf180mcuD` | 21 | `0 Ω` (`3.6e-14 Ω`, `tail`–`ibias`) | `0.331 Ω` (`0.029 fF`, `vdd`–`ibias`) |
          | `ota_fast_sky130A` | 21 | `0.000205 Ω` (`1.66 fF`, `tail`–`ibias`) | `0.425 Ω` (`0.148 fF`, `vdd`–`ibias`) |
          | `ota_gf180mcuD` | 20 | `0 Ω` (`1.8e-15 Ω`, `tail`–`vss`) | `1.814 Ω` (`0.088 fF`, `vdd`–`inn`) |
          | `ota_low_offset_gf180mcuD` | 21 | `9.59e-7 Ω` (`0.829 fF`, `tail`–`ibias`) | `0.268 Ω` (`0.056 fF`, `inn`–`ibias`) |
          | `ota_low_offset_sky130A` | 21 | `0.0113 Ω` (`1.01 fF`, `tail`–`ibias`) | `1.872 Ω` (`30.1 fF`, `inn`–`vss`) |
          | `ota_sky130A` | 21 | `0 Ω` (`2.8e-14 Ω`, `tail`–`ibias`) | `2.512 Ω` (`0.00022 fF`, `vdd`–`ibias`) |
          | `preamp_gf180mcuD` | 54 | `0.000978 Ω` (`3.0 fF`, `tail`–`ibias`) | `0.379 Ω` (`1.11 fF`, `outn`–`vss`) |
          | `resistor_preamp_sky130A` | 78 | `0.00423 Ω` (`2.75 fF`, `tail`–`ibias`) | `0.207 Ω` (`0.154 fF`, `inn`–`ibias`) |
          | `strongarm_four_tracks_gf180mcuD` | 176 | `0.0872 Ω` (`0.029 fF`, `M1.d`–`M10.d`) | `1.246 Ω` (`0.198 fF`, `vdd`–`M1.d`) |
          | `strongarm_four_tracks_sky130A` | 180 | `0.610 Ω` (`0.027 fF`, `M1.d`–`M10.d`) | `1.103 Ω` (`0.486 fF`, `vdd`–`M1.d`) |
          | `strongarm_gf180mcuD` | 176 | `0.0872 Ω` (`0.029 fF`, `M1.d`–`M10.d`) | `1.252 Ω` (`0.186 fF`, `vdd`–`M1.d`) |
          | `strongarm_sky130A` | 180 | `0.610 Ω` (`0.027 fF`, `M1.d`–`M10.d`) | `1.236 Ω` (`0.455 fF`, `vdd`–`M1.d`) |

          Every centered `tail` bus now sits at `0–0.011 Ω` (with `double_tail`
          `tail1` reduced `5.5×–7.5×` to `0.072–0.322 Ω`), while ported off-axis
          pin lumping (`0.03–2.51 Ω` on `vdd`, `vss`, `clkb`, `inn`) remains
          visibly surfaced in the report, table, and sign-off view. Adopted and
          recorded in
          [decisions/signoff.md](../../internal/decisions/signoff.md#extraction).

22. **An arithmetic error in a discarded iterate.** Step 4b's `fd_ota` `sky130A`
    post-layout pool failed on 50 of its first 71 decks in Ledare's solver
    kernel (`reported_error` in `ledare/toolbox/ngspice/solver/lib.rs`) because
    plain Newton's first iterate from 0 V overshot and overflowed SKY130's
    unclamped `res_high_po` polynomial (`pow` / `^` in `brhrpoly_0p35`),
    printing `Error: ... out of range for pow` / `^` and `    in line ...` to
    `stderr` even though `ASRCload` / `ASRCconvTest` returned `E_BADPARM`
    (preventing `NIiter` from accepting that iterate), ngspice discarded it and
    converged cleanly by dynamic gmin stepping to the same operating point as
    error-free solves, completed every analysis, and exited 0. The user chose
    patching ngspice over adding an exception to `reported_error` or clamping
    SKY130's model text.

    - *Patch (`third_party/ngspice/ifeval_discarded_errors.patch`):* adds a
      scoped deferral stack and fixed 2048-byte file-local static buffer in
      `src/spicelib/parser/ifeval.c` (declared in
      `src/include/ngspice/inpptree.h`) that buffers `E_PARMVAL` diagnostics
      from `PTeval` and `ASRCload` (`asrcload.c`) inside retryable Newton solves
      — `NIiter` (`niiter.c`), `CKTop` (`cktop.c`), `DCtran`'s per-timepoint
      retry loop (`dctran.c`), `DCtrCurv`'s continuation `NIiter` + fallback
      `CKTop`/`EVTop` (`dctrcurv.c`), and `EVTop`'s continuation `NIiter` +
      fallback `CKTop` (`evtop.c`) — discarding buffered errors whenever any
      deferred scope exits successfully (`!failed`, at any nesting depth) and
      flushing any remaining error to `stderr` (and honoring `ft_stricterror`)
      when failure reaches depth `0` (`CKTop` also flushes explicitly via
      `IFeval_defer_end(1); IFeval_defer_flush();` before
      `Error: The operating point could not be simulated successfully.` so
      nested callers avoid double-printing). Dropping on inner-scope success
      prevents an overflow from a recovered attempt (such as `DCtran` converging
      in `NIiter` after `dt /= 8` and then hitting `CKTtrunc` LTE `E_TIMESTEP`,
      or `DCtrCurv` + XSPICE `EVTop` solving `CKTop` cleanly and then failing
      `max_op_alternations`) from leaking onto an unrelated later failure; as an
      explicit trade-off, if plain Newton in `CKTop` overflows a B-source and
      one gmin step then converges, that plain-Newton error is dropped even if a
      later step fails with `E_ITERLIM`. `CKTdoJob` (`cktdojob.c`) and
      `ft_sigintr_cleanup` (`signal_handler.c`) reset deferral state across jobs
      and after signal `longjmp`s. Non-iterative `MODETRANOP && MODEUIC` (`.ic`
      in `tran ... uic`), post-convergence `MODEINITSMSIG` `CKTload`,
      `ASRCpzLoad`, `inp_evaluate_temper`, and `E_PANIC` are never deferred.
    - *Reproducer and regression tests:* standalone 5-element reproducer
      `third_party/ngspice/ifeval_discarded_errors_repro.cir` (no PDK,
      reproducing the `pow` overflow on unpatched ngspice 47 under both KLU and
      SPARSE 1.3) and `//third_party/ngspice:ifeval_discarded_errors_test`
      covering recovery across `CKTop`, `DCtran`, `DCtrCurv`, `EVTop`,
      redirected `op >& cap.log`, and `set strict_errorhandling`, recovered
      transient overflow discarded before an unrelated `CKTtrunc` LTE
      `Timestep too small` failure, plus preserved error reporting on
      unrecoverable OP, stepping-disabled OP, transient, DC sweep,
      `tran ... uic` `.ic`, and job-time `inp_evaluate_temper` failures, long
      instance-name truncation marking (`... [truncated]`), and multi-analysis
      deferral balance.
    - *Verification:* all `287 / 287` step-4b `fd_ota_sky130A_postlayout`
      requests (`175` ordinary + `112` mismatch) pass `solver/kernel` with `0`
      failures; both named decks (`04b52f10…` and `fd6c050f…`) drop from `16` to
      `0` `Error:` lines with `9/9` `.show` files bit-identical and `18/18`
      `.raw` files byte-identical to unpatched ngspice after stripping the run
      timestamp in their `Date:` header; `45 / 45` sampled healthy extracted
      post-layout decks across `12` pools / `8` blocks on both PDKs (including
      `voltage_divider`, `resistor_preamp`, `rc_lowpass`, and `miller_ota` on
      `sky130A`) produce bit-identical `session.binpb`, `.arrow`, and `.show`
      files, byte-identical `.raw` files after stripping their `Date:` header
      timestamp, and identical messages; and all four full post-layout Bazel
      specs (`voltage_divider` on both PDKs, `rc_lowpass` and `resistor_preamp`
      on `sky130A`) cache-hit downstream against `main`. Recorded in
      `ledare/toolbox/ngspice/docs/decisions.md`.

23. **KLU's ordering stable under card order, and fill-friendly.** Step 21's
    follow-up found that shuffling only the card order of `fd_ota`'s extracted
    netlists, an identical circuit, swung KLU's LU non-zeros 3.77 times on
    `gf180mcuD` (9,881–37,261 over 7 orderings) and up to 7.68 times on
    `sky130A`, where SPARSE held 9.4k and 49.4k, and that one layout's 1.72×
    slowdown under step 21 was mostly that lottery. The user chose to make KLU's
    ordering stable and fill-friendly on every PDK, without moving any extracted
    capacitance, rather than tighten step 21's tie tolerance (PR #383, parked).

    - *Where the order comes from.* ngspice numbers equations by each node's
      first appearance in the flattened deck, then device-internal nodes and
      source branches at setup, and hands KLU the matrix in that numbering; KLU
      runs a block triangular form (BTF) and then AMD, once per circuit. AMD's
      own tie-breaking moves the non-zeros by 1–3 % across orderings. The
      lottery is BTF's maximum transversal (`btf_maxtrans`), which matched
      columns in equation order, each to the first free row of its column, and
      searched augmenting paths depth first. A voltage source's branch, a
      controlled voltage source's, and a node that only sources and inductors
      touch have no diagonal entry; `fd_ota`'s switched-capacitor bench has five
      such nodes (`cm`, `diff`, `half`, `kickin`, `step`), whose columns took
      other sources' branch rows, and those sources' branch columns found
      augmenting paths of 55–576 equations through the extracted meshes,
      matching 663 of the 3,674 `sky130A` columns to a neighbour's row. KLU then
      pivoted on off-diagonal conductances, its pivot growth fell to about
      `1e-6`, and step 15's patch factored anew at `Common->tol = 0.5`, three to
      four times the non-zeros that AMD estimated. Which paths the transversal
      takes follows the numbering, so the card order.

    - *Candidates, measured* on `fd_ota` (main with PR #370's left-to-right
      layout) and 1–4 sampled post-layout decks of every other block, in scratch
      with an instrumented ngspice (7 card orderings for spread; child CPU of
      single processes for time):

      | Candidate | `fd_ota` `gf180mcuD` non-zeros (7 orderings) | `fd_ota` `sky130A` | CPU, 4 + 4 full decks | 102 other decks |
      | -- | -- | -- | -- | -- |
      | Today | 25.7k–38.7k (1.48–1.50×), all escalate | 229k–382k (1.40–1.67×), all escalate | 13.3 s, 248.9 s | — |
      | ngspice: BTF matches as an MNA preorder does (chosen) | 14.3k–14.5k (1.018×) | 77.5k–79.4k (1.019×) | 8.6 s, 53.2 s | 94 bit-identical, `fd_ota`'s 8 within `5.7e-9 V` |
      | ngspice: a diagonal on every node equation (the first version) | the same, to the bit | the same | 8.5 s, 53.2 s | 85 bit-identical, rest within `4.8e-6 V` |
      | Ledare: 0 F capacitor on each node without a diagonal | the first version's matrix and results | same | same | same |
      | ngspice: KLU without BTF | 14.5k–14.8k (1.018×) | 77.8k–79.7k (1.019×) | 8.5 s, 54.5 s | 3 bit-identical, within `8.5e-6 V`, up to 30 % more non-zeros |
      | Ledare: a sorted card order | 14.6k (one ordering) | 79.3k | — | — |
      | Ledare: reverse Cuthill–McKee order | 47.7k, escalates | 284k–299k, escalates | — | — |

      A sorted order happened to keep the transversal's paths short (6
      equations); reverse Cuthill–McKee lengthened one to 1,402. COLAMD gave
      205k–238k non-zeros on a `sky130A` matrix against AMD's 75k, and analysing
      twice to keep the smaller estimate can't see the defect, which is numeric
      (BTF's estimate of 103k hid a 391k factor).

    - *A first version, reworked.* PR #390 first gave every node equation a
      diagonal entry in `CKTsetup`, the user's first choice of 2026-12-09. A
      conceptual review disproved its guarantee, that a transversal whose nodes
      all have diagonals only swaps sources with their terminals: a floating
      VCVS `E1` from `a` to `b`, stacked on a grounded source `V2` at `a`, its
      control pin reached through a 20 by 20 mesh from `b`, still sends the
      search through the mesh when `a` is numbered first (`E1`'s branch takes
      row `a`, and `V2`'s branch column then searches from row `a` through `b`
      and the mesh to the control pin), 8,183–21,044 non-zeros against
      7,244–7,926 with `b` first, every node already having a diagonal. It also
      changed the matrix: `gshunt` and gmin stepping's diagonal gmin reached
      source-only nodes, a `.nodeset` or `.ic` on one took effect where KLU
      refused it, and an inductor's terminal and branch matched their zero DC
      diagonals rather than their ±1 twins. The user chose to fix the matching
      itself (2026-12-10).

    - *The patch.* `third_party/ngspice/klu_btf_mna_matching.patch` adds a
      `prematch` to `btf_maxtrans` in ngspice's bundled KLU, as SPARSE's
      `spMNA_Preorder` does for its own pivoting, by a heuristic that reads the
      pattern alone: each zero-diagonal column is matched with a free twin, a
      row `t` with entries at both `(t, c)` and `(c, t)`, as a 2-cycle, lone
      twins first and cascading (a grounded source takes its node, leaving a
      floating source stacked on it its other terminal); then each other free
      column with a diagonal entry with its diagonal; and only then augmenting
      paths, for the columns still free, which may move a column matched so far
      to another row, so the matching stays maximum when the search runs to
      completion. It takes time linear in the matrix's entries; its twin search
      counts toward BTF's work and a caller's `maxwork`, and reports a limit it
      spends as BTF's search does. It doesn't know which equations are branches:
      a CCCS feeding a VCVS's current into its control pin makes the pin look
      like a twin, a lossless transmission line's two branch equations pair with
      each other, and where a column has more than one free twin, card order can
      still choose. No matrix entry is added or changed, so `gshunt`, gmin
      stepping, `.nodeset` and `.ic` act as in stock KLU. Under `set ngdebug`,
      `SMPpreOrder` states how many columns the transversal put off their
      diagonal, how many of those are outside a swap and BTF's work, or the
      structural rank and the work where the matching is incomplete. Regressed
      by `//third_party/ngspice:klu_btf_mna_matching_test`, which holds that
      count at 0 and requires each transient to complete: an irregular RC mesh
      with the five source-only nodes, in its own and eight shuffled card
      orders, 20 columns off their diagonal (its ten sources' swaps) and
      non-zeros within 2 % (1,041–1,045; 1,220–1,679 without the patch, six
      orderings escalating); the floating VCVS, the same non-zeros with either
      terminal first across shuffles; a `.nodeset` and `gshunt` on a source-only
      node acting as in stock KLU; a current-feedback deck that only solves
      where augmenting paths move columns the pre-match matched; a
      rank-deficient deck stating its structural rank; an array of floating
      current probes whose BTF work grows linearly (8.0 times for 8 times the
      cells, at most 10); and `btf_maxtrans` at work limits that no deck can
      set, reporting a limit the pre-match spent. A second review found the
      first version of this pre-match quadratic on such an array (1.12 s of user
      CPU on 20,000 cells against 0.19 s without the patch, and 63.9 times the
      work for 8 times the cells); it now takes 0.20 s. A third found the
      pre-match could spend a caller's work limit without BTF reporting it, and
      a timed scaling test that other processes' load could fail; both are
      fixed.

    - *What moves.* Of the 102 sampled decks, 94 are bit-identical and
      `fd_ota`'s 8 move within `5.7e-9 V`. Of step 15's and step 20's
      pivot-growth decks, the 10 `strongarm_four_tracks` `sky130A` decks are
      bit-identical, and 12 pre-layout `fd_ota` decks move within `6.1e-10 V`,
      two `sky130A` escalations gone. Of every block's 121 spec reports, before
      and after layout, 115 are byte-identical; the 6 that move (`fd_ota` before
      layout, `ota_low_offset`'s four gradient reports) move by at most 3e-8 of
      a limit, with no pass or fail changed. `fd_ota`'s layout is on PR #370's
      branch, so its speedup above is from the probes.

The downstream charge pump is expected to drop its three fill violations when it
moves its Ledare pin. That is unverified until it does.

## Acceptance

- Every layout of one frame fills byte-identically, on both PDKs.
- In step 2's fixtures, each mirrored strip holds fill, and each of its mirrored
  parts is its own image under that part's transform; an unmirrored frame's fill
  is the last run's, with its neighbours' fill beside it; and the symmetry test
  passes on both PDKs with no known violation that the fill causes. The pull
  request gives each fixture's couplings on step 1's fill beside them.
- Step 3's comparisons hold each diagram to its script, and the feet's rule
  holds both.
- DRC passes on every fixture and block whose fill changed, on both PDKs.
- `fd_ota` passes DRC, LVS, its specs and its symmetry test on both PDKs, in
  both layouts, with no known violation that the fill causes.
- The Miller OTA passes its checks and specs.

## What it changes of the decisions

- layout_library.md, "A block carries its own fill, ...": the fill is mirrored
  per frame's strip in a layout of several frames. "`Cell.top_to_bottom` asks
  for fill mirrored across the drawn box's middle row ...": the strips' list
  beside the flag, and the count's comparison. "A placed block's fill gives way
  to the metal that its placers draw over it ...": a pruning run keeps each
  strip run's frame.
- routing.md, "Everything in a stick diagram is written out, ...": a pair in a
  frame among several gets its frame's fill mirrored; the sentence "the fill is
  mirrored top to bottom in a layout of one frame alone" goes; a whole-frame
  `mirror_y` in any frame asks for fill, so the expansion accepts it though its
  correspondence comes out empty (the front end's refusal stays); in a layout of
  several frames, the drawing refuses such a frame where nothing establishes its
  axis or its sources disagree; a whole-frame `mirror_x` asks for its frame's
  fill mirrored left to right.
- routing.md, procedural layouts: `top_to_bottom` of frames is no longer refused
  but stated on the frame, with `axis` naming its source. "A row of capacitor
  units is a script's word, `capacitor_units`, which no diagram writes yet;
  ...": its trigger is met, and a diagram writes it too, its feet joined by a
  track on the legs' side.
- routing.md, "A passive row's terminals are landed on from their own metal up,
  anywhere within it; ...": a row of units' feet are left by a stub to a via
  beyond the bound, taken by a wire of a track in the channel on the legs' side,
  the one wire of the row's own frame that takes a passive row's terminals. The
  wires' and channels' sections, and the orders' ("What the order binds"), gain
  the per-foot order of the bound and the via.
- capacitor_pairs.md's "Left for later" item, `capacitor_units` as a word of
  Stick's, is done.
- routing.md, "A subcell's part is a cut of its block's circuit, ...", its
  bullet "A capacitor drawn in part": a diagram's parts count a capacitor's
  units drawn in part and the pairs that they picture, as a script's do, and the
  entry on rows of capacitor units drops their refusal in a diagram with
  subcells, refusing a subcell's statement that makes two rows of units images
  instead (step 6); rows.md's entries on a subcell's pictured pairs and its own
  count of units name a diagram's subcell beside a script's.
- signoff.md, "A layout whose top cell's fill is mirrored across its drawn box's
  middle row ...": the count's comparison, and the frames that
  fill_mirrored.proto and the line name.
- The docs: layout.md's [Fill](../../layout.md#fill) and its paragraph on pairs
  in frames side by side, which keeps `exclude_fill` for GF180MCU's merged
  exclusions but no longer for the fill's symmetry, and its rows of capacitor
  units; stick_format.md's symmetry statements, its subcells' axis, its passive
  rows, halves, wires and channels, what the order binds, and `exclude_fill`;
  procedural_layouts.md's `top_to_bottom` and rows of capacitor units; and the
  coverage tables.
- layout_library.md, "Resistors are drawn in rows with a substrate tap ...": a
  row of resistors requires `tap = "down" | "up"` (no default), drawing `"up"`
  by inverting `flipped` on upright units and reflecting the canonical `"down"`
  drawing across y = 0, and drawing paired resistor rows from their partner's
  image (`passives::resistors_as_image`).
- rows.md, "A row's axis mirrors the schematic's pairs.": `DeclaredFrame.images`
  holds pairs of resistor rows beside rows of a capacitor and of capacitor
  units; `check_images` holds them to mirror images in their netted shapes and
  resistor body layer; and `turned` holds top-to-bottom resistor pairs to
  mirrored ends (upright top with bottom; quarter-turned left with left under
  `mirror_y` and left with right under `half_turn`) and mirrored body nets.
- routing.md, Stick passive rows and symmetry statements (step 8):
  `resistors(..., tap = "down" | "up")` requires `tap` (with no default, as
  `sd`, `contacts`, and `legs` do) and places its `body` rail above or below its
  row in the frame's lines and bands; a `mirror_y` (or `half_turn` without
  `about`) pairing two resistor rows always makes them each other's images with
  opposite `tap` sides; paired resistor rows establish a `mirror_y` frame's axis
  height beside capacitor row pairs; and procedural scripts' `resistors` and
  `images` share the same required `tap` option and resistor-pair rules.
- routing.md, subcells (step 9): a subcell's `Part` carries top-to-bottom
  symmetry (`top_to_bottom` and `top_to_bottom_devices`) distinct from its
  vertical `axis`, complementing step 7's drawn `Geometry.twice_axis_y` and
  lifting capacitor_pairs.md's refusal of top-to-bottom passive pairs inside a
  whole-frame `mirror_y` subcell. stick_format.md ("Passive rows", "Subcells"),
  procedural_layouts.md ("Rows", "Subcells"), and layout.md document required
  `tap`, top-to-bottom resistor rows, and `mirror_y`-only subcells.
- routing.md, Stick symmetry and `unordered`: a new decision adds
  `mirror_y(columns = {a: b})` to pair two distinct columns at one x while
  unwritten columns stay their own images, refusing `{c: c}` and bound-order
  conflicts, enabling `over_parts` and an unpaired-column hint for `mirror_y`,
  and extending `ends_as_placed` for paired columns' band ends; "A column's
  `unordered` names the bands..." updates its Symmetry bullet so distinct paired
  columns of `mirror_y` follow `unordered_alike` when the partner column reaches
  the image band, while single self-image columns keep today's exemption.
  stick_format.md updates Symmetry, its listed-points section and "Each variant
  checks".
- rows.md and routing.md (step 11): frames side by side can align vertically at
  single-row anchors — rails of distinct nets, single-subcell `cells` rows
  (`Geometry.twice_axis_y`), or self-image passive rows (`DeclaredFrame.images`
  with `a == b`) — directly in `Declarations.align` / `placed::Align::Named`
  when all frames share one level, or via a single-row alignment link tree
  (`Declarations.align_links`, `placed::Align::Links`) when mixed with
  `"top"`/`"bottom"` or rail straps for unmirrored frames, preserved through
  `row_places.rs`, `least_gaps.rs`, `graph_rows.rs`, `centroids.rs`, and
  `place_again`. Stick adds `align_axes(*items)` (taking `Frame` and `Rail`
  references) in `layout(statements = [...])`, procedural `place_rows` widens
  `align = (...)` to accept single-subcell `cells` rows and self-image passive
  rows beside rails, and `stick_format.md`, `layout.md`, and
  `procedural_layouts.md` document cutting a top-to-bottom mirrored block into
  subcells side by side aligned at their axes.
- signoff.md, "A device at a row's outer end whose source is on its body is held
  to a tap butted there, ..." (step 12): `butted_taps` partitions the cell's own
  fingers (including flattened subcells) within each drawing scope by that
  drawing's recorded transistor rows (filtering planned fingers by device and
  direction before spatial matching, resolving same-scope overlaps by row plan,
  and recording unresolved ambiguity with sorted record boxes as a `butted_taps`
  error where checked while skipping row measurement when unchecked), falls back
  to connected diffusion from the scope's drawn `"diff"` shapes for unrecorded
  fingers (accepting only one clean row per diffusion component and reporting
  ambiguity on branched components), holds every frame's rows' outer ends
  (including interior ends facing frame gaps), and follows connected diffusion
  within the row through any connected outer dummies while keeping the live
  device as the finding's owner.
- routing.md, Stick written orders (step 13): a column declared in frame `f`
  whose landings are all in other frames falls back to full-frame span
  `(-1, lines[f].len())` in `f` for `Bound::End`, `Bound::Columns`, `clear`, and
  `left_of` wherever heights remain unresolved after authored vertical relations
  (`above` and horizontal wire/strap run membership), while two such columns
  whose landings lie solely in one shared foreign frame compare by their spans
  and metal in that frame; `most_gap` stays on proven `span_in_frame` spans (in
  the shared foreign frame when both columns land solely there, else in `f`);
  `left_of` checks bound relations and run membership including foreign via
  endpoints; `shield` evaluates a foreign-only signal column landing solely in
  one neighbouring frame across that frame's heights while still checking any
  in-between metal whose height can't be ruled out; and the expansion's
  `column_metal_in`, `facing_on`, and `end_items` carry matching spans so
  `columns`, `left_end`, `right_end`, and `withins` emit for every foreign-only
  column. `stick_format.md` ("What the order binds", "Each variant checks")
  documents the same rules.
- routing.md, "A native access's lane metal filter and lane bounds keep its
  terminal's layer's drawn space, ..." and "A native row's bound stands for the
  row's own layers" / "An order may name the layers it separates, ..." (step
  14): `lane_metal` and `lane_bounds` take `drawn_space(&terminal.layer)`
  (removing `default_space` from `Lanes` / `OwnedLanes`, Candidate A),
  layerless-object orders in `order_gap` and `order_differences` use per-layer
  spacing (`order.layers` when scoped, and the largest drawn space across the
  layered item's selected footprints when unscoped; Option 1),
  `OrderSpaces.default_space` applies solely to unscoped `(None, None)` orders
  between two layerless objects, and `lowering.md` updates its order rules to
  match.
- netlists_and_simulation.md, "The Python's files' hashes hold on x86 ..." (step
  14): sixth historical re-recording for `ota` and `double_tail` extracted
  `symmetry` readings on both PDKs after their layouts moved.
- `ledare/toolbox/ngspice/docs/decisions.md` (step 15): adopts the KLU
  `klu_rgrowth` re-factorization patch (`klu_refactor_rgrowth.patch`) that the
  metered-transient entry had kept open for when a deck showed the defect, with
  `fd_ota`'s post-layout evidence and the threshold and tolerance-ladder
  measurements.
- `signoff.md`, `specs.md`, `blocks.md` and
  [bench_format.md](../../bench_format.md) (step 18): qualifies `signoff.md`'s
  "Post-layout specs run the same spec on the extracted netlist" so a test may
  declare
  `after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")` for
  a strict non-empty post-layout subset of its pre-layout conditions and/or
  reduced Monte Carlo sample count (`2 <= N <` pre-layout count), validated on
  both pre- and post-layout checks and recorded in
  `SpecReport.postlayout_subsets` so every report, table and view states the
  omitted coverage while keeping `Spec` rated `OK` with a `Resting` clause
  (`POSTLAYOUT_SUBSET`) and the block finished; leaves `miller_ota`'s full
  225-condition decision unchanged and records the `over`/`per` preservation
  rule for [spec_reductions.md](spec_reductions.md).
- routing.md, Stick symmetry and column facing (step 19): `expansion/orders.rs`
  (`facing_on`) compares columns that meet only at pins of one `Def::Cells` row
  by their placed pin y-ranges (extended along each run's vertical direction),
  so top and bottom pins at strictly disjoint heights do not face each other or
  conflict with `mirror_y(columns = {a: b})`, while overlapping or touching pin
  ranges are still ordered and refused; `frontend/checks.rs` defers pairs whose
  overlap meets only at bracketed `Def::Cells` pin landings (without passing
  strictly through the row) to expansion while keeping `Bound::Columns`.
  `stick_format.md` updates "What the order binds" and "Each variant checks".
- signoff.md, "Each net keeps the capacitance Magic extracts for it, spread over
  its resistor network.", "A net that wire resistance splits has a node with its
  name.", and "The symmetry report and sign-off table diagnose
  coupling-placement asymmetry across mirrored terminals" (step 21):
  `coupling_center.rs` moves single-attachment inter-net and floating-fill
  coupling on port-less multi-node resistive nets to the
  device-terminal-weighted electrical 1-median (1 % near-tie split) between
  `small_resistors::fold` and `floating::eliminate` while keeping ported nets
  lumped for now; `named.rs` breaks near-tied maximum capacitances within
  `1e-12` deterministically by lexicographic node name; and the symmetry report,
  `layout_reading::summary`, and sign-off table/view add a non-gating
  `Coupling placement` (`Family::COUPLING_PLACEMENT`, `Rating::NOTE`) diagnostic
  across mirrored terminals.
- `ledare/toolbox/ngspice/docs/decisions.md` (step 22): adds
  `third_party/ngspice/ifeval_discarded_errors.patch` so ngspice defers B-source
  `E_PARMVAL` arithmetic range errors during retryable Newton solves, discarding
  them on convergence and flushing them on failure while leaving non-iterative
  and non-Newton evaluations immediate.
- `ledare/toolbox/ngspice/docs/decisions.md` (step 23): adds "KLU's block
  triangular form matches a circuit matrix's columns as an MNA preorder does,
  ...", carrying `third_party/ngspice/klu_btf_mna_matching.patch`, with the
  rejected alternatives, the node-diagonal patch among them.

It doesn't reopen the rejection of fill mirrored across the middle for every
mirrored block, which cost the DAC comparator all its own fill on gf180mcuD and
the sky130A blocks 20 % to 100 % of their metal fill by layer: a strip is
mirrored top to bottom only where its frame's statement turns the whole frame
over, as one frame is today.

## Risks

- **Generator runs.** A layout of `n` mirrored frames runs the generator up to
  `3n + 1` times instead of twice. Step 1 measures the fill action's time. If it
  matters, parts that don't interact can share a run.
- **Squares at inner edges.** Each inner strip edge costs half a space of fill
  on each side. Step 2's fixtures report each strip's squares against the
  generator's own.
- **A statement that the drawing doesn't bear out drops squares**, as today in
  one frame, now in frames among several too. The count shows the cost for top
  to bottom. Left to right the cost is what the first frame pays today.
- **Fill moves extraction.** Every layout of several frames with a mirrored
  frame changes its fill, its extraction and its post-layout results: in Ledare,
  step 2's fixtures, `beside` and the Miller OTA. The Miller OTA's other frames
  hold no pair, but its first frame's band now ends at a seam in the gap to
  `second`, and a generator run's frame and the images beside it set its
  lattice, so its fill can move away from that edge too. Step 2 measures it and
  re-runs its specs. Downstream users re-run theirs.
- **The block's shared axis.** Before step 11, frames aligned at rails on their
  axes only where the rails shared one net and could be strapped, and frames
  holding only subcells had no rail on the axis to strap. Step 11 removes both
  limits through `align_axes` / `Align::Links` for single-row placement-time
  axis sources (rails of any net, subcells' `Geometry.twice_axis_y`, and
  self-image passive rows). Frames whose axis comes only from a correspondence
  or from a pair of passive rows without a middle rail still need a rail on the
  axis or a subcell wrapper, and aligned axes must share grid parity modulo
  `2 * tech.grid()`.
- **The feet's rules in two places.** The expansion writes what a script writes
  by hand, so the rules for a foot's stub, via and order must agree between the
  two. Step 3 moves the host's check of a foot (procedural/feet.rs) to the
  graph, where it holds both, and its comparisons hold a diagram to a script of
  the same rows.
- **A post-layout subset can miss a failure (step 18).** Parasitic RC shifts,
  coupling or layout asymmetry can cause a transient to fail or ring at an
  omitted intermediate corner even when pre-layout passed all 225 conditions and
  post-layout passed nominal plus extreme corners. Keeping fast post-layout AC
  and OP tests (`frequency_response`, `output_swing`) at 100% coverage mitigates
  linear stability blind spots on `fd_ota`, and surfacing the exact subset count
  and `why` on every spec summary, qualification table, sign-off line and
  verification view ensures reduced coverage is never mistaken for a full-grid
  pass. For Monte Carlo tests, reducing `samples` widens Ledare's 95% confidence
  bounds (making borderline blocks harder to pass) rather than loosening them.

## The user's decisions

Of 2026-12-06:

1. **The general case, not the charge pump's.** "I care a lot more about the
   general case than this block in particular." The fix is for every layout of
   frames side by side, so the report's narrower rule isn't taken
   ([Not chosen](#not-chosen)).
2. **No sign-off note as a first step.** "I'm not convinced this is worth it if
   we're going to actually fix it immediately after."
3. **A new block exercises it**, as Ledare's own blocks never meet the limit.
   `fd_ota` was proposed and accepted: "a nice and interesting choice".
4. **Stick gains `capacitor_units`** rather than the left-to-right layout
   becoming a script: the missing word is "more like a reason to make .stk
   support this case than to use a procedural layout".
5. **Both of `fd_ota`'s layouts are stick diagrams**, one top to bottom and one
   left to right, rather than one layout and fixtures for the other direction.
6. **No guessed axis height.** A frame among several is mirrored top to bottom
   about a height that its correspondence, its capacitor row images or a
   self-image rail establishes, all agreeing; a script's frame names its rail or
   correspondence, or takes its `images`; and the frame is refused otherwise
   ([A frame's axis height](#a-frames-axis-height)).
7. **A whole-frame `mirror_x` qualifies a frame for left-right mirrored fill**,
   beside a pair that the pairs check finds about its axis
   ([A strip's mirrors](#a-strips-mirrors)). A layout of one frame keeps today's
   rule, mirrored about x = 0 wherever the module declares pairs.

Of 2026-12-07:

08. **The two diagnosability problems are fixed in this proposal** (step 5): "I
    think doing them as part of this is worth it".
09. **Step 4b tries a simpler diagram first.** If frames side by side of its
    size still don't fit the lowering, the user chooses the framework fix from
    the measurements.
10. **Resistor rows as top-to-bottom images are approved in principle** to
    unblock step 4a, and held until step 4b shows whether such a layout fits the
    lowering.
11. **Two points are left to discuss with the user** when the steps are done
    ([Open, to discuss](#open-to-discuss)).
12. **Subcells hold rows of capacitor units** (step 6), whatever any one block
    needs: "It doesn't take much to convince me that adding this feature to
    subcells is worth it. It's already something that I'd be inclined to do even
    if nobody had run into the issue."
13. **Frames side by side place rows of cells in this proposal** (step 7): "I
    lean adding it to this proposal because I intend to do it as part of its
    implementation". Its design was worked through with the user first.
14. **Spacing against cells reuses the existing code** for blocks and cells side
    by side, "so we don't have duplicate implementation", merging per layer only
    where measured to cost.
15. **A subcell's own top-to-bottom axis is an axis source**, carried in its
    cell (option A of the four drawn for the user: the parent pairing the
    subcell's pins, cutting the subcell in two about a rail, and leaving the
    strip unmirrored were the others), and a parent states that it relies on it.
16. **The lowering's scale for frames side by side is complementary**, not an
    alternative: worth doing if possible, after step 4b's measurements.
17. **Both layouts of `fd_ota` are drawn with a subcell per frame**, as step
    4b's simpler flat diagram exceeded the lowering's limits too. Resistor rows
    as top-to-bottom images are released to unblock step 4a, and the lowering's
    scale stays left for later.
18. **Stick's `align_axes(...)` takes frames and rails, with no shorthand**
    (step 11): one spelling, with no `layout(align = "axis")`.
19. **Axis-alignment anchors are single-row only** (step 11): a rail, a
    subcell's recorded axis, or a self-image passive row; two-row passive
    midpoints (`a != b`) are left for later and refused with a rail or subcell
    remedy.
20. **Procedural scripts widen `place_rows(..., align = (...))` only** (step
    11): one mechanism, with no `align = "axis"` or `align_axes = [...]`.

Of 2026-12-08:

21. **ngspice's KLU refactors anew where pivots grow** (step 15): carry the
    `klu_rgrowth` re-factorization patch that
    `ledare/toolbox/ngspice/docs/decisions.md` had kept open for when a deck
    showed the defect, after `fd_ota`'s post-layout transients stalled on
    `gf180mcuD` and aborted on `sky130A`.
22. **Drop per-test transient solver selection (step 17) and keep post-layout
    subsets (step 18):** step 16's measurements showed that Magic's pruning plus
    the tuned KLU steps make KLU faster than SPARSE for `fd_ota` (about 43 s
    against 68 s per deck), so a per-test solver choice isn't needed
    ([Not chosen](#not-chosen)); running all 900 extracted `slewing` and
    `common_mode_loop` transients on `sky130A` still takes ~10.8 CPU-hours, so
    step 18 stays.
23. **One `after_layout(...)` on `test(...)` in `.spec`, with optional `pdks`
    filter** (step 18, option 18-S1):
    `after_layout = after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`
    for post-layout subsets. The optional `pdks` filter (e.g.
    `pdks = ["sky130A"]`) lets `gf180mcuD` keep all conditions. Orchestrator's
    choice for `samples`: `after_layout(samples = N)` requires `2 <= N <` the
    pre-layout count, leaving complete post-layout Monte Carlo omission
    (`samples = 0`) for later ([Left for later](#left-for-later)).
24. **Sign-off rates a post-layout subset `OK`, noting it** (step 18, policy
    18-P1): a `Resting` clause (`POSTLAYOUT_SUBSET`) such as
    `"after layout, 25 of 225 conditions"`, `25/225` in the qualification
    tables, and the block stays finished.
25. **`fd_ota`'s post-layout subset is 25 conditions on `sky130A`** (step 18):
    nominal plus skewed extreme PVT and passive corners including `hl`/`lh` for
    `slewing` and `common_mode_loop` on `sky130A`, applied in step 4b's PR
    rather than step 18's framework PR.
26. **Port-less electrical-centre coupling placement with single-attachment
    guard** (step 21): adopt Option C2 in Rust (`ledare/toolbox/extraction/`)
    between `small_resistors::fold` and `floating::eliminate`, moving inter-net
    and floating-fill coupling on port-less multi-node resistive nets to their
    electrical 1-median (splitting `~1%` near-ties equally), guarded to act only
    when all non-substrate coupling sits on one subnode, with weighting chosen
    by measurement (`device-terminal multiplicity` beat `pre-fill C_sub`),
    capacitance conserved per net pair to the printed precision, and
    deterministic `named.rs` tie-breaking; ports stay lumped for now (bounded
    hubs `k ≤ 2–4` left for later).
27. **Non-gating coupling-placement diagnostic in symmetry and sign-off
    table/view** (step 21): add resistance-weighted
    `Σ (C_ab / C_tot) · R_eff(a, t)` compared between mirrored terminals `t` and
    `t'`, reported in the symmetry report and sign-off table/view
    (`Rating::NOTE`) with no pass/fail gating yet so asymmetric lumping stays
    visible on both port-less nets and off-axis ports.
28. **Candidate A + Option 1 for native access lane and layerless-object order
    spacing, landed in its own pull request** (step 14): `lane_metal` and
    `lane_bounds` read `drawn_space(&terminal.layer)` (Candidate A), and
    layerless-object orders in `order_gap` and `order_differences` use per-layer
    spacing against layered items (Option 1), retaining
    `OrderSpaces.default_space` solely for unscoped `(None, None)` orders
    between two layerless objects; landed on its own branch from `origin/main`
    so step 13 isn't held while moved blocks rerun downstream.
29. **Patch ngspice to defer discarded-iterate arithmetic errors** (step 22):
    carry `third_party/ngspice/ifeval_discarded_errors.patch` rather than adding
    an exception to `solver/lib.rs`'s `reported_error` or clamping SKY130's
    `res_high_po` polynomial in Ledare's copy of the PDK models.

Of 2026-12-09:

30. **KLU's BTF matches a circuit matrix's columns as an MNA preorder does**
    (step 23, 2026-12-10): carry
    `third_party/ngspice/klu_btf_mna_matching.patch`, which fixes BTF's matching
    in ngspice's bundled KLU and leaves the circuit matrix as it is, rather than
    PR #390's first version, which gave every node equation a diagonal entry (a
    floating VCVS disproved its guarantee, and it changed `gshunt`, `.nodeset`,
    `.ic` and gmin stepping on source-only nodes), a 0 F capacitor that Ledare's
    netlister writes, KLU without BTF, or a card order that Ledare writes; and
    park tightening step 21's tie tolerance (PR #383).

Of 2026-12-10:

31. **#383 is closed.** It tightened step 21's coupling-centre tie tolerance to
    0.1 %. Step 23 fixes KLU's ordering instead, without moving capacitance, so
    the tie tolerance stays at 1 %.
32. **Step 23 was reworked.** Its first version added a zero diagonal to every
    node equation. The user rejected it after a conceptual review: it mutated
    the matrix, so that `gshunt` and gmin stepping reached nodes that only
    sources touch, a `.nodeset` or `.ic` on one took effect where KLU refused
    it, and an inductor's terminal and branch matched their zero diagonals; and
    a floating VCVS was a counterexample that kept the card-order lottery. The
    MNA-aware matching of BTF that merged replaced it.
33. **A loop closed inside a block gets a proposal of its own**, PR #402
    (`docs/proposals/done/loops_inside_blocks.md`, not on main when this
    proposal closed), which measures it by Tian's method, with the break named
    as a device terminal.
34. **The switch model's simplification is recorded, not made.** The switch's
    control's resistor and source stand first in their module as a mitigation of
    KLU's maximum matching in card order, which step 23's MNA-aware matching
    (`klu_btf_mna_matching.patch`) now removes. So the placement could be
    simplified later, and the control's cards perhaps returned to the step-2
    VCVS card, measured on more than Linux, as the original failures depended on
    the machine's arithmetic (`ledare/toolbox/ngspice/docs/decisions.md`, the
    switch's entry, and [Left for later](#left-for-later)).

## Open, to discuss

Nothing is open. A loop closed inside a block, such as `fd_ota`'s CMFB loop,
which `LoopGain` can't measure, gets a proposal of its own, PR #402
(`docs/proposals/done/loops_inside_blocks.md`), by Tian's method, with the break
named as a device terminal (the user's decision 33). The other point once listed
here, an arithmetic error in a discarded iterate, became step 22.

## Not chosen

- **The report's rule**, the whole cell mirrored top to bottom where every frame
  is mirrored about one height. A single frame without a statement, such as the
  charge pump's own logic frame, turns it off; it does nothing for left-right
  pairs in frames after the first; and it needs the box's middle row to stand on
  the frames' shared axis.
- **An explicit cell-wide request for several frames.** It mirrors unmirrored
  frames too and loses their fill, the rejected cost in small, and it still
  gives the cell one axis each way. The author must also know to ask.
- **A sign-off note naming frames whose pairs' fill isn't mirrored**, as a first
  step. The user preferred the fix itself.
- **Strips of the frames' envelopes alone.** End columns and tracks past the
  rows would lose their mirror.
- **The middle of a frame's rows as the axis where nothing pairs.** It is
  usually right, but nothing checks it, and a wrong axis fails the symmetry test
  with no hint of the cause.
- **Every frame of a module with pairs mirrored left to right about its own x =
  0**, as a layout of one frame is. A frame with no pair and no stated symmetry,
  such as a bias frame, would only lose squares.
- **One record for every layout, the flag reserved.** A layout of one frame as a
  single strip would change nothing it fills, but every cell record and test
  that reads the flag would move for no difference in the fill.
- **A procedural layout for the left-to-right layout.** It would draw the block
  without the missing word, and so leave the rough edge that a user meets: a
  diagram that needs a left-right capacitor pair must become a script.
- **The feet joined by straps**, as other passive rows' terminals are. A strap
  stands at its terminals' height, within the row's bound, where the plates'
  space keeps metal off; a foot needs its via beyond the bound, which a track in
  the channel gives.
- **`exclude_fill` over wiring and transistor rows.** It isn't fill-symmetric,
  only fill-free, and GF180MCU asks for minimal NDMY over active transistors.
- **`within` bands and `half_turn` statements marking their bands' fill now.**
  Most one-frame blocks with pairs use `half_turn(within = ...)` (the StrongARM,
  the preamplifiers, the folded cascode, the double tail, the low-offset OTA),
  so their fill and results would all move, with the cost that the "every
  mirrored block" rejection measured. That needs its own measurement.
- **Deriving a resistor row's tap side from `mirror_y` or `images`.** Stick's
  `resolve.rs` puts a resistor row's `body` rail into `frame.rows` as its own
  band, so `symmetry.rs::line_images` needs the `body` rail on its physical side
  before it can reverse the bands to pair the rows (with both taps below,
  `line_images` pairs the upper resistor row with the lower row's `body` rail).
  Silently flipping a row from a later statement also violates "everything in a
  stick diagram is written out", breaks parity with `row`'s `sd`, `capacitors`'
  `contacts`, and `capacitor_units`' `legs` (which symmetry statements check
  rather than mutate), can't distinguish taps facing inward toward the axis from
  taps facing outward, can't place a tap above in a frame without `mirror_y`,
  and doesn't fit procedural scripts where `resistors(...)` is declared before
  `frame(..., images = ...)`.
- **Swapping positional arguments (`resistors(body, pattern)`) or splitting the
  tap into a separate `rail(...)` row.** Swapping positional arguments has no
  counterpart in scripts (which pass no `body` to `resistors`), can't take a
  formula, and breaks every other row's `pattern`-first order. Splitting the tap
  out breaks layout_library.md's rule that a resistor row brings its own tap
  with `pplus` bridged inside `passives::resistors` at `tap_space_nm` and
  guarantees the body net is tied.
- **Turning a whole resistor row 180° instead of moving its tap.** A row's
  `turned` turns individual resistors (a serpentine chain flips one unit without
  reversing the row). Rotating a whole row 180° would also reverse left-to-right
  order and swap 90° with 270°, conflating `half_turn` with `mirror_y`.
- **A default of `"down"` for `resistors`' `tap`.** Everything in a stick
  diagram is written out, and neither side is the natural one once taps can go
  either way, matching `row`'s `sd`, `capacitors`' `contacts`, and
  `capacitor_units`' `legs`. Existing diagrams and scripts add `tap = "down"`,
  and a missing `tap` says what to write.
- **Crediting a `mirror_y` frame's transistor rows in `check_pairs_for` (or
  scoping `axis` per frame) instead of top-to-bottom resistor row images.**
  Crediting transistor rows under `mirror_y` was already rejected in rows.md
  ("The rows' pairs are completed into a symmetry") and is strictly more complex
  than reflecting `passives::resistors`: either it trusts `mirror_y` without
  checking transistor-row placement geometry, or it adds a top-to-bottom
  `mos::Row` mirror check that breaks existing `mirror_y` blocks. Scoping `axis`
  per frame in `layout/rows/inputs.rs` would be small in code, but still leaves
  `RZa | RZb` standing side by side in a top-to-bottom layout (breaking signal
  routing symmetry from top/bottom inputs and mirroring that frame's fill left
  to right instead of sharing the horizontal axis), doesn't work when resistors
  sit in a `mirror_y` subcell (whose own `|` row still has its tap below and
  can't be mirrored top to bottom), and leaves the Stick gap unfixed.
- **Adding `tap = "up"` and top-to-bottom images to `diodes(...)` now.** No
  block pairs diodes, `diodes` takes neither `|` nor `turned`, and diodes have
  polarized junctions requiring a `plates`-like polarity check and fixtures for
  both ring-tap (`sky130A`) and well-tap (`gf180mcuD`) diodes. Reserving the
  same `tap = "down" | "up"` keyword leaves it clean to add when needed.
- **Status quo for `mirror_y`, using `most_gap(a, b, 0)` per column pair.** It
  costs one statement per pair (five in one downstream block, seven in another),
  states an x-proximity bound rather than mirror symmetry, does not mirror y or
  join the columns' vias into one mirror group or shared open-order symmetry,
  and leaves every column point listed as unpaired in `stick_check`.
- **Documenting the bracket form (`[contacts(...), col]`) alone.** That only
  pairs a column standing directly on a single contact; it fails where a column
  stands beside contacts, between two contacts, on a rail or strap, or at an
  edge without a single contact, and still leaves the column point listed as
  unpaired by the front end.
- **Requiring every column under `mirror_y` to be listed in `columns`**, as
  `mirror_x` and `half_turn` do. `mirror_y` preserves x, so a vertical column
  spanning the axis is naturally its own image; requiring it to be listed would
  break every existing `mirror_y` diagram and force every spanning trunk to be
  written `{vss: vss}`.
- **Accepting `{c: c}` on `mirror_y` as a no-op.** Every unwritten column under
  `mirror_y` is already its own image, and `mirror_y` has no vertical axis;
  accepting `{c: c}` would silently do nothing where an author expected
  `mirror_x(columns = {c: c})` to pin `c` to x = 0.
- **Keeping distinct `mirror_y(columns = {a: b})` pairs exempt from
  `unordered_alike`, or refusing differing band sides in `resolve`.** Keeping
  distinct pairs exempt lets the partner column's bound order against the image
  band silently defeat `a`'s `unordered` on equal-width image bands; refusing
  differing sides of distinct bands in `resolve` would falsely reject legal
  unequal-width bands because `resolve` knows no band widths, so expansion's
  `ends_as_placed` judges them on the placed rows instead.
- **Per-layout `layout(align = "axis")` shorthand in Stick (step 11).** As the
  sole syntax it fails mixed layouts with unmirrored frames (`fd_ota`'s `bias`,
  the downstream comparator's unpaired frame) unless it silently defaults them
  to `"top"` or `"bottom"`, violating Ledare's explicit-alignment rule ("none is
  the natural one"). As a shorthand beside `align_axes(...)` it adds a second
  spelling that has to be rewritten as soon as an unmirrored frame is added;
  Stick keeps one spelling, `align_axes(...)` (decision 18).
- **`align = "axis"` and `align_axes = [...]` in procedural scripts (step 11).**
  `place_rows` already has one mechanism for per-frame vertical alignment, the
  row-name tuple `align = (r_0, r_1, ...)`. Adding `align = "axis"` or a
  separate `align_axes` keyword would duplicate it; widening the tuple entries
  to accept single-subcell `cells` rows and self-image passive rows beside rails
  keeps one mechanism (decision 20).
- **Per-frame `align = ...` on `frame(...)` (step 11).** Alignment is a relation
  between frames, not a property of one frame. Putting `"top"` on one frame and
  `"bottom"` on another has no clear meaning without a layout-level rule saying
  what each aligns against, splits vertical alignment across two places
  (`layout` and `frame` in Stick; `place_rows` and `frame` in scripts), and
  allows meaningless alignment on a single-frame layout.
- **A positional list or dict in Stick's `layout(align = ...)` (step 11).** A
  positional list `align = [...]` breaks with Stick's conditional frames
  (`frame(..., when = ...)`), whose count varies by variant (as in
  `miller_ota.stk`); a dict `{frame: ...}` has no per-entry `when`, breaks
  Stick's convention that dicts only pair items of one kind (`nets`, `columns`),
  and still allows contradictory `"top"` and `"bottom"` entries.
- **Special string keywords `"top"`, `"bottom"`, or `"axis"` inside procedural
  `place_rows(..., align = (...))` tuples (step 11).** Layouts regularly name
  their top and bottom rails `"top"` and `"bottom"` (as in
  `frames_mirror_y.stk.star`); interpreting those strings as frame edges inside
  a row-name tuple would collide with existing rail names. Keeping strings in
  `align = (...)` strictly row names avoids all collisions.
- **Aligning frames only in the lowering, without `place_frames` (step 11).**
  `place_frames` computes cross-frame DRC clearances at the frames' initial
  heights, expansion reads placed coordinates before lowering, layouts with
  pinned gaps (`stick_pin`) have no free row movement, `centroids` runs before
  lowering, and `draw/lowering.rs::place_again` re-calls `place_frames` and
  requires its offsets to match the lowering's `$row.<name>` ("decided is
  drawn"). Lowering-only alignment would break all five; acting in
  `place_frames` and preserving the alignment links in lowering and
  `place_again` keeps them consistent and cleanly bounds which axis sources can
  be used.
- **Guessing a correspondence-only frame's axis from row envelopes in
  `place_frames` (step 11).** A frame with an even number of transistor rows and
  no middle rail has no placement-time axis (its correspondence's `about` pins
  are chosen only during expansion, and a free correspondence's centre only
  during lowering). Guessing from envelopes breaks user decision 6 ("No guessed
  axis height") and fails when row implants or widths are asymmetric; wrapping
  those rows in a subcell records their exact `Geometry.twice_axis_y` before the
  parent places frames.
- **Per-test matrix solver choice for transients (`transient_solver`, dropped
  step 17).** Initially designed when `fd_ota`'s unpruned `sky130A` extracted
  netlist (6,625 equations, 15,046 resistors) took ~425 s per 225 ns transient
  on step 15's KLU patch against ~80 s on SPARSE. Dropped after step 16's
  measurements showed that Magic's pruning plus the tuned KLU steps make KLU
  faster than SPARSE for `fd_ota` (about 43 s against 68 s per deck), so a
  per-test solver choice isn't needed (user decision 22). Automatic solver
  heuristics and global/PDK-wide SPARSE in `.spiceinit` remain rejected as well
  (`ledare/toolbox/ngspice/docs/decisions.md`).
- **Dynamic "worst-K corners from pre-layout report" (`worst_prelayout`) for
  post-layout subsets (step 18).** Making `<name>_<pdk>_postlayout_simulations`
  depend on the pre-layout `SpecReport` serializes post-layout behind pre-layout
  in Bazel, invalidates cached post-layout waveforms whenever near-tied
  pre-layout margins swap order, misses corners that only degrade after layout
  from parasitics (such as fast/cold/high-supply/low-C ringing, which had ample
  pre-layout margin), leaves `.spec` unable to state which corners were checked,
  and is ambiguous across multiple expectations in one test.
- **Seeded random sampling of the condition grid ("nominal plus N sampled
  conditions") (step 18).** Random grid sampling can miss known physical
  extremes (`ss, 125 °C, 0.9, hh` or `ff, -40 °C, 1.1, ll`), reshuffles every
  sampled corner and invalidates caches when the full grid changes, hides which
  corners ran, and blurs condition grids with Monte Carlo device-mismatch
  samples.
- **Spec-wide post-layout condition override (step 18).** `fd_ota`'s AC and OP
  tests (`frequency_response`, `output_swing`, `operating_point`,
  `output_range`, `offset`) are fast after layout and should keep full 100%
  coverage; only slow tests (`slewing`, `common_mode_loop`) should be narrowed,
  sharing a top-level condition formula to avoid repetition.
- **Silent post-layout subsets without `why` or omitted-count reporting (step
  18).** Violates Ledare's explicitness rule (`decisions.md`,
  [spec_reductions.md](spec_reductions.md)) and lets a 25-condition post-layout
  pass masquerade as a 225-condition pass.
- **Flat `postlayout_*` keywords, `subset(...)` on `conditions`, or per-measure
  `monte_carlo(..., after_layout = N)` (options 18-S2, 18-S3).** Flat keywords
  repeat the `postlayout_` prefix across coupled arguments; `subset(...)` splits
  Monte Carlo `samples`, `pdks` and `why` away from `conditions`; per-measure
  sample overrides split `why` and `pdks` away from `after_layout(...)`. One
  `after_layout(...)` on `test(...)` keeps all post-layout settings, `pdks` and
  `why` together (user decision 23).
- **PDK-agnostic-only `after_layout` without `pdks` filter (step 18).** Would
  force `gf180mcuD` onto a 25-condition subset even though all 900 `gf180mcuD`
  transients run in 48 CPU-minutes on KLU; optional `pdks = ["sky130A"]` limits
  the subset to the affected PDK (user decision 23).
- **Rating a post-layout subset `UNCHECKED` or marking the block unfinished
  (step 18, policies 18-P2a / 18-P2b).** Pre-layout still verified all 225
  conditions and post-layout verified its stated extreme/nominal subset; rating
  the `Spec` line `OK` with a `POSTLAYOUT_SUBSET` `Resting` clause and `25/225`
  in tables makes the reduced coverage visible without blocking GDS or parent
  blocks (user decision 24).
- **Spreading coupling across all subnodes of all resistive nets (step 21,
  Options A/B).** Even on unported nets alone, distributing coupling across all
  subnodes multiplies coupling cards `2×–7.6×`, slows `strongarm` `1.36×–2.42×`,
  and causes KLU/SPARSE fill-in blowup and timeouts on `fd_ota`.
- **Deterministic tie-breaking on `max rn_area` (step 21, Option C1).** On
  `strongarm`, `ota`, and `double_tail` `tail2`, the tied nodes are off-axis
  mirror twins (any deterministic pick permanently biases one branch), and
  float32 `rn_area` differs by `≥ 1` ULP across mirror nodes so exact-equality
  tie-breaking does not stop flips.
- **Pre-fill `C_sub` weighting for the electrical 1-median (step 21).** On raw
  pre-`floating::eliminate` netlists, asymmetric internal-tile substrate
  capacitance pulled `resistor_preamp_sky130A` `tail` off-axis (`0.0254 Ω`,
  `2.4×` worse than baseline vs `0.0042 Ω` for device-terminal multiplicity),
  degraded `preamp_gf180mcuD` `tail` `10×` (`0.0106` vs `0.0010 Ω`), and
  produced `2/11` tie-set cardinality mismatches on mirrored pairs (`strongarm`
  `M1.d`/`M10.d` `2` vs `1`).
- **Candidate B for native access lane spacing (step 14):** taking the maximum
  `drawn_space` over `terminal.layer` and the non-cut pad layers of
  `access.landing` and `access.envelope`. Although it would have left several
  `gf180mcuD` block goldens unchanged, it applies upper pad layers' spacing
  rules (such as `m2`'s `310 nm` on `gf180mcuD` or `m3`'s `300 nm` on `sky130A`)
  to shapes drawn on `terminal.layer`, which is no real rule.
- **Keeping `OrderSpaces.default_space` for layerless-vs-layered orders (step
  14).** That would still couple every `m1`–`m4` wire ordered against a rail,
  contact support, or layerless `floor` object to an unrelated `m5` wire
  elsewhere in the graph; `OrderSpaces.default_space` is kept solely for
  unscoped `(None, None)` orders between two layerless objects.

## Left for later

- `within` bands and `half_turn` statements marking their bands' fill.
- One vertical axis across frames (composition.md's decision 6,
  [Symmetry within and across frames](composition.md#symmetry-within-and-across-frames)):
  two frames placed as mirror images left to right about a third frame's
  vertical axis would mirror their strips about it (separate from step 11's
  shared horizontal axis).
- The lowering proving neighbouring frames' tracks and columns apart cheaply, so
  that a flat layout of frames side by side scales: complementary to step 7's
  subcells (the user's decision 16): step 4b's measurements showed two of
  `fd_ota`'s frames already exceed the decide pass's budget.
- A layout of one frame mirrored about its frame's axis height rather than the
  box's middle row, if the two ever differ.
- A selector of a unit's terminal, for a row where one net is both pads' and
  feet's.
- `diodes(..., tap = "down" | "up")` and top-to-bottom paired diode rows, with a
  junction-polarity check analogous to `plates` and both-PDK ring-tap and
  well-tap fixtures, once a block needs paired diodes.
- Two-row midpoint anchors (`MIDPOINT(upper, lower)`) for aligning a frame whose
  only placement-time axis source is a pair of passive rows (`a != b` in
  `DeclaredFrame.images`, with no middle rail or subcell), which would add 3-
  and 4-variable `Constraints::summed` equalities in `row_places.rs` and
  `least_gaps.rs`, even-grid-step gap constraints, and half-weight propagation
  in `centroids.rs` (decision 19).
- Mixed edge-and-axis alignment in procedural scripts for an unmirrored frame
  that has no rail to name in `place_rows(..., align = (...))` (today a script
  names a rail of the unmirrored frame in the tuple, while Stick supports
  `align = "top" | "bottom"` beside `align_axes`; decision 20).
- Hand-drawn `butted_taps` end calculation beyond clipped `Finger.diffusion`
  runs: a narrower stepped terminal extension beyond the outermost finger's
  full-width run without an outer dummy (tested at the clipped run's edge rather
  than the extension's outer edge), and an L-shaped drain elbow joining
  orthogonal `"x"` and `"y"` fingers (each direction checked as its own row,
  flagging the interior elbow edges) — inherited behavior matching `main`;
  generated layouts always record their rows and do not draw either shape.
- Omitting Monte Carlo completely after layout (`samples = 0` / `omit`, step 18,
  orchestrator choice): `after_layout(samples = N)` requires `2 <= N <` the
  pre-layout count; whole-test omission remains on `unsimulated` (which marks
  the block unfinished).
- Bounded spatial hubs (`k ≤ 2–4` hubs per ported net) to reduce off-axis
  pin-lumping asymmetry on ported nets (`vdd`, `vss`, `clkb`, `inn`, etc.)
  without regressing `fd_ota` KLU fill-in, and calibrating pass/fail gating for
  the coupling-placement symmetry diagnostic (step 21).
- A simpler switch model (the user's decision 34). The switch's control's
  resistor and source stand first in their module, and its control is a resistor
  and a VCCS rather than the step-2 VCVS, to mitigate KLU's maximum matching
  taking columns in card order, whose augmenting paths ran through the control
  into the circuit (`ledare/toolbox/ngspice/docs/decisions.md`, "A switch is a
  behavioural current source of its law, ...", its bullet "The control's
  resistor and source first in their module"). Step 23's MNA-aware matching
  (`klu_btf_mna_matching.patch`) removes that cause, so the placement could be
  simplified, and the control's cards perhaps returned to the step-2 VCVS card,
  measured on more than Linux, since the original failures depended on the
  machine's arithmetic.
