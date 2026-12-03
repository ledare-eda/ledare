<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: scalable sign-off mesh and streaming electromigration measurement

Status: proposed on 2026-12-03, based on `main` at `334c78472` (after PR #78's
matching-report solver/memory improvements and PR #80's diagonal cross-section
support). Revised on 2026-12-03 after Sol xhigh's review of `98ac35ef3`, which
found: a Stage-2 zero-ohm pin-shorting counterexample; Stage-3 coboundary
soundness requiring final-root validation, pin-leaf clipping, and collinear
segments; Stage-1 `solve_with` short-chunk rejection, pre-solve RHS validation
order, sparse pairwise reduction, DC batch `worst::record` selection, and
waveform/memory accounting; Stage-3's `∂B`/`∂Face` collar exceeding its own cell
target on a 1,024-unit GF180MCU array; PR #80 Cartesian pruning certificate
incompatibility; exact scaled-integer coordinate/symmetry bounds and
reflection-equivariant chord ties; and reproducible fixture / poly baseline /
complete scaling inventory requirements. Nothing in this proposal has been
implemented or benchmarked yet; cell-count and memory figures for the 1,024-unit
MIM array are analytical estimates from the GF180MCU geometry and source code at
`334c78472`.

## What

Enable flat electromigration (`electromigration_report`), poly
(`poly_currents_report`, `narrow_poly_report`), and matching (`matching_report`)
sign-off checks to handle thousand-element capacitor and device arrays without
hitting the `MOST_CELLS` ceiling or exhausting host RAM, in three ordered,
independently shippable stages:

1. **Stage 1 — Zero-drift EM streaming, bounded solve/response buffers, and
   actionable diagnostics.** Stream nets one at a time in `measure_states` and
   `measure_poly_entering` instead of holding every net's `Network`
   simultaneously; replace the dense `nodes × regions` `Feeds` table with a
   sparse representation preserving exact IEEE-754 sums and NumPy pairwise
   reductions; add a `Factored::solve_columns_with` helper in `sparse` so
   column-chunked solves handle short trailing chunks and exact logical column
   error indices after pre-validating all kept RHS columns; eliminate dead
   switching-waveform copies (`wave_currents_only` flat buffers) and the 3×
   switching sensitivity copies via a single bounded (and row-tileable)
   `response` buffer while preserving full-batch `worst::record` selection;
   separate streaming per-net cell budgets from a cumulative work guard; and
   enrich refusal errors with net, layer, and contributor diagnostics.
2. **Stage 2 — Compact cut-array footprinting before meshing.** Move cut
   clustering and `Builder::compact` ahead of `meshed_raw` while distinguishing
   raw projected obstacles (`joining`) from attached cut arrays (`cuts`). When a
   compact via array on a wire layer satisfies four exact geometric soundness
   guards (exact `u128` containment in the piece's union, symmetric disjointness
   from every other raw cut obstacle and candidate footprint on that layer,
   closed `f64` pin-exit exclusion plus pin-separation preservation, and exact
   `u128` `ceil(gap / 2)` distance cover), pass its single bounding rectangle to
   the mesher instead of every individual cut rectangle.
