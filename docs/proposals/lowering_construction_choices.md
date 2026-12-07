<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: declarative construction catalogues chosen by the lowering

Status: proposed on 2026-12-07 against `main` (`8bfb8b69c`), following
[shared_via_any_offset.md](shared_via_any_offset.md),
[frame_fill.md](frame_fill.md), and the exact 128-bit bound propagation in PR
#312. Nothing of this proposal is built yet; its [open decisions](#open) are for
the user before step 0 starts.

Stick diagrams state topology and design intent, while the lowering solves exact
coordinates against a PDK's actual rules
([stick_format.md](../stick_format.md#what-a-stick-diagram-does-not-say)). Today
that boundary leaks in two places: the stick expansion commits to local routing
topologies before geometry is known (re-deriving PDK lower bounds, hand-picked
margins, and re-expansion fallbacks), and the lowering's proof and area rules
special-case individual graph patterns (such as `Junction.joint`) rather than
general geometric primitives.

This proposal moves geometric construction choices into the lowering's solve
through a **declarative construction catalogue**: the expansion emits topology
and a small finite catalogue of allowed local realizations (filtered only by
design intent and a coarse performance envelope), the lowering's `decide` pass
chooses whichever realization satisfies every real PDK rule at lowest cost, and
a per-PDK finite-grid qualification suite verifies completeness against the real
lowering and DRC with zero drift.

## Why

The history of [shared_via_any_offset.md](shared_via_any_offset.md) (PRs #206,
#247, #254, #266, #270, #272, and its Rule-E follow-up) and
[frame_fill.md](frame_fill.md) (Step 5b) shows the same structural failure mode
repeating across features:

1. **Expansion guesses geometry before geometry exists.** Every rule added for
   two rows' joins on one wire approximated the lowering's rules from PDK
   descriptor figures—and failed at the edges the lowering knows about and the
   expansion does not:

   | Expansion rule | What it guesses | Where the guess broke |
   | -- | -- | -- |
   | Band refusal (#206) | "two vias don't fit" | Lower bound only; matched pads and strap metal failed past it |
   | Step 1 per-via bound | Same, with matched enclosures | Still missed the 520 nm unmatched strap/pad notch on gf180mcuD |
   | Step 5 hand-off margin | "two vias might still fail" | Hand-picked `+ 1 metal space`, needing two passes and rollback loops |
   | Keeper rules | "which join keeps the via" | Needed marks, `cuts`, `no_end_pads`, and a separate NAND non-overlap heuristic |
   | "The wire keeps a run" | "a run exists and is legal" | Short 2-join wires failed metal 2 least area from 10–180 nm on gf180mcuD |
   | Rail-end / strap check (Step 5b) | "metal 1 stays separate" | Needed another `Expanded` failure note (`RunOnUnder`) |

   Each fix added another approximation and another PDK-sensitive edge. Scaling
   to additional PDKs (with different min-width, spacing, matched-enclosure,
   min-area, end-of-line, and via-stack ratios) compounds that brittleness.

2. **Lowering legality rules are pattern-enumerated instead of general.** When a
   plain L-turn (`junction` + `segment`) was tried directly in
   [shared_via_any_offset.md](shared_via_any_offset.md#a-turn-as-the-graph-can-already-say-it),
   it failed in three places inside the lowering: `one_conductor` did not join
   two escapes connected through a piece, notch fill was asymmetric, and least
   area was checked on the short piece alone. Step 2 worked around all three
   with a bespoke `Junction.joint` flag and hardcoded `j.piece` exemptions. If
   we move choices to the solver without generalizing those three lowering
   primitives, future constructions (jogs, wide-window offsets, taller stacks,
   rail-end bridges) will simply move the special-case pile-up from expansion
   into the lowering.

## Audit of where the code stands

Reading `ledare/layout/stick/expansion/` and `ledare/layout/routing/lowering/`
separates today's local-routing rules cleanly into three buckets:

### 1. Expansion rules guessing geometry (targets for deletion)

- **`expansion/facing.rs` (348 lines):** derives `pad`, `two_vias`, `hand_off`
  (`two_vias + min_space`), `Facing::{Shared, Apart, TooNear}`, `one_place`, and
  the `too_near` / `apart` failure text.
- **`expansion/reach.rs` (610 lines) and `expansion/expand.rs`:** two-pass
  candidate matching (`TooNear` then `hand_off`), heuristic keeper selection
  (`Kept::{Either, Lower, Upper, Neither}`), `unlike` symmetry rollback,
  `expand_freeing` full re-expansion loops, synthetic `<wire>/<contact>.stop`
  junctions with 0-distance holds, and `Expanded.apart` / `Lack.unseparated`
  note plumbing (`failure_words.rs`, `diagram.py`).
- **`expansion/feet.rs` (`Expander::foot`):** repeats aligned-overlap sharing
  for facing capacitor-unit feet across a channel (`FootVia::{Shared, New}`)
  with no reach alternative if slightly offset.
- **`expansion/joins.rs` (`RunOnUnder`):** carries another `Expanded` note when
  a rail's metal 1 runs past a strap's landing without a same-layer join.

### 2. Lowering primitives hardcoded to one pattern (targets for generalization)

- **Same-layer merged-copper groups (`passes/graph_footprints.rs`,
  `joint_regions`, and `passes/proofs.rs`, `one_conductor`):**
  `proofs::one_conductor` already works cleanly via a shared token in
  `Footprint.joins` (`a.joins.intersection(&b.joins).next().is_some()`). What is
  bespoke is that `Graph` only allows minting a conductor-group token and
  notch-covering region via the rigid `Junction.joint` pattern (exactly two
  vertical escapes, one horizontal piece, and one via).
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
- Electrical and matching exclusions: contacts of a `resistance_critical` net or
  a matched device are not silently given an asymmetric escape-width metal 1
  stub unless explicitly permitted.
- Author-written statements: `width`, `cuts`, `no_end_pads`, `spacing`,
  `same_metal`, `within`, `order`, `symmetry` (`mirror_x`, `mirror_y`,
  `half_turn`), `exclude_fill`, and bracketed column membership (`brackets.rs`).

## The principle

Record in [decisions/routing.md](../internal/decisions/routing.md):

> **Where a routing topology is a design choice, the diagram states it; where it
> is a geometric consequence of placement and PDK rules, the expansion offers a
> declarative catalogue of allowed alternatives and the lowering chooses.**

The catalogue defines *what* constructions exist, *how* they preserve the
external graph interface, and *how* they transform under symmetry. It never
encodes PDK offset formulas for *when* to pick one over another; the lowering's
exact solver decides legality and cost against the PDK's real rules in context.

## The design

### 1. Declarative construction catalogue (not selection conditions)

Each **construction family** (starting with `opposing_joins_on_track`, and later
reusable for `facing_feet_on_track`, `rail_end_strap_join`, or local jogs) is
specified declaratively (protobuf-backed `.txtpb` or typed spec generated from a
proto in `ledare/layout/routing/`) by four parts:

1. **Fixed external interface (anchors).** Named attachment points seen by the
   rest of the graph—for `opposing_joins_on_track`: `upper_pin`, `lower_pin`,
   `track_y`, `stop_upper`, `stop_lower`, `escape_layer`, `wire_layer`. Every
   alternative in the family binds the exact same external anchors, so `Export`,
   `Width`, `SpatialOrder`, `Within`, `brackets`, and neighbouring wire segments
   never change structure depending on which alternative wins.

2. **Finite list of named alternatives.** For `opposing_joins_on_track`:

   - `aligned`: one shared via at a point inside both terminals' windows, both
     escapes straight to it.
   - `reach_upper`: one via at the upper join; lower escape turns and reaches it
     through a declared same-layer copper group and covering region.
   - `reach_lower`: symmetric mirror with the via at the lower join.
   - `two_vias`: an independent via and escape for each join, connected along
     the wire's track.

   Each alternative declares its internal nodes, segments, native accesses,
   optional same-layer `CopperGroup`s/regions, its objective preference tier,
   and **design-intent preconditions only** (never PDK distance thresholds)—for
   example, omitting `reach_upper` and `reach_lower` when a contact is excluded
   by `resistance_critical` or matching, or omitting single-via alternatives
   when the two joins declare conflicting `cuts`.

3. **Closed symmetry bijection table.** For each transform (`mirror_x`,
   `mirror_y`, `half_turn`), the family declares the bijection `T(alt) -> alt'`
   and the internal node correspondence. For `opposing_joins_on_track`:

   - `mirror_x`: every alternative maps to itself.
   - `mirror_y` / `half_turn` (exchanging upper and lower rows): `aligned` and
     `two_vias` map to themselves; `reach_upper <-> reach_lower`.

4. **Coarse geometric envelope (performance filter only).** Expansion opens a
   multi-alternative site only when two opposing joins lie within a deliberately
   generous, coarse envelope (e.g., several times the layer's cut/metal pitch—on
   the order of 2–3 µm on m1/m2, well past every plausible two-via failure).
   Pairs farther apart emit plain unconditional `two_vias`. Because the envelope
   boundary sits deep inside the region where `two_vias` is unconditionally
   legal, shifting it by ±50 % changes zero feasibility outcomes while keeping
   distant pairs out of `discovery` and `open_orders`.

### 2. The `Graph` and `Decision` boundary

Ledare already separates `decide` (which solves discrete choices and coordinates
and writes a `Decision`) from `draw` (which checks the solved point, runs
`proofs::lacks` and `realization::filled`, and solves nothing;
[lowering.md](../internal/lowering.md#lowering-a-request)). That split lets
optional shapes live **exclusively inside `decide`**:

- **`graph.proto` (`Graph.sites`):** `Graph` gains `repeated Site sites = 12;`,
  where each `Site` names its family, its external anchor bindings, and its
  instantiated list of allowed `Alternative` subgraphs (internal `Node`s,
  `Segment`s, `NativeAccess`es, optional `CopperGroup`s, cost tier, and symmetry
  map). Because `Graph` carries instantiated sites, Stick diagrams and
  procedural scripts share one IR.
- **Inside `decide`:**
  - **One-hot site binaries:** each site `s` gets binaries `$site.<s>.<alt>`
    with `sum_alt b[s, alt] == 1`.
  - **Symmetry (`Correspondence`):** two mirrored sites `(s1, s2)` under
    transform `T` add `b[s1, alt] == b[s2, T(alt)]` and conditional reflection
    rows (active when `b[s1, alt] == 1`) on internal nodes. This replaces
    `reach.rs`'s `unlike` rollback and `expand_freeing` loops, and keeps
    `Drawn.points` symmetric for `frame_fill.md`'s per-frame fill axis heights.
  - **Tightened big-M activation & inactive pinning:** internal rows of
    alternative `alt` are activated by `b[s, alt]` via tightened big-M (matching
    `open_orders.rs` and `via_rows.rs`, requiring no indicator-constraint
    rewrite in `cpsat.cc`). When `b[s, alt] == 0`, private coordinates of `alt`
    are pinned to a canonical anchor value so unchosen alternatives leave zero
    free coordinates.
  - **`discovery` and `open_orders`:** `discovery` takes the union of
    alternatives' footprints tagged with `(site, alt)`. Any neighbor-order
    binary `z` involving a guarded shape carries exact gating:
    - against an unconditional shape: `sum_dir z_dir == b[s, alt]`;
    - against another guarded shape `(s2, a2)`:
      `sum_dir z_dir >= b[s1, a1] + b[s2, a2] - 1`,
      `sum_dir z_dir <= b[s1, a1]`, and `sum_dir z_dir <= b[s2, a2]`.
  - **Tie-break ordering:** `$site.*` binaries sit in the binary-tie phase
    *before* conditional neighbor-order binaries. Once `$site.<s>.<alt>` fixes
    to `0`, PR #312's exact 128-bit propagation in `Settled` immediately forces
    every inactive neighbor-order binary `z = 0` and every inactive coordinate
    to its anchor without extra CP-SAT solves.
  - **Objective:** existing block-level objectives (fewest single cuts, track
    extent/height, wirelength) stay ahead of construction preference—so cases
    like the uncontacted NAND choose one lane automatically because two lanes
    cost height—followed by an explicit construction-preference level
    ([Open](#open), 1).
- **`lowering.proto` (`Decision.site_choices`):** `Decision` records
  `(site, chosen_alt)` beside `chosen` cut choices, `orders`, and `sides`.
- **`draw`, `proofs::lacks`, `realization`, `finish`:** before `draw` and
  post-solve proof run, the lowering materializes a plain, unconditional `Graph`
  by substituting each site's chosen alternative and dropping unchosen ones.
  `proofs::lacks`, `realization::filled`, `cuts`, and `finish` require **zero
  optional-shape logic**.

### 3. Generalizing the three lowering primitives

To stop future construction families from adding bespoke flags inside the
lowering:

1. **General `CopperGroup` (replacing hardcoded `Junction.joint`):** an
   alternative (or plain graph) may declare a same-layer `CopperGroup` naming
   its member owners and optional covering rectangle(s) expressed over member
   pad/segment edges. `graph_footprints` stamps one shared join token onto every
   member's `Footprint.joins` and emits the covering rectangle(s)—reusing
   `proofs::one_conductor` and `realization::filled` unchanged. `Junction.joint`
   becomes a single instance of `CopperGroup` and can be retired once nothing
   emits it.
2. **Connected same-layer min-area and free-end overhang:**
   - A short segment belonging to a `CopperGroup` whose connected same-layer
     members (or native metal) already meet the layer's minimum area requires no
     hardcoded `j.piece` check.
   - Where a straight run has an unconstrained free end (such as a 2-join-only
     wire whose end stop sits at a reaching join), an optional non-negative
     overhang variable `overhang >= 0` (minimized by wirelength so it stays `0`
     whenever min-area and pin length already hold) lets the solver extend the
     run cleanly for any PDK—replacing expansion-side end-stop workarounds.
3. **Interval `access_lane` (lifting `one_place`):** extend
   `graph_rows::access_lane` from `low_x == high_x` to an interval
   `[low_x, high_x]` (reserving `[low_x + landing.x0, high_x + landing.x1]` in
   `lane_metal` and bounding the escape's `x` within `[low_x, high_x]`). That
   lets wider terminal windows participate in opposing-join sites without
   expansion-side special cases.

### 4. Failure explanation across disjunctions

When no alternative fits, a raw UNSAT core mixes `sum_alt b == 1` with conflict
rows from every alternative. Step 5a of [frame_fill.md](frame_fill.md) (PR #301)
already added hierarchical `Parts` narrowing (`lowering.proto`'s `Parts`) before
row-level narrowing:

- Each construction site is registered as a part in `Parts`.
- On infeasibility, `Narrow` drops unrelated frames and items first via `Parts`.
- When the kept core contains a single construction site `S`, the lowering runs
  one fast diagnostic check per allowed alternative `alt` of `S` (pinning
  `b[S, alt] = 1` within the already-narrowed core) and reports why *each*
  alternative failed in the diagram's words (for example: aligned via lacked
  window overlap; reach-upper and reach-lower were blocked by net `clk`'s m1
  escape; two vias lacked m1 pad spacing).
- When the core spans multiple interacting sites, it reports the joint core
  naming the interacting sites rather than enumerating their Cartesian product.

### 5. Completeness: structural invariants + per-PDK finite-grid qualification

Completeness is split into two machine-checked layers that cannot drift from the
real rules:

1. **Catalogue structural proofs (PDK-independent, run in unit tests):**
   - *Symmetry closure:* for every family and every transform
     `T ∈ {mirror_x, mirror_y, half_turn}`, `T` is an involution on the family's
     alternatives (`T(T(alt)) == alt`) and maps every internal node to a
     compatible counterpart.
   - *External anchor invariance:* every alternative in a family binds the exact
     same external anchor set and connects all external terminals on the net.
   - *Inactive determinism:* setting `b[s, alt] = 0` pins every private
     coordinate and forces every guarded neighbor-order binary to `0`.
   - *Solver exactness:* relative to the catalogue, CP-SAT is an exact
     finite-domain solver—no feasible combination of catalogue alternatives is
     missed within budget.
2. **Per-PDK exhaustive finite-grid qualification (automated Bazel suite per
   PDK):**
   - Coordinates lie on the PDK's finite manufacturing grid (e.g., 5 nm), and
     offsets past the coarse envelope reduce to unconditional `two_vias`.
   - Each PDK package qualifies every construction family by sweeping **every
     grid point** from `0` through the coarse envelope boundary across all
     marking combinations (`neither`, `upper`, `lower`, `both`), both
     orientations, pinned and unpinned 2-join wires, and each supported layer
     pair—running the **real lowering** at every grid point and **real DRC** at
     transition boundaries and samples.
   - Onboarding a new PDK requires writing **zero** expansion geometry rules:
     run its qualification suite, and any dead zone caused by a new PDK rule
     surfaces immediately with exact offset and cause.

## What was measured

Before proposing this architecture, we probed CP-SAT on exact decide-pass traces
of the five heaviest real layouts (`folded_cascode`, `current_dac` on both PDKs,
`mirror_bank`, `double_tail`) and landed the main bottleneck fix in PR #312:

- **Optimization search handles construction choices comfortably:** injecting 20
  contested 3-way construction sites (`reach_upper` / `reach_lower` /
  `two_vias`) with 4 conditional neighbor clearances each (+720 binaries) into
  `folded_cascode` on gf180mcuD moved all 5 lead optimization levels from 10.4 s
  to 13.4 s with 36 conflicts (fewer than baseline's 40). Similar ratios held on
  `mirror_bank` (1.3 s → 1.8 s, 8 conflicts) and `current_dac` (~8.2 s, 11
  conflicts).
- **Tightened big-M matched or beat native `enforcement_literal`:** across
  `folded_cascode`, `mirror_bank`, and `current_dac`, tightened big-M was equal
  or 5–20 % faster than CP-SAT `enforcement_literal`, so `cpsat.cc` needs no
  indicator-constraint overhaul.
- **Exact gating (`sum(z) == b_active`) is essential:** leaving inactive
  neighbor-order binaries unconstrained inflated binary tie-breaking 3×–11×;
  forcing `sum(z) == b_active` eliminates phantom tie-breaks.
- **Tie-breaking headroom is now 2× wider (PR #312):** exact 128-bit bound
  propagation in `Settled` cut `folded_cascode` (gf180mcuD) from 24.25 s to
  11.98 s (1,040 → 130 coordinate tie solves, 52.3 → 19.7 deterministic units),
  `current_dac` (gf180mcuD) from 12.42 s to 5.59 s (632 → 0), and `mirror_bank`
  from 3.54 s to 1.91 s (437 → 8), bit-for-bit identically.
- **Coarse envelope gating is mandatory (`frame_fill.md`, Step 4b):** lowering
  five frames of `fd_ota` flat stalled on thousands of cross-frame `open_orders`
  choices. Keeping construction choices gated to genuinely nearby pairs prevents
  `discovery` from inflating `open_orders` on large blocks, and hierarchical
  subcells (`frame_fill.md`, Steps 6–7) keep individual lowering solves
  frame-sized.

## What it deletes, and what stays

This proposal is held to the bar of leaving **materially fewer rules** than it
finds. Once Step 4 switches `stick/expansion/` over to the catalogue:

- **Deleted:** `expansion/facing.rs`'s tight PDK pad/cut/margin bounds and
  `hand_off`; `expansion/reach.rs`'s two-pass matching, heuristic keeper rules,
  `unlike` rollback, and `expand_freeing` re-expansion loops; `Expanded.apart`
  and `Lack.unseparated` plumbing across expansion, lowering,
  `failure_words.rs`, and `diagram.py`; and bespoke `Junction.joint` / `j.piece`
  lowering checks once superseded by `CopperGroup`.
- **Stays:** design-intent filtering in expansion (resistance-critical and
  matched contact exclusions, `cuts` compatibility, explicit author statements),
  the lowering's drawn joint geometry (generalized as `CopperGroup`), and the
  32-sweep / NAND / `drains_reached` qualification fixtures from
  [shared_via_any_offset.md](shared_via_any_offset.md) and its follow-up.

## Steps

Nothing touches `stick/expansion/` until PR #312, the Rule-E follow-up in
[shared_via_any_offset.md](shared_via_any_offset.md), and the active expansion
PRs in [frame_fill.md](frame_fill.md) (`#302`, `#306`, `#310`) have merged.

0. **Gate — Stage 2 lowering-only vertical slice (throwaway prototype).** Wire
   `opposing_joins_on_track` (`aligned` / `reach_upper` / `reach_lower` /
   `two_vias`) through real `graph_footprints`, `discovery`, `open_orders`, and
   `decide` on top of PR #312, without editing `stick/expansion/`. Measure:

   - real `discovery` → `open_orders` binary count and wall time on
     `folded_cascode`, `current_dac`, `mirror_bank`, `double_tail`, and the
     downstream ADC blocks (`latch_amp`, `sar_logic`, `sampler`), comparing
     coarse-envelope gating against all-pairs open;
   - the `gates_offset` grid sweep on both PDKs (verifying zero gaps, matched
     pads, and automatic selection of `two_vias` or the opposite keeper when an
     m1 crossing escape blocks one reach). Stop and reconsider if coarse-gated
     solve time regresses materially on real blocks.

1. **Generalize lowering primitives.** Introduce general `CopperGroup` (with
   covering region and connected same-layer min-area) and bounded free-end
   overhang in `graph_footprints` / `graph_rows`; optionally lift
   `access_lane`'s fixed-x restriction ([Open](#open), 3). All existing block
   goldens stay unchanged.

2. **`Graph.sites`, `Decision.site_choices`, and disjunctive conflict diagnosis
   in the lowering.** Implement conditional footprints in `decide`, big-M +
   `sum(z) == b_active` gating in `open_orders`, symmetry binding on site
   binaries, graph materialization before `draw` / `proofs::lacks` /
   `realization`, and `Parts`-based per-alternative failure messages in
   `Narrow`. Tested with hand-written graphs and procedural fixtures across all
   transforms (`mirror_x`, `mirror_y`, `half_turn`) and conflict cases.

3. **Declarative catalogue and per-PDK finite-grid qualification suite.** Add
   the catalogue definition, its compile/unit-test structural proofs (symmetry
   involution, anchor invariance, inactive pinning), and the per-PDK exhaustive
   grid-point qualification targets for `gf180mcuD` and `sky130A` (reusing and
   extending the 32-sweep harness).

4. **Switch `stick/expansion/` opposing joins to the catalogue and delete legacy
   rules.** Replace `facing.rs` tight bounds, `reach.rs`'s two-pass/keeper/
   rollback machinery, and `Expanded.apart` with site emission under the coarse
   envelope. Verify the uncontacted NAND, `drains_reached`, every block golden
   (documenting any intentional moves), and the full per-PDK qualification
   suites.

5. **Follow-on construction families (separate PRs as real designs need them).**
   Plug additional local-interconnect families into the same catalogue without
   new expansion heuristics: facing capacitor-unit feet (`feet.rs`), wider
   windows, taller multi-metal via stacks (`m2 -> m3`+), rail-end/strap joins
   (`frame_fill.md` Step 5b), and local m1 jogs.

## Open

Decisions for the user before Step 0 begins:

1. **Objective preference when multiple constructions are legal.** After track
   height and wirelength, when both a reach and two vias fit at the same height
   (with no crossing escape blocking either), should the solver prefer:
   - `aligned` > `two_vias` > `reach` (minimizes m1 crossing obstruction and
     asymmetric m1 stub length, using a reach only where two vias don't fit or
     cost height); or
   - `aligned` > `reach` > `two_vias` (minimizes via count/pads)?
2. **Catalogue representation.** Store construction family specs as `.txtpb`
   files parsed from a proto (consistent with Ledare's protobuf data-format
   convention, inspectable as data) or as Rust const definitions compiled
   against the same proto schema?
3. **Scope of Step 1 lowering primitives.** Include interval `access_lane`
   (lifting `one_place` for wider windows) in Step 1 alongside `CopperGroup` and
   free-end overhang, or defer interval `access_lane` to Step 5 to keep the
   first vertical slice smaller?
4. **When to run Step 0 (Stage 2 prototype).** Start Step 0 as soon as PR #312
   merges on `main`, or wait until the Rule-E follow-up from
   [shared_via_any_offset.md](shared_via_any_offset.md) also merges so its
   32-sweep harness is already on `main`?

## Rejected

- **Declarative selection tables by PDK formulas.** Moving `facing.rs`'s bounds
  into a `.txtpb` table still asks expansion to predict lowering legality from
  partial PDK figures, keeping the same drift and margin hacks across PDKs.
- **Completeness proved against a separate SMT model.** A standalone
  mathematical model of DRC/lowering rules drifts from what `proofs.rs`, fills,
  and foundry DRC actually enforce—the exact bug class this proposal eliminates.
  Exhaustive grid sweeps against the real lowering and DRC have zero drift.
- **Native CP-SAT `enforcement_literal` overhaul in `cpsat.cc`.** Benchmarked in
  Stage 1 and found equal or 5–20 % slower than tightened big-M on real blocks;
  not worth the solver-boundary churn.
- **Retry-after-failure lowering.** Trying two vias first and re-running on
  failure pays multiple slow solves, fails ambiguously when another constraint
  caused infeasibility, and can't coordinate adjacent sites jointly.
- **Exposing reach/jog constructions as stick-diagram keywords.** Offsets follow
  from device sizing and PDK rules, not author intent; putting them in `.stk`
  syntax would force per-PDK and per-sweep conditional diagrams.
