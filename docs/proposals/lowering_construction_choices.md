<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: declarative construction catalogues chosen by the lowering

Status: proposed on 2026-12-07 (simplified on 2026-12-08) against `main`,
following [shared_via_any_offset.md](shared_via_any_offset.md),
[frame_fill.md](frame_fill.md), and the exact 128-bit bound propagation landed
in PR #312 (`bfad44e52`). Nothing of this proposal is built yet; its
[open decisions](#open) are for the user before Step 0 starts.

Stick diagrams state topology and design intent, while the lowering solves exact
coordinates against a PDK's actual rules
([stick_format.md](../stick_format.md#what-a-stick-diagram-does-not-say)). Today
that boundary leaks in two places: stick expansion commits to local routing
topologies before geometry is known (re-deriving PDK lower bounds, hand-picked
margins, and re-expansion fallbacks), and the lowering's proof and area rules
special-case individual graph patterns (such as `Junction.joint`) rather than
general geometric primitives.

This proposal moves geometric construction choices into the lowering's solve
through a **declarative construction catalogue**:

- Stick expansion emits topology and a small finite catalogue of allowed local
  realizations (**sites**), filtered only by design intent and a coarse
  performance envelope.
- The lowering treats sites as first-class choices in **one joint CP-SAT
  solve**, using clean, sound semantics designed for multi-alternative graphs
  rather than emulating every internal heuristic of today's single-topology
  passes.
- After `decide` chooses the winning alternative at each site, pure
  materialization produces a plain, site-free `Graph`, so `draw`,
  `proofs::lacks`, `realization`, and `finish` run unchanged as independent
  ground-truth verifiers.
- A per-PDK finite-grid qualification suite verifies completeness against the
  real lowering and foundry DRC with zero drift.

## Why

The history of [shared_via_any_offset.md](shared_via_any_offset.md) (PRs #206,
#247, #254, #266, #270, #272, and its Rule-E follow-up) and
[frame_fill.md](frame_fill.md) (Step 5b) shows the same structural failure mode
repeating across features:

1. **Expansion guesses geometry before geometry exists.** Every rule added for
   two rows' joins on one wire approximated the lowering's rules from PDK
   descriptor figures—and failed at edges the lowering knows about and expansion
   does not:

   | Expansion rule | What it guesses | Where the guess broke |
   | -- | -- | -- |
   | Band refusal (#206) | "two vias don't fit" | Lower bound only; matched pads and strap metal failed past it |
   | Step 1 per-via bound | Same, with matched enclosures | Still missed the 520 nm unmatched strap/pad notch on gf180mcuD |
   | Step 5 hand-off margin | "two vias might still fail" | Hand-picked `+ 1 metal space`, needing two passes and rollback loops |
   | Keeper rules | "which join keeps the via" | Needed marks, `cuts`, `no_end_pads`, and a separate NAND heuristic |
   | "The wire keeps a run" | "a run exists and is legal" | Short 2-join wires failed metal 2 least area from 10–180 nm on gf180mcuD |
   | Rail-end / strap check (Step 5b) | "metal 1 stays separate" | Needed another `Expanded` failure note (`RunOnUnder`) |

   Each fix added another approximation and another PDK-sensitive edge. Scaling
   to additional PDKs (with different width, spacing, matched-enclosure,
   min-area, end-of-line, and via-stack ratios) compounds that brittleness.

2. **Lowering legality rules are pattern-enumerated instead of general.** When a
   plain L-turn (`junction` + `segment`) was tried directly in
   [shared_via_any_offset.md](shared_via_any_offset.md#a-turn-as-the-graph-can-already-say-it),
   it failed in three places inside the lowering: `one_conductor` did not join
   two escapes connected through a piece, notch fill was asymmetric, and least
   area was checked on the short piece alone. Step 2 worked around all three
   with a bespoke `Junction.joint` flag and hardcoded `j.piece` exemptions. If
   we move choices to the solver without generalizing those three primitives,
   future constructions (jogs, wide-window offsets, taller stacks, rail-end
   bridges) will simply move the special-case pile-up from expansion into the
   lowering.

## Audit of where the code stands

Reading `ledare/layout/stick/expansion/` and `ledare/layout/routing/lowering/`
separates today's local-routing rules cleanly into three buckets:

### 1. Expansion rules guessing geometry (targets for deletion)

- **`expansion/facing.rs` (348 lines):** derives `pad`, `two_vias`, `hand_off`
  (`two_vias + min_space`), `Facing::{Shared, Apart, TooNear}`, `one_place`, and
  the `too_near` / `apart` failure text.
- **`expansion/reach.rs` (610 lines) and `expansion/expand.rs`:** two-pass
  candidate matching (`TooNear` then `hand_off`), heuristic keeper selection
  (`Kept::{Either, Lower, Upper, Neither}`), `unlike` symmetry rollback, the
  reach rollback loop inside `expand_freeing`, synthetic `<wire>/<contact>.stop`
  junctions with 0-distance holds, and `Expanded.apart` plumbing
  (`failure_words.rs`, `diagram.py`).
- **`expansion/feet.rs` (`Expander::foot`):** repeats aligned-overlap sharing
  for facing capacitor-unit feet across a channel (`FootVia::{Shared, New}`)
  with no reach alternative if slightly offset.
- **`expansion/joins.rs` (`RunOnUnder`):** carries another `Expanded` note when
  a rail's metal 1 runs past a strap's landing without a same-layer join.

### 2. Lowering primitives hardcoded to one pattern (targets for generalization)

- **Same-layer merged-copper groups (`passes/graph_footprints.rs`,
  `joint_regions`, and `passes/proofs.rs`, `one_conductor`):**
  `proofs::one_conductor` already works via a shared token in `Footprint.joins`.
  What is bespoke is that `Graph` only allows minting a conductor-group token
  and notch-covering region via the rigid `Junction.joint` pattern.
- **Per-run minimum area (`passes/graph_footprints.rs`, `run_footprints`):**
  `least_length` runs independently on each straight run, with a single
  hardcoded `pieced` exemption for `Junction.joint`'s piece. Any other short
  piece on a connected same-layer conductor—or a short 2-join wire whose free
  end has room to overhang—fails artificially.
- **Fixed-x native access (`passes/graph_rows.rs`, `access_lane`):** refuses any
  native access where `low_x != high_x`
  (`"native access currently requires a fixed x lane"`), forcing
  `facing::one_place` to reject every terminal window wider than one escape.

### 3. Genuine design intent (stays in Stick and expansion)

- Which terminals share a track, rail, or strap, and whether a diagram uses one
  track or two.
- Electrical and matching exclusions: source/drain contacts excluded by
  `resistance_critical` or matched-device intent are not silently given an
  asymmetric escape-width metal 1 stub unless explicitly permitted.
- Author-written statements: `width`, `cuts`, `no_end_pads`, `spacing`,
  `same_metal`, `within`, `order`, `symmetry` (`mirror_x`, `mirror_y`,
  `half_turn`), `exclude_fill`, and bracketed column membership (`brackets.rs`).

## The principle

Record in [decisions/routing.md](../internal/decisions/routing.md):

> **Where a routing topology is a design choice, the diagram states it; where it
> is a geometric consequence of placement and PDK rules, the expansion offers a
> declarative catalogue of allowed alternatives and the lowering chooses.**

The catalogue defines *what* constructions exist, *how* they bind public
references, and *how* they transform under symmetry. It never encodes PDK offset
formulas for *when* to pick one over another; the lowering solves legality and
cost against the PDK descriptor's real rules in context.

A companion lowering principle keeps the solver architecture simple:

> **Plain graphs without sites preserve existing lowering behavior unchanged.
> Site-bearing graphs use clean, sound joint-solve semantics designed for
> multi-alternative topologies—they do not try to emulate every pre-solve
> pruning heuristic or tie-break of today's single-topology passes.**

## The design

### 1. Declarative construction catalogue (not selection conditions)

Each **construction family** (starting with `opposing_joins_on_track`, and later
reusable for `facing_feet_on_track`, `rail_end_strap_join`, or local jogs) is
specified declaratively by four parts:

1. **Fixed external interface and stable track anchoring.** Every alternative in
   a family binds the same typed public slots (`upper_pin`, `lower_pin`,
   `upper_via`, `lower_via`, and `wire_run`) so the rest of the graph never
   rewrites topology based on which alternative wins:

   - **Multi-stop or exported tracks stay one unconditional straight run:** a
     horizontal track `W` with external stops or an `Export` keeps a single
     unconditional segment run `(W.left -> W.right)` with one stable name, and
     every site alternative's via(s) land **on** `W` using Ledare's existing
     `Via.on` landing (`W.left.x <= v.x <= W.right.x`, `v.y == W.y`;
     `graph_footprints.rs:1054`). `Export`, `Width`, `Within`, and
     `SpatialOrder` targeting `W` always reference that one unconditional run—no
     boundary-crossing run remapping is needed. When a site sits at an
     unconstrained end of `W`, minimizing wirelength pulls `W.left`/`W.right`
     tight to the active outermost via while still allowing bounded free-end
     overhang when min-area requires it.
   - **2-join-only wires without a `wire_layer` export:** the entire connection
     lives inside the site. Where no external stop or `wire_layer` export needs
     `m2`, single-layer `m1` direct/reach alternatives avoid an unnecessary `m2`
     stub and its short-wire min-area failure mode altogether ([Open](#open),
     2), while `two_vias` carries its `m2` bridge with bounded overhang.
   - **Via-naming statements (`cuts`, `no_end_pads(at=...)`, `Within`,
     `SpatialOrder`):** in `two_vias`, `upper_via` and `lower_via` bind to
     distinct vias; in single-via alternatives, both bind to the shared via.
     Expansion enforces design-intent compatibility upfront: conflicting `cuts`
     (`1` vs. `2`) or asymmetric `no_end_pads(at=...)` omit single-via
     alternatives. Explicit `SpatialOrder` or `Within` targeting a site's public
     slots resolves per alternative before the solve; if an alternative
     collapses an explicit order's two distinct slots onto the same shared via,
     that alternative is cleanly disqualified (`b[S, alt] <= 0`) while valid
     alternatives (such as `two_vias`) remain eligible.

2. **Finite list of named alternatives.** For `opposing_joins_on_track`:

   - `aligned`: one shared connection at a point inside both terminals' windows,
     both escapes straight to it.
   - `reach_upper`: via/connection at the upper join; lower escape turns and
     reaches it through a validated `CopperGroup` and covering region.
   - `reach_lower`: symmetric mirror with the via/connection at the lower join.
   - `two_vias`: an independent via and escape for each join, landing on the
     wire's track.

   Each alternative declares its internal nodes, segments, native accesses,
   optional `CopperGroup`s, preference tier, and **design-intent preconditions
   only** (never PDK distance thresholds)—for example, omitting `reach_upper`
   and `reach_lower` for contacts excluded by `resistance_critical` or matching.

3. **Closed symmetry bijection table.** For each transform (`mirror_x`,
   `mirror_y`, `half_turn`), the family declares the bijection `T(alt) -> alt'`
   and the correspondence between internal elements:

   - `mirror_x`: every alternative maps to itself.
   - `mirror_y` / `half_turn` (exchanging upper and lower rows): `aligned` and
     `two_vias` map to themselves; `reach_upper <-> reach_lower`.

4. **Candidate ownership and symmetry-orbit coarse envelope.**

   - **v1 ownership scope:** each terminal belongs to at most one opposing-join
     site (matching `reach.rs`'s unique-candidate rule), and bracketed joins
     stay unconditional in v1. Multi-terminal clusters and bracketed sites can
     follow later if needed.
   - **Coarse envelope applied by symmetry orbit:** expansion opens a
     multi-alternative site only when opposing joins lie within a generous
     coarse envelope (a configurable multiple of the layer's cut/metal pitch,
     e.g., ~2–3 µm on `m1`/`m2`). The decision is evaluated per **symmetry
     orbit**: if any pair in an orbit enters the envelope (and intent allows),
     every pair in the orbit opens as a site, so symmetry never pairs an open
     site with an unconditional `two_vias`. Distant pairs emit plain
     unconditional `two_vias` so `discovery` and `open_orders` stay lean on
     large blocks.

### 2. First-class site lowering: one joint solve, plain `draw` replay, and cleaner rooms

Ledare already separates `decide` (which solves discrete choices and coordinates
and writes a `Decision`) from `draw` (which checks the solved point in exact
integers, runs `proofs::lacks` and `realization::filled`, and solves nothing;
[lowering.md](../internal/lowering.md#lowering-a-request)). That split lets
optional constructions live **exclusively before `draw`**, with five clean
components:

#### IR boundary

- **`graph.proto` (`Graph.sites`):** add `repeated Site sites = 13;` (field 12
  is `head_pairs`). Each `Site` holds its unique name, family, public slot
  bindings, and instantiated list of allowed `Alternative` subgraphs (internal
  nodes, segments, native accesses, `CopperGroup`s, preference tier, and
  symmetry maps). Stick diagrams and procedural layouts share one IR.
- **`lowering.proto` (`Decision.site_choices` and `Choices.sites`):** add
  `repeated SiteChoice site_choices = 19;` to `Decision` recording
  `(site, chosen_alt)` beside `chosen`, `orders`, `sides`, `bounds`, `clusters`,
  `crossings`, and `point`, and surface chosen site alternatives in
  `Drawn.choices` (`--choices` / `<block>_<pdk>_choices`).

#### Conditional encoding: native `OnlyEnforceIf` for site rows, tightened big-M for dense orders

- **One-hot site binaries and symmetry:** each site `S` gets binaries
  `$site.<S>.<alt>` with `sum_alt b[S, alt] == 1`. Mirrored sites `(S1, S2)`
  under transform `T` add `b[S1, alt] == b[S2, T(alt)]` and conditional
  reflection rows on their corresponding internal nodes.
- **Optional per-row enforcement literal in `cpsat.h` / `cpsat.cc`:** `cpsat.cc`
  already uses `constraint->add_enforcement_literal(...)` for `Narrow`
  assumptions (`cpsat.cc:316`). Adding an optional
  `(enforcement_column, negated)` span to `Rows` (~15 lines in `Build` and
  `Settled`) lets site-local structural rows, symmetry rows, conditional
  `Within` / `keep_off` / `array_rule` rows, and inactive coordinate pinning
  (`!b[S, alt] => x == 0`) use CP-SAT's native half-reification directly:
  - **Zero big-M constants** on conditional site geometry or free row/frame gaps
    (no `i64` overflow, no `kBox` finite-box distortion, no artificial domain
    bounds).
  - When `b[S, alt] == 0`, every structural row of `alt` is inactive and every
    private coordinate of `alt` is pinned to `0`—zero free coordinates, zero
    phantom unanchored variables, zero wasted coordinate tie-breaks.
  - When `b[S, alt] == 1`, every structural row holds as an exact linear
    constraint, and `Settled` (PR #312) propagates bounds through it normally.
  - Plain models without enforcement literals take the unchanged fast path.
- **Exact gating on dense `open_orders` clearances:** existing pairwise
  separation rows in `open_orders` keep their tightened big-M formulation (which
  Stage 1 benchmarked 5–20 % faster than `enforcement_literal` on dense pairwise
  orders) with exact binary gating:
  - Guarded shape `(S, alt)` vs. unconditional shape:
    `sum_dir z_dir == b[S, alt]`.
  - Two guarded shapes from distinct sites `(S1, a1)` and `(S2, a2)`: introduce
    one auxiliary binary `b_both` (`b_both <= b1`, `b_both <= b2`,
    `b_both >= b1 + b2 - 1`) and `sum_dir z_dir == b_both`.
  - Two shapes from mutually exclusive alternatives of the **same** site are
    never paired.
- **Tie-break order:** `$site.*` binaries sit in the binary-tie phase *before*
  conditional cut, side, and order binaries. As soon as `$site.<S>.<alt>` fixes
  to `0`, PR #312's `Settled` propagation forces every inactive cut/side/order
  binary and every inactive private coordinate to `0` without extra CP-SAT
  solves.

#### Simplified `SingleCut` + `CutChoice` (no per-assignment covering)

Plain graphs without sites run the existing `SingleCut -> Decide -> Draw`
pipeline unchanged. On site-bearing graphs:

1. **`SingleCut` runs once with sites open at 1-cut** (the exact same site model
   with every via at one cut and gaps free). If even 1-cut is infeasible across
   every combination of site alternatives, the lowering fails fast with a
   conflict.
2. **Unconditional vias** take their `room_targets` from that 1-cut drawing,
   conservatively also offering a 2-cut `CutChoice` to any unconditional via on
   a site's net whose static metal widths do not already guarantee two cuts (so
   a different site choice in `Decide` can never leave an unconditional via
   unexpectedly single-cut).
3. **Site-owned vias** do not depend on `SingleCut`'s incidental site pick:
   every site-owned via that connects two conductor layers alone (not on a
   `single_cuts` net, not excluded by `single_cuts(at=...)`, and not a fixed
   1-cut matched resistor terminal) gets a gated `CutChoice` directly per
   alternative (`sum_k c[v, k] == b[S, alt]`), mirror-coupled across `(S1, alt)`
   and `(S2, T(alt))` whenever `(S1, S2)` are mirrored under `T`.
4. **`Decide` optimizes site choices and cut choices jointly:** the single-cut
   objective simply sums `c[v, Way::One]` over all active open-cut choices
   (unconditional and site-owned), so inactive alternatives contribute `0` and
   the solver automatically picks whichever site alternative achieves fewer
   single cuts (and, at equal single cuts, better height and wirelength).

#### Sound pre-solve pruning + exact CP-SAT enforcement

Pre-solve difference-graph pruning (`open_orders`, `keep_off`, `array_rule`,
`sides`) becomes strictly a **sound speedup** rather than a semantic dependency:

- Build the unconditional difference graph `D_uncond` once.
- Check each alternative `(S, alt)`'s own rows against `D_uncond`: if an
  alternative is locally contradictory (e.g., `aligned` when `upper_pin` and
  `lower_pin` x-windows do not overlap), emit `b[S, alt] <= 0` with its exact
  human-readable reason instead of aborting the whole lowering.
- **`open_orders`:** unconditional pairs prune against `D_uncond` as today. Any
  pair involving a guarded shape prunes only against `D_uncond` plus its own
  alternative's rows. If all 4 separation directions are proved impossible for a
  co-active non-`one_conductor` pair, emit `b_active == 0` right inside CP-SAT
  (ruling out the colliding alternative cleanly instead of deferring a
  guaranteed short to `proofs::lacks`); otherwise emit the gated `z_dir` order
  binaries and let CP-SAT decide them jointly with sites.
- **`keep_off`, `array_rule`, `sides`:** unconditional footprints follow today's
  logic. Guarded footprints add their keep-off / equal-coverage / array-spacing
  rows gated by `b[S, alt]` (or `b_both`), and gated pad-side binaries
  (`sum_side s == b_active`). No per-assignment Bellman–Ford or multi-round
  context tables are needed.
- **Objective:** existing lexicographic priorities (fewest single cuts, fewest
  line ends, `rows_between`, `lengths`, wirelength, bounded reach) stay ahead of
  construction preference—so cases like the uncontacted NAND pick one lane
  automatically whenever two lanes cost height—followed by an explicit
  construction-preference tier ([Open](#open), 1).

#### Pure materialization, unchanged `Draw`, and cleaner `room_of` / `needed_room`

- **Pure `materialize(graph, site_choices) -> Graph`:** once `Decide` finishes,
  substitute each site's winning alternative into `Graph`, drop all unchosen
  alternatives, and project `Decision` (`chosen`, `orders`, `sides`, `bounds`,
  `clusters`, `crossings`, `point`) onto the winning plain graph.
- **`Draw` and post-solve proofs require zero optional-shape logic:** both the
  in-process `draw_pass` (when rows did not move) and `passes::drawing` (after
  the caller re-places widened rows) run completely unchanged on
  `materialize(graph, decision.site_choices)`. `Constraints::check`,
  `proofs::lacks`, `array_rule::check_clusters`, `keep_off::check_kept_off`,
  `proofs::check_single_cuts`, `realization::filled`, `cuts`, and `finish`
  independently verify every drawn shape, cut, and clearance on the materialized
  graph.
- **Cleaner, better `room_of` and `needed_room`:** on a conflict over pinned
  native rows, `room_of` checks
  `least_gaps::across_rows(&room.conflict, framed)` as today and—when row or
  frame axes appear in the conflict—runs `lowest_room` on the single-cut
  site-bearing constraints with gaps freed and **site choices kept open**
  (`needed_room` does the same). Because sites remain open inside `lowest_room`,
  the lowering reports the true minimum row/frame gaps across all allowed
  constructions rather than assuming one fixed topology, with zero legacy
  Bellman–Ford conflict-winner emulation.

### 3. Generalizing the three lowering primitives

To stop future construction families from adding bespoke flags inside the
lowering:

1. **General `CopperGroup` (superseding hardcoded `Junction.joint`):**

   - An alternative (or plain graph) may declare a same-layer `CopperGroup`
     naming its member segments/vias and optional covering rectangle(s)
     expressed over member pad/segment edges.
   - **Strict validation before stamping join tokens:** because
     `proofs::one_conductor` (`proofs.rs:1833`) short-circuits on a shared join
     token before checking net or layer, `reading` / `proofs` validates that
     every member exists on `group.layer` and `group.net`, that covering
     rectangles have valid non-negative `Expr` bounds, and that all
     token-bearing footprints (member runs, member via pads, and covering
     rectangles) form **one connected same-layer overlapping union** across
     every admitted cut mode.
   - **Cut-census connectivity:** `via_choices::room_targets` unions all members
     of each validated `CopperGroup` on `group.layer` so cuts bridged by a
     covering rectangle are not miscounted as disconnected conductors.
   - **Connected-union minimum area:** a member segment may waive its individual
     `least_length` only when a proved lower bound on the connected same-layer
     union's area (or proved overlap with qualifying same-net native metal)
     meets `tech.min_area(layer)`. `Junction.joint` becomes a single instance of
     `CopperGroup` and can be retired once nothing emits it.

2. **Bounded free-end overhang:**

   - For an unconstrained free end of a straight run (never an internal stop,
     collinear continuation, or boundary-pinned end), an optional variable
     `0 <= overhang <= max_overhang` (capped at the worst-case area/landing
     requirement on the grid, minimized by wirelength so it stays `0` whenever
     min-area already holds) lets the solver extend a short run cleanly for any
     PDK.
   - The overhang participates fully in the run's physical footprint across
     `discovery`, `open_orders`, `sides`, `cell_box`, `Decision.point`, and
     `Export` (included in exported pin geometry when it supplies required
     landing area).

3. **Interval `access_lane` (optional / staged, lifting `one_place`):**

   - Extend `graph_rows::access_lane` from `low_x == high_x` to an on-grid
     interval `[low_x, high_x]` (reserving
     `[low_x + landing.x0, high_x + landing.x1]` in `lane_metal`, bounding the
     escape's `x` within `[low_x, high_x]`, and checking `envelope` via x-reach
     honestly). Reserving the full strip is conservative when an obstacle clips
     only one side of a wide window; Step 1 vs. Step 5 staging is in
     [Open](#open), 3.

### 4. Failure explanation across disjunctions

When no alternative fits, a raw UNSAT core mixes `sum_alt b == 1` with conflict
rows from every alternative. Building on `Parts` narrowing (`cpsat.cc:1040`,
`Members::of_row` at `conflicts.rs:158`):

1. **Explicit row provenance:** every site one-hot row, enforced structural row,
   guarded order/coverage row, and cross-site symmetry row includes its owning
   site name(s) in `row.names`, so `Parts` drops unrelated frames and items
   cleanly.
2. **Focus first, then diagnose:** run normal `Parts` + row narrowing on the
   full problem and inspect the narrowed core's provenance:
   - **No site implicated:** report the ordinary contradiction directly.
   - **One site `S` implicated:** starting from the `Parts`-focused slice, check
     each allowed alternative `alt` of `S` under a bounded slice of diagnostic
     budget by resolving `b[S, alt] = 1` and `b[S, alt'] = 0`—dropping rows
     whose enforcement literal resolved to `0`, activating rows whose
     enforcement resolved to `1`, handling any violated 0-term row directly (so
     `Narrow` never sees an empty row), and re-narrowing—to report why *each*
     alternative failed in the diagram's words (for example: `aligned` lacked
     window overlap; `reach_upper` and `reach_lower` were blocked by net `clk`'s
     m1 escape; `two_vias` lacked m1 pad spacing). Stop early if an unmodified
     branch-independent core is found, or fall back to the joint narrowed core
     if a branch is feasible within the slice.
   - **Multiple interacting sites implicated:** report the joint narrowed core
     naming the interacting sites (no Cartesian product).

### 5. Scoped completeness and per-PDK qualification

Completeness is verified by three machine-checked layers that cannot drift from
the real lowering or foundry DRC:

1. **Catalogue structural proofs (PDK-independent unit tests):** verify symmetry
   involution closure (`T(T(alt)) == alt` for `mirror_x`, `mirror_y`,
   `half_turn`), public-slot bindings, and inactive-variable pinning to `0`.
2. **Small-fixture joint-enumeration oracle:** on small multi-site fixtures, an
   independent test oracle enumerates legal materialized site combinations
   (respecting symmetry bijections) and checks that:
   - every solution returned by guarded lowering passes `materialize` +
     `draw_pass` (`Constraints::check`, `proofs::lacks`,
     `array_rule::check_clusters`, `keep_off::check_kept_off`, `drew_checked`,
     `realization`, `finish`);
   - whenever any legal materialized combination exists, guarded lowering finds
     a feasible solution whose full lexicographic objective is **at least as
     good as** (optimal across) all legal materialized combinations; and
   - when no legal combination exists, guarded lowering reports a clean
     conflict.
3. **Bounded per-PDK finite-grid qualification suite:** each PDK package
   (`gf180mcuD`, `sky130A`, and each future PDK) qualifies each construction
   family across a stated finite-grid fixture matrix:
   - every `5 nm` grid point from `0 nm` past the coarse envelope boundary
     (`0..2500 nm` on `gf180mcuD`, `0..2000 nm` on `sky130A`), verifying both
     sides of the hand-off to unconditional `two_vias`;
   - across marking combinations (`neither`, `upper`, `lower`, `both`),
     orientations, cut modes, 2-join-only and multi-stop wires, clear and
     m1-crossing-escape neighbors, and interacting site pairs;
   - running the **real lowering + proofs** at every grid point and **real
     foundry DRC** at transition boundaries and sampled points.

Onboarding a new PDK requires writing **zero** expansion geometry rules: run its
qualification suite, and any dead zone caused by a new PDK rule surfaces
immediately with exact offset and cause.

## What was measured

Three sets of measurements informed this proposal:

1. **Exact 128-bit bound propagation in `Settled` (PR #312, landed as
   `bfad44e52`):** decide-pass trace replays (`-c opt`, `kTieRun = 24`,
   bit-for-bit identical tie outcomes) cut `folded_cascode` (`gf180mcuD`) from
   24.25 s to 11.98 s (1,040 → 130 coordinate tie solves, 52.34 → 19.68
   deterministic units), `current_dac` (`gf180mcuD`) from 12.42 s to 5.59 s (632
   → 0, 33.52 → 9.90 units), and `mirror_bank` (`gf180mcuD`) from 3.54 s to 1.91
   s (437 → 8, 10.59 → 5.47 units).
2. **Local synthetic trace-replay stress probe (uncommitted probe in
   `scratch/construction-choice/probe.cc`, `-c opt`):** replayed `lower --trace`
   decide-pass traces of `folded_cascode`, `current_dac`, and `mirror_bank` on
   `gf180mcuD` while injecting 20 synthetic 3-way construction sites with 4
   conditional neighbor clearances each (`+720` / `+740` binaries):
   - Lead optimization levels on `folded_cascode` moved from 10.4 s (40
     conflicts) to 13.4 s (36 conflicts), with similar modest growth on
     `mirror_bank` (1.3 s → 1.8 s, 8 conflicts) and `current_dac` (~8.2 s, 11
     conflicts).
   - Tightened big-M matched or beat `enforcement_literal` by 5–20 % on dense
     pairwise separation rows (hence keeping tightened big-M for `open_orders`
     while using `enforcement_literal` only for sparse site-local structural
     rows and inactive pinning).
   - Exact gating (`sum(z) == b_active`) eliminated the 3×–11× tie-break
     inflation seen when inactive neighbor-order binaries were left
     unconstrained.
3. **Multi-frame scaling lesson ([frame_fill.md](frame_fill.md), Step 4b):**
   lowering five frames of `fd_ota` flat stalled on thousands of cross-frame
   `open_orders` choices, showing why symmetry-orbit coarse envelope gating and
   hierarchical subcells (`frame_fill.md`, Steps 6–7) are essential.

## What it deletes, and what stays

This proposal is held to leaving **materially fewer rules** than it finds. Once
Step 4 switches `stick/expansion/` over to the catalogue:

- **Deleted:** `expansion/facing.rs`'s tight PDK pad/cut/margin bounds and
  `hand_off`; `expansion/reach.rs`'s two-pass candidate matching, heuristic
  keeper rules, `unlike` symmetry rollback, and the reach rollback loop inside
  `expand_freeing` (`expand.rs`, keeping `expand_freeing` itself for
  `stick_expand --free=` track-order search); `Expanded.apart` and its consumer
  plumbing (`failure_words.rs`, `diagram.py`); and bespoke `Junction.joint` /
  `j.piece` lowering checks once superseded by `CopperGroup`.
- **Stays:** `Lack.unseparated` (a general proof diagnostic in
  `lowering.proto`), design-intent filtering in expansion (`resistance_critical`
  and matched contact exclusions, `cuts` and `no_end_pads` compatibility,
  explicit author statements), generalized `CopperGroup` geometry, and the
  sweep, NAND, and `drains_reached` qualification fixtures.

## Steps

PR #312 (`bfad44e52`) and the `frame_fill.md` expansion PRs (`#302`, `#306`,
`#310`, `#327`) are already on `main`. Nothing touches `stick/expansion/` until
Steps 0–3 pass (and [Open](#open), 4 decides whether Step 0 waits for the
unmerged Rule-E follow-up of
[shared_via_any_offset.md](shared_via_any_offset.md)).

0. **Gate — Stage 2 lowering-only vertical slice (throwaway prototype).** Add
   optional per-row `enforcement_literal` to `cpsat.h`/`cpsat.cc` and wire
   `opposing_joins_on_track` through `graph_footprints`, `open_orders`,
   `keep_off`, `decide`, and `materialize` + `draw_pass` without editing
   `stick/expansion/`. Verify:

   - the small-fixture joint-enumeration oracle (soundness + optimal objective +
     clean `draw_pass` / `proofs::lacks`);
   - the `gates_offset` grid sweep on both PDKs (zero gaps, matched pads,
     automatic fallback to `two_vias` or the opposite keeper when an m1 crossing
     escape blocks one reach);
   - real `discovery` → `open_orders` binary count and solve wall time on
     `folded_cascode`, `current_dac`, `mirror_bank`, `double_tail`, and the
     downstream ADC blocks (`latch_amp`, `sar_logic`, `sampler`), comparing
     coarse-envelope gating against all-pairs open (and confirming
     `OnlyEnforceIf` on site-local rows adds no solve-time regression). Stop and
     reconsider if coarse-gated solve time regresses materially on real blocks.

1. **Generalize lowering primitives.** Introduce validated `CopperGroup`
   (whole-group connectivity, `room_targets` unioning, connected-union min-area)
   and bounded free-end overhang; optionally include interval `access_lane`
   ([Open](#open), 3). All existing block goldens stay unchanged.

2. **`Graph.sites`, `Decision.site_choices`, joint `decide`, open-site rooms,
   and disjunctive failure explanation.** Land optional per-row enforcement in
   `cpsat.cc`, conditional site footprints, gated `CutChoice` / `open_orders` /
   `keep_off` / `array_rule` / `sides`, symmetry binding on site binaries, pure
   `materialize` before `draw` / `proofs::lacks` / `realization`, open-site
   `room_of` / `needed_room`, and `Parts`-focused per-alternative failure
   messages in `Narrow`. Tested across all transforms (`mirror_x`, `mirror_y`,
   `half_turn`), rooms, and conflict cases.

3. **Declarative catalogue and per-PDK finite-grid qualification suite.** Add
   the catalogue definition, its structural unit tests, the joint-enumeration
   oracle tests, and the per-PDK exhaustive grid-point qualification targets for
   `gf180mcuD` and `sky130A`.

4. **Switch `stick/expansion/` opposing joins to the catalogue and delete legacy
   rules.** Replace `facing.rs` tight bounds, `reach.rs`'s two-pass/keeper/
   rollback machinery, and `Expanded.apart` with site emission under the
   symmetry-orbit coarse envelope. Verify the uncontacted NAND,
   `drains_reached`, every block golden (documenting any intentional moves), and
   both PDKs' qualification suites.

5. **Follow-on construction families (separate PRs as real designs need them).**
   Plug additional local-interconnect families into the same catalogue without
   new expansion heuristics: facing capacitor-unit feet (`feet.rs`), wider
   windows (with interval `access_lane`), taller multi-metal via stacks
   (`m2 -> m3`+), rail-end/strap joins (`frame_fill.md` Step 5b), and local m1
   jogs.

## Open

Decisions for the user before Step 0 begins:

1. **Objective preference when multiple constructions tie.** After single cuts,
   line ends, cell height/`lengths`, and wirelength, when both a reach and two
   vias fit at the same cost (with no crossing escape blocking either), should
   the solver prefer:
   - `aligned` > `two_vias` > `reach` (minimizes m1 crossing obstruction and
     asymmetric m1 stub length, using a reach only where two vias don't fit or
     cost height); or
   - `aligned` > `reach` > `two_vias` (minimizes via count/pads)?
2. **2-join-only wires without a `wire_layer` export.** Should `aligned` and
   `reach` on a 2-join-only wire with no other stops or `m2` export connect
   directly on `m1` (zero vias, avoiding short `m2` min-area altogether) beside
   the `two_vias` alternative, or keep an `m2` track with bounded free-end
   overhang in every alternative?
3. **Scope of Step 1 lowering primitives.** Include interval `access_lane`
   (lifting `one_place` for wider windows) in Step 1 alongside `CopperGroup` and
   bounded free-end overhang, or defer interval `access_lane` to Step 5 to keep
   the first vertical slice smaller?
4. **Catalogue storage and Step 0 timing.** Store construction family specs as
   `.txtpb` data files parsed from a proto (consistent with Ledare's protobuf
   convention) or as Rust `const` definitions checked against the same proto
   schema; and start Step 0 immediately on current `main` or wait for the
   unmerged Rule-E follow-up in
   [shared_via_any_offset.md](shared_via_any_offset.md)?

## Rejected

- **Bit-for-bit parity with legacy single-topology lowering heuristics.**
  Replicating today's per-graph `SingleCut` covering, Bellman–Ford `keep_off` /
  `positive_cycle` tie-breaking, and `room_of` conflict-winner selection across
  combinatorial site assignments turned the lowering protocol into thousands of
  lines of context-guard and witness-replay machinery—while preventing `Decide`
  and `room_of` from coordinating sites cleanly. First-class joint semantics
  with unchanged post-materialization `draw`/`proofs::lacks` verification is
  dramatically simpler, sound by construction, and strictly more capable.
- **Declarative selection tables by PDK formulas.** Moving `facing.rs`'s bounds
  into a `.txtpb` table still asks expansion to predict lowering legality from
  partial PDK figures, keeping the same drift and margin hacks across PDKs.
- **Completeness proved against a separate SMT model.** A standalone
  mathematical model of DRC/lowering rules drifts from what `proofs.rs`, fills,
  and foundry DRC actually enforce. Exhaustive finite-grid qualification against
  the real lowering and DRC cannot drift.
- **Rewriting dense `open_orders` clearances from big-M to
  `enforcement_literal`.** Benchmarked in Stage 1 and found equal or 5–20 %
  slower than tightened big-M on dense pairwise clearances; we keep tightened
  big-M for `open_orders` and use optional per-row `enforcement_literal` only
  for sparse site-local structural rows and inactive coordinate pinning.
- **Retry-after-failure lowering.** Trying two vias first and re-running on
  failure pays multiple slow solves, fails ambiguously when another constraint
  caused infeasibility, and cannot coordinate adjacent sites jointly.
- **Exposing reach/jog constructions as stick-diagram keywords.** Offsets follow
  from device sizing and PDK rules, not author intent; putting them in `.stk`
  syntax would force per-PDK and per-sweep conditional diagrams.