3. **Stage 3 — Locally refined, width-adaptive, orientation-symmetric quadtree
   mesh.** Replace the piece-global Cartesian tensor-product grid in `mesh.rs`
   with a sparse, 2:1-balanced quadtree anchored symmetrically on each piece's
   exact rectilinear union bounding box, refined locally using exact maximal
   horizontal and vertical union strips (`w_local`) and size-adaptive cut/face
   boundary targets (`h_cut(B)`, `h_face(F)`) so narrow wires, small cuts, pin
   exits, and concave corners refine to `h_fine = least * size` while wide
   plates and large equipotential via footprints stay coarse up to
   `h_coarse = 2^K * h_fine`. Construct orthogonal cross-sections on final
   electrical roots (with root-validated coboundary completion across both
   interior-crossing and collinear chord segments, pin-exit leaf clipping, and
   fixed-line length-weighted `poly` averaging), and port PR #80's diagonal
   discovery onto `H_strips` with sound pruning certified strictly against
   emitted, root-validated, source-free sections.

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
out-of-tree branch, Stage 3b defines a self-contained synthetic 1,024-unit
GF180MCU MIM array stress fixture matching those exact physical parameters (see
[Acceptance criteria and benchmarks](#acceptance-criteria-and-benchmarks)).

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
     scaling as `3 × (sections + cuts) × regions × 8 B`.
   - For derived switching periods, `wave()` constructs both `w` (amperes) and
     `gross` (`Vec<Vec<f64>>`), and `figures_over()` flattens `w` into a third
     dense `Vec<f64>` even though `figures_over()` never reads `gross` or
     `left_out`—holding three dense `regions × time_points × 8 B` buffers at
     once (`~2.3 GiB` for 1,024 regions × 100,000 time points).

Fixing only the limit or only the mesher leaves the remaining bottlenecks to
fail on the next larger block. The three stages dismantle all four in order of
risk and return.

## Scope

### In scope

- `ledare/signoff/sparse/lib.rs` (add `Factored::solve_columns_with` accepting
  `1 <= columns <= workspace.columns` with a structured `column_offset` so
  chunked solves support short trailing chunks and exact `Error::NotFinite`
  column indices without string rewriting).
- `ledare/signoff/electromigration/mesh.rs` (quadtree meshing, cross-sections,
  PR #80 diagonal discovery/finalization on `H_strips`, and explicit budgets).
- `ledare/signoff/electromigration/network.rs` (cut planning, compact-array
  footprinting, per-net vs. cumulative budgets, canonical `min_width_nm == 0`
  fallback, and diagnostics).
- `ledare/signoff/electromigration/measuring.rs` (streaming `measure_states`,
  sparse `Feeds` + exact sparse pairwise summation, chunked column solves, flat
  current-only derived waveform reads, single/tiled `response`, and streaming
  full-batch `worst::record`).
- `ledare/signoff/electromigration/worst.rs` (slice-range recording and
  streaming full-batch selection helper).
- `ledare/signoff/electromigration/poly.rs` (streaming `measure_poly_entering`,
  sparse `Feeds` / `exactly` / `left_out_on`, fixed-line `SectionEnds`, and
  length-weighted collinear `averaging`).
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
  `TIES`, `NOISE`, `WIRING` (10%), or simulation planning (`plan_crates_test`
  still links no network crate).

## Where the code stands

Counted from `main` at `334c78472`:

- **`sparse/lib.rs` (773 lines):**
  - `Factored::workspace(columns)` allocates a `faer` scratch `MemBuffer` sized
    for `(self.n, columns)` (checking padded
    `n.next_multiple_of(64) * columns * 8`).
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
  - `parts` (`mesh.rs:408`) accepts negative or `+inf` `size` by clamping
    `ceil(span / size).max(1.0)`; `meshed_raw` (`mesh.rs:726-734`) rejects
    falling `f64` grid lines (`pair[1] < pair[0]`) as `Overflow` while allowing
    equal collapsed edges (`pair[1] == pair[0]`) to reach later code.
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
    `self.pin()`, root numbering, and `collect_specials` + `finalize_diagonals`.
  - `Index` hashes rectangles into inclusive `BUCKET = 2000` nm squares
    (`x0.div_euclid(2000)..=x1.div_euclid(2000)`) with `MOST_ENTRIES = 1 << 24`
    (an aligned `1 mm × 1 mm` box spans `501 × 501 = 251,001` entries, so 67
    such boxes trip `MOST_ENTRIES`). `measuring.rs:1944`'s `wires()` builds a
    second `Index` over drawn layer shapes.
- **`measuring.rs` (3,086 lines):**
  - `measure_states` collects all networks into `built: Vec<Network>`, checks
    `!held.is_empty()` shape bounds, runs `contactless(cell, *at, &built)` over
    all states in state order, then calls `measure_net` per net.
  - `Feeds::of` builds dense `shares: Vec<Vec<f64>>`; `measure_net` computes
    component `share` with NumPy pairwise `sum`
    (`third_party/numpy/numpy.rs:165`) over all `on`-component rows (including
    zeros), copies `feeds.shares` into dense `entering`, solves all kept columns
    via `Solved::potentials`, expands `cuts` and `sections` via `spread`, scales
    into `response`, and calls `figures_over`.
  - `figures.rs` integrates rows in `LANES = 4` tiles across the concatenated
    `sections ++ cuts` matrix using exact `BigInt` cancellation and `higher`
    peak tie-breaking; `Seen` counts work while deduplication is performed by
    held-period bit keys (`figures.rs:134`) and `by_key` in `figures_over`
    (`measuring.rs:1330`), both rebuilt per call.
  - `worst.rs`'s `record` computes per-row `most = max(current_row)` across the
    whole batch before selecting the earliest column within `ROUNDING = 1e-9` of
    `most`, then feeds every column sequentially into `Names::add`.
- **`poly.rs` (796 lines):**
  - `measure_poly_entering` collects all `on_poly` nets into
    `built: Vec<Network>`, then measures each net using `Feeds::of`, `product`,
    `exactly`, `carried` (pairwise for 1 state, sequential for >1), component
    `sum(&sizes)`, `floor_sum`, `left_out_on`, `Solved::potentials`, `averaging`
    (unweighted `1 / crossed.len()` for `Span::Axis`, length-weighted
    `SectionEnds` for `Span::Diagonal`), and `Drops::add`.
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
- Section-to-face incidence entries (`network.rows`/`columns`/`signs`) across
  critical coordinates (bounded by a new explicit `MOST_SECTION_FACES` budget in
  Stage 3);
- Switching transient waveform buffers (`regions × time_points × 8 B`),
  deduplicated RHS keys, DC streaming accumulators, per-row `Names` band
  history, and `figures` outputs;
- Both `network.rs`'s `Index` and `measuring.rs:1944`'s `wires()` `Index` on
  millimetre-scale shapes.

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
       now **pass** (that is an intentional capability change, not a drift on
       passing cells).
- **Per-net vs. cumulative budgets.**
  - Keep the cumulative `MOST_CELLS = 1 << 24` cap on the *collecting* APIs
    (`networks`, `networks_without_sections`), which retain every net in memory
    simultaneously.
  - For streaming callers (`each_network_with_sections`), separate resident
    memory from cumulative work across all four diagonal counters and cells:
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
  only `+0.0` (`v.to_bits() == 0`) as implicit zero!
- **Exact sparse NumPy pairwise summation for component `share`:**
  `measuring.rs:1127-1135` computes each region `k`'s on-component share via
  `signoff_numpy::sum` (`third_party/numpy/numpy.rs:165`) over all `on` rows,
  including zeros—which is **not** equal to summing only the nonzero entries
  (for `[0.5, 0, 0, 0, 0, 0, 2^-54, 2^-54]`, NumPy's pairwise tree gives
  `0.5 + 2^-53`, whereas sequential nonzero summation gives `0.5`). Implement a
  `sum_sparse(len, &[(pos, val)])` helper over `region_shares[k]` mapped to
  on-component positions `0..ons.len()` that mirrors
  `third_party/numpy/numpy.rs`'s exact `BUFFER = 8192` block split,
  `half = (n/2) - (n/2) % 8` pairwise split, 8-lane (`pos % 8`) +
  `joins(depth, call)` + tail reduction for `8 <= n <= 128`, and linear fold
  from `-0.0` for `n < 8`, short-circuiting any empty non-zero subrange to
  `+0.0` in `O(1)`. This matches `signoff_numpy::sum` **bit-for-bit** in
  `O(nnz_k * log(ons.len()))` time and `O(log(ons.len()))` stack space with zero
  dense allocation.
- **Preserve `poly.rs`'s floor reductions:** Keep `poly.rs`'s exact distinction
  between global `carried` (pairwise when 1 state, sequential row-by-row when
  > 1 states), per-component `sum(&sizes)`, and the `floor_sum` exact fallback.
- Provide a small `#[cfg(test)]` constructor from dense shares for existing unit
  tests that construct `Feeds` literals (such as `poly_tests.rs:356`).

### 1.4 Chunked solves, flat derived waves, single/tiled `response`, and memory model

Stage 1 replaces the unbounded solve, sensitivity, and derived-waveform copies
while preserving bit-exact results and error precedence:

1. **Structured multi-column chunking in `sparse`:** Add
   `Factored::solve_columns_with(&self, rhs: &mut [f64], columns: usize, column_offset: usize, workspace: &mut Workspace) -> Result<(), Error>`
   in `ledare/signoff/sparse/lib.rs`:
   - Accepts any `1 <= columns <= workspace.columns` (verifying
     `solve_in_place_scratch(self.n, columns, Par::Seq)` fits in
     `workspace.mem`, so a workspace allocated for `B` columns cleanly solves a
     shorter final chunk of `kept.len() % B` columns without reallocating or
     padding).
   - Passes `column_offset` directly into `check_rhs` and `solve_checked` so
     `Error::NotFinite` always reports the exact logical column index
     `column_offset + at / self.n` structurally.
2. **Sparse RHS deduplication and exact pre-solve validation order:**
   - Short-circuit `kept.is_empty()` or `size == 0` immediately before sizing
     any chunk or workspace.
   - Deduplicate columns using sparse keys `Vec<(usize, u64)>` recording every
     unknown feed row whose entry bit pattern is not `+0.0_f64.to_bits()` (thus
     preserving `-0.0`, `NaN` payloads, and `±inf` bit-for-bit!). Build
     `cols_of_kept[k]` mapping each kept column `k` to its original columns `c`.
   - **Pre-validate every kept RHS column in exact logical order**
     (`k = 0..kept.len()`, rows ascending within each column) **before** calling
     `solve_columns_with` on any chunk, returning the exact
     `solve::Error::NotFinite("right-hand side {k}'s value {row} is {val}")` on
     the earliest non-finite RHS entry. This guarantees a finite column `0`
     whose solution overflows can never hide a non-finite RHS in column `1`
     regardless of chunk size `B`.
3. **Chunked column solves with combined RHS + workspace sizing:**
   - Define a **soft** per-solve-pass buffer cap `SOLVE_BUDGET_BYTES = 64 MiB`.
   - Because `rhs` (`size * B * 8`) and `Workspace` (\`>=
     size.next_multiple_of(64)
     - B \*
       8`) are two separate allocations, compute per-column bytes as `per_col =
       2 * size.next_multiple_of(64) * 8`(minimum 1) and choose`B =
       (SOLVE_BUDGET_BYTES / per_col).clamp(1,
       kept.len())`(after checking`!kept.is_empty()`and`size >
       0`). Reserve `rhs`fallibly via`try_reserve_exact`(mapping failure to`solve::Error::OutOfMemory`) and allocate one `Workspace`via`factored.workspace(B)?\`.
   - For each chunk `k_start..k_end`, fill `rhs` sparsely, call
     `factored.solve_columns_with(&mut rhs[..size * count], count, k_start, &mut ws)?`,
     and immediately project the readout rows (`self.cuts`, `self.sections`, and
     in `poly.rs` `low`/`high` potential averages).
4. **Full-batch-exact streaming `worst::record` for DC chunks:**
   - Calling `worst::record` independently per DC chunk changes the winner when
     three ratios are `[1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9]` (full batch selects
     index `1`; scalar chunks select index `2`).
   - Instead, introduce a streaming `BatchRecorder` in `worst.rs` (`O(rows)`
     state, zero full `rows × K` buffer):
     - Feeds every chunk sequentially into `Names::add` (which is already
       strictly streaming-associative left-to-right across columns).
     - Per row `r`, tracks `first_col` (column 0's `(current, value, limit)` for
       `NaN` fallback), `has_nan`, `most`, and a small monotone-increasing
       candidate band of strict running maxima `(col, current, value, limit)`,
       evicting front entries once `front.current * (1.0 + ROUNDING) < most`.
       Because any column `c2 > c1` with `current[c2] <= current[c1]` can never
       be the earliest column within `ROUNDING` of any future maximum, the front
       of the band at batch end (or `first_col` if `has_nan`) is **bit-for-bit
       identical** to full-batch `worst::record`'s winner!
     - On batch finish, applies the single
       `chosen > kept.key[r] * grown && measured > 0.0` update per row.
5. **Flat current-only derived waveforms in `figures_over`:**
   - When `figures_over` reads a `State::Derived` period, it uses only `w`
     (amperes) and `times`—never `gross` or `left_out`. Add a
     `wave_currents_only` path in `measuring.rs` that reads only `amperes` from
     the Arrow store directly into a single flat `Vec<f64>` of length
     `regions * times.len()` (eliminating both the unused `gross` allocation and
     the `Vec<Vec<f64>> → Vec<f64>` flatten copy, cutting peak derived-waveform
     RAM by **3×**, e.g. from `~2.3 GiB` to `~781 MiB` on a 1,024-region ×
     100k-point period).
6. **Single switching `response` buffer + concatenated 4-row-aligned tiling:**
   - Let `n_sec = network.sections.len()`, `n_cut = network.cuts.len()`,
     `total_rows = n_sec + n_cut`, `regions = here.len()`, and soft cap
     `RESPONSE_BUDGET_BYTES = 256 MiB`.
   - **Common case (`total_rows * regions * 8 <= RESPONSE_BUDGET_BYTES`):**
     Allocate a single flat `response: Vec<f64>` of length
     `total_rows * regions` (fallibly via `try_reserve_exact`), scatter each
     solved column chunk's scaled section and cut readouts directly into
     `response[row * regions + c]` for every `c ∈ cols_of_kept[k]`, and run
     `figures_over` once.
   - **Extreme case (`total_rows * regions * 8 > RESPONSE_BUDGET_BYTES`):** Tile
     the **concatenated** `0..total_rows` row space (sections followed by cuts,
     matching `figures.rs`'s original concatenation!) into tiles whose length
     `T` is rounded down to a multiple of `LANES = 4` (minimum `4`, or
     `total_rows - start` on the final tile) with
     `T <= (RESPONSE_BUDGET_BYTES / (regions * 8)).max(1)`. Rounding to
     multiples of `LANES = 4` on the concatenated space guarantees identical
     4-row SIMD lane grouping even when `n_sec` is not a multiple of 4.
     - For each tile `r0..r1`, fill the `tile_rows × regions` buffer via
       column-chunked back-substitutions against the already-factored matrix
       (evaluating only readout rows in `r0..r1`), integrate each period in
       `active`, immediately record the section sub-slice
       (`[r0..r1] ∩ 0..n_sec`) into `worst.section` and the cut sub-slice
       (`[r0..r1] ∩ n_sec..total_rows`) into `worst.cut` via
       `Store::record_range`, and drop the tile's `figures` before moving to the
       next tile (avoiding `O(total_rows * FIGURES * active.len())` figure
       accumulation).
     - **Memory vs. work disclosure:** `SOLVE_BUDGET_BYTES` and
       `RESPONSE_BUDGET_BYTES` are *soft per-buffer caps* (not total process RSS
       ceilings; single-column `size > 8M` or single-row `regions > 33M` floors
       still allocate one column/row fallibly, and total RSS additionally
       includes the resident `Network`, LU factor fill, one derived waveform
       buffer, sparse RHS keys, `BatchRecorder`, and `Names` band history). Row
       tiling multiplies back-substitution and derived-waveform read work by
       `ceil(total_rows / T)`, so Stages 2–3 remain essential to keep
       `total_rows` small enough that normal thousand-element arrays run in a
       single tile.

## Stage 2: compact cut-array footprinting before meshing

Stage 2 removes the worst single multiplier on MIM arrays and power-grid via
arrays without changing the mesh algorithm yet.

### 2.1 Separating projected cut obstacles from attached cut arrays

Today, `network.rs` uses cuts in two distinct places with slightly different
layer semantics:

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
3. **Closed `f64` pin-exit exclusion and pin-separation preservation.** Evaluate
   every pin exit `(px, py)` on `(net, L)` using the exact rounded `f64`
   coordinates that `Builder::at` / `Mesh::at` queries (`pin_exits(r)` in
   `network.rs:602`), and reject footprinting `(A, L)` if:
   - *(a) Any pin exit touches `closed(B)` in `f64`:*
     `B.x0 as f64 <= px && px <= B.x1 as f64 && B.y0 as f64 <= py && py <= B.y1 as f64`.
     This prevents both newly shorting a pin exit inside an inter-cut gap AND
     the exterior-cell shorting hazard where a pin exit on `∂B` unions `B` with
     a newly coarser exterior cell containing a second pin exit.
   - *(b) Eliminating `A`'s interior cut lines merges two distinct pin exits on
     the same connected piece:* verify that for every pair of distinct pin exits
     `p1, p2` on the same piece whose `x` (or `y`) coordinates were separated by
     an interior cut edge of `A` (`min(x1, x2) < e < max(x1, x2)` in `f64`), at
     least one remaining `x_edge` / `y_edge` (or `size` subdivision line in the
     piece's `xs`/`ys`) still strictly separates `p1` and `p2`. If not, reject
     footprinting `(A, L)` (or keep the separating pin coordinate). On any real
     array, a net has at most a handful of pins, so this check is `O(|pins|^2)`
     with tiny constant factor and guarantees footprinting can **never** create
     a new zero-ohm pin-to-pin or pin-to-via short.
   - *(c) Coordinates near `2^53 nm`:* reject footprinting if any edge of `B` or
     of `A.shapes` falls in the `near_f64_limit` regime (`>= 2^52 nm`) where
     distinct integer cut coordinates can round to the same `f64`.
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

When all four conditions hold for `(A, L)`:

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

- **Source-free layers (e.g., `m5` above `capm_via`):** In a `3 × 3` or larger
  filled grid, interior gap pockets fully surrounded by cuts of `A` sit at
  uniform potential `V(v_A)` and carry `0 A` in both models. However, in a
  `2 × 2` grid the central gap has open channels to the exterior between cuts,
  and in any grid the outer perimeter has sub-pitch recesses (width `<= gap`,
  depth `<= cut_size`) between adjacent outer-row cuts. Making `B`'s perimeter
  flush at `V(v_A)` slightly lowers local spreading resistance around `A`, which
  can also shift current splitting slightly when a plate or bus has another exit
  path in parallel with the via array.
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
  \`least_piece = min(min\_{s ∈ H_strips} (s.x1 - s.x0), min\_{v ∈ V_strips}
  (v.y1
  - v.y0))`. This makes `h_fine\` piece-local and 100% invariant to shape
    splitting, buried shapes, and sibling pieces (recorded explicitly in
    [What it changes of the decisions](#what-it-changes-of-the-decisions)).

### 3.2 Piece-anchored, sparse, 2:1-balanced quadtree and coordinate contract

- **Legacy `size` and `aspect` validation:** Preserve existing `mesh.rs` error
  semantics for `size == 0.0` (`ZeroDivision`), `size.is_nan()` (`Value`),
  `aspect < 0.0` (`Value`), and negative or `+inf` `size` (clamped to `D = 0`,
  one root covering the piece without subdivision, matching `parts()`'s
  `.max(1.0)` behavior).
- **Piece-local scaled-integer anchoring:** Let `[bx0, bx1] × [by0, by1]` be
  `U`'s exact integer bounding box with `W = bx1 - bx0`, `H_box = by1 - by0` (in
  `i128`), `h_fine = least * size`, and `h_coarse = h_fine * 2^K` (default
  candidate `K = 3`, i.e. `8 × h_fine`, benchmarked against `K = 4`). Choose
  `D >= 0` as the smallest integer with `2^D * h_fine >= max(W, H_box)` and
  anchor the root square of side `S = 2^D * h_fine` symmetrically on `U`'s
  bounding-box midpoint `(cx, cy) = ((bx0 + bx1) / 2, (by0 + by1) / 2)`.
  - **Exact scaled `i128` coordinates for dyadic `h_fine`:** Whenever `h_fine`
    is an exact dyadic rational `k / 2^m` with small `m` (e.g., `m <= 10`, which
    covers `MESH_SIZE = 1.0`, halving `size = 0.5`, `0.25`, `1.5`, odd `least`,
    and `D = 0`—for example `D = 0, h_fine = 1.5 nm, bbox = [0, 1]²` has
    `rx0 = -0.25 nm`, exact at `scale = 4 * 2^m = 8`!), represent all
    piece-local quadtree node and leaf boundaries exactly in `i128` scaled by
    `4 * 2^m` relative to `(bx0, by0)`. Any non-dyadic `aspect` sub-division of
    a clipped cell into `p` parts stores exact `(base, span, s, p)` (matching
    `mesh.rs:812-817`) and converts to `f64` only when emitting `Mesh.cells`.
  - **Non-dyadic `size` fallback & `f64` monotonicity/collapse check:** For
    non-dyadic `size` (e.g., `0.3`), construct quadtree lines in piece-local
    `f64` relative to `(cx, cy)` before adding the global offset. When
    converting emitted cell edges to world `f64`, check **both** falling edges
    (`x1 < x0` or `y1 < y0` → `Raised::Overflow`) and collapsed zero-width edges
    (`x1 == x0` or `y1 == y0` past `2^53 nm` → `Raised::Overflow` / `Index`,
    preventing zero-thickness cells from entering FVM conductances).
  - **Exact symmetry contract:** Under dyadic `size` (including `1.0` and `0.5`)
    and coordinates strictly below `2^53 nm`, the quadtree cells and faces are
    **exact invariants** of translation, 90° rotation, and X/Y reflection, and
    independent of sibling pieces. For non-dyadic `size` or coordinates near
    `2^53 nm`, piece-local construction preserves rotation and reflection
    symmetry up to final world-offset `f64` rounding.
- **Sparse top-down construction with explicit budgets:** Discard any node `Q`
  disjoint from `U` immediately (tested via `H_strips` BVH)—zero memory is
  allocated for empty space inside an L-shape, ring, or meander, eliminating
  `inside: Vec<bool>` and the `MOST_BLOCKS` cliff. Charge every quadtree node
  visit, leaf creation, clipped cell, and emitted section-face entry against
  explicit budgets (`MOST_QUADTREE_NODES`, `MOST_NET_CELLS` /
  `total_cells_left`, and `MOST_SECTION_FACES`) before allocating.

### 3.3 Refinement rules, size-adaptive cut/face targets, and 2:1 balancing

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
  so `h_cut(B) == h_fine` and `h_face(F) == h_fine` (full fine resolution!).
- A giant `8,620 × 9,380 nm` 156-via `capm_via` footprint on `m5`
  (`h_fine = 440 nm`) has `8,620 / 4 = 2,155 nm` →
  `h_cut(B) = 4 * 440 = 1,760 nm`, and a full `10,075 × 10,390 nm` `m4`
  capacitor `Face` (`h_fine = 280 nm`) has `10,075 / 4 = 2,518 nm` →
  `h_face(F) = 8 * 280 = 2,240 nm` (`h_coarse`)—because `Builder::faces()`
  already computes exact fractional overlap area on any cell size, and every
  cell inside `B` merges into one equipotential root `v_B`!

Subdivide an intersecting quadtree node `Q` of side `H > h_fine` into 4 children
whenever **any** of the following holds:

1. **Coarse ceiling:** `H > h_coarse`.
2. **Proximity to singularities (without over-refining equipotential
   interiors):**
   - **Pin exit point `(px, py)`** (in `f64` lookup coordinates): refine to
     `h_fine` whenever `Q` grown by `H` holds `(px, py)`.
   - **Concave corner of `∂U`:** refine to `h_fine` whenever `Q` grown by `H`
     holds a concave corner (ensuring `h_fine` resolution around every L-bend,
     T-junction, stub junction, hole corner, and PR #80 diagonal constriction).
   - **Cut footprint boundary `∂B_k`:** refine only while `H > h_cut(B_k)` when
     `Q` intersects `∂B_k` or lies outside `B_k` within distance `H` of `∂B_k`.
     **Do not** apply a halo into the equipotential interior of `B_k` (a leaf
     wholly contained in `B_k` subdivides only as required by 2:1 balance or
     `H > h_coarse`, since all cells inside `B_k` collapse to one electrical
     root `v_B` and `Builder::faces()` sums their overlap areas onto `v_B`).
   - **`Face` boundary `∂F_k`:** refine only while `H > h_face(F_k)` when `Q`
     intersects `∂F_k`.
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

**Verified cell-count check on the 1,024-unit GF180MCU MIM array:** Center a
`12 × 13` grid of `capm_via` cuts (`size_nm = 260`, `space_nm = 500`, so
`B = 8,620 × 9,380 nm`) on each `10,075 × 10,390 nm` plate (`m5`
`h_fine = 440 nm`, `m4` `h_fine = 280 nm`, `W_FACTOR = 4`, `K = 3`):

- **`m5` top-plate shared bus:** `h_cut(B) = 1,760 nm` (`4 × h_fine`). Each
  `10.075 × 10.39 µm` plate footprint spans `~6 × 6 = 36` leaves (`~55–80`
  emitted cells after local `∂B` clipping) → **`~60,000–120,000` cells** across
  all 1,024 plates including routing stems and bus perimeter (well under
  `250,000`).
- **`capm` plates:** `h_cut(B) = 1,760 nm`, `h_face(F) = h_coarse`; each plate's
  `727.5 nm` rim outside `B` plus `B` yields `~45–65` cells per plate →
  **`~50,000–70,000` cells** across all 1,024 plates.
- **`m4` bottom plates:** `h_face(F) = 2,240 nm` (`8 × 280 nm`). Each
  `10.075 × 10.39 µm` plate spans `~5 × 5 = 25` leaves (`~35–55` clipped cells
  plus switch-escape stem) → **`~45,000–70,000` cells** across all 1,024 plates.
- **Total across all layers and nets:** **`~160,000–300,000` cells** (versus
  `>16,777,216` today—a `>50×` reduction, comfortably inside the `< 250,000`
  top-net and `< 500,000` total targets).

### 3.4 Leaf clipping, sliver aspect floor, and FVM stencil

For each leaf square `Q` of the balanced quadtree:

- **Wholly interior, cut-boundary-free, pin-free leaf** (`Q ⊆ U`, intersecting
  no `∂B_k` and containing no pin exit): emit one cell `Q`.
- **Boundary-crossing, cut-boundary-crossing, or pin-exit leaf:** Clip `U ∩ Q`
  and `cuts ∩ Q` strictly locally inside `Q` (using only edges of `∂U` and
  `∂B_k` intersecting `Q`'s interior) **plus** the exact `f64` coordinates
  `(px, py)` of any pin exit falling inside `Q`!
  - *Why clip pin-exit leaves at `(px, py)`:* Adds at most 3 cells per pin exit
    (negligible across an entire chip) and guarantees no finite `h_fine` cell
    ever straddles a pin exit and a distinct critical coordinate `x_c` on
    opposite sides.
- **Sliver aspect floor:** When subdividing any clipped rectangle `[w, h]` for
  `aspect`, replace `divisions(long, short, aspect)` with
  `effective_short = short.max(h_fine)` (preserving `aspect == 0.0`,
  `f64::INFINITY`, and `< 0.0` behavior). A 10 nm boundary sliver clipped at a
  leaf edge therefore never subdivides finer than `h_fine` along its long axis.
- **Leaf balance vs. emitted-cell thickness ratio (explicit):** 2:1 leaf balance
  bounds the ratio of adjacent *quadtree leaves*, **not** the ratio of adjacent
  clipped boundary cells: clipping two equal-size `100 × 100` leaves against a
  boundary 1 nm inside one leaf still emits a `1 × 100` sliver cell adjacent to
  a `100 × 100` cell (thickness ratio `100:1`, identical to today's Cartesian
  mesh on a 1 nm offset). When a coarse leaf (`H > h_fine`) clips to a sliver
  with `short < H / aspect`, subdividing `Q` down by quadtree levels toward
  `h_fine` avoids emitting >2:1 strips along coarse interior neighbors.
- **FVM faces across leaves:** Construct faces between adjacent cells (within a
  clipped leaf and across shared leaf boundaries, via `O(1)`-amortized quadtree
  neighbor queries) using `add_overlaps`'s `shared / gap` formula, where
  `gap = (thickness_a + thickness_b) / 2`.
  - *Hanging-node flux accuracy (explicit):* Across a hanging-node face between
    a `2h` cell and two `h` cells, `shared / gap` produces the **exact** flux
    for an affine potential gradient *normal* to the face, and introduces a
    **spurious transverse flux** (`O(h)` localized bypass error) for an affine
    gradient *tangential* to the face (the exact same approximation already
    present in `mesh.rs`'s `add_overlaps` whenever adjacent blocks have unequal
    `q`). Because 2:1 balancing caps leaf jumps at 2:1 and Rule 3 refines every
    constant-width straight wire uniformly across its width, straight wires have
    zero longitudinal hanging-node transitions; transitions occur only radially
    around localized features inside wider buses and are validated directly in
    the `//blocks/...` halving benchmark.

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
   `root_of(a) != root_of(b)`). Only root-clean, source-free collinear runs may
   certify PR #80 diagonal KCL pruning (see Section 3.6).
2. **Critical-coordinate chord completion (`X_crit`, `Y_crit`):** Collect every
   vertical `∂U` segment x-coordinate, every `∂B_k` vertical edge, and every pin
   exit `px` on the piece into `X_crit` (symmetrically `Y_crit` for horizontal
   edges and `py`). For each `x_c ∈ X_crit`, decompose `{x_c} ∩ interior(U)`
   into maximal contiguous vertical chords `C = {x_c} × [y_lo, y_hi]` (excluding
   degenerate exterior-only chords). If `C` already has a natural collinear
   edge-to-edge run covering `[y_lo, y_hi]`, reuse it (validating roots as
   below). Otherwise, construct the chord's **final-root coboundary** across
   both its interior-crossing and collinear segments:
   - **Chord cell set `S_chord` (handles partially aligned chords):** Include
     every cell whose open interior intersects `{x_c} × (y_lo, y_hi)` **and**
     both adjacent cells `(a, b)` of every vertical face lying on
     `{x_c} × (y_lo, y_hi)`.
   - **Initial cell side assignment:** Cells with `c.x1 <= x_c` go to `Low`;
     cells with `c.x0 >= x_c` go to `High`. Interior-crossing cells
     (`c.x0 < x_c < c.x1`) go to `Low` if `c.x0 + c.x1 < 2 * x_c`, to `High` if
     \`c.x0 + c.x1
     > 2 * x_c`; exact center ties (`c.x0 + c.x1 == 2 * x_c\`) follow the
     > reflection-equivariant rule below.
   - **Final-root coboundary deformation and validation:** Lift the partition to
     final electrical roots (`root_of`):
     - If no `SpecialNode` (merged cut/footprint or pin-merged root) touches
       both `Low` and `High`, every face `(a, b)` between `Low` and `High`
       satisfies `root_of(a) != root_of(b)` and `roots(Low) ∩ roots(High) == ∅`.
       Because `(x_c, y_lo)` and `(x_c, y_hi)` lie on `∂U`, every face-neighbor
       `n ∉ S_chord` of `S_chord` lies strictly on one side (`n.x1 <= x_c` →
       `Low` or `n.x0 >= x_c` → `High`) even when a concave corner lands on a
       quadtree horizontal line `qy1 == y_hi`, so `∂(Low, High)` is a leak-free
       root-level topological cutset across `U`.
     - If one or more `SpecialNode`s `s` touch both sides (for example, a stub
       edge `x_c` aligns with a via `s` inside the bus, or `x_c` passes through
       a pin-merged root): deform `∂(Low, High)` in the final-root graph (the
       same coboundary deformation PR #80 uses in `diagonal_run`), assigning
       each straddling `s` wholly to one side when `s` stays local to the chord
       component, does not merge opposite-side terminals, and leaves non-empty
       unshorted crossing faces (`root_of(a) != root_of(b)`).
     - **When no valid unshorted root-separating cut exists at `x_c`** (for
       instance, a compact via array `B` spans the entire wire width
       `[y_lo, y_hi]` at `x_c`, so every path across `x_c` passes through `v_B`
       with zero unshorted metal faces): **do not** emit a degenerate zero-face
       cut or claim KCL coverage at `x_c`. Instead, rely on the flanking chords
       at `B.x0` and `B.x1` (both are already in `X_crit`, clipped cleanly on
       `∂B`, and root-clean, measuring the exact currents entering the left side
       of `B` and leaving the right side of `B`, matching how today's grid
       measures the edges of a full-width via!).
   - **Reflection-equivariant center-tie handling (`c.x0 + c.x1 == 2 * x_c`):**
     - On a source-free cell (`no Face/cut/pin`), assigning the tied cell to
       `Low` (`C_L`) vs. `High` (`C_H`) changes no net crossing current by exact
       KCL (`I(C_L) == I(C_H)` up to solver rounding), so `C_L` already gives
       reflection-invariant currents.
     - If a tied cell carries a nonzero distributed `Face` injection, emit the
       reflection-invariant pair `{C_L, C_H}` (keeping `Network.signs: Vec<i8>`
       unchanged; for a symmetric piece with `D >= 1`, `x = cx` is already a
       quadtree root split line so no cell is centered on `cx` anyway).
   - **Distributed `Face` source bound:** On source-free wire layers (`m1`–`m3`,
     `m5`, `poly` outside gates), a root-clean coboundary measures the **exact**
     total current crossing `{x_c} × [y_lo, y_hi]` by KCL, even between two
     close stubs on a wide bus. On capacitor plates (`capm`, `m4`), a coarse
     straddling cell of width `H` shifts at most the uniform `Face` injection
     inside its `±H / 2` band (`O(H / L_plate)`, consistent with the plate's FVM
     discretization).
   - **Charge every emitted section-face entry to an explicit budget
     (`MOST_SECTION_FACES`, e.g. `1 << 24` per net)** so a pathological layout
     with thousands of critical coordinates crossing thousands of cells refuses
     cleanly with `Raised::Memory` before allocating.
3. **Compatibility with `wires()`, `crosses()`, `Drawn::holder`, and
   `poly.rs`:**
   - `wires()` (`measuring.rs:1944`) and `crosses()` (`measuring.rs:516`) handle
     both `Span::Axis` and `Span::Diagonal`. `Drawn::holder` and
     `Drawn::crossed` attribute any section using its **nominal `Span`
     geometry** (not individual detoured coboundary faces, consistent with PR
     #80's existing attribution of coboundary-deformed `Span::Diagonal` cuts).
   - **Fixed-line `poly` averaging (`poly.rs::averaging`):**
     - For **collinear** `poly` `Span::Axis` runs whose faces have unequal
       lengths (e.g., across a 2:1 transition or clipped boundary), replace the
       unweighted `1 / crossed.len()` mean in `poly.rs:647` with **face-length
       weighted** averaging (identical to `1 / crossed.len()` whenever faces are
       equal length, and mesh-refinement-consistent when lengths vary).
     - For any **coboundary-completed (non-collinear)** `poly` `Span::Axis` at
       `x_c`, do **not** sample at `S_chord`'s mesh-dependent `[x_min, x_max]`
       envelope (which shifts under mesh refinement!). Instead, record
       length-weighted linear-interpolated `SectionEnds` along **fixed physical
       sampling lines** `x_c - d` and `x_c + d` (with `d` a fixed physical
       offset such as `min_width_nm / 2`, clamped to stay inside `U` across
       `[y_lo, y_hi]`, reusing PR #80's `SectionEnds` structure so `narrow_poly`
       DC voltage drops stay mesh-refinement-invariant).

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
2. **Disable legacy Cartesian pre-cut pruning; certify pruning strictly against
   emitted root-clean sections:**
   - Remove the legacy grid-based `CrossingSums` / `pair_certificates`
     assumption that arbitrary coarse lines exist as reported orthogonal cuts.
   - Allow current-density pruning of a visible diagonal `D` **only** when a
     certificate names an **actual emitted, root-clean
     (`roots(Low) ∩ roots(High) == ∅`), source-free** set of reported
     `Span::Axis` sections whose reported lengths satisfy
     `cutset_fits(total_width, multi_factor, |pq|)` and whose closed region
     between `D` and the cutset contains zero cuts, `Face`s, or pin exits.
   - Concretely, perform current-density diagonal pruning in the post-cut
     finalization pass (after `Span::Axis` sections and final electrical roots
     are built and verified root-clean), indexing emitted collinear root-clean
     `Span::Axis` runs into a lightweight interval index; any candidate lacking
     a verified emitted cutset certificate is kept and finalized (within
     `DiagonalBudget`). Pruning fewer diagonals is unconditionally conservative.
3. **`collect_specials` and `diagonal_run` on quadtree cells:** Generalize
   `SpecialNode` and `diagonal_run` from `(i, j)` Cartesian block indices to
   cell bounding boxes `[x0, y0, x1, y1]` and quadtree overlap queries over the
   diagonal's bounding box, retaining PR #80's exact root-level coboundary
   deformation, unshorted-face validation (`mesh.rs:2186-2204`), `poly`
   `KeepAllDiagonals` policy, and fixed overlap-box `SectionEnds`. Charge every
   discovery, pruning, deformation, and face-storage visit to `DiagonalBudget`.

### 3.7 `matching` (`same_wiring`) symmetry and phase-invariance

`matching_measures::wiring` uses `em_network::networks_without_sections`. Under
Stage 3:

- **Purely symmetric pieces** (mirrored or 90°-rotated pairs on independent
  pieces or on a symmetric shared bus): because the quadtree root is anchored on
  the piece's exact bounding-box midpoint `(cx, cy)` and every refinement rule
  is invariant under translation, 90° rotation, and reflection, two symmetric
  members receive **identically symmetric meshes** (`0.000%` artificial
  mismatch).
- **Separating numerical phase sensitivity from physical tail effects:**
  Attaching a real metal tail along a finite span of a bus physically alters the
  bus's resistance (current can detour into the tail along its attachment span
  even with zero net current leaving the tail), while also shifting the piece's
  bounding-box midpoint `(cx, cy)` and thus the quadtree phase
  `(cx, cy) mod h_coarse`. Stage 3 therefore tests these two effects
  **separately**:
  1. **Pure numerical phase-shift test (fixed geometry):** Hold a symmetric
     matched pair on a shared wide bus (`4–10 µm`) completely fixed in geometry,
     and explicitly shift the quadtree root anchor `(cx + δx, cy + δy)` across
     `[0, h_coarse)²` in `h_fine / 4` steps to measure pure discretization phase
     asymmetry (target `< 0.2%`, hard gate `< 0.5%`).
  2. **Physical asymmetric-tail test vs. fine reference:** Attach an asymmetric
     tail to the shared bus and compare the quadtree matching spread against a
     `size = 0.25` fine reference mesh of the exact same geometry.
- **Note on `Wiring.networks` retention:** `matching/wiring.rs` still retains
  every built `Network` in `Wiring.networks` for the lifetime of `Wiring`.
  Stages 2–3 reduce each retained `Network` by >30×; if future multi-net
  matching cells retain too many large networks simultaneously, adding an LRU
  bound on `Wiring.networks` (analogous to `Wiring.factor_cache`) is a small,
  localized follow-up.

### 3.8 `Index` scaling in `network.rs` and `measuring.rs`

Both `network.rs:251` and `measuring.rs:1944` (`wires()`) use the fixed
`BUCKET = 2000` nm inclusive hash grid (`MOST_ENTRIES = 1 << 24`). Because
`Index::squares` (`network.rs:257`) includes both `x0.div_euclid(2000)` and
`x1.div_euclid(2000)`, an aligned `1 mm × 1 mm` square spans
`501 × 501 = 251,001` entries—so 64 such boxes fit (`16,064,064 < 2^24`), while
67 trip `MOST_ENTRIES`. Replacing `Index` in both `network.rs` and
`measuring.rs::wires` with the lightweight static 2D BVH already built for Stage
3 removes the quadratic area hazard on millimetre-scale rings, plates, and buses
in both network construction and wire grouping.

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
   solves, flat derived waves, and single/tiled `response`):**
   - Add `Factored::solve_columns_with` in `ledare/signoff/sparse/lib.rs`.
   - Convert `Feeds` to sparse `node_shares` / `region_shares` with exact
     duplicate accumulation order, non-finite dense fallback in `product()`,
     `no_pin`, `poly.rs::exactly`, and `poly.rs::left_out_on`, `-0.0` key
     preservation, and exact `sum_sparse` matching `third_party/numpy/numpy.rs`.
   - Implement logical-order pre-solve RHS validation, combined
     `rhs + Workspace` chunk sizing, `BatchRecorder` in `worst.rs`, flat
     `wave_currents_only`, and concatenated `LANES = 4`-aligned row tiling via
     `Store::record_range`.
   - Gate: bit-for-bit identical figures on all `//blocks/...` reports + unit
     tests covering `kept.len() == 0`, `B = 1`, `B = 2` with `5` kept columns,
     col-0 overflow vs. col-1 `NaN`, `sum_sparse` on
     `[0.5, 0, 0, 0, 0, 0, 2^-54, 2^-54]`, `BatchRecorder` on
     `[1.0, 1.0 + 0.75e-9, 1.0 + 1.5e-9]`, concatenated `T = 4` tiling with
     `n_sec % 4 != 0`, and `-0.0` from `poly.rs::exact_dot`.
3. **PR 3 (Stage 2 — Compact cut-array footprinting before meshing):**
   - Extract `plan_cuts()` in `Builder::new` before meshing while keeping raw
     projected obstacles (`joining`) distinct from attached arrays (`cuts`).
   - Implement all four exact soundness guards (`wide_area()` `u128`
     containment, symmetric disjointness including raw projected obstacles,
     closed `f64` pin-exit exclusion + pin-separation preservation +
     `near_f64_limit` guard, and widened/clipped `i128` `u128` `ceil(gap / 2)`
     cover).
   - Run the full `//blocks/...` EM, `poly_currents`, `narrow_poly`, and
     `matching` benchmark (recording a fresh `poly_currents`/`narrow_poly`
     halving baseline first) and add unit tests covering Sol's `(7,7)+(9,10)`
     and `(8,7)+(8,13)` pin-shorting cases, filled grids, hollow rings,
     L-shapes, staggered `via1`/`via2`, overlapping candidate footprints, and
     unattached raw cut obstacles.
4. **PR 4 (Stage 3a — Quadtree mesh core, final-root coboundaries, PR #80
   `H_strips` diagonal integration, and `poly` fixed-line averaging):**
   - Implement the sparse, 2:1-balanced, symmetrically anchored quadtree in
     `mesh.rs` with scaled exact `i128` dyadic coordinates,
     `H_strips`/`V_strips` `min_width` BVHs, size-adaptive `h_cut(B)` /
     `h_face(F)`, pin-exit leaf clipping, sliver aspect floor,
     `MOST_SECTION_FACES`, and final-root collinear + coboundary `Span::Axis`
     extraction.
   - Port PR #80 concave corners and `TrapezoidMap` visibility directly onto
     `H_strips`; replace legacy Cartesian pre-cut pruning with emitted,
     root-clean, source-free cutset certificates; generalize `collect_specials`
     and `diagonal_run` to quadtree cells; add face-length-weighted collinear
     averaging and fixed-line `SectionEnds` in `poly.rs`.
   - Benchmark `K = 3` vs. `K = 4` (with `W_FACTOR = 4`) across all
     `//blocks/...` (`electromigration`, `poly_currents`, `narrow_poly`,
     `matching`), mesh-halving, rotation/reflection invariance, and pure
     root-anchor phase sweep.
5. **PR 5 (Stage 3b — In-tree synthetic 1,024-unit MIM array stress suite,
   `Index` BVH replacement, and decision updates):**
   - Add a reproducible in-tree synthetic 1,024-unit GF180MCU MIM array fixture
     (`16 × 64` plates of `10.075 × 10.39 µm`, `12 × 13` = 156 `capm_via` cuts
     per plate at `260/500 nm`, shared `m5` top-plate bus, switching activity)
     verifying both `electromigration_report` and `matching_report` cell counts,
     peak RSS, and runtime.
   - Replace `Index` in `network.rs` and `measuring.rs::wires` with a 2D BVH if
     the fixture or millimetre-scale stress tests show significant bucket
     pressure.
   - Update `docs/internal/decisions/signoff.md` with measured accuracy,
     halving, runtime, and RSS numbers.

## Acceptance criteria and benchmarks

Before Stage 2 or Stage 3 merges, every gate below must pass:

1. **Stage 1 bit-exactness:** All existing passing `//blocks/...`
   electromigration, `poly_currents`, `narrow_poly`, and `matching` reports
   match `main` at `334c78472` bit-for-bit; all forced-chunking (`B = 1`,
   `B = 2` with remainder), concatenated row-tiling (`T = 4` with
   `n_sec % 4 != 0`), `sum_sparse`, `BatchRecorder`, and non-finite/`-0.0` unit
   tests match reference runs bit-for-bit.
2. **Electromigration accuracy across all blocks (`//blocks/...`):** Compared
   against the current `MESH_SIZE = 1.0` grid mesh (and validated with a
   mesh-halving pass `size = 0.5`):
   - Every block's worst wire and cut figures move by at most the existing EM
     mesh-halving tolerance documented in
     [signoff.md](../internal/decisions/signoff.md#the-electromigration-test)
     (`<= 0.015` of limit overall, and `<= 2.7%` relative for figures `>= 0.1`
     of limit), with zero unexpected pass/fail verdict flips (any near-threshold
     change inspected individually).
   - Dedicated regression tests verify:
     - **Close opposite-side stubs on a wide bus** (two `0.5 µm` stubs separated
       by `0.5 µm` on opposite sides of a `10 µm` bus): final-root coboundary
       completion captures the exact current between them within `< 1%`.
     - **Full-width compact cut straddling a chord** and **pin-merged cells on a
       chord**: no silent zero-readout KCL claim; flanking `∂B` chords capture
       the full wire current and unmeasurable bridged constrictions are caught.
     - **Preamplifier staggered `via1`/`via2` corner-to-corner landing**: zero
       short-circuiting, matching the current `0.16` of limit reading.
     - **Voltage divider `vin` `m1` pin over head contacts** and **Sol's
       `(7,7)+(9,10)` / `(8,7)+(8,13)` pin-isolation cases**: zero spurious
       zero-ohm pin shorts.
     - **PR #80 diagonal constrictions** (two `1.5 µm` wires overlapping
       `0.3 × 0.3 µm`, stepped corners, `poly` diagonal voltage drops): exact
       same diagonal endpoints, zero unsound pruning, and consistent current
       density / voltage drop within halving tolerance.
     - **10 nm sliver stress test**: a `10 µm × 10 µm` plate with a 10 nm step
       or offset produces `O(10^2)` cells instead of `O(10^4)` cells.
3. **Poly checks (`poly_currents` and `narrow_poly`) with their own halving
   baseline:** Because the `0.015` / `2.7%` figures in `signoff.md` are
   historical EM-only deltas from commit `725557e22`, PR 3 first measures a
   fresh `size = 0.5` mesh-halving baseline for `poly_currents` and
   `narrow_poly` across all `//blocks/...`. Stages 2 and 3 must stay within that
   measured poly halving band with zero verdict regressions, including
   diagonal-only poly runs and coboundary-based wide poly junctions under fixed
   sampling lines.
4. **Matching (`same_wiring`) accuracy, symmetry, and isolated phase sweep:**
   - All `//blocks/...` matching spreads stay within `<= 0.5` percentage points
     of current values with no verdict flips (noting the tightest existing block
     margins in
     [signoff.md](../internal/decisions/signoff.md#the-matching-test): `8.58%`
     and `9.84%` vs. the `10%` limit).
   - **Pure symmetry test:** Mirrored and 90°-rotated pairs on symmetric pieces
     measure `0.000%` spread (exact symmetry).
   - **Isolated numerical phase-shift test (fixed geometry):** Shifting the
     quadtree root anchor `(cx + δx, cy + δy)` across `[0, h_coarse)²` on a
     fixed symmetric matched pair sharing a wide (`4–10 µm`) bus keeps
     phase-induced resistance mismatch `< 0.5%` (target `< 0.2%`).
   - **Physical asymmetric-tail test:** A symmetric pair on a shared wide bus
     with an asymmetric tail agrees with a `size = 0.25` fine reference mesh
     within `< 0.5%`.
5. **90° rotation and X/Y reflection invariance:** Under dyadic `size` (`1.0`,
   `0.5`) and coordinates below `2^53 nm`, rotating or reflecting any test piece
   leaves cell count, worst wire/cut EM figures, and `same_wiring` resistances
   invariant within solver rounding (`<= 1e-12` relative).
6. **Reproducible in-tree 1,024-unit GF180MCU MIM array scaling gate:** On the
   in-tree synthetic fixture (`16 × 64` plates of `10.075 × 10.39 µm`, `12 × 13`
   = 156 `capm_via` cuts per plate at `260/500 nm`, shared `m5` top-plate bus,
   switching activity with realistic time-point count):
   - Shared top-plate net `< 250,000` cells and full cell `< 500,000` cells
     (analytical estimate: `~60k–120k` top net, `~160k–300k` total).
   - Peak RSS `< 1 GiB` for both `electromigration_report` (excluding any single
     derived waveform exceeding ~500 MiB on ultra-long transients, tracked
     separately) and `matching_report`.
   - Single-CPU wall time `< 60 s` for `electromigration_report` (excluding
     ngspice simulation).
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
    symmetrically anchored quadtree mesh with size-adaptive `h_cut`/`h_face`,
    the sliver aspect floor, canonical per-piece `least` when
    `min_width_nm == 0` (`capm`), and final-root coboundary completion.
  - Preserves every rejected design rationale already recorded (piece-local
    isolation, cut boundary alignment, orientation symmetry, no point-density
    checking, no fixed-axis slabs, and PR #80 diagonal cross-section soundness
    certified against emitted root-clean sections).
  - Records the streaming per-net (`MOST_NET_CELLS`) vs. cumulative work
    (`MOST_TOTAL_CELLS`) budgets, per-net vs. cumulative `DiagonalBudget`
    splits, `MOST_SECTION_FACES`, and the bounded chunked-solve / row-tiled
    response memory model.
- **[The poly checks](../internal/decisions/signoff.md#the-poly-checks):**
  - Notes that collinear `poly` cross-sections with unequal face lengths use
    face-length-weighted potential averaging, and coboundary-completed
    orthogonal `poly` cross-sections use fixed-line `SectionEnds` potential
    averaging just like diagonal `poly` cross-sections, keeping `narrow_poly`
    voltage drops invariant under mesh refinement.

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
  clipping, and the mandatory fixed-geometry root-anchor phase-sweep gate (with
  `K` / buffer-width tuning if needed).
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
- **Derived transient waveform memory on very long simulations:** Even with the
  3× reduction from flat `wave_currents_only`, a single derived period of `R`
  regions × `P` time points still requires `8 * R * P` bytes (`~781 MiB` for
  `R = 1,024, P = 100,000`). If future activities grow further in `R × P`,
  streaming time chunks into `figures.rs`'s incremental trapezoid integrator
  (already step-by-step in `sums`) is a clean follow-up outside this proposal.
- **`Mesh` struct layout and unit-test coupling:** `Mesh` currently exposes
  public fields `xs`, `ys`, and `blocks: BTreeMap<(usize, usize), Block>` read
  by `network_tests.rs`. Stage 3 will replace grid internals with the quadtree
  spatial index and migrate tests asserting internal grid structure to geometric
  and electrical invariants.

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
   figures on existing blocks (within the halving bands). Should every block
   whose figure moves by `> 1%` (above `0.1` of limit) be reviewed individually
   in the PR description before updating goldens? Recommendation: yes.
4. **Replacing `Index` with a BVH:** Should replacing the `BUCKET = 2000` nm
   `Index` in both `network.rs` and `measuring.rs::wires` ride in PR 5 or wait
   until a millimetre-scale block approaches `MOST_ENTRIES`? Recommendation:
   measure peak `Index` entries on the 1,024-unit fixture in PR 5 and replace
   both if either exceeds ~10% of `MOST_ENTRIES` (or unconditionally if the BVH
   from Stage 3 drops right in cleanly).

## Not chosen and deferred

- **Raising `MOST_CELLS` alone:** Masks the symptom while exposing dense
  `Feeds`, `Potentials.right`, derived-waveform, and 3× `response` OOM cliffs
  and leaving minute- to hour-long factorizations on multi-million-node plates.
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
