<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: scalable sign-off mesh and streaming electromigration measurement

Status: proposed on 2026-12-03, based on `main` at `334c78472` (after PR #78's
matching-report solver/memory improvements and PR #80's diagonal cross-section
support). Nothing in this proposal has been implemented or benchmarked yet;
cell-count and memory figures for the 1,024-element MIM CDAC are analytical
estimates from the geometry and source code at `334c78472`.

## What

Enable flat electromigration (`electromigration_report`), poly
(`poly_currents_report`, `narrow_poly_report`), and matching (`matching_report`)
sign-off checks to handle thousand-element capacitor and device arrays without
hitting the `MOST_CELLS` ceiling or exhausting host RAM, in three ordered,
independently shippable stages:

1. **Stage 1 — Zero-drift EM streaming, bounded solve/response memory, and
   actionable diagnostics.** Stream nets one at a time in `measure_states` and
   `measure_poly_entering` instead of holding every net's `Network`
   simultaneously, replace the dense `nodes × regions` `Feeds` table with a
   sparse representation, chunk RHS solves through `sparse::Factored::workspace`
   directly into a single bounded (and row-tileable) `response` buffer, switch
   streaming network builds to a per-net cell budget plus a generous cumulative
   work guard, and enrich refusal errors with net, layer, and contributor
   diagnostics.
2. **Stage 2 — Compact cut-array footprinting before meshing.** Move cut
   clustering and `Builder::compact` ahead of `meshed_raw`. When a compact via
   array on a wire layer satisfies four exact geometric soundness guards
   (contained in the piece's exact union, symmetrically disjoint from every
   other cut and candidate footprint on that layer, adding no newly covered pin
   exit on its closed boundary, and densely covered by `ceil(gap / 2)` around
   its cuts), pass its single bounding rectangle to the mesher instead of every
   individual cut rectangle.
3. **Stage 3 — Locally refined, width-adaptive, orientation-symmetric quadtree
   mesh.** Replace the piece-global Cartesian tensor-product grid in `mesh.rs`
   with a sparse, 2:1-balanced quadtree anchored symmetrically on each piece's
   exact rectilinear union bounding box, refined locally to
   `h_fine = least * size` around cut boundaries, pin exits, concave union
   corners, `Face` boundaries, and narrow metal channels (via exact maximal
   horizontal and vertical union strips), coarsening up to
   `h_coarse = 2^K * h_fine` in wide interiors. Preserve cross-section
   completeness on wide buses via local topological coboundary completion at
   critical coordinates and integrate conservatively with PR #80's diagonal
   cross-sections and `poly` voltage-drop averaging.

Hierarchical macromodeling (reusing reduced N-port stamps for repeated child
cells) is explicitly deferred until chip-scale arrays (10,000+ elements) exceed
what Stages 1–3 handle flat.

## Why

A 12-bit MIM capacitor array (`//blocks/cdac`: 16 placed `//blocks/cdac/leaf`
cells, 1,024 MIM capacitors of roughly `10.075 × 10.39 µm` each, ~156 `capm_via`
cuts per plate) fails `electromigration_report` within seconds before allocating
its meshes:

```text
MemoryError: the meshes of a cell's nets, more than 16777216 cells
```

Inspection of the current pipeline at `334c78472` shows four distinct scaling
bottlenecks that stack multiplicatively:

1. **Individual cut projection before compact-array clustering.** Each MIM
   capacitor has ~156 `capm_via` cuts in a compact 2D grid. `Builder::new`
   passes all 156 rectangles to `meshed_raw`, projecting ~50 cut lines per plate
   (plus sub-20 nm edge slivers against adjacent shapes) across the entire
   connected piece on `capm` and `m5`—even though `Builder::cuts` immediately
   groups the array into a single compact `Cut` and union-finds every cell under
   those cuts into one electrical node.
2. **Global tensor-product grid per connected piece.** `meshed_raw` forms one
   `x_edges × y_edges` Cartesian grid per connected piece, allocates a dense
   `inside: Vec<bool>` of size `columns × rows` (capped at
   `MOST_BLOCKS = 2^28`), projects every shape and cut edge across distant,
   unrelated regions of the same connected piece (for example, a shared
   top-plate `m5` bus connecting all 1,024 plates), and applies
   `divisions(long, short, aspect = 3.0)` globally so a single 10 nm sliver
   slices perpendicular intervals down to 30 nm across the entire row or column.
3. **Uniform `min_width_nm` cell size on wide metal.** `network.rs` meshes every
   10 µm plate and wide routing bus at `min_width_nm * 1.0` (`280–440 nm` on
   GF180MCU `m4`/`m5`), spending 600–1,200 cells per plate per layer even before
   cut projection.
4. **A hidden memory cliff immediately behind `MOST_CELLS`.** Simply raising
   `MOST_CELLS` does not make a 1,024-element CDAC run safely:
   - `measure_states` (`measuring.rs`) and `measure_poly_entering` (`poly.rs`)
     bypass `each_network_with_sections`'s streaming design and collect every
     net's `Network` into `built: Vec<Network>` simultaneously.
   - `Feeds::of` (`measuring.rs`) allocates a dense `feed_nodes × regions`
     matrix (`Vec<Vec<f64>>`), and `measure_net` copies it into a second dense
     `entering` matrix. On a shared top-plate net with 1,024 MIM capacitor
     `Face`s (`R = 1,024`) and ~100,000 plate feed nodes, `Feeds.shares` alone
     consumes `~800 MB` (and `entering` another `~800 MB`), despite >99.9% of
     entries being zero.
   - `Solved::potentials` (`measuring.rs`) allocates a dense
     `unknowns × kept.len()` matrix (`right`) plus a matching `faer` solve
     workspace (`~1.6–8 GB` for 100k–500k unknowns and 1,024 regions).
   - `measure_net` (`measuring.rs`) holds three simultaneous copies of the
     switching sensitivity matrix (`cuts`/`sections`, `spread`, and `response`),
     scaling as `3 × (sections + cuts) × regions × 8 B`.

Fixing only the limit or only the mesher leaves the remaining bottlenecks to
fail on the next larger block. The three stages dismantle all four in order of
risk and return.

## Scope

### In scope

- `ledare/signoff/electromigration/mesh.rs` (meshing, cross-sections, diagonal
  finalization, and budgets).
- `ledare/signoff/electromigration/network.rs` (cut planning, compact-array
  footprinting, per-net vs. cumulative budgets, and diagnostics).
- `ledare/signoff/electromigration/measuring.rs` (streaming `measure_states`,
  sparse `Feeds`, chunked column solves, single/tiled `response`, and worst-case
  recording).
- `ledare/signoff/electromigration/poly.rs` (streaming `measure_poly_entering`,
  sparse `Feeds` / `exactly`, and `SectionEnds` handling for
  coboundary-completed orthogonal poly sections).
- `ledare/signoff/matching/wiring.rs` (already consumes `em_network`; benefits
  automatically from Stages 2–3, verified explicitly for symmetry and
  phase-invariance).
- Tests in `ledare/signoff/electromigration/*_tests.rs`,
  `ledare/signoff/matching/`, and `framework_tests/`.

### Out of scope

