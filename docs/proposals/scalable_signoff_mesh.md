<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: scalable sign-off mesh and streaming electromigration measurement

Status: proposed on 2026-12-03, based on `main` at `334c78472` (after PR #78's
matching-report solver/memory improvements and PR #80's diagonal cross-section
support). Revised after Sol xhigh's reviews of `98ac35ef3` (round 1),
`a7368d5a7` (round 2), `cc6bc8ae4` (round 3), `c79cc0da7` (round 4), `6abe57979`
(round 5), `a4c80ebac` (round 6), `44c482497` (round 7), `45d1f09e9` (round 8),
`40b945588` (round 9), `1aea5b861` (round 10), `1967660ad` (round 11),
`9a653f113` (round 12), and `4dd232741` (round 13), closing: Stage-1
`Derive::amperes_flat` quiet-inlet skip order, exact `wave()` error precedence,
`places[k] == None` handling, and full-scope bounded streaming `no_pin`; Stage-2
open-channel via-grid physics and bidirectional `Π_fp == Π_raw`; Stage-3
synchronous snapshot-round adaptive pin-`Face` refinement (with symmetric 4-way
square splits on the no-size-refinement path and verified 1,024-unit GF180MCU
counts of `119,227` `top`-net / `452,091` total cells), separated geometric
pin-`Face` isolation vs. final-root readout eligibility, piece-local
`Builder::faces()` overlap areas, emitted-edge dyadic world bound
`2^(53 - q_emit)` using `v_2(p)` across all `aspect` split counts `p`, dynamic
`4 * 2^(m + p_max)` `i128` scale, chord-wide `poly` clearance and Neumann
stencil, reflection-equivariant whole-section `{D_L, D_H}` diagonal tie
handling, sign-symmetric `±∂_G(R)` pruning evaluated over full `{D_L, D_H}` and
`{C_L, C_H}` pairs (with direct face-sharing witnesses, `MAX_PRUNE_FACES`
pre-filtering before witness retention/indexing, and orientation-invariant
`MAX_PRUNE_INDEX_FACES` / incidence / scan pre-checks), Criterion 5 exact
ordered replay + verdict invariance, and full Criteria 2–7 gating on PR 5.
Stages 1–3a have landed on `main` (with all-block qualification and convergence
measurements under Criteria 2–4); Stage 3b implements the in-tree 1,024-unit
GF180MCU MIM scaling fixture (measuring `119,230` `top`-net / `452,190`
full-cell emitted cells against the `119,227` / `452,091` pre-implementation
integer-coordinate simulations) and lazy `StaticBvh` indexing for `Index` and
`Drawn.shapes`.

## What

Enable flat electromigration (`electromigration_report`), poly
(`poly_currents_report`, `narrow_poly_report`), and matching (`matching_report`)
sign-off checks to handle thousand-element capacitor and device arrays without
hitting the `MOST_CELLS` ceiling or exhausting host RAM, in three ordered,
independently shippable stages:

1. **Stage 1 — Zero-drift EM streaming, bounded solve/response/waveform buffers,
   and actionable diagnostics.** Stream nets one at a time in `measure_states`
   and `measure_poly_entering` instead of holding every net's `Network`
   simultaneously; replace the dense `nodes × regions` `Feeds` table with a
   sparse representation preserving exact IEEE-754 sums and NumPy pairwise
   reductions; add `Factored::solve_columns_with` in `sparse` so column-chunked
   solves handle short trailing chunks and exact logical column indices after
   pre-validating all kept RHS columns; eliminate dead switching-waveform copies
   (in `measure_net`'s initial pass, `figures_over`, `no_pin` via `O(times)`
   streaming accumulators, and single-period `figures::over_periods_seen`) and
   eliminate the 3× switching sensitivity copies via a single bounded (and
   output-figure-aware row-tileable) `response` buffer while preserving
   full-batch `worst::record` and `poly::Drops::add` selection; separate
   streaming per-net cell budgets from a cumulative work guard; and enrich
   refusal errors with net, layer, and contributor diagnostics.
2. **Stage 2 — Compact cut-array footprinting before meshing.** Move cut
   clustering and `Builder::compact` ahead of `meshed_raw` while distinguishing
   raw projected obstacles (`joining`) from attached cut arrays (`cuts`). When a
   compact via array on a wire layer satisfies four exact soundness guards
   (exact `u128` containment in the piece's union, symmetric disjointness from
   every other raw cut obstacle and candidate footprint on that layer, closed
   `f64` pin-exit exclusion plus bidirectional terminal-partition equality
   `Π_fp == Π_raw` on the combined final mesh, and exact `u128` `ceil(gap / 2)`
   distance cover), pass its single bounding rectangle to the mesher instead of
   every individual cut rectangle.
3. **Stage 3 — Locally refined, width-adaptive, orientation-symmetric quadtree
   mesh.** Replace the piece-global Cartesian tensor-product grid in `mesh.rs`
   with a sparse, 2:1-balanced piece-local quadtree anchored symmetrically on
   each piece's exact rectilinear union bounding box, refined locally using
   exact maximal horizontal and vertical union strips (`w_local`), fixed
   physical singularity halos (`h_fine` around pin exits and concave corners,
   with exact doubled-integer pin lookup and midpoint bisection), and
   size-adaptive cut/face targets (`h_cut(B)`, `h_face(F)`) so narrow wires,
   small cuts, pins, and corners refine to `h_fine = least * size` while wide
   plates and large equipotential via footprints stay coarse up to
   `h_coarse = 2^K * h_fine`. Construct orthogonal cross-sections on final
   electrical roots (with root-validated coboundary completion and consistent
   fixed-offset `poly` sampling), and port PR #80's diagonal discovery onto
   `H_strips` with conservative pruning certified strictly by an exact signed
   boundary identity on the final electrical root graph.

Hierarchical macromodeling (reusing reduced N-port stamps for repeated child
cells) is explicitly deferred until chip-scale arrays (10,000+ elements) exceed
what Stages 1–3 handle flat.

## Why

On `main` at `334c78472`, the in-tree `//blocks/cdac` is a 5-bit, 32-unit
binary-weighted array of `5 × 5 µm` GF180MCU MIM capacitors (with bottom plates
grouped by bit and no `//blocks/cdac/leaf`; see
`blocks/cdac/parameters/gf180mcuD.txtpb` and `blocks/cdac/README.md`). The
failure motivating this proposal was observed on an out-of-tree development
branch (`t3/implement-cdac-array`) scaling the converter's capacitor array to a
12-bit hierarchical/segmented layout of 16 placed `//blocks/cdac/leaf` subcells
totalling 1,024 MIM elements of `10.075 × 10.39 µm` each (~156 `capm_via` cuts
per plate, with a `full_scale` switching activity and bottom plates switching
through 50 Ω resistors). On that branch, `electromigration_report` refused
within seconds before allocating its meshes:

```text
MemoryError: the meshes of a cell's nets, more than 16777216 cells
```

To keep all verification reproducible in-tree without depending on that
out-of-tree branch, Section 3.4 specifies a self-contained synthetic 1,024-unit
GF180MCU MIM array stress fixture with exact layer coordinates, bus dimensions,
and via geometry.

Inspection of the current pipeline at `334c78472` shows four distinct scaling
bottlenecks that stack multiplicatively on large arrays:

1. **Individual cut projection before compact-array clustering.** Each
   `10.075 × 10.39 µm` MIM capacitor has a `12 × 13` grid of 156 `capm_via` cuts
   (`size_nm = 260`, `space_nm = 500` on GF180MCU). `Builder::new` passes all
   156 rectangles to `meshed_raw`, projecting ~50 cut lines per plate (plus
   sub-20 nm edge slivers against adjacent shapes) across the entire connected
   piece on `capm` and `m5`—even though `Builder::cuts` immediately groups each
   array into a single compact `Cut` and union-finds every cell under those cuts
   into one electrical node.
2. **Global tensor-product grid per connected piece.** `meshed_raw` forms one
   `x_edges × y_edges` Cartesian grid per connected piece, allocates a dense
   `inside: Vec<bool>` of size `columns × rows` (capped at
   `MOST_BLOCKS = 2^28`), projects every shape and cut edge across distant,
   unrelated regions of the same connected piece (such as a shared top-plate
   `m5` bus connecting all 1,024 plates), and applies
   `divisions(long, short, aspect = 3.0)` globally so a single 10 nm sliver
   slices perpendicular intervals down to 30 nm across an entire row or column.
3. **Uniform `min_width_nm` cell size on wide metal.** `network.rs` meshes every
   10 µm plate and wide routing bus at `min_width_nm * 1.0` (`280 nm` on
   GF180MCU `m4`, `440 nm` on `m5`), spending ~550–1,300 cells per plate per
   layer even before cut projection.
4. **A hidden memory cliff immediately behind `MOST_CELLS`.** Simply raising
   `MOST_CELLS` does not make a 1,024-unit array run safely:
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
     `unknowns × kept.len()` matrix (`right`) plus a separate padded `faer`
     solve workspace (`~1.6–8 GB` for 100k–500k unknowns and 1,024 regions).
   - `measure_net` (`measuring.rs`) holds three simultaneous copies of the
     switching sensitivity matrix (`cuts`/`sections`, `spread`, and `response`),
     scaling as `3 × (sections + cuts) × regions × 8 B`, and `figures_over`
     retains all `active.len()` four-figure output arrays simultaneously (plus
     `by_key` copies).
   - For derived switching periods, **three** code paths hold multiple dense
     `regions × time_points × 8 B` buffers (`~781 MiB` each at
     `1,024 × 100,000`) at once: (i) the initial switching pass
     (`measuring.rs:1066-1077`, calling full `wave()` + flattening `w` in
     `carried_over` while `gross` is live, `~2.29 GiB`); (ii) `figures_over`
     (calling full `wave()`, flattening `w`, and allocating a waveform-sized
     `Vec<u64>` bit key inside `figures::over_periods_seen` even for a single
     period, `~3.05 GiB`); and (iii) pinless `no_pin` (`measuring.rs:1421`,
     calling full `wave()` over all `feeds.regions` and materializing a
     `piece.here × points` zero-filled `outs` matrix even when `left_out` is
     absent, `~2.29 GiB`).

Fixing only the limit or only the mesher leaves the remaining bottlenecks to
fail on the next larger block. The three stages dismantle all four in order of
risk and return.

## Scope

### In scope

- `ledare/signoff/sparse/lib.rs` (add `Factored::solve_columns_with` accepting
  `1 <= columns <= workspace.columns` with a structured `column_offset`).
