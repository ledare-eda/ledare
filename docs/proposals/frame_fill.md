<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: each frame's fill mirrored about its own axes

Status: proposed on 2026-12-06, from a downstream project's bug report on its
comparator's charge pump, and its open points decided by the user on that day
([The user's decisions](#the-users-decisions)). Figures are of main `3733461ca`
and of the reports cited. Built so far across these pull requests:

- **#260:** the proposal.
- **#271 (step 1):** the fill reads strips: `Cell.strips` (cell.proto's
  `FillStrip`) beside `Cell.top_to_bottom`, refused together; each strip's
  mirrored parts filled about its own axes, left to right, with a last run
  beside them (ledare/toolbox/fill/mirrored.rs's `strips_filled`); each strip
  run's frame kept by pruning; and the count's comparison with every strip's
  mirror top to bottom dropped, naming the frames (`FillMirrored.frames`,
  `MirroredFill.frames`). No layout writes the list yet.
- **#277 (step 2):** the drawing writes each frame's strip. Stick's expansion
  says what each frame asks of its fill (`Expanded.frame_fills`), and a script's
  frame states `top_to_bottom = True` with its `axis`. The drawing program
  writes `Cell.strips` for every layout of several frames: each seam where a
  frame mirrored left to right keeps its strip as wide on each side of its axis
  as the gaps allow (draw_rows/strip_edges.rs), and each axis height from the
  placed rows and the lowering, refused where nothing establishes it. The Python
  `Cell` and the cell fingerprint carry the strips. The fixtures in
  ledare/tests/frame_fill_test pass on both PDKs. The Miller OTA's and
  `beside`'s fill changed; every layout of one frame fills as before, to the
  byte. Built without the `c1, tie, c2` fixture with equal gaps (step 2 below).
- **#274 (step 3):** Stick's `capacitor_units`: the word in the front end, the
  expansion, the formatter and `stick_edit`; its feet taken by a wire of a track
  in the channel on the legs' side, each by a stub to a via beyond the row's
  bound that an order of its own holds, as is every other via on that wire whose
  stack reaches the plates' metal; two rows' facing feet sharing one via where
  nothing written parts them; every wire's column in brackets held against the
  joins written outside its brackets, which a diagram drew on the wrong side
  before; the feet's rule moved to the graph
  (ledare/layout/routing/unit_feet.rs), which holds a script and a diagram
  alike; rows of units as row images and in the centroid guard;
  procedural_comparisons_test holding diagrams of `pair_single` and `two_bit` to
  their scripts; and fixtures of diagrams of rows of units through DRC, LVS and
  symmetry on both PDKs.
- **#269 (step 4's block, before layout):** `fd_ota`'s schematic, requirements,
  spec and sizing on both PDKs, without a layout.
- **#282:** `fd_ota`'s slewing activity steps the stage from its reset, as its
  use does; a sky130A input overshoot of 1.03 of Ledare's estimate of |V_GB|
  remains a known violation at the highest supply, with two ways to clear it in
  the block's README.
- **#301 (step 5):** diagnosability of frames side by side. (a) The drawing
  gives each lowering request its diagram's frames and items (lowering.proto's
  `Parts`, draw/drawing_parts.rs). A conflict's narrowing drops them whole, by
  plain solves within 32 trials a level and half of its budget, before rows, and
  names those that it kept (`Conflict.parts`). A narrowing that stops says its
  rows by them, not its first 30. Its solves get a fifth of the work limit asked
  for, 10 at a build's. On `a_three_frames.stk` it now ends with 8 rows where it
  stopped at 199,510. (b) A strap that lands on a rail's end beyond which the
  rail lists a column that the strap doesn't: the front end refuses it where
  nothing can part them (the column at or above the strap's layer, the strap on
  another rail too, the rail of its PDK's height), and elsewhere the lowering's
  failure that names them says what to write. Both say to move the join to the
  strap. No layout moved.
- **#298 (step 6):** subcells hold rows of capacitor units: a diagram's subcell
  may draw some of a capacitor's units, its part counting its share and the
  pairs that it pictures as a script's does; the front end's refusal is gone.
  `diagram_paired` and `diagram_paired_through` in ledare/tests/
  paired_tiles_test pass DRC, LVS and the symmetry test on both PDKs.
- **#302 (step 7):** frames side by side place rows of cells, and so subcells: a
  frame's facing reads its rows of cells' cells' shapes by the rules that cells
  side by side and a row of cells stacked with others keep, one implementation
  shared with the rows' placement (layout/rows/cell_rules.rs), an
  `exclude_fill`'s members in one frame, and its boxes over two rows as a band
  across; the lowering moves each frame's cells and faces them alike; a frame of
  rows of cells aligns at a tap row or its top or bottom; a meet across frames
  stays refused, saying why; and a subcell's own top-to-bottom axis, recorded in
  its cell, is a fourth axis source that a frame relies on by naming the row.
  The fixtures `cells_pairs` and `cells_axis` pass on both PDKs; no layout
  golden moved.
- **#306 (step 8):** resistor rows as top-to-bottom images with required
  `tap = "down" | "up"` (no default) across Stick, procedural scripts, the rows
  crate, and Python's `passives.resistors`. Drawing `tap = "up"` reflects the
  canonical `tap = "down"` geometry across y = 0 while keeping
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
- **#325 (step 9):** subcells mirrored top to bottom: `Part.top_to_bottom`
  (strictly the subcell's own fill/axis declaration, never inherited from
  callees and conferring no pair credit by itself), `Part.top_to_bottom_devices`
  (strictly verified whole-owned horizontal `mirror_y` paired devices — never
  `half_turn`, never non-subcell instance rows — from checked whole-frame
  `mirror_y` passive rows and placed-geometry-checked transistor rows in Stick,
  and placement-checked `mirror_y` passive row `images` in scripts, composed
  device-by-device across lone 0°/180° callees), and
  `Part.left_to_right_devices` (owned pairs where every own occurrence mirrors
  across vertical `|` and every callee drawing either member stands alone,
  turned 0°/180°, with `axis` and both members in its own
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
- **#310 (step 10):** `mirror_y(columns = {a: b})` in Stick's front end and
  expansion to pair two distinct columns at one x while unwritten columns stay
  their own images, with `{c: c}` refusal, effective bound/order/transitive
  checks, `unordered_alike` for distinct pairs, `over_parts`, unpaired-column
  hints, matched top/bottom boundary pairs for distinct paired columns, free-`y`
  `about = track` anchoring, and emitted-graph x-equality checking
  (`check_x_equalities`). Fixtures in ledare/tests/mirror_y_columns_test pass
  DRC, LVS, matching, symmetry, and `columns_test` on both PDKs.
- **#327 (step 11):** aligning frames side by side at their horizontal axes via
  `AlignLink`, Stick's `align_axes(...)` (decision 18), single-row placement
  anchors (rail, subcell's recorded `Geometry.twice_axis_y`, or self-image
  passive row; decision 19), and procedural `place_rows(..., align = (...))`
  (decision 20). Fixtures in `ledare/tests/frame_fill_test`
  (`different_net_rails`, `self_image_cap_axis`, `subcells_axes_bottom`,
  `subcells_axes_rail`, `subcells_aligned_script`) and step 11 refusals pass on
  both PDKs.
- **#329 (step 12):** sign-off's `butted_taps` partitions the cell's own fingers
  (including flattened subcells) within each finger's drawing scope by that
  drawing's recorded transistor rows (`own_transistor_rows` in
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
- **#331 (step 13):** frame span and orders for columns whose landings are all
  in other frames in Stick's front end (`checks.rs`, `shield.rs`, `symmetry.rs`)
  and expansion (`orders.rs`). A column declared in frame `f` with no own-frame
  landings and at least one foreign landing falls back to full-frame span
  `(-1, lines[f].len())` in `f` regardless of `to` wherever heights remain
  unresolved, while authored vertical relations (`above`, frame band/track
  order, and horizontal wire/strap run membership) rule out proven disjoint
  column and band pairs and two such columns landing solely in one shared
  foreign frame `lf` compare in `lf`; explicit `left_of` checks bound relations
  and run membership across all frames including foreign via endpoints (backed
  by expansion's emitted-graph conflict check); `most_gap` stays on proven
  `span_in_frame` spans; `shield` evaluates a foreign-only signal column landing
  solely in one neighbouring frame `lf` across `lf`'s heights (using proven
  `span_in_frame(..., lf)` for candidate shields while still checking any
  in-between metal whose height can't be ruled out); and `ColumnMetal` carries
  height spans on runs, joins, and pins so `Bound::Columns`, `Bound::End`, and
  `withins` emit for multi-frame drops, single-`to` foreign-only columns, and
  single-station foreign-only columns. Covered by front-end, expansion, and
  dual-PDK drawn lowering tests (`foreign_column_orders.stk`,
  `foreign_column_probes.stk`, `foreign_column_drop.stk`, `expansion_e5.rs`),
  with zero block layout goldens moved.

<!-- steps 13-14 land from their own branches. -->

- **#332 (step 15):** ngspice's KLU interface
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
([layout.md](../layout.md#fill)). So in a layout of several frames:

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
([Several frames](done/capacitor_pairs.md#several-frames)). Then #82 narrowed
the flag to a request for mirrored fill, with no claim about the drawing and no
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

    - **4a, top to bottom, was held.** Rows of resistors can't be top-to-bottom
      images, as each draws its tap on one side. A paired resistor must then
      stand in a row with an axis, and a row with an axis anywhere turns on the
      pairs check for every transistor row, which counts a `mirror_y`'s
      transistor rows as no pair (layout/rows/inputs.rs, `check_pairs_for`).
      Probes of both resistor arrangements were refused on both PDKs. Resistor
      rows as top-to-bottom images, which step 8 draws, unblock it; 4a is drawn
      with a subcell per frame too, as its frames also stand side by side.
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
      So both layouts are drawn with a subcell per frame once step 7 lands.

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
      ([Symmetry within and across frames](done/composition.md#symmetry-within-and-across-frames)).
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
      - [stick_format.md](../stick_format.md#subcells) ("Subcells",
        [The layout and its frames](../stick_format.md#the-layout-and-its-frames),
        and [Other statements](../stick_format.md#other-statements)): document
        `align_axes(*items)` and explain how to cut a block mirrored top to
        bottom — one subcell per frame, side by side, each mirrored top to
        bottom, aligned at their shared horizontal axis with `align_axes`, with
        any unmirrored frame placed by `align = "top" | "bottom"` (or its rail
        in `align_axes`), and cross-reference step 10's
        `mirror_y(columns = {a: b})` for pairing differential columns in the gap
        between frames.
      - [layout.md](../layout.md#subcells) ("Subcells" and
        [Frames side by side](../layout.md#frames-side-by-side)): replace step
        7's statement that a frame holding only cells aligns only at a tap row
        or its top/bottom, and explain cutting a top-to-bottom mirrored block
        into subcells side by side aligned at their axes.
      - [procedural_layouts.md](../procedural_layouts.md#the-rows) ("The rows"
        and [Subcells](../procedural_layouts.md#subcells)): document that
        `place_rows(..., align = (...))` accepts single-subcell `cells` rows and
        self-image passive rows beside rails.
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

<!-- Step 14 lands from its own branch. -->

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
- The docs: layout.md's [Fill](../layout.md#fill) and its paragraph on pairs in
  frames side by side, which keeps `exclude_fill` for GF180MCU's merged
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
- `ledare/toolbox/ngspice/docs/decisions.md` (step 15): adopts the KLU
  `klu_rgrowth` re-factorization patch (`klu_refactor_rgrowth.patch`) that the
  metered-transient entry had kept open for when a deck showed the defect, with
  `fd_ota`'s post-layout evidence and the threshold and tolerance-ladder
  measurements.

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

## Open, to discuss

- **A loop closed inside a block.** `LoopGain` reads a fixture's net and source,
  so it can't measure `fd_ota`'s CMFB loop, which closes through its `cm` net.
  Driving the reference misreads it (43.6 dB and 68.0° on gf180mcuD against 78.6
  dB and 72.4° broken by hand at the CMFB pair's gate), so the block's spec
  stands in a common-mode settling requirement. A measurement that breaks the
  loop inside the block (Middlebrook's voltage injection, or Tian's method,
  which is exact where a gate draws current at crossover) was discussed, not
  decided.
- **An arithmetic error in a discarded iterate.** Ledare's simulator fails a
  session where ngspice prints an error line. SKY130's `res_high_po` body term
  is unclamped, so a first Newton iterate that diverges can overflow its `pow`
  before the homotopy converges to the same point as error-free solves. The
  options are a narrow exception in the simulator for that line inside a
  completed analysis, or a clamp in the model's text that Ledare carries.
  Nothing is blocked by it now.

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

## Left for later

- `within` bands and `half_turn` statements marking their bands' fill.
- One vertical axis across frames (composition.md's decision 6,
  [Symmetry within and across frames](done/composition.md#symmetry-within-and-across-frames)):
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