- Hierarchical N-port macromodeling of repeated subcells (deferred; see
  [Not chosen and deferred](#not-chosen-and-deferred)).
- Changes to PDK electromigration rules, temperatures, `FLOOR`, `KCL_TOLERANCE`,
  `TIES`, `NOISE`, `WIRING` (10%), or simulation planning (`plan_crates_test`
  still links no network crate).
- Changes to `ledare/signoff/sparse/` unless a small helper is needed (PR #78
  already added `Factored::workspace`, `solve_with`, and `solve_column_with`).

## Where the code stands

Counted from `main` at `334c78472`:

- **`mesh.rs` (6,756 lines):**
  - Bounds: `MOST_LINES = 1 << 24`, `MOST_CELLS = 1 << 24`,
    `MOST_BLOCKS = 1 << 28`, `MOST_DIAGONALS = 1 << 16`,
    `MOST_RAW_DIAGONALS = 1 << 18`, `MOST_DIAGONAL_FACES = 1 << 22`,
    `MOST_DIAGONAL_STEPS = 1 << 26`, `MOST_PREFIX_ENTRIES = 1 << 20`.
  - `meshed_raw` computes `x_edges`/`y_edges`, builds `inside: Vec<bool>` of
    length `columns * rows`, counts `p * q` via `divisions(w, h, aspect)` and
    `divisions(h, w, aspect)` against `most`, builds `Mesh` blocks/cells/faces
    and orthogonal `Run`s (`Span::Axis`), and runs PR #80's `find_diagonals` on
    exact rectilinear union geometry (`canonical_union_strips`, `TrapezoidMap`,
    `SplitGrid`).
  - `RawMesh::finalize_diagonals` uses `collect_specials` (`SpecialNode` per
    merged/cut/pin electrical root) to apply post-cut KCL pruning (single-node
    inlet, orthogonal-split via `SplitGrid`, stacked-cut wire-pad) and extracts
    coboundary-deformed `Span::Diagonal` cuts plus `SectionEnds` boundary
    potential averages.
  - `LayerSections` selects `None` (matching, non-poly metal in poly checks),
    `CurrentDensity(multi_factor)` (EM, with `1 + steady / reversing` inflation
    for switching), or `KeepAllDiagonals` (`poly` in poly checks).
- **`network.rs` (1,475 lines):**
  - `each_network_with_sections` decrements one shared `cells_left = MOST_CELLS`
    and one shared `DiagonalBudget` across all nets in sorted net order.
  - `Builder::new` meshes every connected piece of every wire layer with
    `joining(layer)` returning every raw cut rectangle on that layer.
  - `Builder::build` runs `self.cuts()`, `self.faces()`, `self.pin()`, numbers
    disjoint-set roots, emits faces/sections, and runs `collect_specials` +
    `finalize_diagonals`.
  - `Index` hashes rectangles into `BUCKET = 2000` nm squares with a hard cap of
    `MOST_ENTRIES = 1 << 24` entries per `Index`.
- **`measuring.rs` (3,086 lines):**
  - `measure_states` collects all networks into `built: Vec<Network>`, runs
    `contactless(cell, *at, &built)` over all states, then loops over `&built`
    calling `measure_net`.
  - `Feeds::of` builds dense `shares: Vec<Vec<f64>>` of shape `nodes × regions`.
  - `measure_net` copies `feeds.shares` into dense `entering`, calls
    `Solved::currents` → `Solved::potentials` (allocating dense `right` of shape
    `size × kept.len()` and calling `factored.solve`), expands `cuts` and
    `sections` via `spread`, scales into `response`, and calls `figures_over`.
  - `figures.rs` integrates rows in independent `LANES = 4` tiles using exact
    `BigInt` cancellation and `higher` peak tie-breaking; `worst.rs`'s `record`
    and `Names::add` update per-row state independently and compute
    `Names::zero()` only after all rows and passes are recorded.
- **`poly.rs` (796 lines):**
  - `measure_poly_entering` collects all `on_poly` nets into
    `built: Vec<Network>`, then measures each net. Uses `Feeds::of`, `product`,
    `exactly`, `Solved::potentials`, `averaging` (unweighted `1 / crossed.len()`
    for `Span::Axis`, length-weighted `SectionEnds` for `Span::Diagonal`), and
    `Drops::add`.
- **`matching/wiring.rs` (1,580 lines):**
  - Calls `em_network::networks_without_sections` one net at a time on demand
    (`Wiring::network`). After PR #78, it contracts numerically safe dead-end
    single-entry regions, caches sparse factorizations under a bounded LRU
    budget (4 nets / 250k rows), and solves one terminal column at a time via
    `solve_column_with` under a 16 MiB dense-block budget.

## Stage 1: zero-drift streaming, memory bounds, and diagnostics

Stage 1 changes no mesh geometry, no finite-volume conductances, and no
cross-sections. Every passing block must produce **bit-for-bit identical**
electromigration, poly-current, and narrow-poly reports (and matching is
unaffected).

### 1.1 Actionable diagnostics on budget refusals

Today, hitting `MOST_CELLS` reports only:

```text
the meshes of a cell's nets, more than 16777216 cells
```

with no indication of which net, layer, or piece caused it. Stage 1 enriches all
`Raised::Memory` budget messages in `mesh.rs` and `network.rs` while keeping the
`MemoryError` exception type (and keeping existing substrings matched by tests
where practical, or updating the exact unit test assertions in
`network_tests.rs` alongside the message):

- Include the offending `net`, `layer`, piece bounding box (in µm), shape count,
  cut count, and cell/block/line counts when `MOST_CELLS` / `MOST_NET_CELLS`,
  `MOST_BLOCKS`, `MOST_LINES`, `MOST_ENTRIES`, or any `DiagonalBudget` limit is
  exceeded.
- When a cumulative cell budget is exceeded across a cell, append the top 3
  `(net, layer)` contributors by cell count so layout authors immediately see
  whether the explosion came from a MIM array (`capm`/`m5`), a power grid, or a
  sliver.

### 1.2 Streaming nets and per-net vs. cumulative cell budgets

- **Stream in `measure_states` and `measure_poly_entering`.** Replace
  `built: Vec<Network>` with direct processing inside the
  `each_network_with_sections` sink callback, dropping each `Network` as soon as
  `measure_net` (or `poly::Net::measure`) finishes:
  - In `measure_states`, accumulate `contacted: HashSet<i64>` from each net's
    `network.contacts` as nets stream past, accumulate `no_pin` problems in
    `net_problems: Vec<String>`, and run `contactless` once after all nets have
    streamed using `&contacted` instead of `&built`. Prepend
    `contactless_problems` ahead of `net_problems` so the output problem list
    order is **identical** to today.
  - Run the `held` bounds check (`k >= held.len()`) before measuring each net,
    as today.
  - **Explicit error-precedence trade-off:** Previously, because all nets were
    built before any net was measured, a mesh/build error on net `B` (or a
    `contactless` error) took precedence over a solve/tech error on an earlier
    net `A` (in alphabetical order). With streaming, a solve/tech error on net
    `A` now returns before net `B` is meshed or `contactless` runs. Passing
    cells and single-fault cells are completely unaffected; any existing unit
    test that intentionally injects simultaneous faults across multiple nets
    will be audited in Stage 1's test pass.
- **Per-net vs. cumulative budgets.**
  - Keep a cumulative `MOST_CELLS = 1 << 24` cap on the *collecting* APIs
    (`networks`, `networks_without_sections`), because they retain every net in
    memory simultaneously.
  - For streaming callers (`each_network_with_sections`), separate the two
    concerns:
    - **Per-net memory cap:** `MOST_NET_CELLS = 1 << 24` cells on any single net
      (bounds peak resident `Network` memory to one net).
    - **Cumulative work guard:** `MOST_TOTAL_CELLS = 1 << 27` (~134M cells)
      across all streamed nets of a cell, preventing runaway CPU time on
      pathological multi-net layouts while letting a cell with many moderate
      nets stream cleanly.
  - Similarly, split `DiagonalBudget` for streaming callers into a per-net
    storage cap (`MOST_DIAGONALS`, `MOST_DIAGONAL_FACES`) reset per net and a
    generous cumulative step guard across the cell.
  - Preserve `meshed(..., most)`'s explicit `most` parameter so standalone mesh
    tests continue testing exact bounds unchanged.

### 1.3 Sparse `Feeds` with exact IEEE-754 semantics

Replace `Feeds.shares: Vec<Vec<f64>>` (`nodes × regions`) with a sparse
row-major structure (plus optional column index by region when needed for
per-region lookups):

```rust
pub struct Feeds {
    pub nodes: Vec<i64>,
    pub regions: Vec<i64>,
    /// For each feed node `n`, sorted `(region_idx, share)` pairs for every
    /// region that touched `n` in `network.contacts`.
    pub node_shares: Vec<Vec<(usize, f64)>>,
}
```

Memory drops from `8 × |nodes| × |regions|` bytes (`~800 MB` for 100k plate
nodes × 1,024 regions) to `O(contacts)` (`~1.6 MB` for the same net).

**IEEE-754 edge cases preserved bit-for-bit:**

- **`0.0 * non_finite` in `product()` and `no_pin`:** In the dense loop, an
  absent `(node, region)` entry contributed `0.0 * value(i, r)`, which yields
  `NaN` whenever `value(i, r)` is `NaN` or `±inf`. In the sparse loop, scan
  `rested[i]` (`O(|regions|)` once per DC state) to record whether any region
  value is non-finite.
  - If all region values are finite (all real simulations), sum only the stored
    `(region_idx, share)` pairs in ascending `region_idx` order. Because
    `s + 0.0 * finite == s` for every finite `s` except `-0.0 + 0.0 == +0.0`,
    normalize `-0.0` to `+0.0` whenever any zero-share region follows the last
    stored term (i.e., `last_region_idx + 1 < feeds.regions.len()`), preserving
    signed-zero bit patterns for `.to_bits()` deduplication in
    `Solved::potentials`.
  - If any region value at state `i` is non-finite, evaluate that node/state
    with the dense rule (including `0.0 * non_finite = NaN` at omitted indices)
    so adversarial `NaN`/`inf` unit tests stay bit-for-bit identical.
- **`poly.rs::exactly`:** Check finiteness of every region's `value(region)`
  once per DC state (`O(|regions|)`); if any region value is non-finite, return
  `None` (matching the existing dense fallback). Otherwise run Dekker/FMA `fsum`
  or `exact_dot` over the node's sparse `(region_idx, share)` pairs alone, which
  is mathematically identical since `0.0 * finite == 0.0` adds zero exact
  magnitude (with the same `-0.0` check on empty/zero sums).
- **`measure_net` active-region filtering (`here`, `share`, `first`):** Compute
  `here` and per-region `share` on a component in `O(nnz(feeds))` instead of
  scanning `|nodes| × |regions|`, maintaining ascending `region_idx` order.
- Keep `Feeds::of` crate-internal or provide a small test-only dense adapter if
  any external unit test constructs `Feeds` literals directly (as in
  `poly_tests.rs:356`).

### 1.4 Chunked column solves, single `response` buffer, and bounded row-tiling

Today `measure_net` builds dense `entering`, allocates dense `Potentials.right`
(`unknowns × kept.len()`), allocates dense `cuts` and `sections`, copies them
into `spread`, and copies again into `response`. Stage 1 replaces this with a
memory-bounded streaming path for `measure_net` (and column-chunked solves for
`Solved`):

1. **Sparse RHS deduplication.** In `Solved`, deduplicate columns by sparse key
   `Vec<(usize, u64)>` (only unknown feed nodes with nonzero entering current,
   plus preserving exact `-0.0` vs `+0.0` bits for nodes whose sparse row
   produced `-0.0`) instead of allocating `held.len()` words per column. Map
   each distinct column index `k ∈ 0..kept.len()` to the list of original column
   indices `c` with `inverse[c] == k` (`cols_of_kept[k]`).
2. **Column-chunked sparse solves.** Choose a solve buffer budget
   `SOLVE_BUDGET_BYTES = 64 MiB` and chunk width
   `B = (SOLVE_BUDGET_BYTES / (size * 8)).clamp(1, kept.len())` (when
   `size > 0`). Allocate one reusable `rhs` buffer of `size * B` floats
   (fallibly via `try_reserve_exact`, mapping failure to
   `solve::Error::OutOfMemory`) and one reusable `Workspace` via
   `factored.workspace(B)?`. For each chunk `k_start..k_end`:
   - Fill `rhs` sparsely from `feeds.node_shares` (switching) or `into` (DC).
   - Call `factored.solve_with(&mut rhs[..size * count], count, &mut ws)?` (or
     when `Error::NotFinite` occurs, remap the reported column index to the
     logical `kept` index, matching PR #78's `solve_column_with` convention).
   - Immediately project the chunk's readout rows (`self.cuts` and
     `self.sections`) directly into the destination buffer without storing all
     columns' potentials simultaneously.
3. **Eliminate the 3× switching matrix copies + bounded row-tiling.** Let
   `total_rows = network.sections.len() + network.cuts.len()` and
   `regions = here.len()`. Define a soft budget
   `RESPONSE_BUDGET_BYTES = 256 MiB`:
   - **Common case (`total_rows * regions * 8 <= RESPONSE_BUDGET_BYTES`):**
     Allocate a **single** flat `response: Vec<f64>` of length
     `total_rows * regions` (fallibly via `try_reserve_exact`). As each column
     chunk `k` solves, compute each section/cut row's dot product against `rhs`
     (in the exact stored `Row` entry order), multiply once by
     `units.per_section[r]` or `units.per_cut[r]`, and scatter directly into
     `response[row * regions + c]` for each `c` in `cols_of_kept[k]`. Run
     `figures_over(&response, ...)` and `net.record_activity` once. Peak memory
     drops from `>3× response + Potentials.right + entering` to
     `<= SOLVE_BUDGET + response`.
   - **Extreme case (`total_rows * regions * 8 > RESPONSE_BUDGET_BYTES`):**
     Partition `0..sections.len()` and `0..cuts.len()` into row tiles of at most
     `T = (RESPONSE_BUDGET_BYTES / (regions * 8)).max(1)` rows. For each tile,
     allocate one `T * regions` response buffer (fallibly), stream the
     column-chunked back-substitutions against the already-factored matrix
     (evaluating only the tile's readout rows), run `figures_over` on the tile,
     and record the tile into `worst.section` or `worst.cut` via a new
     `Store::record_range(row_start..row_end, ...)` helper (reusing
     `Names::add`'s existing `rows: &[usize]` slice API).
   - **Bit-for-bit equivalence of row-tiling:** `figures::over_periods`
     processes rows in independent `LANES = 4` tiles (so tiling on a multiple of
     4 preserves exact SIMD lane grouping too), and `worst::record` updates
     `kept[r]` and `names.rows[r]` per row independently, computing
     `Names::zero()` only after all tiles and exits have finished.
   - **DC states & `poly.rs`:** Apply the same column-chunked solve + direct
     readout to DC states in `measure_net` and to `poly.rs` (`poly.rs` solves DC
     states only, typically tens of columns; chunking bounds peak memory on
     large multi-condition sweeps too, and `Sides::mean` evaluates `low`/`high`
     per chunk into a compact `sections × kept` potential-mean buffer).

## Stage 2: compact cut-array footprinting before meshing

Stage 2 removes the worst single multiplier on MIM arrays and power-grid via
arrays without changing the mesh algorithm yet.

### 2.1 Cut planning ahead of `meshed_raw`

In `network.rs`, `Builder::cuts` groups cuts by `(cut_layer, below_key)`, unions
cuts within `gap = cut.space_nm.max(cut.array_space_nm)`, and calls
`Builder::compact(&cluster, cut)`—which classifies a cluster as a single compact
array whenever `bound.w.max(bound.h) <= widest` (where `widest` is the maximum
short side of any shape overlapping the cluster on `cut.below` or `cut.above`).
**None of this depends on any mesh:** it reads only `self.shapes`, `self.index`,
`self.region_of`, `self.node_layers`, and `self.rules`.

Stage 2 extracts a `plan_cuts()` pass that runs in `Builder::new` *before* the
layer-meshing loop:

- `plan_cuts()` produces `Vec<PlannedCutArray>` (each holding `cut_layer`,
  `below_layer`, `below_region: Option<usize>`, `shapes: Vec<usize>`,
  `bound: Rect`, and `gap: i64`).
- `Builder::cuts()` consumes those precomputed `PlannedCutArray`s instead of
  re-running union-find clustering, leaving `self.implant(first)?` and
  `self.side(...)` at their exact existing call site in `Builder::build`.
- **Error-precedence note:** `rect.checked_grown(gap, gap)` (`Overflow`/`Value`)
  and cut `Index::add` (`Memory`) move ahead of `meshed_raw`. All valid layouts
  are unaffected; synthetic malformed-input tests in `network_tests.rs` will be
  checked and updated only if any deliberately tests `checked_grown` vs. mesh
  error order.

### 2.2 Four-part soundness guard per wire layer

For each wire layer `L` and each planned compact array `A`
(`A.shapes.len() >= 2`) touching `L` (checked **independently** on
`A.below_layer` when it is a wire layer and on `A.above_layer`), let
`B = A.bound` be the bounding rectangle of `A.shapes`. Replacing `A.shapes` with
the single footprint rectangle `[B]` on layer `L` is permitted **if and only if
all four conditions hold**:

1. **Whole containment in `L`'s exact piece union.** `B` lies completely inside
   the exact rectilinear union `U_L` of the connected metal piece on layer `L`:
   computed without building a grid by clipping piece shapes overlapping `B` to
   `B`, taking their exact union area in `u128` via an `O(p log p)` sweep-line,
   and checking `union_area == B.area()`. This guarantees `B` never bridges
   across an empty gap between pieces, into a notch, or across a hole.
2. **Symmetric disjointness from every other cut and candidate footprint on
   `L`.** Let `candidates_L` be all planned compact arrays (`len >= 2`) touching
   `L`, and `singles_L` be all single cuts (`len == 1`) touching `L` (across all
   cut layers joining `L`, e.g., both `via1` and `via2` on `m2`). Array `A`
   passes Condition 2 iff `B` has **no strict interior overlap** (`!B.overlaps`)
   with any `c ∈ singles_L`, any individual cut of any other array `A' != A`, or
   the bounding box `B'` of any other candidate array `A' != A`. Checking
   against all other candidate `B'` simultaneously makes conflict rejection 100%
   symmetric and independent of iteration order.
   - *Why this protects staggered/stacked vias:* On the preamplifier `vss` `m2`
     landing (`via1` and `via2` alternating corner-to-corner, see
     [signoff.md](../internal/decisions/signoff.md#the-electromigration-test)),
     if two staggered arrays' bounding boxes overlap each other or another
     layer's cuts, both fall back to individual cuts. Stacked arrays on the same
     landing pad (small 2×2 or 3×3 pads) also fall back cleanly.
3. **Closed pin-exit preservation.** For every pin on `(net, L)` and each of its
   three `pin_exits` `(px, py)` (in exact doubled integers `(2*x, 2*y)`),
   `(px, py)` must **not** lie in `closed(B) \ union_{c ∈ A} closed(c)`.
   - *Why closed containment matters:* `Mesh::at(px, py)` uses closed rectangle
     membership (`<=`). If a pin exit lands inside an inter-cut gap or on `B`'s
     outer boundary between two perimeter cuts, footprinting would newly short
     that pin exit to the array's merged node. Pin exits already touching a cut
     `c ∈ A` already merge with `A`'s node under both models (preserving the
     voltage divider `vin` `m1` behavior).
4. **Exact `L_∞` density / convexity cover.** Every point of `B` must lie within
   `r = ceil(A.gap / 2)` (`(A.gap + 1) / 2`) in `L_∞` distance of an actual cut
   in `A`: checked exactly in `u128` via an `O(m log m)` sweep-line verifying
   that `area(B ∩ union_{c ∈ A} c.grown(r, r)) == B.area()`.
   - *Why this guard is necessary:* `Builder::compact` checks only
     `w.max(h) <= widest`, which admits an L-shaped, U-shaped, or hollow-ring
     cluster of vias on a wide plate. Replacing a hollow ring with its bounding
     box `B` would short a large uncut metal interior! Condition 4 holds
     automatically for 100% of filled rectangular via grids with spacing
     `<= gap` (including all 1,024 `capm_via` arrays and standard power-grid via
     arrays), while rejecting L-shapes, U-shapes, hollow rings, and sparse
     chains so no point of `B \ union(A)` is ever farther than half a single via
     spacing from a real cut.

When all four conditions hold for `(A, L)`:

- `meshed_raw` receives `[B]` instead of `A.shapes` on layer `L`.
- `Builder::side(L, A)` joins `self.under(L, &B)` instead of iterating every
  individual cut rectangle.
- `Cut.shapes` still stores the original `A.shapes` (so `cut.shapes.len()`,
  per-cut resistance division, per-cut EM limits, and `Drawn::holder`
  attribution are 100% unchanged), and `Cut.(x_nm, y_nm)` is already the
  midpoint of `B`!

When any condition fails for `(A, L)`, `A` falls back to its individual cut
rectangles on `L`, identical to today. Non-compact clusters (such as long
transistor contact rows where `w.max(h) > widest`) already split into singletons
in `compact()` and are never footprinted.

### 2.3 Physical semantics, accuracy, and PR #80 interaction

Stage 2 is **not** bit-for-bit identical to meshing individual cuts, for two
exact physical reasons that must be understood and benchmarked:

- **Interior vs. perimeter gaps on source-free layers (e.g., `m5` above
  `capm_via`):** Every interior gap cell surrounded by cuts of `A` is bounded
  entirely by the single merged electrical node `v_A`, so in exact arithmetic it
  carries strictly `0 A` in both models. Along `B`'s outer perimeter, however,
  the existing model has sub-pitch recesses (depth `<= cut_size`, width
  `<= gap`) between adjacent outer-row cuts where current from outside `B` bows
  slightly into the recess before hitting the flanking cuts; footprinting makes
  `B`'s perimeter flush at `V(v_A)`, reducing spreading resistance around `A` by
  a small fraction of one via pitch (`<= gap / 2`).
- **Capacitor `Face`s overlapping `B` (e.g., `capm` under `capm_via`):** Under
  the existing model, a `capm` `Face` injects area-weighted current into the
  tiny gap cells between `capm_via` cuts, which immediately drains into the
  adjacent `v_A` cells; under footprinting, that same `Face` area inside `B`
  enters `v_A` directly without creating sub-pitch local gap cross-sections.
  Total current carried by the `capm_via` resistor `v_below -> v_above` and
  current flowing in the plate outside `B` are preserved (up to the perimeter
  recess effect). In `matching`, a capacitor plate's single-inlet region is
  already collapsed into one node by `extra_whole` / dead-end contraction.
- **PR #80 diagonal cross-sections:** Replacing `A.shapes` with `B` is strictly
  conservative for pre-cut diagonal obstacle pruning (`B ⊇ union(A)` can only
  keep more candidates, never falsely prune a cut-bearing region), and
  `collect_specials` / `finalize_diagonals` observe one exact `SpecialNode`
  matching `B` (identical bbox to `union(A)`).

Because of the perimeter-recess and intra-array `Face` differences, Stage 2 is
gated by the full `//blocks/...` accuracy benchmark (see
[Acceptance criteria and benchmarks](#acceptance-criteria-and-benchmarks)).

**Expected impact on the 1,024-element MIM CDAC (Stages 1 + 2 alone):**
Collapses ~159,744 `capm_via` cut rectangles on `capm` and `m5` into 1,024
footprints—a ~10–30× reduction in cut-projected grid lines on `m5` and `capm`.
However, a connected `m5` top-plate bus spanning all 1,024 plates still has
~64–128 distinct plate/footprint x- and y-edges projected globally at uniform
`min_width_nm` (`~280–440 nm`), still producing several million cells on `m5`
alone. Stage 3 eliminates that global Cartesian projection and uniform plate
over-meshing.

## Stage 3: locally refined, width-adaptive, orientation-symmetric mesh

Stage 3 replaces the piece-global tensor-product grid in `mesh.rs` with a
locally refined, width-adaptive, 2:1-balanced quadtree mesh built directly from
each piece's exact rectilinear union.

### 3.1 Exact rectilinear union and maximal strip decompositions

For every connected piece `rects` of a wire layer (with Stage-2 cut footprints
`cuts`, pin exits `pins`, and `Face` rects `faces` on that piece):

- Compute the piece's exact rectilinear union `U` using PR #80's budgeted
  `O((N + S) log N)` integer sweep-line (`canonical_union_strips`), producing:
  1. **Maximal horizontal strips** `H_strips` (each strip
     `s = [x0, x1] × [y0, y1]` has exact local horizontal metal width
     `w_x(s) = x1 - x0`);
  2. **Maximal vertical strips** `V_strips` (by running the exact same sweep
     with `(x, y)` transposed; each strip `v = [x0, x1] × [y0, y1]` has exact
     local vertical metal width `w_y(v) = y1 - y0`);
  3. **Exact union boundary edges** (`∂U`: horizontal and vertical exterior/hole
     segments) and **exact concave corners** (270° interior vertices of `U`,
     already needed for PR #80 diagonal discovery).
- Because this runs on the exact integer union `U` rather than raw overlapping
  input rectangles, buried shapes, split rectangles, and overlapping seams
  produce **zero** spurious mesh lines or cells—and coordinates past `2^53 nm`
  are canonicalized uniformly.

### 3.2 Piece-anchored, sparse, 2:1-balanced quadtree

Let `h_fine = least * size` (validated identically to today: `size > 0`, finite,
`aspect >= 0`, preserving single-rectangle invalid-input error semantics) and
`h_coarse = h_fine * 2^K`, with default candidate `K = 3` (`8 × h_fine`, e.g.
`2.24 µm` on `280 nm` metal) or `K = 4` (`16 × h_fine`), to be chosen from the
`//blocks/...` benchmark (see [Open questions](#open-questions)).

- **Symmetric root anchoring:** Let `[bx0, bx1] × [by0, by1]` be `U`'s exact
  integer bounding box with `W = bx1 - bx0`, `H_box = by1 - by0` (in `i128`).
  Choose `D >= 0` as the smallest integer with `2^D * h_fine >= max(W, H_box)`.
  Center the root square of side `S = 2^D * h_fine` symmetrically on the exact
  midpoint `(cx, cy) = ((bx0 + bx1) / 2, (by0 + by1) / 2)`.
  - **Exact doubled-integer arithmetic when `2 * h_fine` is integral** (true for
    `MESH_SIZE = 1.0`, halving `size = 0.5`, and every integer `least` in nm):
    all quadtree node coordinates `(2*x0, 2*y0, 2*x1, 2*y1)` are exact `i128`
    integers, eliminating floating-point drift during subdivision, neighbor
    lookup, and leaf clipping, and converting to `f64` only when emitting
    `Mesh.cells` (with the existing monotonicity `Overflow` check if coordinates
    past `2^53 nm` collapse two distinct edges to one `f64`). For arbitrary
    fractional `size`, fall back to `f64` coordinates with the same monotonicity
    guard.
  - **Exact symmetry invariants:** Anchoring on `(cx, cy)` with square side `S`
    makes the quadtree **100% invariant under translation, 90° rotation, and X/Y
    reflection**, and completely independent of sibling pieces on the same
    layer.
- **Sparse top-down construction with explicit budgets:** Any node `Q` disjoint
  from `U` (tested via `H_strips` BVH) is discarded immediately—zero memory is
  allocated for empty space inside an L-shape, ring, or meander (eliminating the
  dense `inside: vec![false; columns * rows]` allocation and `MOST_BLOCKS` cliff
  completely). Every node visit and leaf creation is charged to explicit
  `QuadtreeBudget` and `MOST_NET_CELLS` caps before allocating cells.

### 3.3 Refinement rules and 2:1 balancing

Subdivide an intersecting quadtree node `Q` of side `H > h_fine` into 4 children
whenever **any** of the following holds:

1. **Coarse ceiling:** `H > h_coarse`.
2. **Proximity to electrical or geometric singularities:** `Q` grown by `H` (1
   cell width) intersects any:
   - **Cut footprint boundary `∂B_k`** (the four perimeter edges of each Stage-2
     cut footprint or individual cut—**not** the interior of `B_k`!). Because
     every cell strictly inside `B_k` is union-found into a single electrical
     node (and `Builder::faces` sums overlapping `Face` area onto that same
     root), keeping the interior of an `8 µm × 8 µm` compact `capm_via`
     footprint coarse while refining its perimeter `∂B_k` to `h_fine` preserves
     exact boundary alignment and exact `Face` area while saving hundreds of
     redundant interior cells per MIM capacitor.
   - **Pin exit point `(px, py)`** (all 3 `pin_exits` of every pin on the
     piece).
   - **Concave corner** of `∂U` (ensuring `h_fine` resolution around every
     L-bend, T-junction, stub junction, hole corner, and PR #80 diagonal
     constriction).
   - **`Face` boundary edge `∂Face`** (where a capacitor plate or poly gate
     channel starts/ends, without over-meshing the uniform interior of a `10 µm`
     capacitor plate).
3. **Orientation-symmetric local feature width (`W_FACTOR`, default `4`):**
   Query a static 2D BVH over `H_strips` (annotated with subtree `min(w_x)`) and
   a static 2D BVH over `V_strips` (annotated with subtree `min(w_y)`). Compute:
   ```text
   w_local(Q) = min( min_{s ∈ H_strips, s ∩ Q ≠ ∅} (s.x1 - s.x0),
                     min_{v ∈ V_strips, v ∩ Q ≠ ∅} (v.y1 - v.y0) )
   ```
   Refine `Q` whenever `w_local(Q) < W_FACTOR * H`.
   - *Subtree pruning:* Each BVH internal node stores `min_width`; any subtree
     with `min_width >= W_FACTOR * H` prunes in `O(1)`.
   - *Behavior on real geometry:*
     - A `0.44 µm` wire (`h_fine = 0.28 µm`, `W_FACTOR = 4`): refines all the
       way to `h_fine` (`0.28 µm`).
     - A `1.5 µm` rail: refines to `h_fine` (`0.28 µm`, ~5–6 cells across
       width).
     - A `4.0 µm` bus: refines to `2 * h_fine` (`0.56 µm`, ~7 cells across
       width).
     - A `10.0 µm × 10.0 µm` MIM plate:
       `w_local = 10.0 µm >= 4 * 2.24 µm = 8.96 µm` → stays at
       `h_coarse = 2.24 µm` (~20–40 cells per plate away from `∂B` instead of
       600–1,200!).
     - A `10 nm` step on a `10 µm` plate: `w_x` of the step's horizontal strip
       is the full step width (e.g., `5 µm`), not `10 nm`, so only the concave
       corner at the step refines locally to `h_fine`—no global sliver blowup!
     - Under 90° rotation, `H_strips` and `V_strips` swap identically, so
       `w_local(Q)` is **100% orientation-symmetric**.
4. **2:1 face-neighbor balance:** Run a standard bottom-up ripple pass so no two
   face-adjacent leaves (sharing a positive-length horizontal or vertical
   segment inside `U`) differ by more than one quadtree level
   (`H_a / H_b ∈ {1/2, 1, 2}`).

### 3.4 Leaf clipping, sliver aspect floor, and FVM stencil

For each leaf square `Q` of the balanced quadtree:

- **Wholly interior, cut-boundary-free leaf** (`Q ⊆ U` and `Q` intersects no
  `∂B_k`): emit one cell `Q` (with no further subdivision).
- **Boundary-crossing or cut-boundary-crossing leaf:** Clip `U ∩ Q` and
  `cuts ∩ Q` strictly locally inside `Q` (using only the edges of `U` and `cuts`
  that actually intersect `Q`'s interior) to produce pairwise-disjoint
  rectangular sub-cells that partition `U ∩ Q` exactly and never straddle any
  `∂B_k` or `∂U`.
- **Sliver aspect floor:** When subdividing any clipped rectangle `[w, h]` for
  `aspect`, replace `divisions(long, short, aspect)` with:
  ```text
  effective_short = short.max(h_fine)
  ```
  (preserving `aspect == 0.0` / `aspect == f64::INFINITY` / `aspect < 0.0`
  semantics). A 10 nm or 1 nm boundary sliver clipped at a leaf edge therefore
  never subdivides finer than `h_fine` along its long axis—eliminating the
  sliver-amplification explosion that today can turn a 10 nm offset into
  thousands of 30 nm cells. (If a clipped boundary leaf with `H > h_fine` has
  `short < H / aspect`, refining `Q` via the quadtree down to `h_fine` instead
  of splitting `Q` into a >2:1 strip along a coarse interior leaf keeps every
  interface strictly \<= 2:1.)
- **FVM faces across leaves:** Construct faces between adjacent cells (within a
  clipped leaf and across shared leaf boundaries, found via quadtree neighbor
  queries in `O(1)` amortized per leaf) using the exact same `shared / gap`
  formula as `add_overlaps`, where `shared` is the shared edge length and
  `gap = (thickness_a + thickness_b) / 2`.
- **Hanging-node accuracy analysis (explicit):**
  - *Flow normal to a 2:1 interface* (e.g., current crossing from a `2h` cell
    into two `h` cells): each sub-face has `shared = h` and `gap = 1.5 h`, so
    the parallel conductance sums to `2 * h / (1.5 h) = 2h / (1.5 h)`—**100%
    exact** for 1D uniform normal flow.
  - *Flow parallel to a 2:1 interface* (e.g., current running along a boundary
    between a `2h` column and an `h` column): because the coarse cell center
    sits midway between the two fine cell centers, a uniform linear potential
    gradient along the interface induces a local cross-current of `±(2/3) ΔV`
    into the coarse cell and back out, creating a localized `O(h)` parallel
    bypass error (the exact same approximation already present in `mesh.rs`'s
    `add_overlaps` whenever two adjacent blocks have unequal `q`).
  - *Why the error stays tightly bounded:* (i) 2:1 balancing caps the jump at
    2:1; (ii) Rule 3 gives every straight constant-width wire uniform refinement
    across its entire width, so straight wires have **zero** longitudinal
    hanging-node transitions; and (iii) transitions occur only radially around
    localized features (cuts, pins, corners) inside wider buses. The
    `//blocks/...` benchmark and mesh-halving check (see
    [Acceptance criteria and benchmarks](#acceptance-criteria-and-benchmarks))
    will verify this directly; if any block shows sensitivity at a parallel
    transition, expanding the 2:1 buffer width by one cell (`2 * H` proximity
    radius) or switching `K` from `4` to `3` is a direct dial.

### 3.5 Cross-sections: collinear runs and critical-coordinate coboundary completion

A naive quadtree that emits `Span::Axis` sections only where cell faces happen
to line up edge-to-edge across the entire metal width has a subtle soundness
loophole: on a `10 µm` wide horizontal bus with two stubs `0.5 µm` apart on
opposite sides (or two staggered cuts), `h_coarse = 2.24 µm` cells in the bus
interior may straddle the stub x-coordinates so **no** collinear edge-to-edge
face run separates the two stubs! Stage 3 closes that loophole completely
without adding extra cells:

1. **Natural collinear edge-to-edge runs.** Along every cell-face line
   `x = const` or `y = const`, emit every maximal contiguous chain of cell faces
   whose endpoints both lie on `∂U` (identical to today's `Span::Axis` runs; on
   narrow uniformly refined wires this already covers every grid line).
2. **Critical-coordinate coboundary completion.** Collect the piece's critical
   coordinates:
   - `X_crit`: every vertical segment x-coordinate of `∂U`, every vertical edge
     of every Stage-2 cut footprint `∂B_k`, and every pin exit `px` on the piece
     (symmetrically `Y_crit` for horizontal edges and `py`).
   - For each `x_c ∈ X_crit`, decompose `{x_c} ∩ interior(U)` into maximal
     contiguous vertical chords `{x_c} × [y_lo, y_hi]` (excluding degenerate
     chords on `∂U` with metal on only one side).
   - If `{x_c} × [y_lo, y_hi]` already has a natural collinear edge-to-edge run,
     skip it.
   - Otherwise, extract a **local topological coboundary** across the chord in
     `O(|S_chord|)` time (where `S_chord` is the set of cells overlapping
     `{x_c} × (y_lo, y_hi)`):
     - Partition `S_chord` into `Low` (`cell.x0 + cell.x1 <= 2 * x_c`, exact
       doubled integer) and `High` (`> 2 * x_c`).
     - Classify every face-neighbor `n ∉ S_chord` of `S_chord` as `Low` if
       `n.x1 <= x_c` and `High` if `n.x0 >= x_c`.
     - Emit every mesh face `(a, b)` between `Low` and `High` with sign `+1`
       (`a ∈ Low, b ∈ High`) or `-1` (`a ∈ High, b ∈ Low`), paired with
       `Span::Axis { axis: Axis::X, at: x_c as f64, low: y_lo as f64, high: y_hi as f64 }`.
   - **Why this cutset is topologically leak-free and locally bounded:**
     - No neighbor `n ∉ S_chord` can straddle `x_c` across `y_lo` or `y_hi`,
       because `(x_c, y_lo)` and `(x_c, y_hi)` lie on `∂U` (if `n` crossed `x_c`
       past `y_hi` while sharing a face with `c ∈ S_chord` at `y_hi`, then
       `(x_c, y_hi)` would be interior to `U`, a contradiction). Even in the
       degenerate case where a concave corner `(x_corner, y_hi)` lands exactly
       on a quadtree horizontal line `qy1 == y_hi`, `n` lies strictly on one
       side of `x_c` (`n.x0 >= x_c` or `n.x1 <= x_c`), so `∂(Low, High)` closes
       cleanly onto `∂U` with zero current leakage.
     - Because Rule 2 refines within 1 cell width of every `∂B_k`, pin exit,
       concave corner, and `∂Face`, no coarse cell straddling `x_c` touches a
       cut boundary, pin, or `Face` boundary. For a `SpecialNode` (compact cut
       footprint `B_k`) that itself straddles `x_c`, every perimeter cell along
       `∂B_k` is already at `h_fine`, and all interior coarse cells of `B_k`
       share the single root `v_B` (whose internal faces have
       `root(a) == root(b)` and zero readout)—so the coboundary never detours
       remotely to `B_k.x0` or `B_k.x1`.
     - On all source-free metal layers (`m1`–`m3`, `m5`, `poly` outside gates),
       KCL guarantees the coboundary measures the **exact** total current
       crossing `{x_c} × [y_lo, y_hi]`, even between two stubs `0.5 µm` apart on
       a `10 µm` bus! On capacitor plates (`capm`, `m4`), a coarse straddling
       cell shifts at most the uniform `Face` injection inside its `± H / 2`
       band (`O(H / L_plate)`, consistent with the plate's FVM discretization).
   - **Compatibility with `wires()`, `crosses()`, and `poly.rs`:**
     - `wires()` and `crosses()` inspect only `Span::Axis`, so coboundary-based
       orthogonal runs integrate with zero changes.
     - For `poly` (`LayerSections::KeepAllDiagonals`), any coboundary-completed
       (non-collinear) `Span::Axis` records length-weighted `SectionEnds` along
       the two fixed lines flanking the coboundary envelope (or `x_min`/`x_max`
       of `S_chord`), reusing PR #80's `SectionEnds` mechanism so `narrow_poly`
       never takes an unweighted face-count average over a jagged coboundary.
       (We will also verify whether weighting regular collinear `poly`
       `Span::Axis` averaging by face length is cleaner or whether `poly`'s
       narrow geometry keeps uniform `h_fine` faces across every collinear
       `poly` section.)

### 3.6 Integration with PR #80 diagonal cross-sections

PR #80's diagonal pipeline decomposes cleanly across the new mesh:

- **Concave corner discovery and `TrapezoidMap` visibility:** Already operates
  on the exact rectilinear union `U`—completely independent of the mesh grid and
  reused unchanged.
- **Pre-cut geometric pruning:** Box-boundary and overhang obstacle queries
  (`LazyRectTree` over cuts, faces, pin exits) already operate on exact/f64
  rectangles—unchanged.
- **Post-cut KCL pruning (`pruned_with_final_nodes` / `SplitGrid`):** Restrict
  orthogonal-split KCL certificates strictly to **natural collinear
  edge-to-edge** `Span::Axis` runs (never relying on coboundary-completed runs
  whose face envelope wobbles by `± H / 2`). Because pruning fewer diagonals can
  only keep a diagonal section and never drop a needed one, this is
  **unconditionally sound**.
- **`collect_specials` and `diagonal_run`:** Generalize `SpecialNode` and
  `diagonal_run` from `(i, j)` Cartesian block indices to cell bounding boxes
  `[x0, y0, x1, y1]` and quadtree overlap queries over the diagonal's bounding
  box (plus neighbor-face adjacency from the quadtree graph). Since Rule 2
  refines both concave corner endpoints and all cut/pin boundaries to `h_fine`,
  every narrow diagonal constriction is already meshed at `h_fine`!
- **`poly` (`LayerSections::KeepAllDiagonals`):** Retains every visible diagonal
  and its exact overlap-box `SectionEnds`, unchanged.

### 3.7 `matching` (`same_wiring`) symmetry and phase-invariance

`matching_measures::wiring` uses `em_network::networks_without_sections`. Under
Stage 3:

- **Purely symmetric pieces** (mirrored or 90°-rotated pairs on independent
  pieces or on a symmetric shared bus): because the quadtree root is anchored on
  the piece's exact bounding-box midpoint `(cx, cy)` and every refinement rule
  is invariant under translation, 90° rotation, and reflection, two symmetric
  members receive **identically symmetric meshes** (0% artificial mismatch).
- **Phase-shift hazard (asymmetric tail on a shared piece):** Suppose two
  mirrored matched branches attach to one shared bus piece that also has an
  asymmetric routing tail extending out one side. That tail shifts the piece's
  bounding-box midpoint `(cx, cy)` relative to the pair's symmetry axis, so the
  quadtree grid phase `(cx, cy) mod h_coarse` may align differently with the
  left branch versus the right branch.
  - Because Rule 3 refines narrow wires (`<= W_FACTOR * h_fine`) down to
    `h_fine` and boundary-crossing leaves clip to exact `∂U` edges, the
    transverse width of every narrow branch is exact and only the longitudinal
    cut lines shift by `< h_fine`.
  - However, where a wide shared bus transitions from `h_fine` to `h_coarse`, an
    asymmetric phase shift can still introduce a small resistance asymmetry.
    Stage 3 therefore requires an explicit **asymmetric-tail phase-sweep test**
    in the acceptance suite (sweeping stub length from `0` to `h_coarse` on a
    symmetric matched pair sharing a wide bus) and verifies `//blocks/...`
    matching spreads stay tightly within margin (see
    [Acceptance criteria and benchmarks](#acceptance-criteria-and-benchmarks)).

### 3.8 `Index` scaling on millimetre-scale pieces

`network.rs`'s `Index` currently hashes every rectangle into fixed
`BUCKET = 2000` nm squares with `MOST_ENTRIES = 1 << 24`. A single `1 mm × 1 mm`
bounding box (for example, a full-chip guard ring or power mesh piece stored in
`Builder.places`) spans `500 × 500 = 250,000` buckets—still well below `2^24`,
but 64 such bounding boxes would trip `MOST_ENTRIES`. While Stage 3 already
introduces a lightweight static 2D BVH for piece queries, replacing `Index` (or
`Builder.places` and `Builder.index`) with a simple 2D BVH (or multi-level grid)
removes the `BUCKET = 2000` quadratic area hazard on large die-level rings and
plates as well. This can ride cleanly at the end of Stage 3 (or as a small
follow-up PR) without affecting any numeric results.

## Steps

Each stage ships as one or two focused PRs with clean rollback boundaries:

1. **PR 1 (Stage 1a — Diagnostics, streaming `measure_states` /
   `measure_poly_entering`, and per-net + cumulative budgets):**
   - Enrich `Raised::Memory` messages with net/layer/piece/contributor details.
   - Stream nets in `measure_states` and `measure_poly_entering`; run
     `contactless` from streamed `contacted: HashSet<i64>` and prepend its
     problems.
   - Split streaming `MOST_NET_CELLS` (`1 << 24`) + `MOST_TOTAL_CELLS`
     (`1 << 27`) and per-net `DiagonalBudget` storage caps; keep cumulative
     `MOST_CELLS` on collecting `networks()` / `networks_without_sections()`.
   - Gate: zero bit-level drift on every `//blocks/...` EM, `poly_currents`, and
     `narrow_poly` report; all `//ledare/signoff/...` and
     `//framework_tests/...` tests pass.
2. **PR 2 (Stage 1b — Sparse `Feeds`, chunked column solves, single/tiled
   `response`):**
   - Convert `Feeds` to sparse `node_shares`, preserving finite/non-finite and
     signed-zero IEEE-754 behavior in `product()`, `no_pin`, and
     `poly.rs::exactly`.
   - Implement sparse RHS deduplication, `SOLVE_BUDGET_BYTES` chunked solves via
     `Factored::workspace` + `solve_with`, direct readout into a single
     `response` buffer, and `RESPONSE_BUDGET_BYTES` row-tiling via
     `Store::record_range`.
   - Gate: bit-for-bit identical figures on all `//blocks/...` reports + unit
     tests explicitly forcing chunking (`B = 1`) and row-tiling (`T = 4`)
     against unchunked reference outputs, plus adversarial `NaN`/`inf`/`-0.0`
     tests.
3. **PR 3 (Stage 2 — Compact cut-array footprinting before meshing):**
   - Extract `plan_cuts()` in `Builder::new` before meshing.
   - Implement the four exact soundness guards (`u128` sweep-line piece
     containment, symmetric disjointness, closed pin-exit guard, exact `u128`
     `ceil(gap / 2)` cover).
   - Benchmark across all `//blocks/...` (`electromigration`, `poly_currents`,
     `narrow_poly`, `matching`) and add unit tests for filled grids, hollow
     rings, L-shapes, staggered `via1`/`via2`, overlapping candidate footprints,
     and boundary pin exits.
4. **PR 4 (Stage 3a — Quadtree mesh core, leaf clipping, sliver floor, and
   collinear + coboundary `Span::Axis`):**
   - Implement the sparse, 2:1-balanced, symmetrically anchored quadtree in
     `mesh.rs` with `H_strips`/`V_strips` `min_width` BVHs, local clipping,
     sliver aspect floor, `add_overlaps`-equivalent FVM faces, and natural +
     coboundary-completed `Span::Axis` runs (plus `SectionEnds` for coboundary
     `poly` runs).
   - Generalize `Mesh::at`, `Mesh::over`, `collect_specials`, and `diagonal_run`
     to quadtree cell queries and conservative collinear-only `SplitGrid`
     pruning.
   - Run the full `//blocks/...` accuracy/halving/matching/poly benchmark and
     finalize `K` and `W_FACTOR` from measured numbers.
5. **PR 5 (Stage 3b — Synthetic 1,024-element MIM CDAC stress suite, `Index` BVH
   hardening if needed, and decision updates):**
   - Add a synthetic 1,024-element MIM capacitor array (16×64 plates of
     `10.075 × 10.39 µm`, 156 `capm_via` cuts per plate, shared `m5` top-plate
     bus and switching activity) regression test verifying both
     `electromigration_report` and `matching_report` complete well within memory
     and time limits.
   - Update `docs/internal/decisions/signoff.md` with the final measured
     accuracy, runtime, and memory numbers.

## Acceptance criteria and benchmarks

Before Stage 2 or Stage 3 merges, every gate below must pass:

1. **Stage 1 bit-exactness:** All existing `//blocks/...` electromigration,
   `poly_currents`, `narrow_poly`, and `matching` reports match `main` at
   `334c78472` bit-for-bit on all passing blocks, and forced `B = 1` / `T = 4`
   unit tests match unchunked runs bit-for-bit (including `figures.rs` exact
   `BigInt` cancellation and `higher` peak tie-breaking).
2. **Electromigration accuracy across all blocks (`//blocks/...`):** Compared
   against the current `MESH_SIZE = 1.0` grid mesh (and validated with a
   mesh-halving pass `size = 0.5`):
   - Every block's worst wire and cut figures move by at most the existing
     mesh-halving tolerance documented in
     [signoff.md](../internal/decisions/signoff.md#the-electromigration-test)
     (`<= 0.015` of limit overall, and `<= 2.7%` relative for figures `>= 0.1`
     of limit), with zero unexpected pass/fail verdict flips (any near-threshold
     change inspected individually).
   - Dedicated regression tests verify:
     - **Close opposite-side stubs on a wide bus** (two `0.5 µm` stubs separated
       by `0.5 µm` on opposite sides of a `10 µm` bus): coboundary completion
       captures the exact current between them within `< 1%`.
     - **Preamplifier staggered `via1`/`via2` corner-to-corner landing**: zero
       short-circuiting, matching the current `0.16` of limit reading.
     - **Voltage divider `vin` `m1` pin over head contacts**: stable under mesh
       halving.
     - **PR #80 diagonal constrictions** (two `1.5 µm` wires overlapping
       `0.3 × 0.3 µm`, stepped corners, `poly` diagonal voltage drops): exact
       same diagonal endpoints and consistent current density / voltage drop
       within halving tolerance.
     - **10 nm sliver stress test**: a `10 µm × 10 µm` plate with a 10 nm step
       or offset produces `O(10^2)` cells instead of `O(10^4)` cells.
3. **Poly checks (`poly_currents` and `narrow_poly`):** All `//blocks/...` poly
   current densities and DC voltage drops stay within halving tolerance with no
   verdict regressions, including diagonal-only poly runs and coboundary-based
   wide poly junctions.
4. **Matching (`same_wiring`) accuracy and phase-invariance:**
   - All `//blocks/...` matching spreads stay within `<= 0.5` percentage points
     of current values with no verdict flips (noting the tightest existing block
     margins in
     [signoff.md](../internal/decisions/signoff.md#the-matching-test): `8.58%`
     and `9.84%` vs. the `10%` limit).
   - **Pure symmetry test:** Mirrored and 90°-rotated pairs on symmetric pieces
     measure `0.000%` spread (exact symmetry).
   - **Asymmetric-tail phase-sweep test:** A symmetric matched pair sharing a
     wide (`4–10 µm`) bus with an asymmetric tail swept in length from `0` to
     `h_coarse` in `h_fine / 4` steps keeps artificial phase-induced resistance
     mismatch well below `0.5%` (target `< 0.2%`).
5. **90° rotation and X/Y reflection invariance:** Rotating or reflecting any
   test piece leaves cell count, worst wire/cut EM figures, and `same_wiring`
   resistances invariant within floating-point rounding (`<= 1e-12` relative).
6. **1,024-element MIM CDAC scaling gate:**
   - On a realistic 1,024-element MIM array (`16 × 64` plates of
     `10.075 × 10.39 µm`, 156 `capm_via` cuts per plate, shared `m5` top-plate
     bus, 1,024 bottom-plate nets, switching activity):
     - Total cells across the entire cell stay well below `1,000,000` (target
       `< 250,000` cells on the shared top-plate net, `< 500,000` total across
       all nets—a `>30×` reduction from hitting `16,777,216`).
     - Peak RSS stays under `1 GiB` for both `electromigration_report` and
       `matching_report`.
     - Wall time stays under `60 s` on a single CPU for
       `electromigration_report` (excluding ngspice simulation, which already
       runs in seconds).
7. **Full repo gates:** `bazel test //ledare/signoff/... //framework_tests/...`,
   `bazel build --config=lint //...`, and
   `bazel build //tools/lint:markdown_links`.

## What it changes of the decisions

When implemented, this proposal updates two entries in
[docs/internal/decisions/signoff.md](../internal/decisions/signoff.md):

- **[The electromigration test](../internal/decisions/signoff.md#the-electromigration-test)
  ("Each net's current is split over a mesh of its drawn metal..."):**
  - Supersedes the piece-global Cartesian grid built on every raw shape and raw
    cut edge with: (i) Stage-2 compact cut-array footprinting under the four
    exact soundness guards, and (ii) Stage-3's sparse, 2:1-balanced,
    symmetrically anchored quadtree mesh with the sliver aspect floor and
    critical-coordinate coboundary completion.
  - Preserves every rejected design rationale already recorded (piece-local
    isolation, cut boundary alignment, orientation symmetry, no point-density
    checking, no fixed-axis slabs, and PR #80 diagonal cross-section soundness).
  - Records the streaming per-net (`MOST_NET_CELLS`) vs. cumulative work
    (`MOST_TOTAL_CELLS`) budgets and bounded chunked-solve / row-tiled response
    memory model.
- **[The poly checks](../internal/decisions/signoff.md#the-poly-checks):**
  - Notes that coboundary-completed orthogonal poly cross-sections use
    `SectionEnds` boundary potential averaging just like diagonal poly
    cross-sections, keeping `narrow_poly` voltage drops invariant under mesh
    refinement.

`The matching test` decisions remain unchanged (matching continues calling
`em_network::networks_without_sections` and keeping PR #78's dead-end
contraction, LRU factor cache, and single-RHS solve).

## Risks

- **Hanging-node parallel-flow discretization error:** A 2:1 transition running
  parallel to current flow introduces a localized `O(h)` bypass through the
  coarse cell. Mitigated by 2:1 balancing, uniform refinement across straight
  wires (`w_local` rule), and direct measurement against mesh halving across all
  blocks in `//blocks/...` before merging Stage 3.
- **Quadtree phase shift on asymmetric shared pieces in `matching`:** An
  asymmetric routing stub on a shared bus shifts the piece bounding box and
  therefore `(cx, cy) mod h_coarse`. Mitigated by narrow-wire refinement to
  `h_fine`, exact boundary clipping, and the mandatory asymmetric-tail
  phase-sweep gate (with `K` / buffer-width tuning if needed).
- **Stage-2 perimeter-recess shift on tightly margined blocks:** Making compact
  via-array perimeters flush can shift local spreading currents by a small
  amount on pads with low aspect-ratio arrays. Mitigated by the `ceil(gap / 2)`
  density guard, symmetric disjointness, and benchmarking Stage 2 separately
  from Stage 3 so any unexpected shift is isolated immediately.
- **Stage-1 error-precedence change on multi-fault inputs:** Streaming nets
  surfaces a solve/tech error on an earlier net before a mesh or `contactless`
  error on a later net, and Stage 2 moves `checked_grown`/cut-index errors ahead
  of meshing. Only malformed multi-fault cells can observe this; unit tests will
  be checked explicitly.
- **`Mesh` struct layout and unit-test coupling:** `Mesh` currently exposes
  public fields `xs`, `ys`, and `blocks: BTreeMap<(usize, usize), Block>` read
  by `network_tests.rs`. Stage 3 will either keep `meshed()` returning a
  quadtree-backed `Mesh` (replacing `xs`/`ys`/`blocks` with the quadtree spatial
  index and updating tests that assert grid internals rather than geometric /
  electrical invariants) or migrate test assertions cleanly to cell/face/section
  invariants.

## Open questions

1. **Coarse ceiling `K` (`h_coarse = 2^K * h_fine`) and `W_FACTOR`:** Should the
   default start at `K = 3` (`8 × h_fine`, more conservative accuracy and lower
   phase-shift sensitivity, still ~20–50 cells per 10 µm plate) or `K = 4`
   (`16 × h_fine`, even smaller meshes on giant power buses)? Recommendation:
   benchmark both `K = 3` and `K = 4` (with `W_FACTOR = 4`) in PR 4 on
   `//blocks/...` and the 1,024-element CDAC fixture, and pick `K = 3` unless
   `K = 4` is measurably needed and stays well within every accuracy gate.
2. **Stage-1 immediate landing:** Stage 1 is zero-drift and unblocks multi-net
   memory pressure and diagnostics immediately. Should PR 1 + PR 2 land right
   away while Stage 2 and Stage 3 are prototyped and benchmarked?
   Recommendation: yes.
3. **Block golden / exception churn:** Stages 2 and 3 can slightly move worst
   figures on existing blocks (within the ~1–2% halving band). Is updating any
   pinned golden figures (without relaxing any block's pass/fail margin)
   acceptable as part of PR 3 / PR 4, or should any block whose figure moves by
   more than a set threshold (say 1%) be reviewed individually first?
   Recommendation: review every block moving `> 1%` (above `0.1` of limit) in
   the PR description before updating goldens.
4. **Replacing `Index` with a BVH:** Should replacing `network.rs`'s fixed
   `BUCKET = 2000` nm `Index` ride in PR 5 or wait until a millimetre-scale
   block actually approaches `MOST_ENTRIES`? Recommendation: include a small
   check in PR 5 on the 1,024-element CDAC's actual `Index` entry count and
   replace `Index` only if it exceeds ~10% of `MOST_ENTRIES`.

## Not chosen and deferred

- **Raising `MOST_CELLS` alone:** Masks the symptom while exposing the dense
  `Feeds`, `Potentials.right`, and 3× `response` OOM cliffs and leaving minute-
  to hour-long factorizations on multi-million-node plates.
- **Globally raising `MESH_SIZE` (e.g., from `1.0` to `4.0`):** Coarsens narrow
  minimum-width wires and corners equally with wide plates, breaking current
  splitting on minimum-width routes and failing mesh-halving accuracy.
- **Fixed-axis slab decomposition:** Already rejected in
  [signoff.md](../internal/decisions/signoff.md#the-electromigration-test)
  because horizontal vs. vertical slabs diverged by 17.5% on `power_switch` and
  11.4% on `miller_ota`.
- **Global 1-span splitting across wide pads:** Splitting only along edges that
  completely cross a rectangle still projects lines across wide aligned grids
  and loses orientation symmetry on L-shapes and T-junctions.
- **Hierarchical N-port macromodeling (deferred):** Reducing each repeated leaf
  cell (such as `//blocks/cdac/leaf`) to a port-level Schur complement and
  re-expanding leaf internal currents per instance is asymptotically attractive
  for 10,000–100,000+ element chip-scale arrays, but adds substantial
  complexity: handling arbitrary parent-metal overlaps onto child layers,
  shared-pin and multiple-exit boundary conditions, switching-activity waveform
  projection into each instance's distinct stimuli, and cross-boundary PR #80
  diagonal corners. Stages 1–3 compose cleanly underneath future macromodeling
  if Ledare later reaches chip-scale arrays, while solving the 1,024-element
  CDAC flat with a single uniform model.