- `ledare/signoff/electromigration/mesh.rs` (quadtree meshing, cross-sections,
  PR #80 diagonal discovery/finalization on `H_strips`, and explicit budgets).
- `ledare/signoff/electromigration/network.rs` (cut planning, compact-array
  footprinting with bidirectional combined final-mesh verification, per-net vs.
  cumulative budgets, canonical `min_width_nm == 0` fallback, exact piece-local
  pin lookup, and diagnostics).
- `ledare/signoff/electromigration/measuring.rs` (streaming `measure_states`,
  sparse `Feeds` + exact sparse pairwise summation, chunked column solves, flat
  current-only derived waveform reads in initial pass and `figures_over`,
  `O(times)` streaming `no_pin` accumulators, output-figure-aware single/tiled
  `response`, and streaming full-batch `worst::record`).
- `ledare/signoff/electromigration/figures.rs` (single-period fast path in
  `over_periods_seen` skipping bit-key allocation when `periods.len() == 1`).
- `ledare/signoff/electromigration/worst.rs` (slice-range recording and
  streaming full-batch selection helper `BatchRecorder`).
- `ledare/signoff/electromigration/poly.rs` (streaming `measure_poly_entering`,
  sparse `Feeds` / `exactly` / `left_out_on`, `DropsBatch` first-NaN `argmax`
  accumulator, and consistent fixed-offset length-weighted `averaging`).
- `ledare/signoff/matching/wiring.rs` (consumes `em_network`; benefits
  automatically from Stages 2–3, verified explicitly for symmetry and
  phase-invariance).
- Tests in `ledare/signoff/sparse/`,
  `ledare/signoff/electromigration/*_tests.rs`, `ledare/signoff/matching/`, and
  `framework_tests/`.

### Out of scope

- Hierarchical N-port macromodeling of repeated subcells (deferred; see
  [Not chosen and deferred](#not-chosen-and-deferred)).
- Changes to PDK electromigration rules, temperatures, `FLOOR`, `KCL_TOLERANCE`,
  `TIES`, `NOISE`, `WIRING` (10%), `figures.rs`'s existing `higher` exact
  peak-tie convention, or simulation planning (`plan_crates_test` still links no
  network crate).

## Where the code stands

Counted from `main` at `334c78472`:

- **`sparse/lib.rs` (773 lines):**
  - `Factored::workspace(columns)` allocates a `faer` scratch `MemBuffer` sized
    for `(self.n, columns)` (checking padded
    `n.next_multiple_of(64) * columns * 8`; pinned simplicial `faer` scratch is
    a padded row-permutation matrix, monotone in `columns`).
  - `Factored::solve` calls `check_rhs(rhs, columns, 0)` on **all** columns
    before solving any column.
  - `Factored::solve_with` requires exact `workspace.columns == columns`
    (`lib.rs:729`) and hardcodes `column_offset = 0`; `solve_column_with`
    handles only `columns == 1`.
- **`mesh.rs` (6,756 lines):**
  - Bounds: `MOST_LINES = 1 << 24`, `MOST_CELLS = 1 << 24`,
    `MOST_BLOCKS = 1 << 28`, `MOST_DIAGONALS = 1 << 16`,
    `MOST_RAW_DIAGONALS = 1 << 18`, `MOST_DIAGONAL_FACES = 1 << 22`,
    `MOST_DIAGONAL_STEPS = 1 << 26`, `MOST_PREFIX_ENTRIES = 1 << 20`.
  - `parts` (`mesh.rs:408`) checks each edge interval individually, raises
    `Overflow` when `interval / size` overflows to `±inf` (e.g.,
    `size = -1e-320`), clamps finite negative or `±inf` quotients to `1` part
    per original edge interval (leaving `divisions(w, h, aspect)` active on each
    kept block), and `meshed_raw` (`mesh.rs:726-734`) rejects falling `f64` grid
    lines (`pair[1] < pair[0]`) as `Overflow` while allowing equal collapsed
    edges (`pair[1] == pair[0]`) to reach later code.
  - `meshed_raw` builds a dense `inside: Vec<bool>` of size `columns * rows`,
    counts `p * q` via `divisions`, emits `Mesh` blocks/cells/faces and
    orthogonal `Span::Axis` runs, and runs `find_diagonals`—whose normal path
    (`mesh.rs:4939`) reads `inside` and `divided_blocks`, whose exact-i64
    fallback (`mesh.rs:5463`) can still build a coarse tensor-product grid, and
    whose pre-cut `CrossingSums` / `pair_certificates` (`mesh.rs:6484`) certify
    orthogonal widths assuming every coarse grid line emits an orthogonal
    section.
  - `RawMesh::finalize_diagonals` uses `collect_specials` (`SpecialNode`) to
    apply post-cut KCL pruning, deforms surviving diagonals around merged roots,
    validates that crossing faces are non-empty and unshorted
    (`mesh.rs:2186-2204`), and records `SectionEnds` for `poly`.
  - `LayerSections` selects `None`, `CurrentDensity(multi_factor)`, or
    `KeepAllDiagonals`.
- **`network.rs` (1,475 lines):**
  - `each_network_with_sections` decrements one shared `cells_left = MOST_CELLS`
    and one shared `DiagonalBudget` across all nets in sorted net order.
  - `Builder::new` meshes every connected piece of every wire layer with
    `joining(layer)` returning every raw cut rectangle whose `above == layer` or
    `below.contains(layer)` (including cuts later skipped in `cuts()`). When
    `rules.min_width_nm` is `0` (`capm` on GF180MCU), `least` is taken across
    all pieces of the net from raw shape widths (with a
    `canonical_min_feature_nm` path only near `2^53 nm`).
  - `Builder::build` runs `self.cuts()` (selecting the first overlapping
    `node_layer` if any, else `shapes[below[0]].layer` in rule order),
    `self.faces()` (creating one `(node, area)` entry per overlapping cell),
    `self.pin()` (computing both rounded `f64` and exact doubled integer
    `(x2, y2)` exits in `pin_exits`, `network.rs:602`, and currently querying
    `Mesh::at` in rounded `f64`), root numbering, and `collect_specials` +
    `finalize_diagonals`.
  - `Index` hashes rectangles into inclusive `BUCKET = 2000` nm squares
    (`x0.div_euclid(2000)..=x1.div_euclid(2000)`) with `MOST_ENTRIES = 1 << 24`
    (an aligned `1 mm × 1 mm` box spans `501 × 501 = 251,001` entries, so 67
    such boxes trip `MOST_ENTRIES`). `measuring.rs:1944`'s `wires()` builds a
    second `Index` over drawn layer shapes, scans active axis runs
    (`measuring.rs:1977`), and `Drawn::holder`/`Drawn::crossed`
    (`measuring.rs:482`) scan layer shapes per reported section.
- **`measuring.rs` (3,086 lines):**
  - `measure_states` collects all networks into `built: Vec<Network>`, checks
    `!held.is_empty()` shape bounds, runs `contactless(cell, *at, &built)` over
    all states in state order, then calls `measure_net` per net.
  - `Feeds::of` builds dense `shares: Vec<Vec<f64>>`; `measure_net` runs an
    initial switching pass (`measuring.rs:1066-1077`) calling full `wave()` +
    `carried_over` (which flattens `w` while `gross` is live), computes
    component `share` with NumPy pairwise `sum`
    (`third_party/numpy/numpy.rs:106, 165`) over all `on`-component rows
    (including zeros), runs pinless `no_pin` (`measuring.rs:1421`) calling full
    `wave()` over all `feeds.regions` + allocating `piece.here × times` `outs`,
    copies `feeds.shares` into dense `entering`, solves all kept columns via
    `Solved::potentials` (handling `size == 0` while preserving logical
    deduplication and zero readouts), expands `cuts` and `sections` via
    `spread`, scales into `response`, and calls `figures_over`.
  - `figures.rs` integrates rows in `LANES = 4` tiles across the concatenated
    `sections ++ cuts` matrix using exact `BigInt` cancellation and `higher`
    peak tie-breaking (note `higher` breaks exact positive/negative peak ties in
    favor of `+`, `figures.rs:250, 349`); `Seen` counts work while deduplication
    builds full `Vec<u64>` bit keys per period in `over_periods_seen`
    (`figures.rs:134`) and `by_key` in `figures_over` (`measuring.rs:1330`),
    both rebuilt per call.
  - `worst.rs`'s `record` computes per-row `most = max(current_row)` across the
    whole batch before selecting the earliest column within `ROUNDING = 1e-9` of
    `most` (falling back to column `0` when no column qualifies or `most` is
    `NaN`), then feeds every column sequentially into `Names::add`.
- **`poly.rs` (796 lines):**
  - `measure_poly_entering` collects all `on_poly` nets into
    `built: Vec<Network>`, then measures each net using `Feeds::of`, `product`,
    `exactly`, `carried` (pairwise for 1 state, sequential for >1), component
    `sum(&sizes)`, `floor_sum`, `left_out_on`, `Solved::potentials`, `averaging`
    (unweighted `1 / crossed.len()` for `Span::Axis`, length-weighted
    `SectionEnds` for `Span::Diagonal`), and `Drops::add` (which uses first-NaN
    `argmax`, `poly.rs:702, 767`).
- **`matching/wiring.rs` (1,580 lines):**
  - Calls `em_network::networks_without_sections` one net at a time on demand
    (`Wiring::network`) and **retains every built `Network` in
    `Wiring.networks`** for the lifetime of `Wiring`.
  - After PR #78, `Wiring` contracts numerically safe dead-end single-entry
    regions, keeps an LRU cache of sparse **factorizations** (at most 4 nets and
    250,000 combined unknown rows across multiple nets, while still admitting a
    single factor above 250k rows), and solves one terminal column at a time via
    `solve_column_with` with a 16 MiB budget covering dense `m × m` unit
    potential blocks.

### Surviving storage and work terms

Even after Stages 1–3 reduce per-net cells by >30×, the complete scaling
inventory still includes these terms, each accounted for explicitly below:

- Sparse LU factor fill-in (`Factored`) and single-net `Network` storage (plus
  `Wiring.networks` retention across nets in `matching`);
- Per-cell `network.contacts` entries emitted by `Builder::faces` (scales with
  cells under `Face`s, shrunk directly by Stage 3's `h_face(F)`);
- Orthogonal chord discovery/deformation work and emitted section-to-face
  incidence entries (`network.rows`/`columns`/`signs`), bounded by explicit
  `MOST_ORTHO_STEPS` and `MOST_SECTION_FACES` budgets in Stage 3;
- Switching transient waveform buffers (`regions × time_points × 8 B`),
  deduplicated RHS keys, `BatchRecorder` / `DropsBatch` accumulators, per-row
  `Names` band history, and per-tile `figures` outputs;
- Both `network.rs`'s `Index` and `measuring.rs:1944`'s `wires()` `Index`, plus
  `wires()`'s axis-run active-list scan (`measuring.rs:1977`) and
  `Drawn::holder`/`Drawn::crossed` layer-shape scans (`measuring.rs:482`).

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
`MemoryError` exception type (updating exact message assertions in
`network_tests.rs` where needed):

- Include the offending `net`, `layer`, piece bounding box (in µm), shape count,
  cut count, and cell/block/line counts when `MOST_CELLS` / `MOST_NET_CELLS` /
  `MOST_TOTAL_CELLS`, `MOST_BLOCKS`, `MOST_LINES`, `MOST_ENTRIES`, or any
  `DiagonalBudget` limit is exceeded.
- When a cumulative cell budget is exceeded across a cell, append the top 3
  `(net, layer)` contributors by cell count so layout authors immediately see
  whether the explosion came from a MIM array (`capm`/`m5`), a power grid, or a
  sliver.

### 1.2 Streaming nets and per-net vs. cumulative budgets

- **Stream in `measure_states` and `measure_poly_entering`.** Replace
  `built: Vec<Network>` with direct processing inside the
  `each_network_with_sections` sink callback, dropping each `Network` as soon as
  `measure_net` (or `poly::Net::measure`) finishes:
  - Preserve the `!held.is_empty()` sentinel and exact shape-index bounds check
    (cuts first, then wire shapes) before measuring each net.
  - In `measure_states`, accumulate `contacted: HashSet<i64>` from each net's
    `network.contacts` as nets stream past, accumulate `no_pin` problems in
    `net_problems: Vec<String>` (in net order), and run `contactless` once after
    all nets have streamed using `&contacted` instead of `&built` (preserving
    per-state `contactless` order across `states`). Prepend
    `contactless_problems` ahead of `net_problems` so the output problem list
    order is **identical** to today.
  - **Explicit error-precedence and budget-policy changes:**
    1. *Multi-fault precedence:* Previously, all nets were built and
       `contactless` ran before any net was measured, so a mesh/build error on
       net `B` or a `contactless` error took precedence over a solve/tech error
       on an earlier net `A`. With streaming, a solve/tech error on net `A`
       returns before net `B` is meshed or `contactless` runs. Passing cells and
       single-fault cells (apart from the intentional cell-budget lift below)
       are unaffected; any existing unit test injecting simultaneous multi-net
       faults will be audited in PR 1.
    2. *Intentional streaming budget lift:* Under the streaming policy below, a
       cell of two valid 9M-cell nets that fails today's 16M cumulative cap will
       now **pass** (an intentional capability change, not a drift on passing
       cells).
- **Per-net vs. cumulative budgets.**
  - Keep the cumulative `MOST_CELLS = 1 << 24` cap on the *collecting* APIs
    (`networks`, `networks_without_sections`), which retain every net in memory
    simultaneously.
  - For streaming callers (`each_network_with_sections`), separate resident
    memory from cumulative work across cells and all four diagonal counters:
    - **Cells:** Per-net cap `MOST_NET_CELLS = 1 << 24` and cumulative cell-wide
      work guard `MOST_TOTAL_CELLS = 1 << 27` (~134M cells). Before building
      each piece, pass `net_cells_left.min(total_cells_left)` as `most` into
      `meshed_raw` so refusal happens before any cell allocation.
    - **Diagonals (`DiagonalBudget`):** Reset per-net storage counters
      (`diagonals_left = MOST_DIAGONALS`, `faces_left = MOST_DIAGONAL_FACES`)
      between streamed nets; keep cumulative work guards across the cell for
      `raw_diagonals_left` (raised to `MOST_TOTAL_RAW_DIAGONALS = 1 << 20`, with
      a per-net cap of `MOST_RAW_DIAGONALS = 1 << 18`) and `steps_left` (raised
      to `MOST_TOTAL_DIAGONAL_STEPS = 1 << 29`, with a per-net cap of
      `MOST_DIAGONAL_STEPS = 1 << 26`). Collecting `networks()` keeps the
      existing cumulative `DiagonalBudget::default()`.
  - Preserve `meshed(..., most)`'s explicit `most` parameter so standalone mesh
    tests continue testing exact bounds unchanged.

### 1.3 Sparse `Feeds` with exact IEEE-754 and pairwise-reduction semantics

Replace `Feeds.shares: Vec<Vec<f64>>` (`nodes × regions`) with a sparse
structure:

```rust
pub struct Feeds {
    pub nodes: Vec<i64>,
    pub regions: Vec<i64>,
    /// For each feed node `n`, sorted `(region_idx, share)` pairs for every
    /// region that touched `n` in `network.contacts`.
    pub node_shares: Vec<Vec<(usize, f64)>>,
    /// For each region `k`, sorted `(node_idx, share)` pairs matching
    /// `node_shares` (enabling `O(nnz)` component-region reductions).
    pub region_shares: Vec<Vec<(usize, f64)>>,
}
```

Memory drops from `8 × |nodes| × |regions|` bytes (`~800 MB` for 100k plate
nodes × 1,024 regions) to `O(contacts)` (`~3.2 MB` for both CSR and CSC views on
the same net).

**Exact preservation of every edge case:**

- **Duplicate contact accumulation order:** In `Feeds::of`, compute each
  region's `total` and per-contact `share` in the exact order of
  `network.contacts[region]`, accumulating repeated `(node, region)` entries via
  `+= share` in that exact order before compacting into `node_shares` and
  `region_shares`. Store every entry touched by `network.contacts` (even if its
  share is `0.0` or non-finite).
- **`0.0 * non_finite` in `product()`, `no_pin`, and `poly.rs::left_out_on`:**
  In the dense fold, an omitted `(node, region)` entry contributes `0.0 * v`,
  which produces `NaN` whenever `v` is `NaN` or `±inf`. For each DC state `i`,
  scan `rested[i]` (`O(|regions|)`) to test whether any region value is
  non-finite, and record per-node whether any stored share in `node_shares[n]`
  is non-finite:
  - When all region values for state `i` and all stored shares for node `n` are
    finite (all normal simulations), fold `(region_idx, share)` in ascending
    `region_idx` order starting from `0.0`. Because a finite fold starting from
    `+0.0` cannot end at `-0.0` (and `+0.0 + 0.0 * finite == +0.0`), the sparse
    sum matches the dense sum **bit-for-bit**.
  - When any region value at state `i` or any stored share for node `n` is
    non-finite, evaluate that node/state with the exact dense fold semantics
    (applying `0.0 * v` at omitted region indices). Apply this same exact
    fallback in `product()`, `measuring.rs`'s `no_pin` `left_out` dot, and
    `poly.rs`'s `left_out_on`.
- **`poly.rs::exactly` and `-0.0` preservation:** Check finiteness of every
  region's `value(region)` once per DC state (`O(|regions|)`) and every stored
  share in `node_shares[n]`; if any is non-finite, return `None` (falling back
  to the dense-equivalent `summed` value, identical to today). Otherwise run
  Dekker/FMA `fsum` or `exact_dot` over the node's sparse `(region_idx, share)`
  pairs alone (`0.0 * finite == 0.0` contributes zero exact magnitude). Because
  `exact_dot` (`figures.rs:397`) can round a tiny negative exact sum to `-0.0`,
  never strip `-0.0` values when building sparse RHS deduplication keys—treat
  only `+0.0` (`v.to_bits() == 0`) as implicit zero.
- **Exact sparse NumPy pairwise summation for component `share`:**
  `measuring.rs:1127-1135` computes each region `k`'s on-component share via
  `signoff_numpy::sum` (`third_party/numpy/numpy.rs:106, 165`) over all `on`
  rows, including zeros—which is **not** equal to summing only nonzero entries
  (for `[0.5, 0, 0, 0, 0, 0, 2^-54, 2^-54]`, NumPy's pairwise tree gives
  `0.5 + 2^-53`, whereas sequential nonzero summation gives `0.5`). Implement a
  `sum_sparse(len, &[(pos, val)])` helper over `region_shares[k]` mapped to
  on-component positions `0..ons.len()` that mirrors
  `third_party/numpy/numpy.rs`:
  - Returns **`+0.0`** when `len == 0` (matching public
    `signoff_numpy::sum(&[])`, `numpy.rs:109`).
  - Splits top-level chunks of `BUFFER = 8192` joining block totals with
    `Keep::Right`, splits recursive halves (`n > 128`) at
    `half = (n/2) - (n/2) % 8` joining with `Keep::Right` when
    `depth >= 2 && depth % 2 == 0` (else `Keep::Left`), uses explicit `+0.0`
    8-lane accumulators + `joins(depth, call)` + tail for `8 <= n <= 128`, and
    folds sequentially from internal identity `-0.0` for `1 <= n < 8` (short-
    circuiting any non-empty all-zero subrange to `+0.0` in `O(1)`). This
    matches `signoff_numpy::sum` **bit-for-bit** (including NaN payload
    selection) in `O(nnz_k * log(ons.len()))` time and `O(log(ons.len()))` stack
    space with zero dense allocation.
- **Preserve `poly.rs`'s floor reductions:** Keep `poly.rs`'s exact distinction
  between global `carried` (pairwise when 1 state, sequential row-by-row when
  > 1 states), per-component `sum(&sizes)`, and the `floor_sum` exact fallback.
- Provide a small `#[cfg(test)]` constructor from dense shares for existing unit
  tests that construct `Feeds` literals (such as `poly_tests.rs:356`).

### 1.4 Chunked solves, flat derived waves, `no_pin` streaming, and tiled `response`

Stage 1 eliminates the unbounded solve, sensitivity, output-figure, and
derived-waveform copies while preserving bit-exact results and error precedence:

1. **Structured multi-column chunking in `sparse`:** Add
   `Factored::solve_columns_with(&self, rhs: &mut [f64], columns: usize, column_offset: usize, workspace: &mut Workspace) -> Result<(), Error>`
   in `ledare/signoff/sparse/lib.rs`:
   - Checks `workspace.n == self.n`, `columns <= workspace.columns`,
     `column_offset.checked_add(columns).is_some()` (rejecting overflow in
     logical column indices with `Error::Shape`), and verifies
     `solve_in_place_scratch(self.n, columns, Par::Seq)` fits in `workspace.mem`
     (guaranteed because pinned simplicial `faer` scratch is a padded
     row-permutation matrix, monotone in `columns`).
   - Passes `column_offset` directly into `check_rhs` and `solve_checked` so
     `Error::NotFinite` always reports the exact logical column index
     `column_offset + at / self.n` structurally.
2. **Sparse RHS deduplication, zero-unknown preservation, and exact pre-solve
   validation order:**
   - Deduplicate columns using sparse keys `Vec<(usize, u64)>` recording every
     unknown feed row whose entry bit pattern is not `+0.0_f64.to_bits()` (thus
     preserving `-0.0`, `NaN` payloads, and `±inf` bit-for-bit). Build
     `cols_of_kept[k]` mapping each kept column `k` to its original columns `c`.
   - **Zero-unknown (`size == 0`) preservation:** Even when `size == 0` (e.g.,
     an all-grounded component with `columns > 0`), run deduplication first so
     the metadata matches `measuring.rs:1615-1653` (producing `kept = [0]`,
     `inverse = [0; columns]`, and zero cut/section readouts when `columns > 0`,
     or empty when `columns == 0`) without allocating a solve workspace.
   - Short-circuit empty `kept.is_empty()` or `size == 0` before computing chunk
     width `B`.
   - **Pre-validate every kept RHS column in exact logical order**
     (`k = 0..kept.len()`, rows ascending within each column) **before** calling
     `solve_columns_with` on any chunk, returning the exact
     `solve::Error::NotFinite("right-hand side {k}'s value {row} is {val}")` on
     the earliest non-finite RHS entry. This guarantees a finite column `0`
     whose solution overflows can never hide a non-finite RHS in column `1`
     regardless of chunk size `B`.
3. **Chunked column solves with combined RHS + workspace sizing:**
   - Define a **soft** per-solve-pass buffer cap `SOLVE_BUDGET_BYTES = 64 MiB`.
   - Because `rhs` (`size * B * 8`) and `Workspace`
     (`>= size.next_multiple_of(64) * B * 8`) are two separate allocations,
     compute `per_col = 2 * size.next_multiple_of(64) * 8` (minimum 1) and
     choose `B = (SOLVE_BUDGET_BYTES / per_col).clamp(1, kept.len())` (when
     `size > 0 && !kept.is_empty()`). Specifically, `B` reaches `1` just above
     `size = 2,097,152` (~2.10M) unknowns (`2 * per_col > 64 MiB`), and a single
     padded RHS-plus-workspace column fills the 64 MiB cap at `4,194,304`
     (~4.19M) unknowns; above that, `B = 1` allocates fallibly via
     `try_reserve_exact` and `factored.workspace(1)?` (mapping OOM to
     `solve::Error::OutOfMemory`).
   - For each chunk `k_start..k_end`, fill `rhs` sparsely, call
     `factored.solve_columns_with(&mut rhs[..size * count], count, k_start, &mut ws)?`,
     and immediately project the readout rows (`self.cuts`, `self.sections`, and
     in `poly.rs` `low`/`high` potential averages).
4. **Full-batch-exact streaming accumulators for DC chunks
   (`worst::BatchRecorder` and `poly::DropsBatch`):**
   - **EM / `poly_currents` DC (`worst::BatchRecorder`):** Calling
     `worst::record` independently per DC chunk changes the winner on
     `[1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9]` (full batch selects index `1`; scalar
     chunks select index `2`). `BatchRecorder` streams chunks into `Names::add`
     (strictly left-to-right associative) and maintains per row `r`:
     - Exact converted `current` per `worst.rs:342-350`:
       `if l > 0.0 { v / l } else if l == 0.0 { v } else { f64::NEG_INFINITY }`
       (handling positive, signed-zero, negative, and `NaN` limits identically
       to `worst::record`).
     - `first_col` (column `0`'s `(current, value, limit)`), `has_nan` (true if
       any converted `current.is_nan()`), `most` (starting at `-inf`), and a
       monotone-increasing candidate band of strict running maxima
       `(col, current, value, limit)`, evicting front entries once
       `front.current * (1.0 + ROUNDING) < most`.
     - **Empty-band and `NaN` fallback:** At batch end, if `has_nan` is true OR
       the band is empty / its front fails `front.current * grown >= most`
       (e.g., an all-negative finite row `[-2.0, -1.0]`, where
       `-1.0 * (1 + 1e-9) < -1.0`), fall back to `first_col` (column `0`), then
       apply `chosen > kept.key[r] * grown && measured > 0.0`—matching
       `worst.rs:365-376` bit-for-bit (including updating `kept` when column `0`
       is positive and a later column is `NaN`, and skipping negative
       `first_col` via `measured > 0.0`).
     - **Space bound:** Typical storage is `O(rows)` (1–2 band entries per row);
       worst-case storage on adversarially crafted `ROUNDING`-spaced ascending
       columns is `O(rows * K)` (bounded by the number of kept DC columns `K`,
       since >4.5M consecutive doubles above `1.0` fit within `ROUNDING`).
   - **`narrow_poly` DC drops (`poly::DropsBatch`):** `Drops::add`
     (`poly.rs:702, 767`) uses first-NaN `argmax` (on spreads `[1.0, NaN]`, the
     full batch selects `NaN`, leaving `self.most[i]` unchanged, whereas
     chunk-by-chunk calls would commit `1.0` in chunk 0). `DropsBatch` streams
     each chunk into `drops.names.add(...)` and tracks per active run
     `i ∈ inside` one `best: Option<(usize, f64)>` (`O(|inside|)` memory): once
     a `NaN` spread is observed, `best` latches to that first `NaN`; otherwise
     it updates only on strict `spread > best_val`. Only at batch end does it
     apply `if best_val > drops.most[i]` (which is `false` for `NaN`), matching
     unchunked `Drops::add` bit-for-bit.
5. **Flat current-only derived waveforms (`Derive::amperes_flat`) + bounded
   streaming `no_pin` + single-period `over_periods_seen` fast path:**
   - Add
     `fn amperes_flat(&self, regions: &[i64]) -> Result<(Vec<f64>, Vec<f64>), Raised>`
     to `Derive` (`measuring.rs:109`) and a `wave_currents_only` helper in
     `measuring.rs` returning `(Cow<'s, [f64]>, Vec<f64>)` (`times` and a single
     flat `regions.len() * times.len()` `amperes` buffer) while preserving exact
     `wave()` / `by_region` (`measuring.rs:917-966`) optional-row, broadcast,
     and error-precedence semantics:
     - **On `State::Held(at)`:** Materialize flat `w` using `by_region`'s exact
       rules (`None` → zeros, `v.len() == times` → copy, `v.len() == 1` →
       broadcast `v[0]`, else `by_region`'s exact `Raised::Value`), and validate
       `at.gross.get(&r)` in-place without allocating using the exact same
       predicate (`None` accepted; `Some(v)` accepted iff `v.len() == times` or
       `v.len() == 1`, else `by_region`'s exact `Raised::Value`).
     - **On `State::Derived(at)`:** Call `at.amperes_flat(regions)?`, whose
       default implementation matches `wave()`'s exact 4-step error precedence:
       (1) call `self.regions(regions)?`, (2) call `self.times()?`, (3) flatten
       `rows.amperes` using `by_region` against `self.points()`, and (4)
       validate `rows.gross` using `by_region` (`None`, `len == width`, or
       `len == 1`). On `StoredEntering::amperes_flat` (`check.rs:955`):
       1. Open `period`, allocate one flat `Vec<f64>` of length
          `regions.len() * width`, and iterate `self.inlets.inlets` in order for
          every matching region:
          - If `self.places[k]` is `Some((d, t))`, call
            `let current = period.series(d, t).map_err(unread)?;` for **every**
            matching inlet (both quiet and non-quiet, preserving Arrow read
            errors on quiet inlets).
          - **Immediately skip quiet inlets (`if self.quiet[k] { continue; }`)**
            before any length check or accumulation (matching
            `check.rs:983-986`, so quiet inlets never enter `out` and never mark
            a quiet-only region active).
          - For non-quiet inlets only: if `self.places[k]` was `Some((d, t))`,
            fall back to the default `regions()` → `times()` → `by_region` path
            (before calling `self.times()?`) whenever `current.len() != width`,
            and otherwise accumulate
            `out[at * width + j] -= current[j] * part / parts` in place; if
            `self.places[k]` was `None` (the existing zero-series case,
            `check.rs:977`), compute `z = 0.0 * part / parts` once in `O(1)`,
            skipping when `z == 0.0` and otherwise subtracting `z` across
            `0..width` (preserving non-finite `parts == 0` behavior without
            allocating a zero vector).
       2. Call `self.times()?` **after** all inlet reads complete (matching
          `wave()`'s exact error precedence while skipping `gross` and
          `left_out` allocations, valid because `StoredEntering::regions` only
          ever leaves `gross` as `None` or length `width`).
   - Use `wave_currents_only` in `measure_net`'s initial switching pass
     (`measuring.rs:1066-1077`—computing `points`, `period_carried`, and
     `switched_on` directly on flat slices, dropping that pass's peak on
     `1,024 × 100,000` from `~2.29 GiB` to **1× flat buffer (`~781 MiB`)**) and
     in `figures_over`'s held and derived loops (`measuring.rs:1313, 1339`).
   - In `figures::over_periods_seen` (`figures.rs:134`), add a 3-line fast path
     when `periods.len() == 1` that calls `integrated(response, periods, seen)`
     directly without allocating a waveform-sized `Vec<u64>` deduplication key
     (eliminating another `~781 MiB` copy on every derived period).
   - **Bounded streaming `no_pin` (`measuring.rs:1421-1465`):** For an active
     switching component with no pin (`leaving.is_empty()`), instead of calling
     full `wave()` over all `feeds.regions` and materializing `w`, `gross`, and
     a zero-filled `piece.here × times` `outs` matrix (`~2.29 GiB` at
     `1,024 × 100,000`), allocate only **three 1D accumulators of length
     `times`** (`left`, `scale`, `left_out`: `~2.4 MiB` total) and stream in
     bounded chunks (e.g., `C = 16` regions at a time, `<= 38 MiB` at
     `times = 100,000`) while preserving full validation and IEEE-754 semantics:
     - **Full `&feeds.regions` validation scope:** On `State::Held`, validate
       all `&feeds.regions` (`amperes` and `gross` lengths in exact
       `&feeds.regions` order) in `O(1)` extra memory before accumulating
       `piece.here`. On `State::Derived`, read and validate every region in
       `&feeds.regions` in bounded `C = 16` chunks (calling `at.times()?` after
       reads and validating `amperes`/`gross` via `by_region`, keeping the
       identical set of accepted vs. rejected inputs; *narrow explicit
       multi-fault caveat:* if two separate `C`-region chunks of a corrupt
       derived Arrow store both fail to read, chunk order determines which read
       error reports first).
     - **Exact `piece.here` accumulation and `share * 0.0` NaN semantics:**
       Accumulate `piece.share[&k] * v` into `left`, `scale`, and `left_out` in
       exact `piece.here` order (preserving `left_out[k]` length-mismatch
       `Raised::Value` validation). When `left_out[k]` is `None`, compute
       `z = piece.share[&k] * 0.0` once in `O(1)`: skip the `0..times` loop when
       `z == 0.0` (normal finite shares), and add `z` across `0..times` when
       `!z.is_finite()` (preserving exact `NaN` propagation for non-finite
       shares).
6. **Single switching `response` buffer + output-figure-aware 4-row-aligned
   tiling:**
   - Let `n_sec = network.sections.len()`, `n_cut = network.cuts.len()`,
     `total_rows = n_sec + n_cut`, `regions = here.len()`,
     `n_act = active.len()`, and soft cap `RESPONSE_BUDGET_BYTES = 256 MiB`.
   - Size the tile budget across **both** the switching `response` buffer AND
     the per-tile four-figure output arrays held by `figures_over` (including
     `by_key` copies):
     ```text
     bytes_per_row = (regions + 2 * FIGURES * n_act) * 8
     ```
     so a 1-region, 1,000,000-row net with 100 activities (`response` `< 8 MiB`
     but figures `~3.2 GiB`) still tiles cleanly.
   - **Common case (`total_rows * bytes_per_row <= RESPONSE_BUDGET_BYTES`):**
     Allocate a single flat `response: Vec<f64>` of length
     `total_rows * regions` (fallibly via `try_reserve_exact`), scatter each
     solved column chunk's scaled section and cut readouts directly into
     `response[row * regions + c]` for every `c ∈ cols_of_kept[k]`, integrate
     once, and record into `worst`.
   - **Tiled case (`total_rows * bytes_per_row > RESPONSE_BUDGET_BYTES`):** Tile
     the **concatenated** `0..total_rows` row space (sections followed by cuts,
     matching `figures.rs`'s original concatenation) with tile height:
     ```text
     T = ((RESPONSE_BUDGET_BYTES / bytes_per_row.max(1)) / 4 * 4).max(4)
     ```
     (capped to `total_rows - start` on the final tile). Explicit 4-row floor:
     if 4 rows alone exceed `RESPONSE_BUDGET_BYTES`, `T = 4` allocates fallibly
     to preserve exact `LANES = 4` SIMD lane grouping even when
     `n_sec % 4 != 0`.
     - For each tile `r0..r1`, fill the `tile_rows × regions` buffer via
       column-chunked back-substitutions against the already-factored matrix
       (evaluating only readout rows in `r0..r1`), integrate the periods in
       `active`, immediately record the section sub-slice
       (`[r0..r1] ∩ 0..n_sec`) into `worst.section` and the cut sub-slice
       (`[r0..r1] ∩ n_sec..total_rows`) into `worst.cut` via
       `Store::record_range`, and drop the tile's `figures` and `by_key` map
       before moving to the next tile.
     - **Memory vs. work disclosure:** `SOLVE_BUDGET_BYTES` and
       `RESPONSE_BUDGET_BYTES` are *soft per-buffer caps* (not total process RSS
       ceilings; total RSS additionally includes the resident `Network`, LU
       factor fill, one flat derived waveform buffer when active, sparse RHS
       keys, `BatchRecorder`/`DropsBatch`, and `Names` band history). Row tiling
       multiplies back-substitution and derived-waveform read work by
       `ceil(total_rows / T)`, so Stages 2–3 remain essential to keep
       `total_rows` small enough that normal thousand-element arrays run in a
       single tile.

## Stage 2: compact cut-array footprinting before meshing

Stage 2 removes the worst single multiplier on MIM arrays and power-grid via
arrays without changing the mesh algorithm yet.

### 2.1 Separating projected cut obstacles from attached cut arrays

Today, `network.rs` uses cuts in two distinct places with different layer
semantics:

1. **Projected cut obstacles (`Builder::joining(layer)`, `network.rs:849`):**
   Returns every raw cut shape on the net whose `cut.above == layer` or
   `cut.below.contains(layer)`—including cuts that `Builder::cuts()` later skips
   (because they miss metal on the other side) and cuts whose `below` overlaps a
   different layer in `cut.below`.
2. **Attached cut arrays (`Builder::cuts()`, `network.rs:954`):** Keeps only
   cuts overlapping both `cut.below` and `cut.above`, selects the first
   overlapping `node_layer` if any (grouping by `region`) or else
   `shapes[below[0]].layer` in `cut.below` rule order, clusters within
   `gap = cut.space_nm.max(cut.array_space_nm)`, runs `Builder::compact`, and
   attaches each resulting array in `by_layer` order (calling `implant(first)`
   in that exact order).

Neither `joining` nor the clustering/compaction in `cuts()` depends on any mesh.
Stage 2 extracts a `plan_cuts()` pass in `Builder::new` *before* meshing that:

- Runs the exact `by_layer` grouping, `checked_grown` clustering, and
  `Builder::compact` pass once, recording `Vec<PlannedCutArray>` in exact
  `by_layer` / cluster order (`cut_layer`, `below_layer`, `below_region`,
  `shapes: Vec<usize>`, `bound: Rect`, `gap: i64`).
- Keeps the set of **unattached/other raw projected obstacles** on each wire
  layer `L` explicit (`joining(L)` minus the shapes of arrays actually attached
  to `L`), so Guard 2 below accounts for every raw obstacle `joining(L)` would
  have projected.
- Reuses `PlannedCutArray` in `Builder::cuts()` without re-clustering, keeping
  `self.implant(first)?` and `self.side(...)` in their exact existing order in
  `Builder::build`.
- **Error-precedence note:** `rect.checked_grown(gap, gap)` (`Overflow`/`Value`)
  and cut `Index::add` (`Memory`) move ahead of `meshed_raw`. Valid layouts are
  unaffected; synthetic malformed-input tests in `network_tests.rs` will be
  audited in PR 3.

### 2.2 Four-part soundness guard per wire layer

For each wire layer `L` and each planned compact array `A`
(`A.shapes.len() >= 2`) attached to `L` (checked **independently** on
`A.below_layer` when it is a wire layer and on `A.above_layer`), let
`B = A.bound`. Replacing `A.shapes` with the single footprint `[B]` on layer `L`
is permitted **if and only if all four conditions hold**:

1. **Whole containment in `L`'s exact piece union (overflow-safe `u128`).** `B`
   lies completely inside the exact rectilinear union `U_L` of the connected
   metal piece on layer `L`: clip all piece shapes overlapping `B` to `B`,
   compute their exact union area in `u128` via an `O(p log p)` sweep-line, and
   verify `union_area == B.wide_area()` (`geometry.rs:349`). This guarantees `B`
   never bridges across an empty gap between pieces, into a notch, or across a
   hole.
2. **Symmetric disjointness from every other cut obstacle and candidate
   footprint on `L`.** Collect every raw projected cut rectangle on `L` from
   `joining(L)` that does not belong to `A` (including singletons, unattached
   raw cuts, cuts attached to a different `below_layer`, and individual cuts of
   every other array `A' != A`), plus the bounding box `B'` of every other
   candidate compact array `A' != A` attached to `L`. Array `A` passes Condition
   2 iff `B` has **no strict interior overlap** (`!B.overlaps`) with any of
   those rectangles or candidate `B'`. Testing against all other candidate `B'`
   simultaneously makes conflict rejection 100% symmetric and independent of
   iteration order, protecting staggered `via1`/`via2` landings (such as the
   preamplifier `vss` `m2` pad) and stacked via arrays.
3. **Closed `f64` pin-exit exclusion + bidirectional combined final-mesh
   terminal-partition equality (`Π_fp == Π_raw`).** Evaluate every pin exit
   `(px, py)` on `(net, L)` using the exact rounded `f64` coordinates that
   `Builder::at` / `Mesh::at` queries (`pin_exits(r)` in `network.rs:602`):
   - *(a) Closed `f64` exclusion & `near_f64_limit`:* Reject footprinting
     `(A, L)` if any pin exit `(px, py)` on `(net, L)` lies in `closed(B)` in
     `f64`
     (`B.x0 as f64 <= px && px <= B.x1 as f64 && B.y0 as f64 <= py && py <= B.y1 as f64`),
     or if any coordinate of `B`, `A.shapes`, or a pin exit on the piece is
     `near_f64_limit` (`>= 2^52 nm`).
   - *(b) Bidirectional combined final-mesh terminal-partition equality:*
     Removing interior cut edges shifts regenerated `size` and `aspect`
     subdivision lines and can both **merge** formerly distinct pin exits and
     **split** formerly shared pin/cut electrical roots (and two disjoint
     footprints in different `y` bands can interact via projected `x` lines).
     Therefore, after building the piece's **combined footprinted mesh `M_fp`**
     from all accepted footprints on piece `P`, whenever `P` holds any pin exits
     `pins_P` (typically 0–6 points on the entire net; when `pins_P` is empty,
     Guard 2 already guarantees disjointness of footprints from all other cuts
     so the cut partition is unchanged in `O(1)`):
     1. Let `T_P` be the set of all terminals on `P`: every pin exit
        `p ∈ pins_P` plus every cut array (footprinted or individual) attached
        to `P`.
     2. Compute the equivalence partition `Π_fp` over `T_P` induced by
        union-find over `M_fp.at(p)` (for every `p ∈ pins_P`) and
        `M_fp.over(cut_or_footprint)` (for every attached cut/footprint).
     3. Compute the corresponding equivalence partition `Π_raw` over `T_P` on
        the raw piece grid (following BOTH cut unions and pin unions using 1D
        `xs_raw`/`ys_raw` and the exact local raw block aspect subdivisions
        around `pins_P` and any cuts overlapping those blocks—never allocating a
        2D `inside` grid—and conservatively rejecting footprinting on `P` if
        `MOST_LINES` is exceeded).
     4. **Accept footprinting on piece `P` if and only if `Π_fp == Π_raw`**
        (exact bidirectional equality: zero new merges AND zero splits of any
        existing pin/cut electrical root). If `Π_fp != Π_raw`, fall back cleanly
        to individual cuts on piece `P`.
4. **Exact `u128` `L_∞` distance cover (widened, clipped growth).** Compute
   `r = (i128::from(A.gap) + 1) / 2` in `i128`, grow each cut `c ∈ A.shapes` in
   `i128` by `±r` and clip to `B` before running an `O(m log m)` exact `u128`
   sweep-line area check verifying `union_area == B.wide_area()`.
   - *What Guard 4 guarantees and what it does not:* Guard 4 proves that every
     point in `B` lies within `ceil(gap / 2)` (`L_∞` distance) of an actual cut
     in `A`, ruling out large hollow rings, sparse chains, and L-shapes wider
     than `gap` while accepting 100% of filled rectangular via grids (including
     all 1,024 `capm_via` arrays). It does **not** rule out a tiny hole narrower
     than `gap` inside an array whose actual cut pitch is much tighter than the
     rule's `gap` (for example, a 7- or 8-via perimeter on a `3 × 3` unit grid
     when `gap` exceeds the cut width), nor does it bound spreading-resistance
     change analytically—which is why Stage 2 is validated empirically across
     all blocks.

When all four conditions hold for `(A, L)` (and piece `P` passes combined
verification 3(b)):

- `meshed_raw` receives `[B]` instead of `A.shapes` on layer `L`.
- `Builder::side(L, A)` joins `self.under(L, &B)`.
- `Cut.shapes` retains the original `A.shapes` (so `cut.shapes.len()`, per-cut
  resistance division, per-cut EM limits, and `Drawn::holder` attribution are
  unchanged), and `Cut.(x_nm, y_nm)` is already the midpoint of `B`.

When any condition fails for `(A, L)`, `A` falls back to its individual cut
rectangles on `L`. Non-compact clusters (such as long transistor contact rows)
already split into singletons in `compact()` and are never footprinted.

### 2.3 Physical semantics, accuracy, and PR #80 interaction

Stage 2 is a **physically motivated model change**, not a zero-drift
transformation:

- **Source-free layers (e.g., `m5` above `capm_via`):** In any separated via
  grid (`2 × 2`, `3 × 3`, `12 × 13`, etc.), positive spacing between rows and
  columns forms continuous open channels connecting the interior gaps to the
  perimeter, so lateral current can bypass through those channels on a
  source-free layer (and outer-row cuts also leave sub-pitch recesses along the
  perimeter). Replacing `A.shapes` with the solid equipotential footprint `B` at
  `V(v_A)` shorts those intra-array channels and makes `B`'s perimeter flush at
  `V(v_A)`, lowering local spreading resistance around `A` and potentially
  shifting current splitting when a plate or bus has another exit path in
  parallel with the via array. This is therefore a genuine physical modeling
  change validated empirically by the full `//blocks/...` EM, poly, and matching
  accuracy gates before Stage 2 merges.
- **`Face`s overlapping `B` (e.g., `capm` under `capm_via`):** Area-weighted
  `Face` current inside `B \ union(A)` enters `v_A` directly rather than flowing
  across sub-pitch intra-array gaps into adjacent cuts. In `matching`, a
  capacitor plate's single-inlet region is already collapsed into one node by
  `extra_whole` / dead-end contraction.
- **PR #80 diagonal cross-sections:** Replacing `A.shapes` with `B` is strictly
  conservative for pre-cut diagonal obstacle checks (`B ⊇ union(A)` can only
  keep more candidates, never falsely prune a cut-bearing region), and
  `collect_specials` / `finalize_diagonals` see a single `SpecialNode` with the
  exact same bounding box as `union(A)`.

Because of these local spreading and intra-array `Face` changes, Stage 2 is
gated separately by the full `//blocks/...` accuracy benchmark before Stage 3
lands.

**Expected impact on the 1,024-unit MIM array (Stages 1 + 2 alone):** Collapses
~159,744 `capm_via` cut rectangles on `capm` and `m5` into 1,024 footprints—a
~10–30× reduction in cut-projected lines. However, a connected `m5` top-plate
bus spanning all 1,024 plates still projects ~64–128 distinct plate/footprint x-
and y-edges globally at uniform `440 nm` cell size, still producing several
million cells on `m5` alone. Stage 3 eliminates that global Cartesian projection
and uniform wide-plate over-meshing.

## Stage 3: locally refined, width-adaptive, orientation-symmetric mesh

Stage 3 replaces the piece-global tensor-product grid in `mesh.rs` with a
locally refined, width-adaptive, 2:1-balanced quadtree mesh built directly from
each piece's exact rectilinear union.

### 3.1 Exact rectilinear union, maximal strips, and canonical `least`

For every connected piece `rects` of a wire layer (with Stage-2 cut footprints
`cuts`, pin exits `pins`, and `Face` rects `faces` on that piece):

- Compute the piece's exact rectilinear union `U` using PR #80's budgeted
  `O((N + S) log N)` integer sweep-line (`canonical_union_strips`), producing:
  1. **Maximal horizontal strips** `H_strips` (each strip
     `s = [x0, x1] × [y0, y1]` has exact local horizontal metal width
     `w_x(s) = x1 - x0`);
  2. **Maximal vertical strips** `V_strips` (exact same sweep with `(x, y)`
     transposed; each strip `v = [x0, x1] × [y0, y1]` has exact local vertical
     metal width `w_y(v) = y1 - y0`);
  3. **Exact union boundary edges** `∂U` and **exact concave corners** (270°
     interior vertices of `U`, derived directly from `H_strips`/`∂U` without any
     dense Cartesian `inside` array).
- **Canonical per-piece `least` when `min_width_nm == 0` (`capm`):** Today,
  `network.rs:738-772` falls back to the minimum raw shape width across *all*
  pieces of the net, so splitting a `100 × 100` shape into two `50 × 100` shapes
  or placing a narrow sibling piece changes `h_fine`. Stage 3 replaces that
  fallback with each piece's own canonical minimum strip width from `U`:
  ```text
  least_piece = min( min_{s ∈ H_strips} (s.x1 - s.x0),
                     min_{v ∈ V_strips} (v.y1 - v.y0) )
  ```
  On an isolated `10,075 × 10,390 nm` rectangular `capm` plate,
  `least_piece = 10,075 nm` (matching today's `10,075 nm` on that plate while
  making `h_fine` piece-local and 100% invariant to shape splitting, buried
  shapes, and sibling pieces; recorded in
  [What it changes of the decisions](#what-it-changes-of-the-decisions)).

### 3.2 Piece-anchored, sparse, 2:1-balanced quadtree and coordinate contract

- **`size` and `aspect` validation (where `h_fine` is the nm cell target passed
  to `meshed_raw`, i.e., `least_piece as f64 * size` from `network.rs`):**
  - `h_fine == 0.0` (including `size == 0.0` or positive subnormal underflow) →
    `Raised::ZeroDivision`;
  - `h_fine.is_nan()` → `Raised::Value`;
  - `aspect < 0.0` → `Raised::Value`;
  - `(max(W, H_box) as f64) / h_fine` overflowing to `±inf` (e.g.,
    `h_fine = -1e-320` or `1e-320`) → `Raised::Overflow`. *Intentional narrow
    difference from legacy `parts()` (`mesh.rs:408`):* legacy `parts()` checked
    overflow per edge interval rather than over the piece bounding box, so two
    adjacent `1 nm` intervals at `size = -1e-308` accepted individually whereas
    `2 / (-1e-308)` overflows; checking against `max(W, H_box)` matches the
    quadtree's bounding-span formulation and differs only on contrived subnormal
    negative `size` near `-f64::MIN_POSITIVE`.
  - **No-size-refinement path** (`h_fine < 0.0` with finite
    `(max(W, H_box) as f64) / h_fine`, OR `h_fine.is_infinite()`, covering both
    **`+inf` and `-inf`**, including when `least_piece as f64 * size` overflows
    to `±inf`): bypass `h_fine`-based quadtree sizing (`S = 2^D * h_fine`)
    completely and start from a **single covering root box equal to `U`'s exact
    integer bounding box `[bx0, bx1] × [by0, by1]`**. Apply leaf-local
    union-boundary, cut-boundary, and `Face`-boundary clipping (Section 3.4),
    subdivide any clipped sub-rectangle holding two or more distinct pin exits
    (and run synchronous-round pin-`Face` isolation) using the
    orientation-symmetric split rule—bisect `x` when `w > h`, bisect `y` when
    `h > w`, and **split on both midlines into 4 equal child squares when
    `w == h`** (no fixed-axis tie-break)—until every cell holds at most one
    distinct pin exit and no `(p, F)` pair qualifies, and run
    `divisions(long, short, aspect)` with **no `h_fine` sliver floor
    (`effective_short = short`)**—matching legacy `parts()` keeping each
    interval and `divisions()` (`mesh.rs:456`, e.g., a `100 × 1` rectangle at
    `aspect = 3` and `size = +inf` or `-1.0` emits `34` cells).
- **Piece-local scaled-integer anchoring and exact pin lookup (positive finite
  `h_fine` path):** Let `[bx0, bx1] × [by0, by1]` be `U`'s exact integer
  bounding box with `W = bx1 - bx0`, `H_box = by1 - by0` (in `i128`),
  `h_fine > 0.0`, and `h_coarse = h_fine * 2^K` (default candidate `K = 3`, i.e.
  `8 × h_fine`, benchmarked against `K = 4`). Choose `D >= 0` as the smallest
  integer with `2^D * h_fine >= max(W, H_box)` and anchor the root square of
  side `S = 2^D * h_fine` symmetrically on `U`'s bounding-box midpoint
  `(cx, cy) = ((bx0 + bx1) / 2, (by0 + by1) / 2)`.
  - **Piece-local geometry, FVM, `Builder::faces()`, and exact doubled-integer
    pin lookup:** Perform all quadtree subdivision, leaf clipping, neighbor
    adjacency, FVM edge lengths/gaps (`shared / gap`), `Builder::faces()`
    overlap-area computation (`network.rs:1140-1166`, via a piece-local
    `Mesh::local_overlap_area(k, &face.rect)` helper shifting `face.rect` by
    `-origin` instead of reading world-space `mesh.cells[k]`), and `Mesh::over`
    / `Mesh::at_exact` queries in **piece-local coordinates** relative to
    `(bx0, by0)` (storing `origin = (bx0, by0)` on `Mesh`).
    - For pin lookup in `Builder::pin`, use `pin_exits`'s **exact doubled
      integer coordinates `(x2, y2)`** (`network.rs:602`), shifted by
      `(2 * bx0, 2 * by0)` into piece-local doubled coordinates `(dx2, dy2)`,
      rather than rounded world `f64` `(x2 as f64 / 2.0, y2 as f64 / 2.0)`. This
      prevents world `f64` rounding from shifting a half-integer exit such as
      `(2^52 + 1.5)` onto the cell edge `2^52 + 2.0` even when every integer
      cell edge is exact in `f64`. (Recorded in
      [What it changes of the decisions](#what-it-changes-of-the-decisions);
      public `Mesh::at(f64, f64)` remains available for standalone callers.)
    - Let `p_max >= 0` be the maximum extra quadtree refinement depth below
      `h_fine` reached on this piece (from multi-pin bisection or adaptive
      pin-`Face` unshorted-readout refinement; both terminate once `H < 0.5 nm`,
      so `0 <= p_max <= p_bound` where `p_bound = 0` when `2.0 * h_fine < 1.0`,
      else `floor(log2(2.0 * h_fine)) + 1`; Rule 4's 2:1 balance only creates
      leaves at depths `<= D + p_max`). Whenever `h_fine = k / 2^m` is an exact
      dyadic rational (`m >= 0` minimal) and `scale = 4 * 2^(m + p_max)` keeps
      all piece-local coordinates within `i128` headroom (e.g.,
      `m + p_max <= 40` and `max(W, H_box, S) * scale` fits in `i128`, rescaling
      exact integer coordinates on demand if pin refinement grows `p_max`),
      represent all piece-local quadtree and leaf boundaries **exactly in
      `i128`** scaled by `scale = 4 * 2^(m + p_max)`. Because every quadtree
      edge `rx0 + j * H_p` (for `0 <= p <= p_max`, including `D = 0` and odd
      `W`) is an exact multiple of `2^-q_tree nm` where
      **`q_tree = m + max(1, p_max)`**, and every leaf midpoint is an exact
      multiple of `2^-(q_tree + 1) nm`, `scale = 4 * 2^(m + p_max)` represents
      every quadtree boundary, leaf midpoint, `∂U` / `∂B_k` / `∂F_k` edge, and
      doubled-integer pin exit exactly (for example: `D = 0, h_fine = 1.5 nm`
      (`m = 1, p_max = 0`) has `rx0 = -0.25 nm` exact at `scale = 8`;
      `[0, 5]², h_fine = 5 nm` (`m = 0, p_max = 3`) with exits `(0.5, 0.5)` and
      `(1, 1)` has separating midpoint `0.625 = 5/8 nm` exact at `scale = 32`;
      `[0, 4]², h_fine = 4 nm` (`m = 0, p_max = 4`) with exits `(1, 1)` and
      `(1.5, 1.5)` has `H_4 = 0.25 nm` exact at `scale = 64`). Any `aspect`
      subdivision into `p` equal parts stores exact `(base, span, s, p)` in
      piece-local coordinates.
    - For non-dyadic `h_fine` (e.g., `size = 0.3`) or if `m + p_max` /
      `max(W, H_box, S) * scale` exceeds `i128` headroom, build piece-local
      coordinates in `f64` relative to `(cx, cy)`.
  - **World `f64` conversion and narrowed exact-invariance contract:**
    - Let `v2_max = max_p v_2(p)` be the maximum 2-adic valuation
      (`p.trailing_zeros()`) across **all** emitted `aspect` split counts `p` on
      the piece (`0` if none; for example, `v_2(6) = 1`), so every emitted
      **dyadic** cell edge has reduced denominator dividing `2^q_emit` where
      **`q_emit = q_tree + v2_max = m + max(1, p_max) + v2_max`** (for example:
      on `U = [0, 17] × [0, 23] nm` with `h_fine = 1 nm`, `aspect = 3`, a `4 nm`
      leaf clipped to `0.5 × 3.5 nm` splits into `p = 2` at `y = 1.75 nm` with
      `q_tree = 1, v_2(2) = 1 → q_emit = 2`; and on `[0, 129] × [0, 159]` with
      `h_fine = 1, K = 4, aspect = 3`, a `0.5 × 15.5 nm` corner cell splits into
      `p = 6` whose dyadic middle edge `3/6 = 1/2` lies at `y = 7.75 nm` with
      `q_tree = 1, v_2(6) = 1 → q_emit = 2`). Across
      **`|world_coord| <= 2^(53 - q_emit) nm`**, world `f64` coordinates in
      `Mesh.cells` and `Span::Axis` are exact and translation-invariant for all
      emitted **dyadic** edges (quadtree, `∂U`, `∂B_k`, `∂F_k`, and every dyadic
      fraction `s / p` of an `aspect` split). Any non-dyadic `aspect` edge
      (`s / p` whose reduced denominator has an odd factor `> 1`, such as thirds
      on `700 × 50 nm` at `h_fine = 100 nm`, `aspect = 3`) is stored exactly in
      piece-local `(base, span, s, p)` while its emitted world `f64` coordinate
      rounds to nearest `f64`.
    - Keeping internal FVM conductances (`shared / gap`), adjacency,
      `Builder::faces()` overlap areas (`local_overlap_area`—so e.g. translating
      four `1.5 nm` cells by `2^52 nm` retains exact `1.5 nm` weights instead of
      world-rounded `2, 1, 1, 2 nm`), `over`, and doubled-integer `at_exact`
      queries in piece-local coordinates preserves translation invariance for
      the **entire electrical network** even past `2^(53 - q_emit) nm`, while
      refusing with `Raised::Overflow` if any emitted world `f64` cell edge
      falls (`x1 < x0` or `y1 < y0`) or collapses (`x1 == x0` or `y1 == y0` when
      local span `> 0`).
- **Sparse top-down construction with explicit budgets:** Discard any node `Q`
  disjoint from `U` immediately (tested via `H_strips` BVH)—zero memory is
  allocated for empty space inside an L-shape, ring, or meander, eliminating
  `inside: Vec<bool>` and the `MOST_BLOCKS` cliff. Charge every quadtree node
  visit, leaf creation, clipped cell, orthogonal chord step, and emitted
  section-face entry against explicit budgets (`MOST_QUADTREE_NODES`,
  `MOST_NET_CELLS` / `total_cells_left`, `MOST_ORTHO_STEPS`, and
  `MOST_SECTION_FACES`) before allocating.

### 3.3 Refinement rules, fixed physical halos, and 2:1 balancing

For any cut footprint `B` (individual cut or Stage-2 compact footprint) and any
`Face` rectangle `F`, define their size-adaptive target leaf sizes (in powers of
2 of `h_fine`, clamped to `[h_fine, h_coarse]`):

```text
h_cut(B)  = clamp(pow2_floor_mult(min(B.w, B.h) / W_FACTOR, h_fine), h_fine, h_coarse)
h_face(F) = clamp(pow2_floor_mult(min(F.w, F.h) / W_FACTOR, h_fine), h_fine, h_coarse)
```

where `pow2_floor_mult(x, h_fine)` is the largest `2^j * h_fine <= x` (or
`h_fine` when `x < h_fine`), and `W_FACTOR` defaults to `4`:

- Every small individual cut (`260 × 260 nm`), small via pad (`<= 2 × 2` vias),
  narrow poly gate channel, or resistor head has `min(w, h) / 4 < 2 * h_fine`,
  so `h_cut(B) == h_fine` and `h_face(F) == h_fine`.
- An `8,620 × 9,380 nm` 156-via `capm_via` footprint on `m5` (`h_fine = 440 nm`)
  has `8,620 / 4 = 2,155 nm` → `h_cut(B) = 4 * 440 = 1,760 nm`; a full
  `10,075 × 10,390 nm` `m4` capacitor `Face` (`h_fine = 280 nm`) has
  `10,075 / 4 = 2,518 nm` → `h_face(F) = 8 * 280 = 2,240 nm` (`h_coarse`); and
  an isolated `10,075 × 10,390 nm` `capm` plate has `least_piece = 10,075 nm` →
  both targets clamp to `10,075 nm`.

Subdivide an intersecting quadtree node `Q` of side `H > h_fine` into 4 children
whenever **any** of the following holds (using **fixed physical halos**, NOT
level-dependent `H` halos, and letting Rule 4's 2:1 balance provide the minimal
graded transition outward):

1. **Coarse ceiling:** `H > h_coarse`.
2. **Proximity to singularities (fixed physical radius, no equipotential
   interior halo):**
   - **Pin exit point `(dx2, dy2)`** (in exact piece-local doubled integers):
     refine to `h_fine` whenever `Q` grown by fixed radius **`h_fine`** holds
     `(dx2, dy2)`. Furthermore:
     - If any leaf `Q` (even at `H <= h_fine`) contains **two or more distinct
       pin exits** on `(net, L)` in its **closed** box `Q`, continue subdividing
       `Q` into 4 child quadrants until every closed leaf holds **at most one
       distinct pin exit**. Because distinct doubled-integer pin exits differ by
       at least `0.5 nm` along `x` or `y`, separation is guaranteed once
       **`H < 0.5 nm`** (strict inequality!), i.e., in at most `p_bound` extra
       levels below `h_fine` where `p_bound = 0` for `2.0 * h_fine < 1.0` and
       **`p_bound = floor(log2(2.0 * h_fine)) + 1`** otherwise (for example, `4`
       extra splits for `h_fine = 4 nm` on `[0, 4]²` with exits `(1, 1)` and
       `(1.5, 1.5)`, which still share closed `[1, 1.5]²` after 3 splits at
       `H = 0.5 nm` and separate on the 4th at `H = 0.25 nm`; and `3` extra
       splits at `0.625 nm` for `h_fine = 5 nm` on `[0, 5]²` with exits
       `(0.5, 0.5)` and `(1, 1)`, all exact in `i128` at
       `scale = 4 * 2^(m + p_max)`).
     - **Synchronous-round adaptive pin-`Face` isolation refinement:** Execute
       pin-`Face` refinement in **synchronous snapshot rounds** (so the mesh is
       100% invariant to `Face` and pin input ordering as well as 90° rotation
       and reflection): in each round, evaluate **all** `(p, F)` pairs with
       `p ∈ closed(F)` simultaneously against the **same** immutable mesh
       snapshot; a pair `(p, F)` qualifies if **every** clipped cell overlapping
       `F ∩ U` in that snapshot contains `p` in its closed box (so bare-metal
       `Builder::pin(p)` alone would short the entire `Face` `F` into `p`'s
       root). Mark the **union** of all leaves `Q` containing `p` in their
       closed box and overlapping `F ∩ U` across all qualifying `(p, F)` pairs,
       and split every marked leaf into 4 child quadrants in one synchronous
       batch before starting the next round, repeating until no `(p, F)` pair
       qualifies. Because every non-empty integer `F ∩ U` contains at least one
       `1 × 1 nm` square with a corner at `L_∞` distance `>= 0.5 nm` from any
       doubled-integer exit `p`, termination is guaranteed once **`H < 0.5 nm`**
       (the exact same `p_bound` bound as multi-pin bisection, exact in `i128`
       at `scale = 4 * 2^(m + p_max)`). For example: on `[0, 560] × [0, 280]`
       (`h_fine = 280`, pin `(280, 140)`) with abutting left/right `Face`s, 1
       round (`H = 140`) yields unshorted cells and sections at `x = 140` and
       `x = 420`; on `[0, 280]²` (`h_fine = 280`, pin `(140, 140)`) with
       left/right `Face`s `[0, 140]` and `[140, 280]`, round 1 (`H = 140`)
       leaves all 4 quadrants touching `(140, 140)`, so round 2 (`H = 70`)
       yields unshorted cells on `[0, 70]` and `[210, 280]` and exact collinear
       sections at `x = 70` and `x = 210` measuring half the injected current;
       and on `[0, 280]²` (`h_fine = 140`, pin `(140, 140)`) with bottom and
       left `Face`s, evaluating both faces on the same snapshot marks SW, SE,
       and NW together in round 1 regardless of `Face` order or transposition.
       (On the no-size-refinement path, likewise evaluate all `(p, F)` pairs on
       the same snapshot and split the union of marked cells each round using
       the orientation-symmetric split rule: bisect `x` if `w > h`, bisect `y`
       if `h > w`, and split on both midlines into 4 equal child squares if
       `w == h`—so e.g. `U = F = [0, 2]²` with a centered pin `(1, 1)` and
       `size = +inf` splits into 4 then 16 squares with exact 90°-rotation and
       transpose symmetry.)
   - **Concave corner of `∂U`:** refine to `h_fine` whenever `Q` grown by fixed
     radius **`h_fine`** holds a concave corner (2:1 balance then grades
     smoothly from `h_fine` → `2 * h_fine` → `4 * h_fine` outward without
     over-refining wide plates).
   - **Cut footprint boundary `∂B_k`:** refine only while `H > h_cut(B_k)` when
     `Q` grown by fixed radius **`h_cut(B_k)`** intersects `B_k` AND `Q` is not
     wholly contained inside `B_k` (**no** halo into the equipotential interior
     of `B_k`).
   - **`Face` boundary `∂F_k`:** refine only while `H > h_face(F_k)` when `Q`
     intersects `∂F_k` (no halo needed since Section 3.4 clips `∂F_k` cleanly
     inside every boundary-crossing leaf and `Builder::faces()` computes exact
     piece-local overlap area on every cell).
3. **Orientation-symmetric local metal width (`w_local`):** Query static 2D BVHs
   over `H_strips` (annotated with subtree `min(w_x)`) and `V_strips` (annotated
   with subtree `min(w_y)`):
   ```text
   w_local(Q) = min( min_{s ∈ H_strips, s ∩ Q ≠ ∅} (s.x1 - s.x0),
                     min_{v ∈ V_strips, v ∩ Q ≠ ∅} (v.y1 - v.y0) )
   ```
   Refine `Q` whenever `w_local(Q) < W_FACTOR * H` (subtrees with
   `min_width >= W_FACTOR * H` prune in `O(1)`). Under 90° rotation, `H_strips`
   and `V_strips` swap identically, so `w_local(Q)` is 100%
   orientation-symmetric.
4. **2:1 face-neighbor balance:** Run a standard bottom-up ripple pass so no two
   face-adjacent leaves (sharing a positive-length horizontal or vertical
   segment inside `U`) differ by more than one quadtree level
   (`H_a / H_b ∈ {1/2, 1, 2}`).

### 3.4 Leaf clipping, pin separation, sliver floor, FVM stencil, and verified fixture count

For each leaf square `Q` of the balanced quadtree (note: **no** additional
quadtree sliver cascade is run after balancing; leaf sizes are fixed solely by
Rules 1–4 above):

- **Wholly interior, feature-boundary-free, chord-free leaf** (`Q ⊆ U`,
  intersecting no `∂B_k` or `∂F_k` and needing no pin/chord separation): emit
  one cell `Q`.
- **Boundary-crossing leaf (canonical `∂U` / `∂B_k` / `∂F_k` Cartesian
  decomposition):** Inside `Q = [qx0, qx1] × [qy0, qy1]`, form sorted leaf-local
  edge arrays `xs_Q` (from `{qx0, qx1}` plus the `x`-coordinates of vertical
  boundary segments of **`∂U ∩ interior(Q)`**, **`∂B_k ∩ interior(Q)`**, and
  **`∂F_k ∩ interior(Q)`**) and `ys_Q` (symmetrically from `{qy0, qy1}` plus
  horizontal segments of **`∂U ∩ interior(Q)`**, **`∂B_k ∩ interior(Q)`**, and
  **`∂F_k ∩ interior(Q)`**). **Never** include raw drawn-rectangle seams that
  lie in `interior(U)`—the decomposition depends strictly on the canonical metal
  union `U`, cut footprints `B_k`, and `Face` rects `F_k`, never on how `U` was
  drawn. Keep every sub-rectangle of `xs_Q × ys_Q` whose open interior lies
  inside `U`, producing pairwise-disjoint rectangular sub-cells that partition
  `U ∩ Q` exactly and never straddle any `∂U`, `∂B_k`, or `∂F_k`.
- **Pin-exit separation, expected final terminal partition, and failure
  behavior:** Do **not** clip a leaf at raw pin coordinates `(px, py)` (which
  can create a shared closed corner cell bridging two exits). Instead:
  1. Rule 2 guarantees every leaf `Q` contains **at most one** distinct pin exit
     `p = (dx2, dy2)` in its closed box (with at most `p_bound` extra splits
     down to `H < 0.5 nm`, represented exactly in `i128` at
     `scale = 4 * 2^(m + p_max)`), so the bare-metal closed cell sets of any two
     distinct pin exits are strictly disjoint. Because `∂B_k` and `∂F_k` are
     clipped inside every leaf, no pin exit `p ∉ closed(B_k)` can share a cell
     with `mesh.over(&B_k)` and no pin exit `p ∉ closed(F_k)` can share a cell
     with `mesh.over(&F_k)`. **Geometric vs. final-root distinction:** Rule 2's
     synchronous-round pin-`Face` refinement guarantees the **geometric**
     property that `F_k ∩ U` retains at least one clipped cell strictly disjoint
     from `p`'s closed box (preventing bare-metal point-pin coarseness from
     shorting `F_k`, e.g. on `[0, 280]²` with `h_fine = 280`, pin `(140, 140)`,
     and left/right `Face`s). Actual cross-section readout eligibility is always
     determined on the **final electrical root graph** (Section 3.5) after
     `Builder::side` (`network.rs:1052`), `Builder::faces`, and `Builder::pin`:
     if an equipotential cut or footprint `B` physically covers both `F_k` and
     `p`, `Builder::side` legitimately joins every cell under `F_k` into `v_B`'s
     electrical root with `p`, leaving zero unshorted horizontal wire faces
     inside `B` (wire current leaving `B` is measured on flanking `∂B` chords,
     or exits vertically through the cut itself if `B` covers the entire pad).
  2. If a leaf `Q` containing that single pin exit `p` is crossed by a distinct
     critical chord line `x_c` (`2 * x_c != dx2`, or symmetrically `y_c`)
     strictly inside `Q`, split `Q` along `x_c`—NOT at `p`—placing `p` strictly
     on its true side of `x_c` with `Mesh::at_exact(p)` touching zero cells on
     the opposite side.
  3. **Expected final terminal partition after union-find:** Two distinct pin
     exits `p1, p2` on `(net, L)` share a final electrical root **if and only
     if** they coincide in exact doubled integers (`p1 == p2`) or touch the same
     cut / compact-array electrical root `v_B` (transitively across touching
     cuts/pins on `∂B`, preserving voltage-divider `vin` `m1` head-contact
     merging)—never merely because a bare metal cell happened to straddle both
     `p1` and `p2`.
  4. **Failure behavior:** If any pin exit falls outside `U` (zero cells hit),
     `Builder::pin` refuses with `Raised::Electromigration` (exact existing
     error); if a final root merges opposite-side pin exits across a required
     diagonal constriction leaving zero unshorted crossing faces, PR #80's
     `diagonal_run` validation (`mesh.rs:2186-2204`) refuses with
     `Raised::Electromigration`.
- **Sliver aspect floor (local to clipped leaf only):** On the positive finite
  `h_fine` quadtree path, when subdividing any clipped rectangle `[w, h]` inside
  `Q` for `aspect`, replace `divisions(long, short, aspect)` with
  `effective_short = short.max(h_fine)` (preserving `aspect == 0.0`,
  `f64::INFINITY`, and `< 0.0` behavior). On the no-size-refinement path
  (`h_fine < 0.0` or `h_fine.is_infinite()`), disable the `h_fine` sliver floor
  and use `effective_short = short` directly (`mesh.rs:456`).
- **Leaf balance vs. emitted-cell thickness ratio (explicit):** 2:1 leaf balance
  bounds adjacent *quadtree leaves*, **not** adjacent clipped boundary cells:
  clipping equal-size `100 × 100` leaves against a boundary 1 nm inside one leaf
  still emits a `1 × 100` sliver adjacent to a `100 × 100` cell (identical to
  today's Cartesian mesh on a 1 nm offset).
- **FVM faces across leaves:** Construct faces between adjacent cells (within a
  clipped leaf and across shared leaf boundaries, via `O(1)`-amortized quadtree
  neighbor queries) using `add_overlaps`'s `shared / gap` formula, where
  `gap = (thickness_a + thickness_b) / 2`.
  - *Hanging-node flux accuracy (explicit):* Across a hanging-node face between
    a `2h` cell and two `h` cells, `shared / gap` produces the **exact** flux
    for an affine potential gradient *normal* to the face, and introduces a
    **spurious transverse flux** (`O(h)` localized bypass error) for an affine
    gradient *tangential* to the face (the same approximation already present in
    `mesh.rs`'s `add_overlaps` whenever adjacent blocks have unequal `q`).
    Because 2:1 balancing caps leaf jumps at 2:1 and Rule 3 refines every
    constant-width straight wire uniformly across its width, straight wires have
    zero longitudinal hanging-node transitions; transitions occur only radially
    around localized features inside wider buses and are validated directly in
    the `//blocks/...` halving benchmark.

#### Exact simulated cell count on a fully specified 1,024-unit GF180MCU fixture

To make the `< 250,000` shared-net and `< 500,000` total-cell gates concrete and
auditable, Stage 3b defines this exact synthetic GF180MCU 1,024-unit MIM array
fixture (all coordinates in integer nanometres, matching `cdac.stk.star`'s
row-bar top-plate topology scaled to 1,024 units):

- **Array grid:** `16` columns (`col = 0..15`) × `64` rows (`row = 0..63`) =
  `1,024` MIM units at `12,000 × 12,000 nm` center-to-center pitch. Plate
  `(col, row)` occupies
  `[12,000*col, 12,000*col + 10,075] × [12,000*row, 12,000*row + 10,390]` on
  both `capm` and `m4` (array body `[0, 190,075] × [0, 766,390]`). Each plate
  holds a centered `12 × 13` grid of 156 `capm_via` cuts (`size_nm = 260`,
  `space_nm = 500`, Stage-2 footprint `B` of `8,620 × 9,380 nm` inset `728 nm` /
  `727 nm` in `x` and `505 nm` in `y`).
- **Shared `top` net (`m5` + all 1,024 `capm` plates):**
  - 1,024 isolated `capm` plates (`10,075 × 10,390 nm` each).
  - One connected `m5` comb: 64 horizontal row bars
    (`[0, 190,075] × [12,000*row, 12,000*row + 10,390]`) joined on the left by
    one `10,000 nm` wide vertical collector spine
    (`[-10,000, 0] × [0, 766,390]`, creating 126 concave corners along `x = 0`),
    with one `10,000 × 10,000 nm` pin at `[-10,000, 0] × [0, 10,000]`.
- **16 bottom-plate column nets (`col0..col15`, 64 plates per net, on `m4` +
  `m3`):**
  - Each `m4` plate `(col, row)` has one `1,000 × 1,200 nm` escape tab on its
    bottom edge
    (`[12,000*col + 4,538, 12,000*col + 5,538] × [12,000*row - 1,200, 12,000*row]`,
    2 concave corners per plate) holding a centered `2 × 2` `via3` array
    (`size_nm = 260`, `space_nm = 260`, Stage-2 footprint
    `[12,000*col + 4,648, 12,000*col + 5,428] × [12,000*row - 990, 12,000*row - 210]`,
    `780 × 780 nm`).
  - Each column net has one vertical `m3` bus (`2,400 nm` wide × `767,590 nm`
    tall, `[12,000*col + 3,838, 12,000*col + 6,238] × [-1,200, 766,390]`)
    connecting all 64 `via3` arrays of that column, with one `2,400 × 2,400 nm`
    pin at its bottom end (`y ∈ [-1,200, 1,200]`).

Running the exact Rules 1–4 + 2:1 balance + canonical `∂U` / `∂B_k` / `∂F_k`
leaf-local Cartesian clipping + local `short.max(h_fine)` aspect rules
(`W_FACTOR = 4`, `K = 3`, GF180MCU `m5 = 440 nm`, `m4 = 280 nm`, `m3 = 280 nm`,
`capm` `least_piece = 10,075 nm`) in an integer-coordinate simulation over this
exact geometry (strictly against `∂U`, `∂B_k`, and `∂F_k`, with zero interior
drawn-rectangle seams) gives:

- **Shared `top` net (`m5` comb + all 1,024 `capm` plates):**
  - `m5` comb (`h_fine = 440 nm`, `h_cut(B) = 1,760 nm`, no `Face`s): **`51,347`
    leaves, `102,843` emitted cells**.
  - 1,024 isolated `capm` plates (`least_piece = 10,075 nm`, `∂F == ∂U`, `D = 1`
    → 4 quadrants each clipped by `B` into 4 sub-cells = `16` cells/plate):
    **`4,096` leaves, `16,384` emitted cells**.
  - **Total `top` net (`m5` + `capm`):** **`119,227` cells** (more than 2×
    headroom under the `< 250,000` gate).
- **16 bottom-plate column nets (`m4` + `m3`):**
  - 1,024 `m4` plates + escape tabs + `via3` footprints (`h_fine = 280 nm`,
    `h_face = 2,240 nm`, `h_cut(via3) = 280 nm`, with `∂F`'s bottom edge at
    `y = 12,000 * row` splitting the 2 tab-neck leaves cleanly between plate and
    tab): **`100` leaves, `136` cells/plate → `139,264` emitted cells**
    (`102,400` leaves total).
  - 16 vertical `m3` buses (`h_fine = 280 nm`, `w_local = 2,400 nm` → `560 nm`
    away from `via3`, `280 nm` at `via3` and pin, no `Face`s): **`10,858`
    leaves, `12,100` cells/bus → `193,600` emitted cells** (`173,728` leaves
    total).
- **Exact grand total across all 17 nets and all 4 wire layers:** **`452,091`
  cells** (below `< 500,000`, a `>37×` reduction from hitting `16,777,216`).
  *(By contrast, a slotted `m5` grid with 945 inter-plate openings under the
  same `h_fine` corner halo measures `~133,120` plate-body `m5` cells + `16,384`
  `capm` = `~150,000` `top`-net cells—still well under `250,000`.)*

### 3.5 Final-root orthogonal cross-sections, coboundary completion, and `poly`

Because Kirchhoff's current law operates on **final electrical roots** (after
cuts, compact footprints, and pin exits merge cells), orthogonal cross-section
extraction and root validation run **after** `self.cuts()`, `self.faces()`, and
`self.pin()`—using `collect_specials` just as PR #80's `finalize_diagonals`
already does:

1. **Natural collinear edge-to-edge runs (with root validation):** Along every
   cell-face line `x = const` or `y = const`, collect every maximal contiguous
   chain of cell faces spanning from `∂U` to `∂U`. Record whether the run is
   **root-clean** (`roots(Low) ∩ roots(High) == ∅` and every face satisfies
   `root_of(a) != root_of(b)`). Note that local root disjointness across a
   single arm chord (such as the lower arm `x = 4, y ∈ [0, 4]` of a rectangular
   ring `[0, 12]² \ [4, 8]²`) gives a valid **local section reading across that
   arm**, NOT a global partition of the entire ring—PR #80 diagonal pruning
   therefore requires an exact global signed boundary identity on the final
   electrical graph (Section 3.6).
2. **Critical-coordinate chord completion (`X_crit`, `Y_crit`):** Collect every
   vertical `∂U` segment x-coordinate, every `∂B_k` and `∂F_k` vertical edge,
   and every pin exit `dx2` (when even, or flanking chords) on the piece into
   `X_crit` (symmetrically `Y_crit` for horizontal edges and `dy2`). For each
   `x_c ∈ X_crit`, decompose `{x_c} ∩ interior(U)` into maximal contiguous
   vertical chords `C = {x_c} × [y_lo, y_hi]` (excluding degenerate
   exterior-only chords). Charge every chord inspection and root deformation
   visit (including rejected chords) to an explicit work budget
   `MOST_ORTHO_STEPS` (e.g. `1 << 26` per net) and every emitted face entry to
   `MOST_SECTION_FACES` (e.g. `1 << 24` per net).
   - If `C` already has a natural collinear edge-to-edge run covering
     `[y_lo, y_hi]`, reuse it (validating roots as below).
   - Otherwise, construct the chord's **final-root local section** across both
     its interior-crossing and collinear segments:
     - **Chord cell set `S_chord` (handles partially aligned chords):** Include
       every cell whose open interior intersects `{x_c} × (y_lo, y_hi)` **and**
       both adjacent cells `(a, b)` of every vertical face lying on
       `{x_c} × (y_lo, y_hi)`.
     - **Whole-section side assignment (`C_L` and `C_H`):** Cells with
       `c.x1 <= x_c` go to `Low`; cells with `c.x0 >= x_c` go to `High`.
       Interior-crossing cells with `c.x0 + c.x1 < 2 * x_c` go to `Low`, and
       `> 2 * x_c` go to `High`. For exact center ties
       (`c.x0 + c.x1 == 2 * x_c`) and any symmetrically straddling `SpecialNode`
       root `s` (`s.x0 + s.x1 == 2 * x_c`), define two **whole-section**
       assignments: `C_L` assigns all tied cells and tied straddling roots to
       `Low`, and `C_H` assigns all of them to `High`, so reflection `x -> -x`
       exchanges `C_L ↔ C_H` identically.
     - **Final-root deformation and validation:** Lift the partition to final
       electrical roots (`root_of`). If any non-tied `SpecialNode` `s` touches
       both `Low` and `High`, assign `s` wholly to the side of its bbox center
       (`s.x0 + s.x1 < 2 * x_c` → `Low`, `> 2 * x_c` → `High`) when `s` stays
       within the chord's local strip, does not merge opposite-side terminals,
       and leaves non-empty unshorted crossing faces
       (`root_of(a) != root_of(b)`).
       - **When no valid unshorted root-separating cut exists at `x_c`** (for
         instance, a compact via array `B` spans the full chord `[y_lo, y_hi]`
         so every path across `x_c` passes through `v_B` with zero unshorted
         metal faces): skip emitting a degenerate zero-face cut at `x_c`.
         Instead, wire current entering or leaving `B` is captured by whichever
         flanking edges `B.x0`, `B.x1` have a non-empty interior chord
         `{x} ∩ interior(U)` (both edges are already in `X_crit` and clipped
         cleanly on `∂B`; if `B` sits flush against a wire end, no metal extends
         past that end so only the interior flank carries wire current; if `B`
         covers an isolated metal pad from end to end, all current enters and
         leaves vertically through the cut itself).
     - **Exact signed-face condition for collapsing `{C_L, C_H}` to `C_L`:** Let
       `R_reassigned` be the set of final roots assigned to `Low` in `C_L` and
       to `High` in `C_H`. When `R_reassigned` is empty (`C_L` and `C_H` are
       identical), emit the single cut. Otherwise, collapse `{C_L, C_H}` to the
       single representative `C_L` **if and only if all three hold**:
       1. The layer is non-`poly` (potential samples are not required);
       2. Every root `u ∈ R_reassigned` is strictly source-free (no `Face`, cut,
          or pin injection); **and**
       3. In the final electrical root graph `G`, the exact signed face
          difference `faces(C_H) - faces(C_L)` **equals** `±∂_G(R_reassigned)`
          (every incident edge of `R_reassigned` in `G`—including any transverse
          branch face past a chord endpoint, such as a north face into a T-arm—
          is accounted for with zero leftover edges). Whenever any of (1)–(3)
          fails, emit **both** whole-section cuts `{C_L, C_H}` (keeping
          `Network.signs: Vec<i8>` unchanged) so reflection exchanges the pair
          identically.
     - **Distributed `Face` source bound:** On source-free wire layers
       (`m1`–`m3`, `m5`, `poly` outside gates), a root-clean local cut measures
       the exact current crossing that arm across `{x_c} × [y_lo, y_hi]`. On
       capacitor plates (`capm`, `m4`), a coarse straddling cell of width `H`
       shifts at most the uniform `Face` injection inside its `±H / 2` band
       (`O(H / L_plate)`).
3. **Compatibility with `wires()`, `crosses()`, `Drawn::holder`, and consistent
   `poly` sampling (`poly.rs::averaging`):**
   - `wires()` (`measuring.rs:1944`) and `crosses()` (`measuring.rs:516`) handle
     both `Span::Axis` and `Span::Diagonal`. `Drawn::holder` and
     `Drawn::crossed` attribute any section using its **nominal `Span`
     geometry** (consistent with PR #80's existing attribution of
     coboundary-deformed `Span::Diagonal` cuts).
   - **Consistent fixed-offset `poly` sampling with explicit Neumann boundary
     stencil:** Using adjacent cell centers on collinear sections and `x_c ± d`
     on coboundary sections causes the drop across an affine potential to jump
     if a section switches from coboundary to collinear under mesh halving
     (`size = 0.5`). Therefore, for **every** `poly` `Span::Axis` section at
     `x_c` (whether collinear or coboundary-completed), use **one consistent
     rule** recording length-weighted `SectionEnds` along the **fixed physical
     sampling lines** `x_L = x_c - d` and `x_R = x_c + d` across `[y_lo, y_hi]`,
     where `d = min(poly_min_width / 2, dist_left, dist_right)`, and `dist_left`
     (`dist_right`) is the **chord-wide minimum clearance** from
     `{x_c} × (y_lo, y_hi)` to the first left (right) exterior boundary of `U`
     across the chord's entire open span `(y_lo, y_hi)`—computed directly from
     the maximal strips of `H_strips` crossing `x_c` on `(y_lo, y_hi)` as
     `min(x_c - s.x0)` and `min(s.x1 - x_c)` (and transposed via `V_strips` for
     horizontal chords). This guarantees that both sampling segments
     `{x_L} × [y_lo, y_hi]` and `{x_R} × [y_lo, y_hi]` stay inside `U` (in
     interior metal or on `∂U`) at every sampled ordinate `y ∈ [y_lo, y_hi]`:
     - *Exact stencil (including hanging nodes and `∂U` boundaries):* Partition
       `[y_lo, y_hi]` into vertical sub-segments `Δy` lying inside each cell `c`
       intersected by the sampling line `x = x_s` (further split by neighbor
       overlap intervals along the face toward `x_s` whenever `c` meets a
       hanging-node interface!). On each sub-segment `Δy`: if a face-adjacent
       metal neighbor `n` exists on the `x_s` side of `c`'s center (`cx_c`),
       linearly interpolate between `V(c)` and `V(n)` across `[cx_c, cx_n]`;
       where `x_s` lies between `cx_c` and an **exterior boundary `∂U`** (for
       example when `d = dist_left` puts `x_L` right on `∂U`), evaluate as
       constant `V(c)` (the exact first-order zero-flux Neumann boundary
       condition `∂V / ∂n = 0` on `∂U`).
     - *Scope distinction:* This guarantees **per-chord sampling consistency**
       (the same fixed chord `x_c` samples the same two physical lines across
       both collinear and coboundary extraction paths and under mesh halving).
       Because `Drops::add` (`poly.rs:717`) takes `max - min` across *all*
       sampled sections of a run, halving `size = 0.5` can still add sections
       closer to a run's ends and slightly move the full run's drop (bounded by
       the separate `poly` halving baseline).

### 3.6 Integration with PR #80 diagonal cross-sections

Stage 3 cannot reuse PR #80's Cartesian `inside[gx[a].0 * rows + gy[b].0]`
discovery path or pre-cut `CrossingSums` / `pair_certificates`, because those
certify orthogonal cutset widths assuming every coarse Cartesian grid line emits
a full orthogonal section. Stage 3 integrates PR #80 cleanly and soundly:

1. **Visibility discovery directly on `H_strips`:** Port concave corner
   detection and `TrapezoidMap` strict-interior visibility directly onto the
   exact `H_strips` union decomposition (eliminating both the dense `inside`
   array and `find_diagonals_exact_i64`'s coarse tensor-product grid), charging
   every step to `DiagonalBudget`.
2. **Conservative final-electrical-graph KCL pruning certificate (with isolated
   pruning step budget):**
   - Disable legacy Cartesian grid-based `CrossingSums` / `pair_certificates`
     completely.
   - Perform current-density diagonal pruning strictly in the post-cut
     finalization pass on the **final electrical root graph `G`** (whose
     vertices are final electrical roots `u` and whose edges are unshorted mesh
     faces `e = (root(a), root(b))`), after all `Span::Axis` sections and final
     diagonal candidate readouts `faces(D)` are known:
   - **Conservative sufficient policy (sign-symmetric single-subset boundary
     identity over full equivalence pairs):**
     - **Collapsed equivalence pairs evaluated before discarding
       representatives:** When a diagonal pair `{D_L, D_H}` satisfies the
       Section 3.6 item 3 collapse test (making `D_L` and `D_H` KCL-equivalent
       on every electrical solution), decide pruning **before** discarding
       `D_H`: the collapsed pair is pruned if **either** `D_L` **or** `D_H`
       admits a valid certificate (so X/Y reflection swapping `D_L ↔ D_H` always
       reaches the same prune/keep decision!). When `{D_L, D_H}` does not
       collapse, each emitted variant `D_v ∈ {D_L, D_H}` is evaluated
       independently. Symmetrically, when
       `0 < piece_diagonals.len() <= MAX_PRUNED_DIAGONALS`, for every collapsed
       `Span::Axis` section `S_i` (where `{C_L, C_H}` collapsed to `C_L` in
       Section 3.5) that passes the symmetric witness face cap
       `max(|C_L|, |C_H|) <= MAX_PRUNE_FACES` (and the piece-level
       `MAX_PRUNE_INDEX_FACES` witness-storage pre-check below), temporarily
       retain **both** KCL-equivalent face sets `{faces(C_L), faces(C_H)}` as
       the witness family for `S_i` (with the identical reported length
       `S_i.length()`), allowing a certificate to use either `C_L` or `C_H` for
       `S_i`; pieces with zero or `> MAX_PRUNED_DIAGONALS` candidates and
       sections exceeding `MAX_PRUNE_FACES` on either `C_L` or `C_H` never
       retain `C_H` and are never indexed.
     - **Certificate definition:** A diagonal variant `D` is certified by a set
       of `1 <= k <= MAX_PRUNE_K` (default `MAX_PRUNE_K = 2`) **actually
       emitted** `Span::Axis` sections `{S_1, ..., S_k}` (choosing one
       KCL-equivalent face set `F_i ∈ {faces(C_{L,i}), faces(C_{H,i})}` per
       witness `S_i`) **if**:
       1. There exists a single finite subset `R` of vertices (final electrical
          roots) of `G` with `|R| <= MAX_PRUNE_ROOTS` (default `64`) and
          incident-edge sum `∑_{u ∈ R} deg_G(u) <= MAX_PRUNE_BALL_EDGES`
          (default `512`) such that **every root `u ∈ R` is strictly
          source-free** (not in `cut_roots`, not in `pin_roots`, and touched by
          zero `Face` contacts);
       2. In `G`, the exact signed edge coboundary **`±∂_G(R)`** (accepting
          either sign `s_R ∈ {+1, -1}` so reflecting `D` preserves the exact
          same certificate on the same source-free subset `R`) equals
          `faces(D) ⊔ (- ∑_i s_i · F_i)` (`s_i ∈ {+1, -1}`) with **zero
          unexplained residual edges**—uniquely checked in incidence-dependent
          time **`O(|faces(D)| + ∑_i |F_i| + ∑_{u ∈ R} deg_G(u))`** (strictly
          bounded by `O(MAX_PRUNE_FACES + MAX_PRUNE_BALL_EDGES)` under the
          pre-checks below) via BFS over `G \ supp(E_target)` from the forced
          endpoints of `E_target`, adding `deg_G(u)` before scanning `u`'s
          neighbors and rejecting whenever any edge weight `∉ {-1, +1}`, any
          reached root is sourced, `|R| > MAX_PRUNE_ROOTS`,
          `∑_{u ∈ R} deg_G(u) > MAX_PRUNE_BALL_EDGES`, or any residual edge
          remains; and
       3. The reported lengths of `{S_1, ..., S_k}` satisfy
          `cutset_fits(sum_i S_i.length(), multi_factor, D.length())`
          (preserving PR #80's bidirectional `1 + steady / reversing` switching
          inflation). *(This single-subset test is sufficient, not necessary;
          any candidate failing it simply declines pruning and is finalized as a
          diagonal section.)*
   - **Orientation-invariant symmetric work & cardinality pre-checks (no
     `Span::cmp_key` order-dependent truncation, bounded incidence work, and
     zero `DiagonalBudget` starvation):** Never truncate a pruning loop mid-scan
     in coordinate (`Span::cmp_key`) order or via a cross-diagonal step counter
     that reverses under reflection. Instead, bound every phase of pruning
     strictly with **rotation- and reflection-invariant graph-cardinality and
     incidence pre-checks** isolated from `DiagonalBudget`:
     1. **Piece-level diagonal-count and witness-index pre-checks:** Use the
        same `0 < piece_diagonals.len() <= MAX_PRUNED_DIAGONALS` (default
        `4,096`, known from `meshed_raw` before post-cut orthogonal extraction,
        matching `network.rs:1327`) gate for **both** non-emitted `C_H` witness
        retention and witness-index construction. When that gate holds, apply
        the symmetric cap `max(|C_L|, |C_H|) <= MAX_PRUNE_FACES` (`256`) before
        retaining any `C_H` face list or indexing any witness family—any emitted
        `Span::Axis` section exceeding `MAX_PRUNE_FACES` on either `C_L` or
        `C_H` is immediately excluded (so a million-face section never allocates
        retained `C_H` faces or enters the index). Track
        `total_witness_faces = ∑_S witness_faces(S)` over those eligible
        sections (counting `|C_L| + |C_H|` when collapsed with `C_L != C_H`,
        else `|C_L|`, stopping further `C_H` retention if the monotone sum
        exceeds `MAX_PRUNE_INDEX_FACES = 1 << 18 = 262,144`). Whenever
        `piece_diagonals.len() == 0`,
        `piece_diagonals.len() > MAX_PRUNED_DIAGONALS`, **or**
        `total_witness_faces > MAX_PRUNE_INDEX_FACES`, drop any staged `C_H`
        lists immediately, allocate **no** witness indexes, and skip pruning
        uniformly for **all** diagonals on that piece (keeping all of them); all
        staged `C_H` lists and witness indexes are likewise dropped as soon as
        the piece's diagonal finalization completes.
     2. **Per-variant symmetric face, ball-incidence, adjacency-scan, and
        witness pre-checks:** For a diagonal variant `D`:
        - **Face-list cap (`MAX_PRUNE_FACES = 256`):** If
          `|faces(D)| > MAX_PRUNE_FACES`, decline pruning for `D` immediately
          (`O(1)`).
        - **Source-free ball & edge-incidence cap (`MAX_PRUNE_ROOTS = 64`,
          `MAX_PRUNE_BALL_EDGES = 512`):** Expand `B(D)` starting from all
          **source-free** roots incident to `faces(D)` (hop `0`) up to
          `MAX_PRUNE_HOPS` (default `8`) across source-free roots in `G`,
          summing `deg_G(u)` **before** scanning `u`'s neighbors and stopping
          early only if `|B(D)| > MAX_PRUNE_ROOTS` or
          `∑_{u ∈ B(D)} deg_G(u) > MAX_PRUNE_BALL_EDGES` (both are monotone sums
          of non-negative graph invariants, so the accept/decline decision is
          100% independent of traversal order and runs in
          `O(MAX_PRUNE_BALL_EDGES)`).
        - **Adjacency-scan cap (`MAX_PRUNE_SCAN = 256`) and witness collection
          (`MAX_PRUNE_WITNESSES = 16`):** When piece-level pre-check (1) passes,
          build once per piece two `O(total_witness_faces)` (strictly
          `<= MAX_PRUNE_INDEX_FACES`) adjacency maps over only the
          `max(|C_L|, |C_H|) <= MAX_PRUNE_FACES` witness families (indexing
          **both** `C_L` and `C_H` faces for every eligible collapsed axis
          section): `adj_sec(u)` (sections incident to root `u`) and
          `edge_sec(e)` (sections sharing graph edge `e`). Before scanning any
          entries, compute the total incidence length
          `scan_len = ∑_{u ∈ B(D)} |adj_sec(u)| + ∑_{e ∈ faces(D)} |edge_sec(e)|`
          in `O(|B(D)| + |faces(D)|)` time; if `scan_len > MAX_PRUNE_SCAN`,
          decline pruning for `D` immediately without scanning. Otherwise scan
          those lists to form the full eligible witness set `W(D)` of eligible
          emitted `Span::Axis` sections that **either** touch `B(D)` **or**
          share a face directly with `faces(D)` (so a witness canceling a face
          between two sourced roots, such as `x = 4` on the 9-cell regression,
          is included!) and satisfy
          `cutset_fits(S.length(), multi_factor, D.length())`; if
          `|W(D)| > MAX_PRUNE_WITNESSES`, decline pruning for `D`.
     3. **Exhaustive within bounds:** Whenever all symmetric pre-checks pass,
        exhaustively test **every** `1 <= k <= MAX_PRUNE_K` subset of `W(D)`
        fitting `cutset_fits` (at most `16 + 120 = 136` subsets, each running in
        strictly `O(MAX_PRUNE_FACES + MAX_PRUNE_BALL_EDGES)` time) with no
        mid-loop cutoff. Because `piece_diagonals.len()`, `total_witness_faces`,
        `|faces(D)|`, `|B(D)|`, `∑_{u ∈ B(D)} deg_G(u)`, `scan_len`, `|W(D)|`,
        the eligible witness families `{C_L, C_H}`, and the pair `{D_L, D_H}`
        are all invariant under 90° rotation and X/Y reflection, **the
        prune/keep decision is 100% orientation- and reflection-invariant both
        below and above every cap**, witness-index storage is bounded by
        `O(MAX_PRUNE_INDEX_FACES)`, and pruning never touches `DiagonalBudget`.
        If the main `DiagonalBudget` itself (`diagonals_left`, `faces_left`,
        `steps_left`) is exhausted during discovery or finalization, refuse
        cleanly with `Raised::Memory` (never silently dropping a required
        diagonal).
3. **`collect_specials` and reflection-equivariant `diagonal_run` on quadtree
   cells:** Generalize `SpecialNode` and `diagonal_run` from `(i, j)` Cartesian
   block indices to piece-local cell bounding boxes and quadtree overlap queries
   over the diagonal's bounding box, retaining PR #80's exact root-level
   coboundary deformation, unshorted-face validation (`mesh.rs:2186-2204`),
   `poly` `KeepAllDiagonals` policy, and fixed overlap-box `SectionEnds`.
   - **Reflection-equivariant whole-section `{D_L, D_H}` tie handling (replacing
     PR #80's `side == 0 → Low` rule, `mesh.rs:1763`):** Just as Section 3.5
     handles orthogonal center ties, define two whole-section diagonal side
     assignments: **`D_L`** assigns all cells centered exactly on the diagonal
     (`side == 0`) and all symmetrically straddling `SpecialNode`s to `Low`, and
     **`D_H`** assigns all of them to `High` (so reflection exchanges
     `D_L ↔ D_H` identically). Let `R_reassigned` be the set of final roots
     assigned to `Low` in `D_L` and to `High` in `D_H` after root-level
     deformation. When `R_reassigned` is empty (`D_L == D_H`), emit the single
     section; otherwise mark `{D_L, D_H}` as **collapsible** **if and only if**
     the layer is non-`poly`, every root `u ∈ R_reassigned` is strictly
     source-free (no `Face`, cut, or pin injection), and
     `faces(D_H) - faces(D_L) == ±∂_G(R_reassigned)` with zero leftover edges.
     Run item 2's pruning test **before** discarding `D_H` on collapsible pairs
     (pruning the pair if either `D_L` or `D_H` certifies, else emitting the
     single representative `D_L`); when non-collapsible (such as a stepped neck
     with a `Face` injecting into a diagonal-centered tied cell), evaluate `D_L`
     and `D_H` independently for pruning and `mesh.rs:2186-2204` unshorted-face
     validation, emitting every surviving variant. Charge every discovery,
     deformation, and face-storage visit to `DiagonalBudget`.

### 3.7 `matching` (`same_wiring`) symmetry and phase-invariance

`matching_measures::wiring` uses `em_network::networks_without_sections`. Under
Stage 3:

- **Purely symmetric pieces** (mirrored or 90°-rotated pairs on independent
  pieces or on a symmetric shared bus): because the quadtree root is anchored on
  the piece's exact bounding-box midpoint `(cx, cy)` and every refinement rule
  is invariant under translation, 90° rotation, and reflection (within the
  representable world-`f64` contract of Section 3.2), two symmetric members
  receive **identically symmetric meshes** (`0.000%` artificial mismatch).
- **Separating numerical phase sensitivity from physical tail effects:**
  Attaching a real metal tail along a finite span of a bus physically alters the
  bus's resistance (current can detour into the tail along its attachment span
  even with zero net current leaving the tail), while also shifting `(cx, cy)`.
  Stage 3 tests these two effects **separately**:
  1. **Isolated numerical phase-shift test (fixed geometry, offset-padded
     root):** Hold a symmetric matched pair on a shared wide bus (`4–10 µm`)
     completely fixed in geometry, size the padded root depth `D_pad` as the
     smallest integer satisfying
     **`2^(D_pad) * h_fine >= max(W, H_box) + 2 * h_coarse`** (guaranteeing at
     least `h_coarse` margin on every side of the piece even when
     `S == h_coarse` along one axis!), and shift the root anchor
     `(cx + δx, cy + δy)` across `[0, h_coarse)²` in `h_fine / 4` steps to
     measure pure discretization phase asymmetry (target `< 0.2%`, hard gate
     `< 0.5%`).
  2. **Physical asymmetric-tail test vs. fine reference:** Attach an asymmetric
     tail to the shared bus and compare the quadtree matching spread against a
     `size = 0.25` fine reference mesh of the exact same geometry.
- **Note on `Wiring.networks` retention:** `matching/wiring.rs` retains every
  built `Network` in `Wiring.networks` for the lifetime of `Wiring`. Stages 2–3
  reduce each retained `Network` by >30×; adding an LRU bound on
  `Wiring.networks` (analogous to `Wiring.factor_cache`) is a small, localized
  follow-up if future multi-net matching cells grow further.

### 3.8 `Index`, `wires()`, and `Drawn` scaling

At the `334c78472` baseline, both `network.rs:251` and `measuring.rs:1944`
(`wires()`) used the fixed `BUCKET = 2000` nm inclusive hash grid
(`MOST_ENTRIES = 1 << 24`). Because `Index::squares` (`network.rs:257`) included
both `x0.div_euclid(2000)` and `x1.div_euclid(2000)`, an aligned `1 mm × 1 mm`
square spanned `501 × 501 = 251,001` entries—so 64 such boxes fit
(`16,064,064 < 2^24`), while 67 tripped `MOST_ENTRIES`.

At that baseline, two additional scans in `measuring.rs` had to be accounted for
when substantiating runtime on large arrays:

- **`wires()` axis-run active-list scan (`measuring.rs:1977-1997`):** Scaled as
  `O(|over| * active_runs)` for over-limit EM sections (zero work on passing
  layers, and `O(|poly_sections| * active_runs)` in `poly.rs`).
- **`Drawn::holder` / `Drawn::crossed` (`measuring.rs:482-501`):** Linearly
  scanned `drawn.rects(&section.layer)` per reported section. Indexing
  `Drawn.shapes` with the Stage-3 2D BVH improves multi-section query cost to
  **`O(visited_nodes + tested_candidates)`** for `holder` and
  **`O(visited_nodes + tested_candidates + k log k)`** for `crossed` (sorting
  the `k` matched indices to preserve original shape order)—sublinear on typical
  axis-aligned and localized queries, though still `O(N)` worst-case for a long
  diagonal skimming a staircase of disjoint bounding boxes—for example
  `[10i, 10i + 1] × [10i + 2, 10i + 3]` above `y = x`, which visits `Θ(N)` BVH
  nodes with `k = 0`.

*Implemented state:* Production `wires()` moved to the
`O((N + R) log M log^2 N)` `WireSweepIndex` sweep-line in Stage 3a. In Stage 3b,
`Index` in `network.rs` uses a lazy `D_4`-symmetric `StaticBvh<Rect, usize>`
(removing the throwaway per-net bucket map in `index_members` and metering
`Builder::implant` lookups via level-atomic BFS), and `Drawn::crossed` /
`Drawn::holder` in `measuring.rs` use layer size and planned query count
(`Drawn::prepare_layer`, with an `O(log n)` query threshold
`max(4 * ceil(log2(n)), 20)` for layers of `>= 32` shapes) so worst-only and
few-row layers avoid BVH construction and index storage (while `holder` avoids
allocating a `HashSet` on both paths) and multi-section failing and poly layers
amortize a per-layer `StaticBvh<Rect, usize>`.

## Steps

Each stage ships as one or two focused PRs with clean rollback boundaries:

1. **PR 1 (Stage 1a — Diagnostics, streaming `measure_states` /
   `measure_poly_entering`, and per-net + cumulative budgets):**
   - Enrich `Raised::Memory` messages with net/layer/piece/contributor details.
   - Stream nets in `measure_states` and `measure_poly_entering`; preserve
     `!held.is_empty()` checks and per-state `contactless` problem ordering.
   - Split streaming `MOST_NET_CELLS` (`1 << 24`) + `MOST_TOTAL_CELLS`
     (`1 << 27`) passing `net_cells_left.min(total_cells_left)` pre-allocation,
     and split all four `DiagonalBudget` counters into per-net storage +
     cumulative work guards; retain cumulative caps on collecting `networks()` /
     `networks_without_sections()`.
   - Gate: zero bit-level drift on all passing `//blocks/...` EM,
     `poly_currents`, and `narrow_poly` reports; unit tests for diagnostics,
     multi-net streaming, and all four diagonal counters.
2. **PR 2 (Stage 1b — `sparse::solve_columns_with`, sparse `Feeds`, chunked
   solves, flat derived waves, streaming `no_pin`, and output-figure-aware
   single/tiled `response`):**
   - Add `Factored::solve_columns_with` in `ledare/signoff/sparse/lib.rs` (with
     `workspace.n`, `columns <= workspace.columns`, `column_offset` overflow,
     and scratch-fit checks).
   - Convert `Feeds` to sparse `node_shares` / `region_shares` with exact
     duplicate accumulation order, non-finite dense fallback in `product()`,
     `no_pin`, `poly.rs::exactly`, and `poly.rs::left_out_on`, `-0.0` key
     preservation, and exact `sum_sparse` matching `third_party/numpy/numpy.rs`
     (returning `+0.0` on empty slice and preserving depth-dependent and
     `Keep::Right` buffer-join NaN rules).
   - Implement logical-order pre-solve RHS validation, zero-unknown
     (`size == 0`) metadata preservation, combined `rhs + Workspace` chunk
     sizing, `worst::BatchRecorder`, `poly::DropsBatch`, `Derive::amperes_flat`
     returning `(times, flat_amperes)` / `wave_currents_only` (preserving
     `wave()`'s exact `regions()` → `times()` → `amperes` → `gross` error
     precedence, `places[k] == None` zero-series handling, optional `gross`,
     length-1 broadcast, and quiet-inlet read errors) in `measure_net`'s initial
     pass and `figures_over`'s held and derived loops, bounded streaming
     `no_pin` (validating all `&feeds.regions` and preserving `share * 0.0`
     non-finite NaN semantics), the `periods.len() == 1` fast path in
     `figures::over_periods_seen`, and output-figure-aware concatenated
     `LANES = 4`-aligned row tiling via `Store::record_range`.
   - Gate: bit-for-bit identical figures on all `//blocks/...` reports + unit
     tests covering `kept.len() == 0`, `size == 0` all-grounded, `B = 1`,
     `B = 2` with `5` kept columns, col-0 overflow vs. col-1 `NaN`, `sum_sparse`
     against dense `signoff_numpy::sum` (including `&[] == +0.0`,
     `[0.5, 0, 0, 0, 0, 0, 2^-54, 2^-54]`, `n < 8`, `8..=128`, `> 128`, `8192`,
     and NaN payloads), `BatchRecorder` on `[1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9]`,
     all-negative `[-2, -1]`, and `[+1.0, NaN]`, `DropsBatch` on `[1.0, NaN]`,
     `wave_currents_only` (missing `gross`, length-1 broadcast `gross`,
     quiet-only `StoredEntering` region, quiet-inlet read error,
     `places[k] == None`, `times()` error precedence over bad row length,
     invalid `gross` length), streaming `no_pin` (full `&feeds.regions`
     validation, non-finite share × missing `left_out`, and mismatched lengths),
     concatenated `T = 4` tiling with `n_sec % 4 != 0` and high-activity
     low-region nets, and `-0.0` from `poly.rs::exact_dot`.
3. **PR 3 (Stage 2 — Compact cut-array footprinting before meshing):**
   - Extract `plan_cuts()` in `Builder::new` before meshing while keeping raw
     projected obstacles (`joining`) distinct from attached arrays (`cuts`).
   - Implement all four exact soundness guards (`wide_area()` `u128`
     containment, symmetric disjointness including raw projected obstacles,
     closed `f64` pin-exit exclusion + bidirectional `Π_fp == Π_raw` combined
     final-mesh check + `near_f64_limit` guard, and widened/clipped `i128`
     `u128` `ceil(gap / 2)` cover).
   - Run the full `//blocks/...` EM, `poly_currents`, `narrow_poly`, and
     `matching` benchmark (recording a fresh `poly_currents`/`narrow_poly`
     `size = 0.5` halving baseline first) and add unit tests covering Sol's
     `(7,7)+(9,10)`, `(8,7)+(8,13)`, `4000×4000` subdivision-merge
     `(1400,2820)+(1600,2820)`, `4000×4000` subdivision-split
     `(1300,2820)+(1350,2820)+(1400,2820)`, multi-array `y`-band projection,
     filled grids, hollow rings, L-shapes, staggered `via1`/`via2`, overlapping
     candidate footprints, and unattached raw cut obstacles.
4. **PR 4 (Stage 3a — Quadtree mesh core, final-root coboundaries, PR #80
   `H_strips` diagonal integration, and consistent `poly` fixed-offset
   sampling):**
   - Implement the sparse, 2:1-balanced, symmetrically anchored piece-local
     quadtree in `mesh.rs` with dynamic scaled exact `i128` dyadic coordinates
     (`scale = 4 * 2^(m + p_max)`), exact piece-local doubled-integer pin
     lookup, piece-local `Builder::faces()` overlap areas
     (`local_overlap_area`), strict `H < 0.5 nm` multi-pin bisection and
     adaptive pin-`Face` unshorted-readout refinement, canonical
     `∂U`/`∂B_k`/`∂F_k` leaf-local Cartesian clipping (never interior
     drawn-rectangle seams), bounding-box and `effective_short = short` handling
     for the no-size-refinement path (`h_fine < 0.0` or `±inf`),
     `H_strips`/`V_strips` `min_width` BVHs, canonical per-piece `least_piece`,
     fixed physical halos + size-adaptive `h_cut(B)` / `h_face(F)`, local-only
     sliver aspect floor `short.max(h_fine)`, `MOST_ORTHO_STEPS`,
     `MOST_SECTION_FACES`, and final-root collinear + coboundary `Span::Axis`
     extraction (with whole-section `{C_L, C_H}` and the
     `faces(C_H) - faces(C_L) == ±∂_G(R_reassigned)` collapse rule).
   - Port PR #80 concave corners and `TrapezoidMap` visibility directly onto
     `H_strips`; replace legacy Cartesian pre-cut pruning with conservative
     sign-symmetric final-electrical-graph `±∂_G(R)` KCL certificates evaluated
     over full collapsible `{D_L, D_H}` and `{C_L, C_H}` pairs under
     orientation-invariant cardinality caps (`MAX_PRUNE_WITNESSES`,
     `MAX_PRUNE_ROOTS`, `MAX_PRUNE_HOPS`, `MAX_PRUNED_DIAGONALS`); generalize
     `collect_specials` and `diagonal_run` to quadtree cells with
     reflection-equivariant whole-section `{D_L, D_H}` tie handling; switch
     `poly` `Span::Axis` averaging to consistent fixed-offset `x_c ± d`
     `SectionEnds` (with chord-wide `H_strips`/`V_strips` clearance and the
     one-sided Neumann boundary stencil).
   - Benchmark `K = 3` vs. `K = 4` (with `W_FACTOR = 4`) across all
     `//blocks/...` (`electromigration`, `poly_currents`, `narrow_poly`,
     `matching`), mesh-halving, rotation/reflection invariance, and
     offset-padded fixed-geometry phase sweep.
5. **PR 5 (Stage 3b — In-tree synthetic 1,024-unit MIM array stress suite,
   `Index`/`Drawn` BVH hardening, and decision updates):**
   - Add the reproducible in-tree synthetic 1,024-unit GF180MCU MIM array
     fixture specified in Section 3.4 verifying `electromigration_report` and
     `matching_report` cell counts, peak RSS, and single-CPU wall time.
   - Replace `Index` in `network.rs` and `measuring.rs::wires` (and index
     `Drawn.shapes` with the Stage-3 2D BVH for
     `O(visited_nodes + tested_candidates)` queries).
   - Update `docs/internal/decisions/signoff.md` with measured accuracy,
     halving, runtime, and RSS numbers.

## Acceptance criteria and benchmarks

Per-stage merge gates:

- **Stage 1 (PR 1, PR 2):** Criteria **1** and **7**.
- **Stage 2 (PR 3):** Criteria **2** (`//blocks/...` EM accuracy and Stage-2
  regression tests), **3** (fresh `poly_currents`/`narrow_poly` halving baseline
  and accuracy), **4** (`//blocks/...` matching accuracy), and **7**.
- **Stage 3a (PR 4):** Criteria **2–5** and **7**.
- **Stage 3b (PR 5):** Criteria **2–7** (re-running all `//blocks/...` accuracy,
  poly, matching, and rotation/reflection regressions plus Criterion **7**'s
  full test/lint gates alongside Criterion **6**'s 1,024-unit scaling fixture,
  since PR 5 replaces production `Index` and `Drawn` geometry queries in
  `network.rs` and `measuring.rs`).

1. **Stage 1 bit-exactness:** All existing passing `//blocks/...`
   electromigration, `poly_currents`, `narrow_poly`, and `matching` reports
   match `main` at `334c78472` bit-for-bit; all forced-chunking (`B = 1`,
   `B = 2` with remainder), concatenated row-tiling (`T = 4` with
   `n_sec % 4 != 0`), `sum_sparse`, `BatchRecorder`, `DropsBatch`,
   `Derive::amperes_flat` (`regions()` → `times()` → `amperes` → `gross` error
   precedence and `places[k] == None`), streaming `no_pin` (full
   `&feeds.regions` validation and `share * 0.0` non-finite NaN semantics),
   zero-unknown, and non-finite/`-0.0` unit tests match reference runs
   bit-for-bit.
2. **Electromigration accuracy across all blocks (`//blocks/...`):** Compared
   against the current `MESH_SIZE = 1.0` grid mesh (and validated with a
   mesh-halving pass `size = 0.5`):
   - Every block's worst wire and cut figures move by at most the existing EM
     mesh-halving tolerance documented in
     [signoff.md](../internal/decisions/signoff.md#the-electromigration-test)
     (`<= 0.015` of limit overall, and `<= 2.7%` relative for figures `>= 0.1`
     of limit), with zero unexpected pass/fail verdict flips (any near-threshold
     change inspected individually).
     - *Coarse ceiling sweep (`K = 3` vs `K = 4`, `W_FACTOR = 4`):* All 236
       reports across all 59 `//blocks/...` layouts are byte-for-byte identical
       between `K = 3` (`h_coarse = 8 * h_fine`) and `K = 4` (`16 * h_fine`),
       because no existing block contains an unobstructed metal region
       `>= 64 * h_fine` wide; `K = 3` is selected for tighter coarsening bounds
       and smaller root-anchor shift periods on wider buses.
     - *Accepted coarse-baseline delta (measured four-size
       `1.0 / 0.5 / 0.25 / 0.125` convergence):* On `folded_cascode_gf180mcuD`
       `vss` `m1`, the quadtree reads `0.394404` vs the legacy Cartesian
       `size = 1.0` reading `0.375750` (`+0.018654` / `+4.964%`, `0` verdict
       flips). Four-size convergence confirms the delta is coarse Cartesian
       under-estimation: legacy Cartesian climbs monotonically `0.375750`
       (`1.0`) → `0.384562` (`0.5`) → `0.390865` (`0.25`) → `0.394171`
       (`0.125`), while the quadtree already lands at that limit (`0.394404` →
       `0.394267` → `0.396477` → `0.393212`, within `+0.000233` / `+0.06%` of
       `size = 0.125` Cartesian at `size = 1.0` and within `-0.000959` /
       `-0.24%` at `size = 0.125`), and quadtree mesh halving across all 59
       blocks stays strictly within `<= 0.008641` / `<= 2.070%`. This
       coarse-baseline delta is explicitly accepted.
   - Dedicated regression tests verify:
     - **Close opposite-side stubs on a wide bus** (two `0.5 µm` stubs separated
       by `0.5 µm` on opposite sides of a `10 µm` bus): final-root coboundary
       completion captures the exact current between them within `< 1%`.
     - **Ring arm chord (`[0,12]² \ [4,8]²`)**, **T-junction tied-cell north
       face (`([-3,5]×[0,2]) ∪ ([-3,0]×[2,4])`)**, **full-width compact cut
       straddling a chord (interior and flush-end)**, and **pin-merged cells on
       a chord**: local arm reading works without misclassifying as a global
       cutset, `{C_L, C_H}` does not falsely collapse across transverse branch
       faces, diagonal pruning rejects any non-zero residual boundary, and
       flanking interior `∂B` chords capture wire current.
     - **Preamplifier staggered `via1`/`via2` corner-to-corner landing**: zero
       short-circuiting, matching the current `0.16` of limit reading.
     - **Voltage divider `vin` `m1` pin over head contacts**, Stage-2
       bidirectional pin-partition cases (`(7,7)+(9,10)`, `(8,7)+(8,13)`,
       `4000×4000` merge and split cases, multi-array `y`-band projection), and
       Stage-3 pin separation & `Face` isolation (`[0,10]²`, `h_fine = 4`,
       `(2.5,2.5)+(4.5,4.5)`; `[0,4]²`, `h_fine = 4`, `(1,1)+(1.5,1.5)`
       requiring 4 extra splits to `H = 0.25 nm`; `[0,5]²`, `h_fine = 5`,
       `(0.5,0.5)+(1,1)` requiring `0.625 nm` exact at `scale = 32`;
       `[0,560] × [0,280]`, `h_fine = 280`, pin `(280,140)` with equal-opposite
       end or abutting `Face`s reading current at `x = 140` and `x = 420`;
       `[0,280]²`, `h_fine = 280`, pin `(140,140)` with left/right `Face`s
       `[0,140]` and `[140,280]` refining to `H = 70` and reading half the
       injected current at `x = 70` and `x = 210`; `[0,280]²`, `h_fine = 140`,
       pin `(140,140)` with bottom and left `Face`s verifying identical mesh
       when reversing `Face` input order and transposing `(x, y)`; plus a `Face`
       physically covered by an equipotential cut containing `p`, verifying
       geometric cell separation under Rule 2 while final-root validation omits
       zero-face shorted crossings inside the cut) + translated half-integer pin
       lookup (`[1,2]²` shifted by `2^52 nm`) + translated `Face` overlap
       weights (four `1.5 nm` cells shifted by `2^52 nm` keeping exact
       piece-local `1.5 nm` shares) + no-size-refinement `100 × 1` at
       `aspect = 3` and `size = +inf` / `-1.0` (`34` cells) and
       `U = F = [0, 2]²` with centered pin `(1, 1)`, `size = +inf`, `aspect = 3`
       (symmetric 4-way square splits yielding 16 equal squares invariant under
       transposition): exact expected terminal partitions and unshorted readouts
       with zero spurious zero-ohm pin shorts.
     - **PR #80 diagonal constrictions** (two `1.5 µm` wires overlapping
       `0.3 × 0.3 µm`, stepped corners, `poly` diagonal voltage drops): exact
       same diagonal endpoints, zero unsound pruning under `∂_G(R)` validation,
       and consistent current density / voltage drop within halving tolerance.
     - **10 nm sliver stress test**: a `10 µm × 10 µm` plate with a 10 nm step
       or offset produces `O(10^2)` cells instead of `O(10^4)` cells.
3. **Poly checks (`poly_currents` and `narrow_poly`) with their own halving
   baseline:** Because the `0.015` / `2.7%` figures in `signoff.md` are
   historical EM-only deltas from commit `725557e22`, PR 3 first measures a
   fresh `size = 0.5` mesh-halving baseline for `poly_currents` and
   `narrow_poly` across all `//blocks/...`. Stages 2 and 3 must stay within that
   measured poly halving band with zero verdict regressions, including
   diagonal-only poly runs and wide poly junctions under consistent fixed-offset
   `x_c ± d` sampling (verifying per-chord continuity when a section switches
   from coboundary to collinear under halving, and verifying the one-sided
   Neumann stencil when `d = dist_left`).
   - *Accepted coarse-baseline delta (measured `size = 0.25` / `0.125`
     convergence):* On `voltage_divider*_gf180mcuD` `narrow_poly`, the quadtree
     reports `1.5917 mV` vs legacy Cartesian `1.2228 mV` (`+0.3689 mV`, and
     promotes `voltage_divider_units2_2*_gf180mcuD` `1.0 µm` resistor heads from
     `0.917 mV` to `1.194 mV` at passing ratio `0.36`, `0` over-limit flips).
     Fine-mesh sweeps show legacy Cartesian climbs `1.2228` (`1.0`) → `1.3106`
     (`0.5`) → `1.3335` (`0.25`) → `1.3282 mV` (`0.125`) because unclipped
     Cartesian smearing of the `1 nm` body `Face` across `160 nm` masked the
     inside-contact FVM half-cell, while the quadtree places `∂F_k` exactly and
     converges monotonically downward (`1.5917` → `1.4594` → `1.3745` →
     `1.3744 mV`) while keeping `h_cut = h_fine` (avoiding 4× cell inflation on
     multi-thousand-contact blocks). Quadtree mesh halving stays within
     `<= 0.000005` (`poly_currents`) and `0.1323 mV` / `0` ratio change
     (`narrow_poly`). This conservative `narrow_poly` delta is explicitly
     accepted.
4. **Matching (`same_wiring`) accuracy, symmetry, and isolated phase sweep:**
   - All `//blocks/...` matching spreads stay within `<= 0.5` percentage points
     of current values with no verdict flips (noting the tightest existing block
     margins in
     [signoff.md](../internal/decisions/signoff.md#the-matching-test): `8.58%`
     and `9.84%` vs. the `10%` limit).
     - *Accepted coarse-baseline delta (measured four-size
       `1.0 / 0.5 / 0.25 / 0.125` convergence):* On `dac_comparator_sky130A`
       `XN`/`XP:C0..CD`, the quadtree moves from `47.397%` to `53.103%`
       (`+5.705` percentage points, `0` verdict flips, agreeing with standalone
       `cdac_sky130A`'s `53.134%` within `0.031` percentage points). Four-size
       convergence directly on `dac_comparator_sky130A` `XN`/`XP:C0..CD` proves
       this removes legacy Cartesian sliver-aspect under-estimation: legacy
       Cartesian climbs monotonically `47.397%` (`1.0`) → `49.892%` (`0.5`) →
       `51.590%` (`0.25`) → `52.258%` (`0.125`, still climbing `+0.67`
       percentage points on the final halving), while the quadtree is already
       converged within `0.31` percentage points (`53.103%` → `52.943%` →
       `52.844%` → `52.796%`, within `0.54` percentage points of `size = 0.125`
       Cartesian; standalone `cdac_sky130A`, `mirror_bank_gf180mcuD` `ibias`,
       and `folded_cascode_gf180mcuD` `MB1/MB2` show the same convergence).
       Quadtree mesh halving across all 1,604 rules moves by at most `1.1225`
       percentage points (`0.062–0.242` percentage points on
       `cdac`/`dac_comparator`) with `0` verdict flips. This coarse-baseline
       delta is explicitly accepted.
   - **Pure symmetry test:** Mirrored and 90°-rotated pairs on symmetric pieces
     measure `0.000%` spread (exact symmetry).
   - **Isolated numerical phase-shift test (fixed geometry, offset-padded
     root):** Size the padded root with
     `2^(D_pad) * h_fine >= max(W, H_box) + 2 * h_coarse` (Section 3.7) and
     shift the quadtree root anchor `(cx + δx, cy + δy)` across `[0, h_coarse)²`
     on a fixed symmetric matched pair sharing a wide (`4–10 µm`) bus;
     phase-induced resistance mismatch stays `< 0.5%` (target `< 0.2%`).
   - **Physical asymmetric-tail test:** A symmetric pair on a shared wide bus
     with an asymmetric tail agrees with a `size = 0.25` fine reference mesh
     within `< 0.5%`.
5. **90° rotation and X/Y reflection invariance (raw-readout vs. ordered-replay
   report gates):** Under dyadic `size` (`1.0`, `0.5`) within the representable
   world-`f64` range `|coord| <= 2^(53 - q_emit) nm`
   (`q_emit = m + max(1, p_max) + v2_max`, where `v2_max` is the maximum 2-adic
   valuation across all emitted `aspect` split counts `p`), validate each layer
   separately under 90° rotation and X/Y reflection:
   - **Per-element raw readouts (`<= 1e-12` relative):** Mesh cell count,
     piece-local FVM resistance network, `same_wiring` resistances, and every
     corresponding transformed raw section and cut readout across every
     transformed `(state, resistance, exit, figure)` candidate match within
     solver rounding (`<= 1e-12` relative) for DC, `average`, `each direction`,
     and `rms`. For `bidirectional` (`figures.rs:250, 349`), because `higher`
     can flip branch direction across a solver-rounding perturbation whenever
     positive and negative peak magnitudes are nearly tied (e.g.
     `[1+δ, 1+δ, -1, 1+δ]` vs. reflected `[-1+δ, -1+δ, 1, -1+δ]` with
     `δ = 1e-13`), require `<= 1e-12` relative equality whenever the waveform's
     positive and negative peak ordering is stable beyond solver error
     (`|peak_+ - peak_-| > 1e-10 * max(peak_+, peak_-)`), and when peak ordering
     is ambiguous within that band, validate the emitted bidirectional figure
     directly against `figures.rs`'s selected branch formula. Include dedicated
     diagonal reflection fixtures: (i) a stepped neck with a `Face` injecting
     into a diagonal-centered (`side == 0`) tied cell and the exit on the
     original `Low` side, verifying that `{D_L, D_H}` exchanges bijectively with
     identical DC raw readouts under `x → -x`; (ii) a path `a → r → b` with only
     `r` source-free, axis section `S` on `(a, r)`, and diagonal `D` on
     `(r, b)`, verifying that sign-symmetric `±∂_G({r})` makes the identical
     prune/keep decision in both orientations; (iii) the 9-cell unit mesh
     `{(3,1), (2,2), (3,2), (4,2), (2,3), (3,3), (2,4), (3,4), (3,5)}` with
     diagonal `(3,5) → (4,2)` and only `(3,3)` and `(2,4)` source-free,
     asserting that `{D_L, D_H}` is **pruned** (using `x = 4` via direct face
     sharing and `y = 4` via `R = {(2,4)}`) in **both** orientations under X
     reflection (plus an analogous collapsed axis witness `{C_L, C_H}` test
     asserting pruning in both orientations); and (iv) a pruning-cap fixture
     with one fitting witness and enough distractors to exercise
     `MAX_PRUNE_WITNESSES` / `MAX_PRUNE_SCAN` (below and above the cap),
     verifying identical prune/keep decisions under reflection.
   - **Report-level ordered selection replay and provenance (covering both
     `LayerCurrent.worst` and `LayerCurrent.over`):** Because the existing
     report selectors are intentionally preserved unchanged and reflection
     reorders both pin exits (`measuring.rs:415`) and sections/cuts, replay the
     exact ordered base decision rules over the transformed raw candidates (in
     the transformed fixture's exit and section/cut order):
     1. **`worst::record` (`worst.rs:363`):** Applies `ROUNDING = 1e-9` both
        within each batch and when replacing a previously stored key (so e.g.
        stored `1.0` followed by `[1.0 + 0.8e-9, 1.0 + 1.7e-9]` legitimately
        retains `1.0`, and two pin-exit candidates straddling `1.0` within
        `ROUNDING` such as `0.9999999998` and `1.0000000002` can flip a verdict
        when exit order reverses).
     2. **`first_worst` (`measuring.rs:1856`):** Picks the earliest element in
        `ks` within `ROUNDING` of the retained `store.key` maximum (preserving
        over-limit status).
     3. **`first_named` (`measuring.rs:1887` — section/cut-level naming):**
        Picks the earliest element `k` of the judged verdict whose retained key
        `key[k]` ties `key[judged]` within `TIES = 1e-6`
        (`tied(key[k], key[judged], 0.0)`), OR whose retained absolute values
        satisfy `value[k].abs() <= zero && value[judged].abs() <= zero`.
     4. **`Names::named` (`worst.rs:175, 227`) + `naming()` (`measuring.rs:3058`
        — per-element candidate naming):** Takes its near-zero shortcut only
        when the maximum `|value|` across **all** finite-key candidates of that
        row (`named.largest`) is `<= zero` (returning `named.first`, the first
        finite-key candidate, iff its verdict matches `over`, else `None`);
        otherwise searches the retained band of strict running maxima
        (`named.band[named.start..]`) still tied within `TIES = 1e-6` of
        `named.most` for the first candidate matching `over`. `naming()` emits
        that candidate when both its key and `store.key[k]` are finite, else
        falls back to the judged candidate.
     5. **Report emission paths (`measuring.rs:1763-1822`):**
        - `LayerCurrent.worst` (wires and cuts): `first_worst` → `first_named` →
          `report.section(named, k, zero)` / `report.cut(named, k, zero)`.
        - Wire `LayerCurrent.over`: filter `limit[k] > 0.0 && key[k] > 1.0`,
          group into connected wires via `wires(network, &over, drawn)`, run
          `first_worst` and `first_named` per wire (deduplicating repeated
          `named` places in first-named order with the latest `judged`), sort
          via `ordered(&places, &keyed, 0.0)`, and emit
          `report.section(n, judged, zero)`.
        - Cut `LayerCurrent.over`: filter `limit[k] > 0.0 && key[k] > 1.0`, sort
          individually via `ordered(&over, &c.key, 0.0)`, and emit each
          over-limit cut individually via `report.cut(k, k, zero)` (so tied
          over-limit cuts both appear at their own locations). Assert that every
          emitted `LayerCurrent.worst` and `LayerCurrent.over` entry matches
          this ordered replay, AND assert that every emitted judged and named
          figure (`value_ma`, `limit_ma`, `ratio`, `judged_*`) matches the
          corresponding transformed raw readout of the specific
          `(section/cut, state, resistance, exit, figure)` it describes within
          `<= 1e-12` relative.
   - **Pass/fail verdict invariance:** Assert identical pass/fail verdicts under
     90° rotation and X/Y reflection on all test fixtures where (a) worst ratios
     clear the `1.0` limit by margin `> 1e-7` (preventing existing
     `worst::record` straddling-`1.0` exit-order flips from being confounded
     with mesh asymmetry), **and** (b) every bidirectional waveform either has
     stable peak ordering beyond solver error
     (`|peak_+ - peak_-| > 1e-10 * max(peak_+, peak_-)`) or yields the same
     pass/fail verdict on both bidirectional branches (preventing existing
     `figures.rs`'s tied-peak positive-branch rule—as in `figures_tests.rs:796`,
     where reflecting an axis section flips `1.375` to `0.875`—from being
     confounded with mesh asymmetry).
6. **Reproducible in-tree 1,024-unit GF180MCU MIM array scaling gate (Stage 3b /
   PR 5):** On the exact synthetic fixture specified in Section 3.4 (`16 × 64`
   plates of `10,075 × 10,390 nm` at `12,000 × 12,000 nm` pitch, 64-row `m5`
   comb with `10,000 nm` spine and `10 × 10 µm` pin, 1,024 isolated `capm`
   plates, 1,024 `m4` plates with `1,000 × 1,200 nm` tabs and `780 × 780 nm`
   `2 × 2` `via3` arrays, 16 vertical `2,400 × 767,590 nm` `m3` column buses,
   and switching activity):
   - Shared `top` net (`m5` + all 1,024 `capm` plates) `< 250,000` cells
     (simulated exact `∂U`/`∂B_k`/`∂F_k` count: `119,227` cells) and full cell
     `< 500,000` cells (simulated exact count: `452,091` cells).
   - Peak RSS `< 1 GiB` for both `electromigration_report` (excluding any single
     flat derived waveform exceeding ~500 MiB on ultra-long transients, tracked
     separately) and `matching_report`.
   - Single-CPU wall time `< 60 s` for `electromigration_report` (excluding
     ngspice simulation).
   - *Measured results (`//ledare/signoff:mim_array_scaling_test`):*
     - Shared `top` net (`m5` comb + 1,024 `capm` plates): **`119,230` emitted
       cells** (`73,798` final nodes; gate `< 250,000`, vs. `119,227`
       simulated).
     - Full cell (all 17 nets, 4 wire layers): **`452,190` emitted cells**
       (`381,334` final nodes; gate `< 500,000`, vs. `452,091` simulated).
     - Cell-count probe (`mim_array_cell_counts`, optimized): **`2.24 s`** CPU
       (`2.24 s` wall), peak RSS **`218.8 MiB`**.
     - Production `electromigration_report` (optimized, 32-step switching period
       across all 1,024 units): **`45.91 s`** standalone single-CPU wall time
       (meeting the `< 60 s` standalone criterion; `49.76 s` CPU / `49.77 s`
       wall running beside `network_rust_test`), peak RSS **`345.8–381.5 MiB`**
       (gate `< 1 GiB`). The automated Bazel test enforces the `< 250,000` /
       `< 500,000` emitted-cell upper bounds, `< 1 GiB` peak RSS for both
       reports, and a load-tolerant `180 s` CPU regression guard for parallel
       `bazel test //...` runs.
     - Production `matching_report` (optimized, `C00..C15` `m = 64` with
       `UNIT_DEVICES`, `PROXIMITY`, and `EQUAL_WIRING`): **`1.84 s`** CPU
       (`1.83–1.90 s` wall), peak RSS **`190.2–191.9 MiB`** (gate `< 1 GiB`).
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
    exact soundness guards (including bidirectional `Π_fp == Π_raw` combined
    final-mesh verification), and (ii) Stage-3's sparse, 2:1-balanced,
    symmetrically anchored piece-local quadtree mesh with fixed physical halos,
    size-adaptive `h_cut`/`h_face`, exact piece-local doubled-integer pin lookup
    and midpoint bisection, local-only sliver aspect floor, canonical per-piece
    `least_piece` when `min_width_nm == 0` (`capm`), and final-root coboundary
    completion.
  - Preserves every rejected design rationale already recorded (piece-local
    isolation, cut boundary alignment, orientation symmetry, no point-density
    checking, no fixed-axis slabs, and PR #80 diagonal cross-section soundness
    certified by exact conservative `∂_G(R)` boundary identities on the final
    electrical graph).
  - Records the streaming per-net (`MOST_NET_CELLS`) vs. cumulative work
    (`MOST_TOTAL_CELLS`) budgets, per-net vs. cumulative `DiagonalBudget`
    splits, orientation-invariant diagonal pruning caps (`MAX_PRUNE_WITNESSES`,
    `MAX_PRUNE_ROOTS`, `MAX_PRUNE_HOPS`, `MAX_PRUNED_DIAGONALS`),
    `MOST_ORTHO_STEPS` / `MOST_SECTION_FACES`, and the bounded chunked-solve /
    `O(times)` `no_pin` / output-figure-aware row-tiled memory model.
- **[The poly checks](../internal/decisions/signoff.md#the-poly-checks):**
  - Notes that all `poly` `Span::Axis` cross-sections use consistent
    fixed-offset (`x_c ± d`) length-weighted `SectionEnds` potential averaging
    with a one-sided zero-flux Neumann boundary stencil (matching diagonal
    `SectionEnds`), keeping per-chord `narrow_poly` sampling consistent across
    collinear and coboundary extraction and under mesh refinement.

`The matching test` decisions remain unchanged (matching continues calling
`em_network::networks_without_sections` and keeping PR #78's dead-end
contraction, LRU factor cache, and single-RHS solve).

## Risks

- **Hanging-node tangential-gradient error and clipped-sliver thickness
  ratios:** A 2:1 transition parallel to current flow induces a localized `O(h)`
  transverse bypass flux, and clipping equal-size leaves against a boundary can
  still emit high thickness-ratio sliver cells. Mitigated by 2:1 leaf balancing,
  uniform refinement across straight wires (`w_local` rule), and direct
  measurement against mesh halving across all blocks in `//blocks/...` before
  merging Stage 3.
- **Quadtree phase shift on asymmetric shared pieces in `matching`:** Shifting
  `(cx, cy) mod h_coarse` can introduce a small resistance asymmetry on a shared
  wide bus. Mitigated by narrow-wire refinement to `h_fine`, exact boundary
  clipping, and the mandatory offset-padded fixed-geometry phase-sweep gate
  (with `K` / buffer-width tuning if needed).
- **Stage-2 perimeter-recess and multi-exit current shift:** Making compact
  via-array perimeters flush can slightly change local spreading resistance and
  current split when another exit exists in parallel. Mitigated by the four
  exact soundness guards and benchmarking Stage 2 separately from Stage 3 so any
  shift is isolated immediately.
- **Stage-1 error-precedence and budget-policy shifts:** Streaming nets surfaces
  a solve/tech error on an earlier net before a mesh or `contactless` error on a
  later net, lifts the cell-wide cap for multi-net streaming (so two 9M-cell
  nets pass), and Stage 2 moves `checked_grown`/cut-index errors ahead of
  meshing. Unit tests will be audited explicitly in PR 1 and PR 3.
- **Derived transient waveform memory on very long simulations:** Even after
  eliminating duplicate copies in the initial switching pass, `figures_over`,
  `no_pin`, and `over_periods_seen`, a single flat derived period of `R` regions
  × `P` time points still requires `8 * R * P` bytes (`~781 MiB` for
  `R = 1,024, P = 100,000`). If future activities grow further in `R × P`,
  streaming time chunks into `figures.rs`'s incremental trapezoid integrator is
  a clean follow-up outside this proposal.
- **`Mesh` struct layout and unit-test coupling:** `Mesh` currently exposes
  public fields `xs`, `ys`, and `blocks: BTreeMap<(usize, usize), Block>` read
  by `network_tests.rs`. Stage 3 will replace grid internals with the
  piece-local quadtree spatial index and migrate tests asserting internal grid
  structure to geometric and electrical invariants.

## Open questions

1. **Coarse ceiling `K` (`h_coarse = 2^K * h_fine`) and `W_FACTOR`:** Should the
   default start at `K = 3` (`8 × h_fine`, more conservative accuracy and lower
   phase-shift sensitivity) or `K = 4` (`16 × h_fine`, even smaller meshes on
   giant power buses)? Recommendation: benchmark both `K = 3` and `K = 4` (with
   `W_FACTOR = 4`) in PR 4 on `//blocks/...` and the 1,024-unit synthetic
   fixture, and pick `K = 3` unless `K = 4` is measurably needed and stays well
   within every accuracy gate.
2. **Stage-1 immediate landing:** Stage 1 is zero-drift on passing blocks and
   unblocks multi-net memory pressure, derived-waveform bloat, and diagnostics
   immediately. Should PR 1 + PR 2 land right away while Stage 2 and Stage 3 are
   prototyped and benchmarked? Recommendation: yes.
3. **Block golden / exception churn:** Stages 2 and 3 can slightly move worst
   figures on existing blocks (within the EM and poly halving bands). Should
   every block whose figure moves by `> 1%` (above `0.1` of limit) be reviewed
   individually in the PR description before updating goldens? Recommendation:
   yes.
4. **Replacing `Index` and indexing `Drawn.shapes` with a BVH:** Should
   replacing the `BUCKET = 2000` nm `Index` in `network.rs` and
   `measuring.rs::wires` (and indexing `Drawn.shapes`) ride in PR 5 or wait
   until a millimetre-scale block approaches `MOST_ENTRIES`? *Resolved in PR 5:*
   production `wires()` already moved to `WireSweepIndex` in PR 4; PR 5 replaces
   `network.rs`'s `Index` (backing cell implants and removing the throwaway
   per-net bucket index in `index_members`) and indexes `Drawn.shapes` in
   `measuring.rs` with lazy `D_4`-symmetric `StaticBvh<Rect, usize>` trees.
   Recommendation: measure peak `Index` entries and `Drawn`/`wires` runtime on
   the 1,024-unit fixture in PR 5 and replace both if they show measurable
   pressure (or drop the Stage-3 BVH in cleanly once built).

## Not chosen and deferred

- **Raising `MOST_CELLS` alone:** Masks the symptom while exposing dense
  `Feeds`, `Potentials.right`, derived-waveform, `no_pin`, output-figure, and 3×
  `response` OOM cliffs and leaving minute- to hour-long factorizations on
  multi-million-node plates.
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
  cell to a port-level Schur complement and re-expanding leaf internal currents
  per instance is asymptotically attractive for 10,000–100,000+ element
  chip-scale arrays, but adds substantial complexity: handling arbitrary
  parent-metal overlaps onto child layers, shared-pin and multiple-exit boundary
  conditions, switching-activity waveform projection into each instance's
  distinct stimuli, and cross-boundary PR #80 diagonal corners. Stages 1–3
  compose cleanly underneath future macromodeling if Ledare later reaches
  chip-scale arrays, while solving thousand-element arrays flat with a single
  uniform model.
