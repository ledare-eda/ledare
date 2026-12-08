<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: declarative construction catalogues chosen by the lowering

Status: proposed on 2026-12-07 against `main` (`8bfb8b69c`), following
[shared_via_any_offset.md](shared_via_any_offset.md),
[frame_fill.md](frame_fill.md), and open PR #312 (exact 128-bit bound
propagation in `Settled`). Nothing of this proposal is built yet; its
[open decisions](#open) are for the user before step 0 starts.

Stick diagrams state topology and design intent, while the lowering solves exact
coordinates against the PDK descriptor rules and proof checks enforced by the
lowering
([stick_format.md](../stick_format.md#what-a-stick-diagram-does-not-say)). Today
that boundary leaks in two places: the stick expansion commits to local routing
topologies before geometry is known (re-deriving PDK lower bounds, hand-picked
margins, and re-expansion fallbacks), and several lowering proof and area rules
are hardcoded to specific graph patterns (such as `Junction.joint`) rather than
general geometric primitives.

This proposal moves geometric construction choices into the lowering's solve
through a **declarative construction catalogue**: the expansion emits topology
and a small finite catalogue of allowed local realizations (filtered only by
design intent and a coarse symmetry-orbit envelope), the lowering chooses a
legal realization jointly with single-cut selection and coordinates, projects
the chosen subgraph and solved state for drawing and clearance proof, and
qualifies each PDK against a bounded finite-grid fixture matrix run through the
lowering and DRC.

## Why

The history of [shared_via_any_offset.md](shared_via_any_offset.md) (PRs #206,
#247, #254, #266, #270, #272, and its unmerged Rule-E follow-up at `ee575d697`)
and [frame_fill.md](frame_fill.md) (Step 5b, PR #301) shows the same structural
failure mode repeating across features:

1. **Expansion guesses geometry before geometry exists.** Every rule added for
   two rows' joins on one wire approximated the lowering's constraints from PDK
   descriptor figures—and broke at edges the lowering knows about and the
   expansion does not:

   | Expansion rule | What it guesses | Where the guess broke |
   | -- | -- | -- |
   | Band refusal (#206) | "two vias don't fit" | Lower bound only; matched pads and strap metal failed past it |
   | Step 1 per-via bound | Same, with matched enclosures | Still missed the 520 nm unmatched strap/pad notch on gf180mcuD ([shared_via_any_offset.md](shared_via_any_offset.md#where-two-vias-draw)) |
   | Step 5 hand-off margin | "two vias might still fail" | Hand-picked `+ 1 metal space`, needing two passes and rollback loops |
   | Keeper rules | "which join keeps the via" | Needed marks, `cuts`, `no_end_pads`, and a NAND placement heuristic |
   | "The wire keeps a run" | "a run exists and is legal" | Short 2-join wires failed metal 2 least area at 10–180 nm on gf180mcuD (measured in unmerged follow-up `ee575d697`) |
   | Rail-end / strap check (#301) | "metal 1 stays separate" | Needed a front-end refusal where inseparable plus a `RunOnUnder` lowering note |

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
   we move choices to the solver without generalizing those lowering primitives,
   future constructions (jogs, wide-window offsets, taller stacks, rail-end
   bridges) will move the special-case pile-up from expansion into the lowering.

## Audit of where the code stands

Reading `ledare/layout/stick/expansion/` and `ledare/layout/routing/lowering/`
at `main` (`8bfb8b69c`) separates today's local-routing rules into three
buckets:

### 1. Expansion rules guessing geometry (targets for deletion)

- **`expansion/facing.rs` (348 lines):** derives `pad`, `two_vias`, `hand_off`
  (`two_vias + min_space`), `Facing::{Shared, Apart, TooNear}`, `one_place`, and
  the `too_near` / `apart` failure text.
- **`expansion/reach.rs` (610 lines) and `expansion/expand.rs`:** two-pass
  candidate matching (`TooNear` then `hand_off`), keeper selection
  (`Kept::{Either, Lower, Upper, Neither}`), `unlike` symmetry rollback, the
  reach rollback loop inside `expand_freeing` (`expand.rs:214`, keeping
  `expand_freeing` itself for `stick_expand --free=` track-order search),
  synthetic `<wire>/<contact>.stop` junctions with 0-distance holds, and
  `Expanded.apart` note plumbing (`failure_words.rs`, `diagram.py`). (Note: the
  unmerged follow-up at `ee575d697` already removes step 5's keeper heuristics,
  adds directed tails, and moves `shared_via_any_offset.md` into
  `docs/proposals/done/`; Step 4's deletion list and links rebase onto it once
  merged.)
- **`expansion/feet.rs` (`Expander::foot`):** repeats aligned-overlap sharing
  for facing capacitor-unit feet across a channel (`FootVia::{Shared, New}`)
  with no reach alternative if slightly offset.
- **`expansion/joins.rs` (`RunOnUnder`) and front-end refusal (#301):**
  [frame_fill.md](frame_fill.md) Step 5b added a front-end refusal where a
  rail's metal 1 run-on and a strap landing cannot be parted, plus `RunOnUnder`
  as a lowering diagnostic note elsewhere.

### 2. Lowering primitives hardcoded to one pattern (targets for generalization)

- **Same-layer merged-copper groups (`passes/graph_footprints.rs`,
  `joint_regions`, and `passes/proofs.rs`, `one_conductor`):**
  `proofs::one_conductor` checks
  `a.joins.intersection(&b.joins).next().is_some()` before comparing nets or
  layers (`proofs.rs:1833`). Today only `Junction.joint` mints a shared
  conductor-group token and covering region, validated against a single
  hardcoded pattern (two vertical escapes, one horizontal piece, one via).
- **Per-run minimum area (`passes/graph_footprints.rs`, `run_footprints`):**
  `least_length` runs independently on each straight run, with a single
  hardcoded `pieced` exemption for `Junction.joint`'s piece. Any other short
  segment on a connected same-layer conductor—or a short 2-join wire whose free
  end has room to extend—fails unless exempted.
- **Fixed-x native access (`passes/graph_rows.rs`, `access_lane`):** refuses any
  native access where `low_x != high_x`
  (`"native access currently requires a fixed x lane"`), forcing
  `facing::one_place` to reject every terminal window wider than one escape.

### 3. Genuine design intent (stays in Stick and expansion)

- Which terminals share a track, rail, or strap, and whether a diagram uses one
  authored track or two.
- Electrical and matching exclusions: `reach.rs`'s `excepted` excludes
  source/drain contacts on a `resistance_critical` net or of a device in a
  matched group from silently taking an asymmetric escape-width metal 1 stub.
  (Matched gate straps are governed by separate matched-enclosure and intent
  rules rather than `excepted`.)
- Author-written statements: `width`, `cuts`, `no_end_pads`, `spacing`,
  `same_metal`, `within`, `order`, `symmetry` (`mirror_x`, `mirror_y`,
  `half_turn`), `exclude_fill`, and bracketed column membership (`brackets.rs`).

## The principle

Record in [decisions/routing.md](../internal/decisions/routing.md):

> **Where a routing topology is a design choice, the diagram states it; where it
> is a geometric consequence of placement and PDK rules, the expansion offers a
> declarative catalogue of allowed alternatives and the lowering chooses.**

The catalogue defines *what* constructions exist, *how* they bind public
references, and *how* they transform under symmetry. It does not encode PDK
offset formulas for *when* to pick one over another; the lowering decides
legality and cost within its encoded model against the PDK descriptor's rules.

## The design

### 1. Declarative construction catalogue (not selection conditions)

Each **construction family** (starting with `opposing_joins_on_track`, and later
reusable for `facing_feet_on_track`, `rail_end_strap_join`, or local jogs) is
specified declaratively by four parts:

1. **Typed public references (external contract).** A fixed list of point
   anchors alone is insufficient because downstream features reference segments,
   runs, vias, and shapes—not just points:

   - `Export` and `Export.run` reference a segment on `wire_layer` (checked by
     `pin_lengths` at `graph_footprints.rs:2848` and `2901`);
   - `Width` sizes segments by net and layer;
   - `Within` holds a via's or segment's shapes (or points where `points` is
     set);
   - `cuts` and `no_end_pads(at=...)` resolve joins to concrete graph via names
     (`written.rs:238`);
   - `SpatialOrder` and `brackets.rs` reference track stops and vias.

   Each family therefore declares **typed public reference slots**—for
   `opposing_joins_on_track`: `upper_pin`, `lower_pin`, `track_y`, `stop_upper`,
   `stop_lower`, `upper_via`, `lower_via`, and `wire_run_segment` (a segment on
   `wire_layer` whenever the wire requires an exportable or sized run). Every
   allowed alternative binds each required slot explicitly:

   - **Via-naming statements (`cuts`, `no_end_pads(at=...)`):** in `two_vias`,
     `upper_via` and `lower_via` bind to distinct vias; in `aligned`,
     `reach_upper`, and `reach_lower`, both bind to that alternative's single
     shared via (deduplicated on materialization). Design-intent compatibility
     runs in expansion: conflicting `cuts` (`1` vs. `2`) omit single-via
     alternatives; asymmetric `no_end_pads(at=...)` (only one join named, or
     distinct released layer sets) excludes single-via alternatives in v1
     because one shared via cannot both keep and release end pads on the same
     layer; one-sided `cuts` (one join states `cuts`, the other is unstated)
     either inherits onto the shared via (matching `reach.rs:268-274`) or
     excludes single-via sharing ([Open](#open), 2).
   - **Boundary-crossing straight runs (`reading.rs:213`,
     `graph_footprints.rs:2901`):** `Export.run`, `least_length`, `CopperGroup`
     run-owner tokens, and physical footprint records (`orders`, `sides`,
     `crossings`) key off the full straight run assembled after aliasing, owned
     by `run[0].name`. An interior site on a multi-stop track leaves the run's
     outer endpoints and `run[0].name` unchanged, whereas a 2-join-only wire or
     an end-of-track site can change both the run's endpoint and `run[0].name`
     across alternatives. To keep `decide` and `draw` replay on the exact same
     physical run without cross-multiplying multiple sites on one track:
     - **Canonical run key + guarded endpoints (recommended):** represent each
       site-touching straight run on `wire_layer` as one physical run keyed by a
       stable run ID with guarded start/end coordinates bound to the active
       leftmost/rightmost stops (or active only when a `wire_layer` run exists),
       and have pre-encoding `project_decision` remap that canonical run key
       onto the materialized graph's `run[0].name` (with `materialize` asserting
       exact endpoint agreement). If a 2-join-only wire requires an exportable
       or `Width`-sized run on `wire_layer`, single-via alternatives either
       include an explicit bounded-overhang segment on `wire_layer` or are
       omitted when no exportable run exists.
     - **Simpler v1 alternative:** restrict v1 sites to fixed external run
       boundaries (forbidding sites that alter an external run's `run[0].name`
       or endpoints, allowing boundary changes only on 2-join-only wires owned
       entirely by the site) ([Open](#open), 2).
   - **`Within`, `SpatialOrder`, and `brackets`:** public-slot statements are
     bound **before the solve**—not deferred until replay—so `discovery`,
     `Pass::SingleCut`, `decide`, and `draw` enforce the same constraints:
     - `Within` targeting a site's public slot (`graph_footprints.rs:2621`) is
       expanded per allowed alternative `(s, alt)` (and, under Option B, per
       mutually exclusive `CutChoice` context `C`) in `discovery`, `SingleCut`,
       and `decide`: point-based for `Within.points` or `dry`; exact segment
       footprint for `wire_run_segment`; `via_rows::edge_bounds` across cut
       options in `discovery`; and in `decide`, for any via belonging to a
       `CutChoice` group `(G, C)`, exact per-cut-option `option_rows` guarded by
       that group's contextual option binaries `c[G, C, k]` (defined below, with
       `sum_{k in keep(G, C)} c[G, C, k] == g(C)`—reducing to `c[G, k]` with
       `sum_k c[G, k] == g(G)` under Option A, or directly `g(C)` when
       `|keep(G, C)| == 1` or the via has fixed pads in `C`).
     - **Pre-solve validation and branch disqualification of explicit orders and
       `Within` (`graph_rows.rs:1427`):** `graph_orders` rejects repeated
       objects (`distinct.len() != order.items.len()`), missing/empty objects,
       and missing `order.layers` shapes *before* generating differences (so
       `first_ruled_out` never runs on them). For example, an explicit
       `SpatialOrder` naming both `upper_via` and `lower_via` collapses both
       items to the same shared via in `aligned`, `reach_upper`, and
       `reach_lower`. After binding public slots, run full `graph_orders` and
       `Within` structural validation per alternative (and across site pairs for
       multi-site orders) *before* `Pass::SingleCut` and `decide`: disqualify
       any alternative (or forbid co-activation for a multi-site pair) that
       produces a repeated item, missing object/slot, or missing required layer
       (pruning individually invalid alternatives from site domains and
       recording every **joint multi-site structural exclusion**
       `C_bad in E_struct_joint` as `g(C_bad) == 0` in `Added`—forming edges in
       the symmetry-quotiented hypergraph of `Eligible(graph)` below—with its
       validation reason recorded for diagnostics) while keeping valid
       alternatives (such as `two_vias`) eligible. Return `LayoutError`
       immediately when `Eligible(graph)` is empty (including when joint
       multi-site disqualifications or symmetry eliminate every remaining
       combination) or an unconditional statement fails.
     - Explicit `SpatialOrder` targeting a site's public slot is then bound
       under `b[s, alt]` (or co-activation across two sites) in `discovery`,
       `SingleCut`, and `decide` for all remaining valid alternatives; likewise
       `cuts` and `no_end_pads(at=...)` bind via `upper_via` / `lower_via`
       before `SingleCut` and `decide`.
     - During `materialize(graph, decision)`, those same public-slot statements
       resolve onto the chosen alternative's concrete objects for unconditional
       replay in `draw`.
     - Bracketed joins (where a column stands in brackets with one join of the
       pair) stay excluded from multi-alternative sites in v1 unless explicitly
       modeled per alternative ([Open](#open), 2).

2. **Finite list of named alternatives.** For `opposing_joins_on_track`, all
   four alternatives implement **one authored track**:

   - `aligned`: one shared via at a point inside both terminals' windows, both
     escapes straight to it.
   - `reach_upper`: one via at the upper join; lower escape turns and reaches it
     through a validated `CopperGroup` and covering region.
   - `reach_lower`: symmetric mirror with the via at the lower join.
   - `two_vias`: an independent via and escape for each join, connected along
     the wire's track.

   Each alternative declares its internal nodes, segments, native accesses,
   optional `CopperGroup`s, preference tier, and **design-intent preconditions
   only** (never PDK distance thresholds)—for example, omitting `reach_upper`
   and `reach_lower` for source/drain contacts excluded by `resistance_critical`
   or matched-device intent, or omitting single-via alternatives when the two
   joins declare conflicting `cuts`.

3. **Closed symmetry bijection table.** For each transform (`mirror_x`,
   `mirror_y`, `half_turn`), the family declares the bijection `T(alt) -> alt'`
   and the full node, via, and segment correspondence inside each alternative:

   - `mirror_x`: every alternative maps to itself.
   - `mirror_y` / `half_turn` (exchanging upper and lower rows): `aligned` and
     `two_vias` map to themselves; `reach_upper <-> reach_lower`.

4. **Candidate ownership and symmetry-orbit coarse envelope.**

   - **Shared-candidate ownership:** two independent one-hot sites cannot both
     own the same terminal (e.g., one upper join near two lower joins). In v1,
     each terminal belongs to at most one opposing-join site (keeping
     `reach.rs:261`'s unique-candidate check in the loop at line 246); explicit
     multi-terminal cluster ownership is deferred ([Open](#open), 3).
   - **Coarse envelope applied by symmetry orbit:** expansion opens a
     multi-alternative site only when a pair lies within a generous coarse
     envelope (a configurable multiple of the layer's cut/metal pitch—for
     example, 2–3 µm on m1/m2). The envelope decision is computed across each
     **symmetry orbit** (including self-images and composed transforms): if any
     pair in an orbit enters the envelope, the whole orbit opens as sites (or
     none does if intent excludes a member), so symmetry never pairs an open
     site with an unconditional `two_vias`. Note that a large offset alone does
     not prove deleting a reach alternative preserves feasibility or optimality
     in the presence of neighbors, matching, or cut-room constraints; the coarse
     envelope is a bounded scope trade-off tested on both sides of its boundary
     in qualification, not an equivalence theorem.

### 2. Lowering pipeline: single-cut pass, `decide`, `draw` replay, and rooms

#### IR and codec changes

- **`graph.proto`:** add `repeated Site sites = 13;` to `Graph` (field 12 is
  already `head_pairs`), where each `Site` holds its unique name, family, public
  reference bindings, and instantiated `Alternative` subgraphs (internal nodes,
  segments, accesses, `CopperGroup`s, preference tier, and symmetry maps).
- **`lowering.proto`:** add `repeated SiteChoice site_choices = 19;` to
  `Decision` recording `(site, chosen_alt)` beside `chosen`, `orders`, `sides`,
  `bounds`, `clusters` (`pairs`, `gaps`, `tight`, `before`), `crossings`, and
  `point` (**always pre-projected to the winning assignment `site_choices` by
  `project_decision` at the end of `lower_decided` BEFORE encoding**, so
  serialized `Decision` carries zero unchosen-context entries and zero duplicate
  `chosen`/`targets` keys and decodes cleanly through `values/messages.rs:350`
  without adding context fields to existing `Decision` submessages!); add
  `message SiteContext { repeated SiteChoice active = 1; }` (empty =
  unconditional),
  `enum GuardMode { GUARD_ALL = 0; GUARD_SC_BYPASS = 1; GUARD_SC_STOPPED = 2; GUARD_SC_REACHES = 3; GUARD_DECIDE_ALL = 4; GUARD_DECIDE_BYPASS = 5; GUARD_DECIDE_ACTIVE = 6; GUARD_DECIDE_REACHES = 7; GUARD_NON_BYPASSED = 8; GUARD_ZERO_CROSSINGS = 9; }`,
  `message ActivationGuard { repeated SiteContext contexts = 1; GuardMode mode = 2; uint32 reach_step = 3; bool negated = 4; }`
  (serialized wire guard for the `SingleCut`/`Decide` -> `ConstraintFailure` ->
  `RoomRequest` -> `least_gaps::room` boundary, where room-build predicates such
  as `use_framed` do not yet exist—governed by **one shared activation evaluator
  `ctx_active(K)` and `act(G)` used identically across row emission,
  carried-order application, `decode_guarded_crossings`,
  `compatible_with_surviving`, and freed room replay**:
  - **`ctx_active(K)`** over `K = guard.contexts`: when **`K.is_empty()`**,
    evaluates to constant **`1`** (unconditional—**NEVER** an empty sum `0`!);
    when `K = [C]`, evaluates to `g(C)` (with `g(empty) = 1`); when
    `K.len() >= 2` (every element non-empty and pairwise mutually exclusive,
    validated by codecs and `room_of`), evaluates to the mutually exclusive sum
    `sum_{C in K} g(C) in {0, 1}` (losslessly round-tripping merged native
    guards such as `{S=a} OR {S=b}` out of `{a, b, c}` without losing an active
    branch or gaining an inactive one!);
  - **`pass_cond(mode, reach_step)`**: `1` (`GUARD_ALL`), `g_sc_bypass`
    (`GUARD_SC_BYPASS`), `(1 - g_sc_bypass) AND (1 - g_decide)`
    (`GUARD_SC_STOPPED`), `g_sc_reaches(reach_step)` (`GUARD_SC_REACHES`),
    `g_decide` (`GUARD_DECIDE_ALL`), `g_dec_bypass` (`GUARD_DECIDE_BYPASS`),
    `g_decide AND (1 - g_dec_bypass)` (`GUARD_DECIDE_ACTIVE`),
    `g_dec_reaches(reach_step)` (`GUARD_DECIDE_REACHES`), `1 - g_sc_bypass`
    (`GUARD_NON_BYPASSED`), and `g_sc_bypass + g_dec_bypass`
    (`GUARD_ZERO_CROSSINGS`);
  - **`act(G)`**: when **`negated == false`**,
    **`act(G) = pass_cond(mode, reach_step) AND ctx_active(K)`** (so empty
    `contexts: []` with `GUARD_NON_BYPASSED` evaluates to `1 - g_sc_bypass`, and
    empty `contexts: []` with `GUARD_DECIDE_REACHES(4)` evaluates to
    `g_dec_reaches(4)`, honoring both empty-list truth AND pass/reach gating!);
    when **`negated == true`**—restricted strictly by codec and `room_of`
    validation to **`ConflictRow.guard` ONLY** with
    **`mode in {GUARD_NON_BYPASSED, GUARD_DECIDE_ACTIVE}` and
    `reach_step == 0`** (the sole place used for Stage B2 inactive-proxy zero
    pins `$binary.proxy_off.<k> = 1 - g_proxy`; rejecting `negated = true` on
    `StagedContext.guard`, `GuardedOrder.guard`, and `GuardedConflict.guard`, as
    well as on every other `GuardMode` or whenever `reach_step != 0`)—applying
    De Morgan's Law (`1 - ctx_active(K)` equals `0` when `K.is_empty()` and
    `AND_{C in K} (1 - g(C))` when `K` is non-empty): `GUARD_NON_BYPASSED`
    (`negated = true`) evaluates `1 - ((1 - g_sc_bypass) AND ctx_active(K))`
    (`= g_sc_bypass` when `K.is_empty()`, else
    `(g_sc_bypass == 1) || (g_sc_bypass == 0 && AND_{C in K} !g(C))`), and
    `GUARD_DECIDE_ACTIVE` (`negated = true`) evaluates
    `g_decide AND (1 - ((1 - g_dec_bypass) AND ctx_active(K)))`
    (`= g_decide AND g_dec_bypass` when `K.is_empty()`, else
    `g_decide == 1 && ((g_dec_bypass == 1) || (g_dec_bypass == 0 && AND_{C in K} !g(C)))`)!
    Default `GUARD_ALL` with empty `contexts` and `negated = false` evaluates to
    constant `1`; room-local exclusions and witnesses inside
    `needed_room`/`room_of`/`lowest_room` extend this in-process with factored
    room-build predicate bits via `RoomGuard`, detailed below),
    `GuardedOrder { ledare.routing.SpatialOrder order = 1; ActivationGuard guard = 2; }`,
    `enum CrossingScope { ANY = 0; SINGLE_CUT_STOPPED = 1; DECIDE_ENTRY = 2; }`,
    `GuardedCrossing { Crossing crossing = 1; SiteContext context = 2; CrossingScope scope = 3; }`,
    `enum StageB2Submode { B2_ALL = 0; B2_PROP_TAKE = 1; B2_NO_KO_CONFLICT = 2; B2_ON_KO_CONFLICT = 3; }`,
    `RoundConflict { SiteContext context = 1; uint32 round = 2; bool stuck = 3; bool non_room = 4; }`
    (serialized whenever **EITHER** a pass hits a Stage B2 `propagated` closure
    `found.add` refusal or `left`-dependent `one_of` refusal **OR**
    `ConstraintFailure.witnesses` carries any `kept.ruled_out` witness
    (`prop_kind != WITNESS_NONE`), recording `K_stuck(r)` with `stuck = true`
    and `non_room = !least_gaps::across_rows(&conflict, framed)` matching
    `keep_off.rs:1953`'s strict non-room preference, and recording `K_cycle(r)`
    with `stuck = false` and
    `non_room = !least_gaps::across_rows(&conflict, framed)` to define factored
    `$binary.prop_take.<r>`, `$binary.ko_conflict`, and exact `kept.ruled_out`
    witness preemption in `least_gaps::room`!),
    `VarCountTerm { repeated SiteContext present_when = 1; uint32 count = 2; }`
    (non-empty set of possibly overlapping `SiteContext`s whose OR-presence
    indicator `p_t(A) in {0, 1}` equals `1` iff at least one `C in present_when`
    holds on `A`—linearized without double-counting shared multi-site variables
    or inclusion-exclusion blowup via `p_t >= g(C)` and `p_t <= sum_C g(C)`,
    collapsing directly to `sum_C g(C)` when pairwise mutually exclusive!),
    `RoundVarCount { uint32 round = 1; uint32 base_vars = 2; repeated VarCountTerm terms = 3; }`
    (exact `closure(r + 1).variables.len()` formula
    `N_r(A) = base_vars + sum_t t.count * p_t(A)` for round `r`, required and
    validated whenever ANY `CycleWinPredicate` at `prop_round == r` has
    `always_wins == false`, and omitted for rounds where every predicate has
    `always_wins == true`),
    `CycleWinPredicate { SiteContext relevant_state = 1; bool always_wins = 2; uint32 period = 3; uint32 settled_at = 4; repeated uint32 winning_exact = 5; repeated uint32 winning_residues = 6; }`
    (exact assignment-dependent same-round cycle-winner predicate derived by
    running Bellman-Ford with `differences::period` on the exact ordered edges
    of the directed cycle-relevant subgraph `Anc(R)` for each mixed-cycle
    assignment `relevant_state` of the combined Bellman-Ford AND
    `Rounds::explained` provenance site set `V_cyc(r)` across `[N_min, N_max]`,
    matching `differences.rs:1106-1225` and `keep_off.rs:1971, 2130-2206` even
    when an optional edge in `Anc(R)`, an untaken option or earlier ruling-out
    path in `Rounds::explained`, a `$zero`-reachable outgoing edge, or an
    unrelated alternative's variable count shifts either the selected cycle or
    its `across_rows` explanation; when **`always_wins == true`** the witness
    wins at every attainable `N_r(A)` for `relevant_state`—requiring `period`,
    `settled_at`, `winning_exact`, and `winning_residues` all zero/empty and
    needing no `RoundVarCount`—whereas **`always_wins == false`** requires
    `winning_exact` and/or `(period > 0, non-empty winning_residues)` PLUS a
    validated `RoundVarCount` for `round == w.prop_round`!),
    `StagedContext { ActivationGuard guard = 1; uint32 step = 2; StageB2Submode b2_mode = 3; uint32 prop_round = 4; }`
    (pass-mode guard + monotone pass-order ordinal: `0` = Stage B2 `kept_off`
    with optional `b2_mode`/`prop_round`—`B2_ALL` default, `B2_PROP_TAKE` at
    `prop_round = r` for `propagated` `closure(r + 1)` `found.add` refusals
    gated by `g_prop_reaches_take(r)`, `B2_NO_KO_CONFLICT` / `B2_ON_KO_CONFLICT`
    for `left`-dependent `one_of` refusals—`>= 1` = exact ordered post-discovery
    return sites in source execution order requiring `b2_mode == B2_ALL` and
    `prop_round == 0`; `guard.mode` is `GUARD_ALL` in `bypassable_excluded` and
    `single_cut_stopped`, and one of
    `{GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE, GUARD_DECIDE_BYPASS}` in
    `decide_bypassable_excluded` and `decide_stopped`—with `step = 0` requiring
    `GUARD_DECIDE_ACTIVE`, `step >= 1` in `single_cut_stopped` /
    `decide_stopped`, `guard.contexts.len() <= 1` (single conjunctive context,
    written `guard.context` below, or empty = unconditional),
    `guard.reach_step = 0`, and `guard.negated = false` so `act(guard)` depends
    strictly acyclically on `g(guard.context)`, `g_decide`, and `g_dec_bypass`),
    `GuardedCrossings { repeated SiteContext excluded = 1; repeated SiteContext single_cut_bypassed = 2; repeated StagedContext bypassable_excluded = 3; repeated StagedContext single_cut_stopped = 4; repeated SiteContext decide_excluded = 5; repeated SiteContext decide_bypassed = 6; repeated StagedContext decide_bypassable_excluded = 7; repeated StagedContext decide_stopped = 8; repeated GuardedCrossing crossings = 9; repeated RoundConflict single_cut_prop_stops = 10; repeated RoundConflict decide_prop_stops = 11; repeated RoundVarCount single_cut_var_counts = 12; repeated RoundVarCount decide_var_counts = 13; }`
    (component-factored exclusions + strictly pass-scoped `kept_off`-bypass and
    `Decide`-entry predicates + ordered post-discovery precedence + scoped
    crossings without exponential Cartesian blowup across independent
    components: `excluded` lists unconditional `SingleCut` Stage A / Stage B0
    gate-setup (`keep_off.rs:824-853`) / `rows_in_solve` pre-discovery
    exclusions; `single_cut_bypassed` (`B_sc`) is populated **solely by
    `SingleCut`** for its Stage B1 pre-`keep_off` difference-cycle contexts
    (`keep_off.rs:859`, only when `!gates.is_empty()` and Stage B0
    succeeded)—defining factored binary `g_sc_bypass` (`$binary.sc_bypass == 1`
    iff any `C_cyc in B_sc` holds), where bypassed assignments never trigger
    `bypassable_excluded`, carry **zero** crossings, and stop post-discovery at
    `open_orders.rs:1240` without entering `Decide`; `bypassable_excluded`
    (`E_sc_byp`) lists `SingleCut` Stage B2 (`step = 0`, all `kept_off` refusals
    including `add_wide`, `propagated` closure `found.add`, and
    `stated_choices`/`one_of`, governed by `b2_mode` / `prop_round` via the
    shared `decode_guarded_crossings` rule below) and ordered post-discovery
    refusals (`step >= 1`, preserving exact return-site order across nested
    `orders_opened` / `open_orders` / `held_open`, `row_places::later`, the
    ordered `lanes.graph.accesses` walk in `bounds_by_option`, fixed-edge `add`
    overflow, `held_sides`, `choose_cuts`, `row_places::span_held`, final
    `check_differences()` (`s_pre_solve_diff`), and pre-submission branch-local
    `MostActivity` overflow `E_oversized` (`s_oversized`, strictly after
    `s_pre_solve_diff` and before `s_solve`)) forbidding `A` iff
    `g_sc_bypass(A) == 0` AND no `(G_fp, j) in single_cut_stopped` with strictly
    earlier `j < entry.step` holds via
    `g_sc_reaches(step) + g(guard.context) <= 1` (at `step = 0`, using
    `b2_mode`: `g(guard.context) <= g_sc_bypass` for `B2_ALL`,
    `g_sc_prop_take(r) + g(guard.context) <= 1` for `B2_PROP_TAKE(r)`,
    `(1 - g_sc_ko_conflict) + g(guard.context) <= 1 + g_sc_bypass` for
    `B2_NO_KO_CONFLICT`, and
    `g_sc_ko_conflict + g(guard.context) <= 1 + g_sc_bypass` for
    `B2_ON_KO_CONFLICT`); `single_cut_stopped` (`F_sc`) lists ordered
    non-bypassed `SingleCut` `FailedPostDiscovery` `ConstraintError` partial
    contexts (`step >= 1`, `guard.mode = GUARD_ALL`)—defining factored binaries
    `g_sc_reaches(k)` (`$binary.sc_reaches.<k> == 1` iff `g_sc_bypass == 0` and
    no `(G_fp, j) in F_sc` with `j < k` holds) and `g_decide`
    (`$binary.decide_entry == 1` iff `g_sc_bypass == 0` and no
    `(G_fp, j) in F_sc` holds, with zero `2^k` conjunction enumeration);
    `decide_excluded` (`E_dec`) lists `SingleCut` post-solve
    `realized`/`via_choices` non-recoverable failures plus `E_unanchored` (which
    occur iff `g_decide == 1`) plus `Decide` Stage A / Stage B0 gate-setup
    (`keep_off.rs:824-853`) / `rows_in_solve` (in full `!dry` `Decide`) /
    build-only Stage C (`state_held`/`held_sides`) exclusions active only when
    `g_decide == 1` via `g_decide + g(C_d) <= 1`; `decide_bypassed` (`B_dec`) is
    populated **solely by `Decide`** for Stage B1 pre-`keep_off` difference
    cycles occurring *after* entering `Decide` (`g_decide == 1`, only when
    `!gates.is_empty()` and Stage B0 succeeded—defining factored binary
    `g_dec_bypass` = `$binary.dec_bypass == 1` iff `g_decide == 1` and any
    `C_cyc in B_dec` holds, carrying zero `Decide` crossings without ever
    claiming `SingleCut` bypassed `kept_off`); `decide_bypassable_excluded`
    (`E_dec_byp`) lists `Decide` Stage B2 `kept_off` refusals (`step = 0`,
    `guard.mode = GUARD_DECIDE_ACTIVE`, including `add_wide`, `propagated`
    closure `found.add`, and `stated_choices`/`one_of`, governed by `b2_mode` /
    `prop_round` via the exact same shared `decode_guarded_crossings` rule:
    `act(guard) == 0` for `B2_ALL`, `g_dec_prop_take(r) + act(guard) <= 1` for
    `B2_PROP_TAKE(r)`, `act(guard) <= g_dec_ko_conflict` for
    `B2_NO_KO_CONFLICT`, and `g_dec_ko_conflict + act(guard) <= 1` for
    `B2_ON_KO_CONFLICT`) plus, in **full `!dry` `Decide`** (`passes.rs:412`),
    ordered post-discovery refusals (`step >= 1`, across per-layer
    `array_rule::selected` and its cluster-order restatement at
    `array_rule.rs:774-804`, nested `open_orders` / `held_open` / `r.kept()?`,
    `array_rule::gaps_held`, `near_pairs`, `row_places::later`, ordered
    `bounds_by_option`, fixed-edge `add`, `held_sides`, `choose_cuts`,
    `row_places::span_held`, pre-submission branch-local `MostActivity` overflow
    `E_oversized` (`s_oversized`, strictly after final `check_differences()` at
    `s_pre_solve_diff` and before `s_solve`), and post-solve `decided_levels`,
    `decided_pass` / `row_places.rs:1511`, and `sides_decided`) active iff
    `g_dec_reaches(step) == 1 && act(guard) == 1` via
    `g_dec_reaches(step) + act(guard) <= 1`; `decide_stopped` (`F_dec`, empty in
    build-only `deciding(..., false, true)`) lists full-`Decide` ordered
    post-discovery `ConstraintError` guarded contexts (`step >= 1`:
    `GUARD_DECIDE_ACTIVE` for `kept.ruled_out` at `assembly.rs:2662`,
    `GUARD_DECIDE_BYPASS` for `B_dec` at each layer's first proximity query or
    `open_orders.rs:1240`, and exact mode guards for nested `open_orders`,
    `near_pairs`, framed `row_places::later` (`frames_apart` `between` queries),
    `bounds_by_option`, `held_sides`, `choose_cuts`, final `check_differences()`
    at `s_pre_solve_diff`, and solve stops) needed to define `g_dec_reaches(k)`
    (`$binary.dec_reaches.<k> == 1` iff `g_decide == 1` and no
    `(G_df, j) in F_dec` with `j < k` has `act(G_df) == 1`) for **every**
    serialized `step >= 1` refusal in `E_dec_byp` **and every serialized
    `GUARD_DECIDE_REACHES` guard** (on `guarded_orders`, `ConflictRow.guard`, or
    `witnesses`) so earlier active full-`Decide` `ConstraintError`s preempt
    later full-`Decide` refusals and guard later carried orders/rows/witnesses
    without an inactive `GUARD_DECIDE_ACTIVE` stop ever suppressing a refusal on
    a bypassed assignment; an empty `SiteContext` in `excluded` forbids all
    assignments; and every `crossing` is active under
    `(1 - g_sc_bypass) AND (1 - g_dec_bypass) AND g(context)` for `ANY`,
    `(1 - g_sc_bypass) AND (1 - g_decide) AND g(context)` for
    `SINGLE_CUT_STOPPED`, or `g_decide AND (1 - g_dec_bypass) AND g(context)`
    for `DECIDE_ENTRY` and must be compatible with
    `Allowed(excluded, single_cut_bypassed, bypassable_excluded, single_cut_stopped, decide_excluded, decide_bypassed, decide_bypassable_excluded, decide_stopped, empty)`
    over `Eligible(graph)` under its `scope`), and
    `enum WitnessPropKind { WITNESS_NONE = 0; WITNESS_PROP_STUCK = 1; WITNESS_PROP_CYCLE = 2; }`
    and
    `GuardedConflict { ActivationGuard guard = 1; Conflict conflict = 2; WitnessPropKind prop_kind = 3; uint32 prop_round = 4; repeated CycleWinPredicate cycle_wins = 5; }`
    (default `WITNESS_NONE`, `prop_round = 0`, `cycle_wins = []` for
    non-`propagated` witnesses; `WITNESS_PROP_STUCK` / `WITNESS_PROP_CYCLE` with
    `prop_round = r`—plus `cycle_wins` ONLY when `WITNESS_PROP_CYCLE` co-occurs
    with a same-round `non_room = true` cycle—requiring
    `guard.mode in {GUARD_NON_BYPASSED, GUARD_DECIDE_ACTIVE}`,
    `guard.reach_step == 0`, and `guard.negated == false`, so `least_gaps::room`
    evaluates exact round, `across_rows`, and whole-assignment `positive_cycle`
    preemption against `single_cut_prop_stops` / `decide_prop_stops` per
    `keep_off.rs:1943-1971` and `differences.rs:1106-1150`!); add
    `ActivationGuard guard = 10;` and `string enforcement = 11;` to
    `ConflictRow` (`lowering.proto:473`: `guard` unset = unconditional
    `GUARD_ALL` with empty `contexts` and `negated = false`, `enforcement` empty
    = unconditional, leaving siteless graphs unchanged—preserving BOTH the exact
    native implication column `metric::Row.enforcement` for codecs and
    diagnostic formatting in `metric.py:249-256` / `_relation` at
    `metric.py:872` (rendering `when <enforcement> = 1: <relation>` whenever
    `row.enforcement` is non-empty so a guarded constant row like
    `g => $zero >= 1` renders its antecedent rather than unconditional
    `0 >= 1`!) AND the **full pass- and stage-scoped `ActivationGuard`**
    (including explicit disjunction `contexts: K` whenever a row is shared
    across multiple mutually exclusive branches `K`!) on every positive guarded
    row (`GUARD_ALL` for `SingleCut` Stage A/B0/C, `GUARD_NON_BYPASSED` for
    `SingleCut` Stage B2 keep-off / MP.10 / equal-coverage / `$crossing.k`
    bounds, `GUARD_SC_REACHES` for `SingleCut` post-discovery step `k >= 1`,
    `GUARD_DECIDE_ALL` for `Decide` Stage A/B0/C, `GUARD_DECIDE_ACTIVE` for
    `Decide` Stage B2 keep-off / MP.10 / equal-coverage / `$crossing.k` bounds,
    `GUARD_DECIDE_REACHES` or `GUARD_DECIDE_BYPASS` for `Decide` post-discovery
    step `k >= 1`, plus `negated = true` restricted strictly to
    `GUARD_NON_BYPASSED` / `GUARD_DECIDE_ACTIVE` with `reach_step == 0` for
    `$binary.proxy_off.<k>` complements) so `least_gaps::across_rows` scopes
    every direct guarded conflict row strictly to assignments where its native
    guard was actually ON!); add `repeated GuardedOrder guarded_orders = 8;`,
    `GuardedCrossings guarded_crossings = 9;`, and
    `repeated GuardedConflict witnesses = 10;` to `ConstraintFailure`
    (`lowering.proto:920`, keeping fields `6`/`7` unchanged for siteless graphs,
    preserving total pre-discovery failure unset/`None` vs. post-discovery
    `Some` with empty `crossings` or factored exclusions via `GuardedCrossings`,
    and carrying the original geometric witness `Conflict` tagged with its exact
    `ActivationGuard` for every plain `g(C) == 0` **or pass-/mode-scoped**
    exclusion row present in the narrowed conflict core), and add
    `repeated GuardedOrder guarded_orders = 5;`,
    `GuardedCrossings guarded_crossings = 6;`, and
    `repeated GuardedConflict witnesses = 7;` to `RoomRequest`
    (`lowering.proto:423`, keeping fields `3`/`4` unchanged for siteless graphs
    so factored crossing exclusions, pass-scoped `kept_off`-bypass and
    `Decide`-entry predicates, and pass-scoped geometric row-sensitivity
    witnesses survive intact into `room_of`), and add `string enforcement = 10;`
    to `trace.proto`'s `Row` (`trace.proto:60-70`, empty = unconditional,
    leaving siteless traces wire-compatible and unchanged so trace replay
    reconstructs native `enforcement_column` rows and call hashes).
- **Codecs:** update both Rust (`reading.rs`, `lowering_rust_proto`,
  `values/encoding.rs:692`, `values/messages.rs`, `draw/lowering.rs:1997`,
  `results_messages`, `solve/traces.rs:73`, `solve/replay.rs:81, 93, 258`) and
  Python (`graph.py`, `graph_messages.py`, `lowering/messages.py:1375-1420`,
  `metric.py:249-256, 872`, `results.py`) graph, decision, `ConflictRow`,
  `ConstraintFailure`, and `RoomRequest` codecs and formatters to round-trip,
  validate, and render `sites`, `site_choices`, `ActivationGuard` (disjunctive
  `contexts` on `ConflictRow.guard`, `GuardedOrder.guard`, and
  `GuardedConflict.guard`, `negated` permitted strictly on `ConflictRow.guard`
  with `GUARD_NON_BYPASSED`/`GUARD_DECIDE_ACTIVE` and `reach_step == 0`, and
  single-conjunction `negated = false` on `StagedContext.guard`),
  `ConflictRow.enforcement` (rendered with its `when <enforcement> = 1:`
  antecedent in `metric.py`), `guarded_orders`, `guarded_crossings` (preserving
  `HasField("guarded_crossings")` / `MessageField` presence, `excluded`,
  `single_cut_bypassed`, `bypassable_excluded` (with `guard`, `step`, `b2_mode`,
  and `prop_round`), `single_cut_stopped` (with `guard` and `step`),
  `decide_excluded`, `decide_bypassed`, `decide_bypassable_excluded` (with
  `guard`, `step`, `b2_mode`, and `prop_round`), `decide_stopped` (with `guard`
  and `step`), `single_cut_prop_stops` and `decide_prop_stops` (with `round`,
  `stuck`, and `non_room`), `*_var_counts` (`RoundVarCount` / `VarCountTerm`),
  and `GuardedCrossing.scope`), and `witnesses` (with `prop_kind`, `prop_round`,
  and `cycle_wins`).
- **Stable naming:** every internal node, segment, via, access, and
  `CopperGroup` of `(site, alt)` carries a deterministic, collision-free name
  scoped by `(site.name, alt.name, local_name)` and validated against
  `unreserved`. Public references keep their graph names.

#### Single-cut pass contract (`passes::first` → `choices_of`)

In `passes.rs:221` and `1283`, `first` runs `choices_of` (`Pass::SingleCut`)
*before* `lower_decided` (`Pass::Decide`): it realizes one dry single-cut
result, derives `room_targets` (`via_choices.rs:324, 440`) from actual conductor
connectivity and the realized cut census (`rooms[(via, cut)] == 1`), builds
`CutChoice` groups from correspondences, crossings, and access envelopes
(`coupled_groups`, `via_choices.rs:852`), derives preferred axes (`free_axis` /
`wire_axis` and `line_axis`) and cut options, and later `drew_checked`
(`proofs.rs:3304`) checks realized single-cut connections against those targets.

Neither a dry pass on a bare graph (which misses site vias or fails when one
construction is infeasible), nor a dry pass on the union of alternatives (which
invents parallel connectivity), nor reading the cut census from a single dry
branch (which has no realized cuts for inactive alternatives, even though
`decide` may pick another branch) is sound. Moreover, disconnected escape-layer
terminals alone do *not* guarantee every site via is a target or that non-site
targets are invariant: if the upper terminal already has another via to the same
track, `two_vias` places both vias on the same `(cut, root_low, root_above)`
conductor pair so neither qualifies; and even with fixed target membership, an
access envelope or crossing in one alternative can change a non-site target's
`coupled_groups`, cut options, or preferred axes. The single-cut contract is:

1. **Construction-aware `Pass::SingleCut` without locking `decide`:**
   `choices_of` runs `Pass::SingleCut` with `Graph.sites` active at 1 cut per
   via (same guarded site encoding as `decide`, without 2-cut room options), so
   `Pass::SingleCut` succeeds whenever *any* combination of site alternatives
   fits at 1 cut, while leaving all site alternatives open for `decide`. For
   `needed_room`'s `discovery_crossings` (`passes.rs:1411`), `choices_of` also
   records each context's `SingleCut` outcome
   (`Succeeded(single_cut_crossings)`,
   `FailedPostDiscovery(single_cut_crossings)`, `FailedPreDiscovery`, or
   `Refused(reason)`) even when `choices_of` returns `Ok`, so contexts that
   stopped post-discovery in `SingleCut` keep their `SingleCut` crossing outcome
   across every component instead of being overwritten by or lost to `Decide`
   discovery.
2. **Per-alternative connectivity and cut census (never from one dry branch or
   the union):** derive `nets` and the single-cut census (`rooms[(via, cut)]`)
   for *every* alternative `(s, alt)` from that alternative's own materialized
   single-cut via specification (cross-checked against `first.drawn` on the
   branch `SingleCut` realized; any via whose single-cut count cannot be
   determined per-alternative without coordinate-settled realization is refused
   from multi-alternative sites in v1). Compute conductor connectivity and
   `via_choices` outputs per alternative (or per joint assignment of interacting
   sites). Two v1 options are open for user decision ([Open](#open), 1):
   - **Option A (checked v1 invariance restriction, recommended first):** group
     sites into interacting components that share a net/cut-layer, a
     `Correspondence`, a `crossing_groups` structure, an `access.envelope`, or
     an `array_rule` interaction component—defined on each cut layer as the
     union of (a) sites contributing cut blocks reachable through transitive
     `arrays_near` reach (`reach + grid` under shared bounds) and (b) any site
     whose guarded difference edges connect through unconditional and
     site-guarded differences to the coordinate/row/frame difference component
     of any routed via or pre-existing `$before` cut group in that reach
     component (because `orders_opened` calls `array_rule::selected` at
     `assembly.rs:500` *before* `solved` installs `constraints.metric`, so
     although `near` at `array_rule.rs:602` calls `proofs::separated` at
     `proofs.rs:136`, `Constraints::bound` at `constraints.rs:1808` falls back
     to **difference closure** `Constraints::distance`—meaning a site's guarded
     difference edge on shared coordinates can change a proximity edge without
     adding a cut block, whereas linear-only 3+-variable rows do not). Check
     across every supported combination of site alternatives in each component
     that all five `via_choices` / `array_rule` invariants stay identical for
     every non-site via (and that each site's own optional vias have invariant
     target, group, and third-site-independent cluster properties across other
     sites' choices):

     1. `room_targets` membership and target cut-layer sets (catching parallel
        vias between the same terminal and track),
     2. `coupled_groups` (`mirror_groups`, `crossing_groups`, `access.envelope`)
        and `free` group membership (`via_choices.rs:852`),
     3. `cut_choices` available cut options (ways/modes),
     4. preferred axes (`free_axis`/`wire_axis`, `line_axis`) and `stated_vias`,
        and
     5. `arrays_near` cluster selection—both **`Clusters.pairs`**,
        **`Clusters.before`**, **`Clusters.tight`**, and active layer
        **`Clusters.gaps`** (`array_rule.rs:613, 724`, `results.rs:88-160`):
        because `arrays_near` sums cut counts across transitively connected
        blocks (`count[&r] >= n * n`) using difference-closure proximity
        (`assembly.rs:500`, `array_rule.rs:602`, `constraints.rs:1808`), a third
        site (either by contributing a cut block or by adding a guarded
        difference edge on shared coordinates) can create or alter a
        `Clusters.pairs` entry between two *unconditional* vias, a
        `Clusters.before` entry (`holders` and `crowded`) between an
        unconditional routed via and pre-existing cuts, or a via's
        `Clusters.tight` flag / active cut-layer `Clusters.gaps` entry (which
        alters `Clusters::gap` and `Clusters::before_gap` at
        `results.rs:101-149` even when `pairs` and `before` stay unchanged, and
        affects restated explicit orders in `array_rule::selected`). Under
        Option A, `Clusters.pairs`, `Clusters.before` (`holders` and `crowded`),
        `Clusters.tight`, and active layer `Clusters.gaps` for every non-site
        via must be identical across all supported combinations in the full
        interaction context, and any `Clusters.pairs`, `Clusters.before`, or
        `Clusters.tight` entry touching a site via must depend only on its own
        endpoint site activation(s).

     Reject (or keep unconditional in expansion) any site or interacting
     component that violates these invariants, and reject any coupling that
     mixes distinct un-equated activation guards in one `coupled_groups` group
     (`via_choices.rs:852`). Every non-site `CutChoice` group `G` uses ordinary
     group-option binaries `sum_{k in keep(G)} c[G, k] == 1`
     (`via_rows.rs:855`). Each site-owned `CutChoice` group `G` (including a
     symmetry-coupled mirror pair of optional vias whose site binaries satisfy
     `b[s1, alt] == b[s2, T(alt)]`) shares one guard `g(G) = b[s, alt]` and one
     set of group-option binaries `sum_{k in keep(G)} c[G, k] == g(G)` (or, when
     `|keep(G)| == 1`, guards its sole option's rows and cut cost directly by
     `g(G)`).

   - **Option B (full joint target, group, and cluster eligibility):** index
     target sets, `coupled_groups` (`via_choices.rs:852`), cut options,
     preferred axes, and full `array_rule` outputs—both **`Clusters.pairs`** and
     **`Clusters.before`** (`holders` and `crowded`, `array_rule.rs:724`), plus
     restated explicit orders in `array_rule::selected` and `clustered.gap` /
     `clustered.before_gap` in `open_orders`—by the **joint activation** of the
     full interacting site component (including sites affecting
     difference-closure proximity at `assembly.rs:500`, `array_rule.rs:602`,
     `constraints.rs:1808`). For each mutually exclusive co-active context `C`
     and each `CutChoice` group `G` present in `C`, define **one set of
     contextual group-option binaries `c[G, C, k]`** (`k in keep(G, C)`) with
     **one activation equation** (`via_rows.rs:855`):
     **`sum_{k in keep(G, C)} c[G, C, k] == g(C)`** (with `c[G, C, k] <= g(C)`
     so inactive contexts fix every binary to `0`, `Constraints.determined`
     unconditionally linking `c[G, C, 0]` to `{g(C), c[G, C, 1..]}`, and a
     1-option contextual group `(G, C)` guarded directly by `g(C)` with its
     constant cut cost multiplied by `g(C)`). Because `Settled`
     (`cpsat.cc:647, 900`) treats every `Constraints.determined` entry
     unconditionally—so registering separate per-context rules
     `{v.x, v.y, g(C_i), c[G_i, C_i, ..]} -> pads(v)` on shared pad edges would
     let an inactive context's settled zeros mark `pads(v)` fixed while the
     active contextual group's binaries are still open, cutting off valid tie
     outcomes—use **one combined `Constraints.determined` rule per shared via
     `v`** across all mutually exclusive contexts `C_1, ..., C_m` in which `v`
     can appear: emit big-M-guarded option/fixed-pad rows per context (pinning
     `pads(v)` to `$zero` whenever `v` or that pad layer is inactive) and
     register `pads(v)` once against the union `{v.x, v.y}` (plus `act(v)` if
     optional) union
     `Union_{i=1..m} ({g(C_i)} U {c[G_i, C_i, k] for k in keep(G_i, C_i)})`
     (which settles in the binary-tie phase before coordinate ties, so `Settled`
     never fixes `pads(v)` prematurely; equivalently, context-private pad edges
     `pads(v, C_i)` pinned to `$zero` when `g(C_i) == 0` with replay remapping
     may register each `pads(v, C_i)` against its own
     `{v.x, v.y, g(C_i), c[G_i, C_i, ..]}`). Every member via `v in G` in
     context `C` uses those **same** group binaries `c[G, C, k]` across option
     rows, pad edges, `Within`, pad-side `act_cut`, `access_bounds`,
     objective/tie-break terms (`option_terms`, `via_rows.rs:894`), and
     `Decision.chosen` replay—never emitting a separate per-via
     `sum_w c[v, w] == b[s, alt]` equation on contextual copies (which would
     simultaneously activate mutually exclusive group copies of an active via).
     Guard every resulting cluster pair, `before` spacing, and restated order by
     its effective context guard `g(C)` (defined below), and project both
     `Decision.clusters.pairs` and `Decision.clusters.before` (alongside
     `Decision.targets`, `Decision.choices`, `Decision.chosen`, and
     `Decision.stated`) by `g(C) == 1` for the chosen joint assignment.

   - **Pad-side and cluster activation under both Option A and Option B
     (`via_rows.rs:968`, `sides.rs:203, 293, 371, 385, 463, 516`,
     `placing.rs:356`, `proofs.rs:1496, 1690, 1825`,
     `array_rule.rs:599, 724`):** even when both endpoints (`v` and neighbor
     `f`) stay active—including when both are unconditional—`near_sides`
     (`sides.rs:293`) uses `given.ways` to decide whether to test `v`, which of
     `v`'s pads can grow, and which `largest` footprint to use for a neighboring
     via `f`; `near_pair` (`sides.rs:371`) first filters out pad ways classified
     as `proofs::one_conductor` (`proofs.rs:1825`, where an alternative's
     `CopperGroup`/joint/run/landing join token
     (`graph_footprints.rs:1933, 2020`), one-hop base-shape `native_joints`
     (`proofs.rs:1496`), endpoint `sources`/`continued`, or `holding`/`way_held`
     rail-containment (`proofs.rs:1690`, `sides.rs:203`) can make a pair one
     conductor in one assignment and separate in another); `near_pair`
     (`sides.rs:385`) and `sides::gap` (`sides.rs:516`) read both the selected
     cluster gap (`Clusters.pairs` / `Clusters.before`) and `PieceWidths`
     (`placing.rs:356`, where on a `WideStubs::Whole` layer an alternative can
     attach a wider shape or merge a connected piece and raise the required gap
     through connectivity alone); and `opened` (`sides.rs:463`) prunes sides
     against the active difference closure. Thus a third site can flip
     `one_conductor` classification, change either endpoint's cut choices, raise
     `gap` via `Clusters` or `PieceWidths`, or eliminate every side in only one
     assignment. Build each pad-side pair's context `C` from `v`'s site (if
     optional), `f`'s site (if optional), **both endpoints' `one_conductor`
     contexts** (any site whose alternatives can change `CopperGroup`/joint/run/
     landing join tokens, `native_joints`, endpoint `sources`/`continued`, or
     `holding`/`way_held` rail-containment for `v` or `f`), **both endpoints'
     cut-choice contexts** (the sites that determine `given.ways` for `v` and
     `largest` for `f` at `sides.rs:293-325`), **both endpoints' `PieceWidths`
     contexts** (any site whose alternatives can change connected-piece width
     for `v` or `f` on a `WideStubs::Whole` layer), and any site whose
     `Clusters` entries or difference edges (reachable through both
     unconditional and site-guarded differences) affect `near_pair` (`gap`,
     `proven`, `nearest`) or `opened` (`sides.rs:463`) for `(v, f)`:

     - **Option A (checked invariance):** extend Option A's invariance check to
       pad-side eligibility (`near_sides` `given.ways`/`largest`,
       `one_conductor` filtering at `sides.rs:371`, `near_pair`
       `gap`/`PieceWidths`/`close` ways) and surviving sides (`opened`,
       `sides.rs:463`) over that full component: for any non-site via vs.
       unconditional neighbor, `near_sides`, `one_conductor`, `near_pair`, and
       `opened` must stay invariant across all supported combinations; for any
       pair touching a site via or site neighbor, they must depend only on the
       endpoints' own site activation(s) (never on a third site's
       `one_conductor` tokens/joins/rail-holding, cut choices, `PieceWidths`,
       cluster gap, or differences). Reject (or keep unconditional) any
       violating site/component.
     - **Option B (per-context pad sides):** evaluate `near_sides`,
       `one_conductor` (`sides.rs:371`), `near_pair`, and `opened` per co-active
       context `C` (using `C`'s active `CopperGroup`/join tokens,
       `native_joints`, `continued`/`way_held`, `given.ways`, `PieceWidths`,
       `Clusters` gaps, and differences), skipping ways where `one_conductor`
       holds in `C`.
     - **Gating formula (both options) and stated sides
       (`assembly.rs:1408, 1770`):** skip any pair where `v` and `f` belong to
       different alternatives of the same site. Let `(G, C_cut)` be `v`'s
       `CutChoice` group and cut-choice context within pad-side context `C` (so
       `C_cut ⊆ C` and `g(C) <= g(C_cut)`; under Option A, `C_cut = empty` for a
       non-site via or `{(s1, a1)}` for an optional via). Define `act_cut` from
       that group's single set of contextual option binaries:
       `act_cut = sum_{k in taking} c[G, C_cut, k]` (or `g(C_cut)` when
       `|keep(G, C_cut)| == 1` and its sole way is in `taking`, `0` otherwise),
       which automatically satisfies `act_cut <= g(C_cut)`. Define `g(C)`
       cleanly for every case:
       - under Option A: `g(C) = 1` when both `v` and `f` are unconditional;
         `g(C) = b[s1, a1]` when `v` is on `(s1, a1)` and `f` is unconditional
         or on the same `(s1, a1)`; `g(C) = b[s2, a2]` when `v` is unconditional
         and `f` is on `(s2, a2)`; and `C = {(s1, a1), (s2, a2)}` with
         `g(C) = b[s1, a1] AND b[s2, a2]` when `v` is on `(s1, a1)` and `f` is
         on `(s2, a2)` (`s1 != s2`, where `act_cut <= b[s1, a1]` makes
         `act_cut AND g(C)` equivalent to `act_cut AND b[s2, a2]`);
       - under Option B: `g(C)` is the full context guard of `C` (which already
         contains `C_cut`, both endpoints' sites, `one_conductor` contexts,
         cut-choice and `PieceWidths` contexts, and all cluster/difference
         dependencies).
       - when `C == C_cut` (including `C = C_cut = empty` or
         `C = C_cut = {(s1, a1)}`, so `act_cut <= g(C)` already holds):
         `sum_side s == act_cut` (or `act_cut == 0` when `open` is empty);
       - otherwise (whenever `C` strictly refines `C_cut` with a neighbor site
         or third site): gate by the conjunction **`act_cut AND g(C)`**—emitting
         `sum_side s >= act_cut + g(C) - 1`, `sum_side s <= act_cut`,
         `sum_side s <= g(C)` when `open` is non-empty, and
         **`act_cut + g(C) <= 1`** when `open` is empty (disqualifying those cut
         modes only in context `C`, never across unrelated assignments)—and
         project into `Decision.sides` iff `act_cut == 1` and `g(C) == 1`.
       - For any `Stated::Sided` (`held_sides`, `assembly.rs:1408, 1770`),
         evaluate `sides::stated` per context `C` using `C`'s active `clustered`
         and `widths` under `g(C)`, and mark `pair.stated` per `(C, side_key)`.
     - **For `Clusters`:** under Option A (where third-site cluster and
       proximity dependence is excluded by invariant 5), guard each
       site-touching `Clusters.pairs` or `Clusters.before` entry by its endpoint
       activation(s) and drop inactive entries when projecting
       `Decision.clusters`; under Option B, guard and project every
       `Clusters.pairs` and `Clusters.before` entry (and its restated explicit
       orders) by the full joint activation of every alternative in its
       interaction context that determines it.

#### Inside `decide`

- **One-hot site binaries, `metric::binary` `[0, 1]` domain registration
  (`metric.rs:148, 684`), and effective context guards `g(C)`:** because
  `metric::binary` (`metric.rs:148, 684`, mirrored in `metric.py:131`,
  `replay.rs:263`, `constraints.rs:1648`, `assembly.rs:1210`, and `cpsat.cc:911`
  via `column_lower = 0, column_upper = 1`) recognizes only the `CHOICE`
  (`"$choice."`) and `BINARY` (`"$binary."`) prefixes—and any variable outside
  those prefixes receives unbounded integer domain `[-inf, +inf]` (allowing a
  one-hot sum `b0 + b1 == 1` to take invalid integer values such as `(2, -1)`)—
  name **every** site choice binary and every auxiliary/factored guard binary
  under `metric::BINARY` (`"$binary."`): each site `s` gets binaries
  **`$binary.site.<s>.<alt>`** with `sum_alt b[s, alt] == 1`, and every
  auxiliary guard, bypass, trigger, reach, and fallback binary uses `$binary.*`
  (`$binary.guard.<id>`, `$binary.proxy_off.<k>`, `$binary.decide_entry`,
  `$binary.sc_bypass`, `$binary.sc_reaches.<k>`, `$binary.sc_prop_take.<r>`,
  `$binary.sc_ko_conflict`, `$binary.dec_bypass`, `$binary.dec_reaches.<k>`,
  `$binary.dec_prop_take.<r>`, `$binary.dec_ko_conflict`,
  `$binary.find_reaches_A.<k>`, `$binary.find_reaches_B0`,
  `$binary.find_reaches_D.<k>`, `$binary.fixed_cycle`,
  `$binary.freed_pre_cycle`, `$binary.prop_take.<r>`, `$binary.framed_trigger`,
  `$binary.reaches_A.<k>`, `$binary.reaches_B0`, `$binary.reaches_B`,
  `$binary.reaches_C`, `$binary.use_framed`, `$binary.held_fallback`,
  `$binary.pre_ko_cycle`, `$binary.ko_conflict`), while cut/keep-off/order
  option binaries keep `$choice.*`—so **100% of 0/1 variables satisfy
  `metric::binary(name) == true`** and receive exact `[0, 1]` bounds across
  Rust, C++ (`cpsat.cc:911, 922`), and Python (`metric.py:131`). Whenever a
  lowering pass (`via_choices`/`via_rows`, `array_rule`, `sides`, `open_orders`,
  `keep_off`, or `access_bounds`) depends on a co-active context
  `C = {(s_1, a_1), ..., (s_k, a_k)}` (a conjunction of site alternatives),
  define its **effective context guard `g(C)`**:
  - `g(empty) = 1` (unconditional),
  - `g({(s, a)}) = b[s, a]` (single-site context),
  - for `k >= 2` (two-site pairs under Option A or multi-site joint contexts
    under Option B), an auxiliary binary `g(C)` defined by
    `g(C) >= sum_i b[s_i, a_i] - (k - 1)` and `g(C) <= b[s_i, a_i]` for each
    `i`, registered in `Constraints.determined` against `{b[s_i, a_i]}` (so
    `Settled` fixes it automatically without extra tie-break solves) and tagged
    with all site names of `C` in `row.names` for `Parts` provenance.
  - Disqualifying context `C` emits **`g(C) == 0`** (equivalently
    `sum_i b[s_i, a_i] <= k - 1`)—never an endpoint-only `b[s, a] == 0` when
    `|C| > 1`, so other assignments with the same endpoint alternative remain
    eligible.
- **Tightened big-M activation, canonical inactive pinning, and zero-leak
  objective/box guarding (`graph_footprints.rs:1684`,
  `graph_rows.rs:2028, 2539`):** internal rows of alternative `alt` are
  activated by `b[s, alt]` via tightened big-M (matching `open_orders.rs` and
  `via_rows.rs`, requiring no indicator-constraint rewrite in `cpsat.cc`). When
  `b[s, alt] == 0`, private coordinates of `alt` are pinned to **`$zero`**
  (fixed constant 0, not a moving anchor), so exact propagation fixes them
  immediately once `b[s, alt] == 0` is settled without waiting for a moving
  anchor to fix. Pinning private endpoints to `$zero` alone does **not** make an
  inactive alternative objective-neutral, because `segment_footprints`
  (`graph_footprints.rs:1684`) adds `+(after.along - before.along)` directly to
  `constraints.objective`: if an optional segment connects a private endpoint
  (pinned to `0`) to a **shared moving endpoint** (e.g. `stop_upper`,
  `stop_lower`, or `track_y`), leaving the raw endpoint terms in the objective
  would leak `±shared_endpoint` from the inactive alternative into `wire_length`
  and bias shared coordinates. Therefore:
  - **Guarded optional segment lengths, native anchoring, & parallel replay
    (`graph_footprints.rs:1684`, `cpsat.cc:951-964`,
    `metric.rs:148, 684-702, 1283-1345`, `replay.rs:263, 334-350`):** for every
    optional segment `seg` of `(s, alt)` with
    `!held(&seg.start) && !held(&seg.end)`, introduce one nonnegative auxiliary
    length variable **`$len.<seg>`** (recognized by shared helper
    **`metric::derived_length(name)`** = `name.starts_with("$len.")`, instead of
    adding `after.along`/`before.along` directly to `constraints.objective`)
    with explicit native column bounds
    **`column_lower = 0, column_upper = 2 * cpsat::BOX`** (matching the exact
    maximum distance `kBox - (-kBox) = 2 * kBox` across the full CP-SAT box
    `[-kBox, +kBox]^2`, enforced in `Arrays::of` at `metric.rs:684-702` and
    `replay::feasible` at `replay.rs:263`, with `MostActivity` reach
    `2 * cpsat::BOX = 2^32 << kMostActivity = 2^62`!) and tightened big-M bounds
    over the sound bounding span `M_seg` (up to **`2 * cpsat::BOX`**, NEVER
    clipped to `cpsat::BOX`!) under guard `b = b[s, alt]`: `$len.<seg> >= 0`,
    `$len.<seg> <= M_seg * b`,
    `$len.<seg> >= (after.along - before.along) - M_seg * (1 - b)`, and
    `$len.<seg> <= (after.along - before.along) + M_seg * (1 - b)`, registered
    in `Constraints.determined` against `[b[s, alt], before.along, after.along]`
    (omitting `$zero` if either endpoint is `$zero`; serialized into
    `trace::Model.determined` at `trace.proto:238` and reconstructed by
    `replay::metric_of` at `replay.rs:415`) and added as `($len.<seg>, +1)` to
    `constraints.objective`. Using `[0, 2 * cpsat::BOX]` and
    `M_seg <= 2 * cpsat::BOX` preserves the **entire base feasible domain
    `[-kBox, +kBox]^2`** through CP-SAT outcome classification:
    - anchored endpoints such as `-3*kBox/8` and `+3*kBox/8` (yielding
      `$len.<seg> = 3*kBox/4 > kBox/2`) keep `own == true` in `cpsat.cc:958`, so
      CP-SAT never triggers a false `Outcome::kUnanchored`;
    - unanchored endpoints fixed by metric rows at `-3*kBox/4` and `+3*kBox/4`
      (yielding `$len.<seg> = 3*kBox/2 in [0, 2 * kBox]`) stay **feasible**
      through CP-SAT (never clipped into `Infeasible` by `$len <= kBox`!) so the
      post-solve anchoring check runs and reports exact `Error::Unanchored`;
    - update `metric.rs:1338` to match `cpsat.cc:958`'s exact `!own` filter
      (`!binary(n) && !derived_length(n)`, so `$len.<seg>` never leaks into
      `Error::Unanchored(names)`), and run one shared helper
      **`unanchored_derived_endpoints(determined, leads, point)`** inside
      **`IntegerMetric::solve` (`metric.rs:1283-1345`)** on **BOTH**
      `Outcome::Optimal` (after verifying optima) and `Outcome::Unanchored`
      (unioned with base `!own` unanchored names): for every `derived_length`
      variable appearing with non-zero coefficient in any `lead`, look up its
      `([guard_binary, endpoints...], [len_name])` entry in `self.determined`,
      and whenever `point[guard_binary] == 1` (active!), flag every non-binary,
      non-`$zero` endpoint outside `[-kBox/2, +kBox/2]` as
      `Err(Error::Unanchored(names))` (matching base Ledare's
      `levels.lead_columns` anchoring check at `cpsat.cc:956` even when
      `whole == false`, never checking inactive segments' endpoints, and
      replaying identically from `trace::Model.determined` with zero extra
      `trace.proto` fields!);
    - in **`replay::solve_matches_parallel` (`replay.rs:334-350`)**, update
      `same_objective` to apply the exact same bounded-column and
      active-endpoint anchoring rules as `IntegerMetric::solve`: exempt
      `metric::binary(&t.variable)` directly, and for
      `metric::derived_length(&t.variable)` rely on `replay::feasible`'s
      `[0, 2 * cpsat::BOX]` column bound plus `unanchored_derived_endpoints`
      against `metric.determined` on both `rec_at` and `comp_at` (so valid
      `±3*kBox/8` witnesses with `$len = 3*kBox/4` pass parallel replay cleanly
      while unanchored active endpoints still fail!). Register `$len.<seg>` and
      its four length rows via `constraints.transient` (never pushed to
      `Added`): `assembly.rs:1527` reads `wire_length` *before* `settle`
      (`assembly.rs:1544`) drops transient auxiliaries, and `Constraints::freed`
      (`lowest_room`, which minimizes row/frame gaps rather than
      `constraints.objective`) drops them cleanly so a pinned-domain `M_seg`
      never falsely caps a freed row or frame gap. Thus `$len.<seg>` equals the
      exact materialized segment length `after.along - before.along` when
      `b == 1` and equals identically `0` when `b == 0` (even when the shared
      endpoint moves freely across `[-kBox, +kBox]`), matching `draw_pass`'s
      unconditional `wire_length`, `Unanchored` vs. `Infeasible` outcome
      classification, and single-/multi-worker replay semantics identically.
      **Site-bearing boxed-solver domain contract (`constraints.rs:1204, 2084`,
      `cpsat.cc:951`):** whenever `Graph.sites` is non-empty, site one-hot rows
      (`sum_alt b[s, alt] == 1`) are discrete sums in `Constraints.sums`, so
      BOTH dry `SingleCut` (solve 1 AND locked solve 2, keeping site sums in
      `Constraints.sums` rather than dispatching to unboxed `least_optimum`) AND
      full `Decide` (`assembly.rs:1083` bypassed) solve strictly in the **CP-SAT
      boxed domain** (`[-kBox, +kBox]` box, `[-kBox/2, +kBox/2]` anchoring
      threshold—identical to base Ledare whenever any `CutChoice`,
      `open_orders`, `keep_off`, or `extent` sum is present!). Siteless
      difference-only requests
      (`graph.sites.is_empty() && sums.is_empty() && extent.is_empty()`) retain
      base `solve_by`'s unboxed `least_optimum` fast path
      (`constraints.rs:2094`) completely unchanged; on site-bearing requests, a
      difference-only active coordinate anchored past `kBox/2` (e.g. `3*kBox/4`)
      consistently returns `Error::Unanchored` across solve 1, locked solve 2,
      and `Decide` (and coordinates outside `[-kBox, +kBox]` lie outside the
      site-bearing domain);
  - **Guarded cell-edge/`$box.*` bounds and optional reaching pulls
    (`graph_rows.rs:2028, 2539`, `constraints.rs:1773, 1849`,
    `cpsat.cc:951-964`):** guard every optional node/pad's
    `$top`/`$bottom`/`$left`/`$right`/`$box.*` edge-bound rows by `b[s, alt]`
    via tightened big-M (recomputed with freed-domain big-M bounds if replayed
    in `Constraints::freed`, so inactive `$zero`-pinned pads never pull cell
    edges or `$box.*` toward `0` when the active cell sits away from the
    origin). For any optional reaching pull `$reach.*` belonging to `(s, alt)`
    (`graph_rows.rs:2539`, `constraints.rs:1773`), keep base Ledare's unbounded
    native column domain `(kNoLower, kNoUpper)` (`own == false` in
    `cpsat.cc:958`, matching base `at_least_apart` so active `$reach.*` receives
    the exact same `[-kBox/2, +kBox/2]` anchoring check as the materialized
    branch, while inactive `$reach.* == 0` lies strictly inside
    `[-kBox/2, +kBox/2]` and never triggers `Unanchored`!); pinning `$reach.*`
    to `0` while keeping unguarded `gap >= |a - b|` would force `a == b` on an
    inactive branch, so instead **guard both defining inequalities** alongside
    `0 <= $reach.* <= M_reach * b` under `b = b[s, alt]`:
    `$reach.* + (a - b_coord) + M_reach * (1 - b) >= 0` and
    `$reach.* - (a - b_coord) + M_reach * (1 - b) >= 0` (active:
    `$reach.* >= |a - b_coord|`; inactive: `$reach.* == 0` with both
    inequalities relaxed, placing zero constraint on `a` or `b_coord` and zero
    objective contribution). Register optional `$reach.*` pulls via
    `constraints.transient` (never pushed to `Added::AtLeastApart` at
    `constraints.rs:1782`, matching `$len.<seg>`): `assembly.rs:1527` reads
    `wire_length` before `settle` (`assembly.rs:1544`) strips transient
    auxiliaries, `Constraints::freed` (`lowest_room`, which minimizes row/frame
    gaps rather than `constraints.objective`) drops them cleanly without leaking
    a pinned-domain `M_reach` cap into freed gaps, and `materialize` /
    `draw_pass` rebuilds only the chosen alternative's reaching pulls
    unconditionally via base `at_least_apart` (`constraints.rs:1773`) while
    **explicitly reconstructing every active materialized `$reach.*` gap in
    `Decision.point` as `(point[a] - point[b_coord]).abs()`** before
    `Constraints::check` (`constraints.rs:1268`, since `at_least_apart`
    registers the gap as an ordinary variable and `Constraints::check` faults if
    `point` omits it).
- **Full symmetry (`Correspondence`):** for mirrored sites `(s1, s2)` under
  transform `T`, add `b[s1, alt] == b[s2, T(alt)]`, conditional coordinate
  reflection rows for internal nodes, and pair the corresponding internal vias
  in `CutChoice` so cut counts, cut axes, pad dimensions, and `CopperGroup`
  regions mirror identically. Materialized `Correspondence` entries preserve the
  statement's exact `transform`, `free` axes, and `about` pins so per-frame fill
  axis heights (`frame_fill.md` Step 2) stay consistent.
- **Guarded `open_orders` (`open_orders.rs:251, 931-1000, 1270, 1458`):**
  `discovery` takes the union of alternatives' footprints tagged with
  `(site, alt)` (with public-slot `Within` and validated explicit `SpatialOrder`
  bindings already active per alternative). Every stage of `open_orders`—from
  candidate filtering (`offer`, `open_orders.rs:1270`) through sequential
  `forced`/`choices` pruning and closure updates (`open_orders.rs:931`) to
  emission, extraction, and replay—must use the full co-active context `C` and
  its effective guard `g(C)`
  ([decisions/routing.md](../internal/decisions/routing.md)):
  - **Intra-site mutual exclusion:** skip pairs of shapes belonging to different
    alternatives of the same site `s`.
  - **Co-active candidate filtering and sequential pruning
    (`open_orders.rs:931, 1207, 1252, 1270, 1345, 1354, 1384, 1427, 1439, 1598, 1780`,
    `graph_rows.rs:183, 1123`, `placing.rs:356`,
    `proofs.rs:1496, 1772, 1825, 2022`):** ordinary `open_orders` builds
    candidate footprints from `kind_pads`/`room_ways` (`open_orders.rs:1207`),
    filters out pairs classified as `proofs::one_conductor` across all five
    candidate loops (`open_orders.rs:1345, 1354, 1384, 1427, 1439, 1598`—where
    an alternative's `CopperGroup`/joint/run/landing join token
    (`graph_footprints.rs:1933, 2020`), one-hop base-shape `native_joints`
    (`proofs.rs:1496`), `object_joints` via alternative accesses
    (`proofs.rs:2022`), `sources`/`continued`, or `held` rail-containment
    (`proofs.rs:1772`) can make a pair one conductor in one assignment and
    separate in another), computes candidate order layers from
    `graph_rows::joined` (`open_orders.rs:1780, 1812`, `graph_rows.rs:183`,
    where an alternative segment or track landing joining two vias on a metal
    layer omits that metal layer from cut-layer options), and filters out pairs
    already proven separated in `offer` (`open_orders.rs:1270`, using difference
    bounds, `PieceWidths` wide-metal spacing on `WideStubs::Whole` layers, and
    `Clusters.pairs` / `Clusters.before` gaps), then walks `forced` and `pairs`
    in deterministic order, immediately calling `add(constraints, ...)` on each
    accepted `forced` or sole-direction (`holds.is_some() || taken.len() == 1`)
    order so later candidates see the updated difference closure
    (`open_orders.rs:938, 985`). For every context `C` (the pair's owning
    site(s) plus any site whose `CopperGroup`/join tokens, `native_joints`,
    `object_joints`, `continued`/`held` status (`one_conductor` at
    `proofs.rs:1825`), `graph_rows::joined` metal joins (`graph_rows.rs:183`),
    `kind_pads`/`room_ways`/`OrderSpaces` extents (`open_orders.rs:1207`,
    `graph_rows.rs:1123`), `PieceWidths` connectivity on `WideStubs::Whole`
    layers, `Clusters` entries, difference edges reachable through both
    unconditional and site-guarded differences, or earlier accepted
    `forced`/sole orders affect either object):
    - evaluate `one_conductor` (preserving the exact guards at
      `open_orders.rs:1345, 1354, 1384, 1427, 1439`), `order_options` /
      `graph_rows::joined` (`open_orders.rs:1780`), and `offer`'s already-proven
      separation check (with `C`'s active `CopperGroup`/join tokens,
      `native_joints`/`object_joints`, `continued`/`held`, `kind_pads`/
      `room_ways`, differences, `PieceWidths`, and `Clusters.pairs` /
      `Clusters.before` gaps) inside `C`'s co-active view—skipping pairs
      filtered out by `one_conductor` in `C`;
    - preserve the exact sequential processing order (`forced` then `pairs`)
      within `C`'s own sequential difference view: unconditional accepted
      `forced`/sole orders enter the shared closure (and every `C`), whereas a
      guarded accepted `forced`/sole order under `C` enters *only* `C`'s
      sequential difference view (never the shared unconditional closure), so
      later candidates in `C` see the exact same cumulative closure as
      materialized lowering;
    - **under Option A (checked v1 invariance):** check across every supported
      combination of sites in each conductor/cut/coordinate/width/cluster-
      connected component that no non-owning site's alternative alters (i)
      `one_conductor` classification (`proofs.rs:1825`), `graph_rows::joined`
      order layers (`open_orders.rs:1780`), `kind_pads`/`room_ways`/
      `OrderSpaces` extents, `offer`'s already-proven filtering, `PieceWidths`
      spacing, or `Clusters` gaps, (ii) sequential `forced`/`choices` pruning
      outcomes (`first_ruled_out`, surviving directions, `holds`, including
      effects propagated from earlier accepted `forced`/sole orders), or (iii)
      the per-shape 4-direction exclusion vs. proof-fallback classification of
      any unconditional or other-site pair; reject (or keep unconditional) any
      violating site/component, so every guarded pair's context `C` reduces
      strictly to its own owning site(s) and every unconditional pair has
      `C = empty` (`g(C) = 1`);
    - **under Option B (full context-guarded `open_orders`):** run
      `one_conductor` filtering, `order_options`, `offer`, and sequential
      `forced`/`choices` pruning per co-active joint assignment `C` of the
      reachable component and carry `g(C)` into every emission and replay clause
      below.
  - **Explicit required orders vs. generated `forced` candidates
    (`open_orders.rs:1458`):** `order_candidates` places generated completion
    pairs that have only one offered direction (`options.len() == 1`,
    `own: true`) into `forced`, and ordinary lowering sends a ruled-out
    generated `forced` candidate to the proof fallback rather than failing.
    Therefore, under context `C` with effective guard `g(C)`:
    - for **genuinely required IR/author orders** (`graph.orders`, including
      validated public-slot orders that passed pre-solve structural validation),
      guard the order by `g(C)`; if `first_ruled_out` rejects it in `C`'s
      sequential view, emit **`g(C) == 0`**;
    - for **generated completion candidates** (both 1-direction entries in
      `forced` and multi-direction entries in `choices`), guard any viable
      single direction by `g(C)` (and add it to `C`'s sequential view), and
      apply the per-shape exclusion vs. proof-fallback rule below whenever all
      offered directions are ruled out (`first_ruled_out` on a generated
      `forced` entry, or `taken.is_empty()` in `choices`).
  - **Sole remaining relation (`holds.is_some() || taken.len() == 1`):** when
    `C` is non-empty, emit the sole relation under `g(C)` (and add it to `C`'s
    sequential view) rather than calling `add` unconditionally (unless
    `holds.is_some()` holds unconditionally across all coordinates with
    `C = empty`).
  - **Required separation vs. completion candidate when ruled out:** ordinary
    lowering does *not* fail when all whole-object orders of a generated
    completion candidate are ruled out (whether via `forced` or `choices`),
    because `proofs::lacks` checks individual shapes per layer and full linear
    rows (e.g., a column between two boxes of one object cannot be parted by a
    whole-object order yet still has per-shape clearance;
    `decisions/routing.md:5138`). Therefore, in context `C`:
    - emit a **hard context exclusion `g(C) == 0`** *only* when a specific
      non-`one_conductor` same-layer shape pair `(f1, f2)` (a single rectangle
      on each side whose extents cannot shrink or become `one_conductor` under
      any eligible cut mode) has all four per-shape separation directions ruled
      out in `C`'s sequential difference view at a **draw-proof-required lower
      bound gap**—the minimum spacing `proofs::check_separation`
      (`proofs.rs:3207`) is guaranteed to require across all eligible cut modes
      (computed from each individual realized rectangle's own minimum static
      width rather than `candidate_wide_space`'s connected-piece width at
      `open_orders.rs:1070`, plus any `Spacing`, active `Clusters`, or plate
      space that `check_separation` enforces)—never excluding an endpoint
      alternative alone when a third site in `C` is what makes the pair
      impossible;
    - for all other ruled-out generated candidates (multi-box or multi-layer
      whole-object pairs where per-shape clearance may still hold, whether they
      entered through `forced` or `choices`), **preserve the proof fallback**:
      record the pair in guarded `ruled_out` / `Discovery` tagged with its full
      context `C` and project it into `Decision.discovery` / `ruled_out` for
      `draw` and `proofs::lacks` iff `g(C) == 1` under the chosen site
      assignment.
  - **General multi-direction pair:** emit `sum_dir z_dir == g(C)` (which
    reduces to `sum_dir z_dir == b[s, a]` for a single-site context and ties all
    direction binaries to `0` whenever `g(C) == 0`).
  - **Context-indexed stated orders (`holding_orders`, `open_orders.rs:455`) and
    symmetry linking (`order_terms`, `open_orders.rs:697`):** because under
    Option B the same object pair (even an unconditional pair) can have multiple
    choice/stated records across mutually exclusive contexts `C`, indexing by
    object pair alone would overwrite contexts or equate an active binary with
    an inactive zero. Therefore:
    - in **`holding_orders` (`open_orders.rs:455-523`)**, index `found`,
      `stated`, and `choices` by **`(context C, object pair)`**. For each stated
      order `own` in `held` (active under `C_own`) and **every** context `C` in
      the full mutually exclusive partition of `pair = items_of(own)`'s
      component compatible with `C_own`—**including contexts `C` where `pair`
      produced no candidate record at all** (for example because `one_conductor`
      or `offer` filtered it out in `C`)—let `C_eff = C U C_own` and apply the
      exact three branches of `open_orders.rs:486-521`:
      1. *Matching choice option exists (`barred.len() < options.len()`,
         matching both side and `layers` via `side(o) == side(own)`):* bar each
         non-matching direction binary `z` of `(C, pair)` under `g(C_eff)`
         (`z == 0` when `C_own ⊆ C`, or `z + g(C_eff) <= 1` when `C_own` adds
         literals beyond `C`) and tag `holding` as `Some(kept)` with `C_eff`;
      2. *Late-order fallthrough (`open_orders.rs:511-517`):* whenever (a)
         `(C, pair)` has a choice record (`!options.is_empty()`) in which no
         option matches `own`'s side **and** `layers` together
         (`barred.len() == options.len()`, for example when `graph_rows::joined`
         changed `layers` in `C`—do **not** bar every binary of `(C, pair)`,
         which would contradict `sum_dir z_dir == g(C)`), (b) `(C, pair)` is
         absent from `found` (filtered out by `one_conductor` or `offer`, or no
         candidate generated in `C`), (c) `stated` holds a different side or
         `layers` for `(C, pair)`, or (d)
         `choose && stated.get(&(C, pair)).is_none()` (every candidate direction
         was ruled out in `C`): emit `own` as a **`late`** order
         (`order_differences` evaluated in `C_eff`, guarded by `g(C_eff)`),
         record `own` in `opened.stated` and `holding = Some(own)` tagged with
         `C_eff`, and include its guarded differences in `C_eff`'s view for
         downstream `access_bounds`;
      3. *Already held / dry open (`open_orders.rs:518-520`):* emit no extra
         `late` row and tag `holding = stated.get(&(C, pair)).cloned()` with
         `C_eff`. Project `opened.stated` and `opened.held` (`held_as_drawn`,
         `open_orders.rs:413`) by `g(C_eff) == 1` under the chosen site
         assignment;
    - in **`order_terms`**, map each object pair in `at` to its **list of
      context-tagged choice records** `[(C_1, opts_1), ...]` (rather than one
      entry per pair). For every choice record `(C, opts)` of pair `P` and every
      **compatible** choice record `(C', opts')` of its image pair `T(P)` (where
      `C` and `C'` neither assign conflicting alternatives to any site nor
      contradict any site-symmetry equality `b[s, alt] == b[T(s), T(alt)]`)
      whose option lists match under `imaged(..., image, transform)`:
      - if `g(C)` and `g(C')` are **provably identical** (e.g., `C' == C`, or
        `C' == T(C)` via site-symmetry equalities): emit the unconditional
        equality `z - w == 0` and union `(C, P)` and `(C', T(P))` in `parent`
        for `ties`;
      - otherwise—for **every** compatible co-active pair `(C, C')` whose guards
        are not identical (including asymmetric cases such as `C = {(S, a)}` and
        `C' = empty` even when `S` has a symmetry image)—emit the conditional
        equality `|z - w| <= 1 - g(C U C')` without unioning them in `parent`
        (so both retain their tie entries when `g(C U C') == 0`).
  - **`Opened::chosen` extraction (`open_orders.rs:251`):** tag `Opened.stated`
    and `Opened.choices` entries with their context `C`; skip entries whose
    `g(C)` evaluates to `0` under `decided` (asserting all their `z_dir == 0`),
    and remove the silent `.unwrap_or(&options[0])` fallback for guarded choices
    so an inactive choice never emits a phantom `SpatialOrder`.
  - **Big-M domain bounds:** bound every guarded row's big-M slack from domains
    valid when the relation is disabled, including moving rows/frames and
    bounded overhangs, checked against `kMostActivity`.
- **Guarded `keep_off` (entire `SameMetal` path,
  `keep_off.rs:516, 1542, 1583, 1794, 1957, 2312, 2590, 2678`):**
  classification, equal-coverage crossings, and regular keep-off row generation
  (including `$crossing.*` penetration variables and shared MP.10 1% gate-area
  budgets) all share one effective classification guard `g` per classified
  result:
  - **Pre-bypass gate setup vs. whole-assignment pre-`keep_off` difference-cycle
    bypass (`keep_off.rs:824-870`, `open_orders.rs:1240`):** base `kept_off`
    executes in two strictly ordered phases before classification begins:
    1. **Stage B0 — Pre-bypass gate setup (`keep_off.rs:824-858`):** runs
       `waivers_checked(request)?` (`824`), exits early with
       `Ok(KeptOff::default())` if
       `statements.is_empty() && intent.groups.is_empty()` (`833`), validates
       `stated_gates(...)` (`844`, where a malformed `same_metal` statement
       refuses!) and `intent_gates(...)` (`850`), and exits early with
       `Ok(KeptOff::default())` if `gates.is_empty()` (`851`) **without ever
       querying `constraints.check_differences()`**. Stage B0 refusals execute
       *before* the bypass check and are **never** bypassed by a Stage A
       difference cycle (recording in Stage A / `excluded` in `SingleCut` and
       `decide_excluded` in `Decide`, never in bypassable Stage B2).
    2. **Stage B1 — Difference-cycle bypass boundary (`keep_off.rs:859-870`):**
       only when `!gates.is_empty()` and Stage B0 succeeded does `kept_off` call
       `constraints.check_differences()` on the entire difference graph:
       non-`Constraint` errors (`Err(error)` at `869`, e.g. `Error::Refused`)
       are **not** bypassed and return directly, whereas
       **`Err(Error::Constraint { .. })`** (`862`) immediately bypasses Stage B2
       (`keep_off.rs:871+`: all keep-off classification, grid refusals, choices,
       and crossing generation), returning
       `Ok(KeptOff { gates: stated, held: found.held, ..default() })`. Preserve
       this exact separation across every pass (`needed_room`'s `build`,
       `single_room` Pass 1 `finding` and Pass 2, side-by-side-frames `built`,
       `SingleCut`, and `decide`): only after Stage B0 succeeds with
       `!gates.is_empty()`, partition the pre-`keep_off` difference graph
       (`constraints.edges`, unconditional + site-guarded) into
       variable-connected components (including `Eligible(graph)` couplings),
       collect every minimal pre-`keep_off` difference-cycle context
       `C_cyc in K_pre_ko_cycle`, and define one factored binary
       **`g_pre_ko_cycle`** (`$binary.pre_ko_cycle in {0, 1}`, constant `0` if
       `gates.is_empty()` or `K_pre_ko_cycle` is empty, constant `1` if
       unconditional, else `g_pre_ko_cycle >= act(C_cyc)` for all
       `C_cyc in K_pre_ko_cycle` and
       `g_pre_ko_cycle <= sum_{C_cyc in K_pre_ko_cycle} act(C_cyc)`, recorded in
       `Added` and `Constraints.determined`). Whenever `g_pre_ko_cycle(A) == 1`:
    - Stage B2 `kept_off` (`keep_off.rs:871+`) is bypassed across **every**
      component of `A`—gating every Stage B2 refusal (`on_grid`,
      `crossed_on_grid`, `relative`, `add_wide` at `keep_off.rs:673`,
      `kept_rows` at `keep_off.rs:736`, `stated_choices`/`one_of` at
      `keep_off.rs:1805, 1827` and `constraints.rs:859, 891, 921`,
      `equal_statements`, `budgets`, and `covered`—every direct `Err` return in
      Stage B2 is `Error::Refused`, never `Error::Constraint`!—including those
      whose local context is `C = empty`!), every `keep_off` `Added` operation
      (`add_wide`, `Added::OneOf`, sole-option `Added::Add`), every crossing
      record, and every transient MP.10/equal-coverage row by
      **`(1 - g_pre_ko_cycle)`** (so a pre-`keep_off` difference cycle in
      component `S` prevents even an unconditional `C = empty` or component-`T`
      Stage B2 refusal from firing and omits all `keep_off` `Added` operations
      for `A`, while never bypassing a Stage B0 malformed `same_metal` refusal
      at `keep_off.rs:844`);
    - in `build_only && !finding` (`needed_room`'s `build`, `single_room` Pass
      2, framed `built`), `discovery` proceeds straight to Stage C (`state_held`
      / `held_sides`) and returns `Ok(Built)` (carrying the Stage A cycle into
      `Constraints::freed` without `keep_off` operations);
    - in **`dry` passes (`finding` and `SingleCut`, where `assembly.rs:487`
      skips `array_rule::selected`)**, Stage B2 is bypassed (empty crossings, no
      Stage B2 refusals) and Stage D enters directly at `open_orders.rs:1240`
      (`constraints.check_differences()?`), immediately catching
      `g_pre_ko_cycle == 1` as a `ConstraintError` *before* any Stage D refusal
      can fire (triggering `g_held_fallback == 1` in `finding` and recording
      `K_pre_ko_cycle` in `GuardedCrossings.single_cut_bypassed` with empty
      crossings in `needed_room`'s `SingleCut`);
    - in **room crossing discovery's
      `deciding(..., completing = false, build_only = true)` (`passes.rs:1416`,
      `assembly.rs:443-456`)**, `discovery` returns
      `Discovered::Built(kept.crossed)` at `assembly.rs:456` **before Stage D
      ever runs**; any `Decide`-only pre-`keep_off` cycle records in
      **`GuardedCrossings.decide_bypassed`** (`B_dec`, active only when
      `g_decide == 1`, never modifying `single_cut_bypassed`), bypassing
      `Decide`'s Stage B2 refusals and emitting zero `Decide` crossings;
    - in a **full `!dry` `Decide` pass (`build_only = false`, `passes.rs:412`,
      `assembly.rs:500`, `array_rule.rs:605, 678-748`)**, Stage B2 is bypassed
      (empty crossings, no Stage B2 refusals), and Stage D walks arrayed cut
      layers `L_1, L_2, ...` in `by`'s exact deterministic order
      (`array_rule.rs:678`): on each layer `L_i`, `groups_of` (`703`) and `read`
      (`716`) run before `L_i`'s `arrays_near` (`720`), and `arrays_near`
      (`array_rule.rs:605-621`) invokes a difference-closure query
      (`constraints.check_differences()?`) **if and only if** `L_i` has at least
      one proximity candidate pair
      (`(!arrays.is_empty() && vias.len() >= 2) || blocks.len() >= 2`).
      Therefore, preserve the **exact per-layer query order** via monotone
      `step` ordinals and `StagedContext.guard` pass-mode guards in
      `decide_bypassable_excluded` and `decide_stopped`: each `C_cyc in B_dec`
      records in `decide_stopped` with `guard.mode = GUARD_DECIDE_BYPASS` at
      each layer `L_i`'s `arrays_near` step `s(L_i, near)` under
      `(C_cyc U C_pair)` whenever context `C_pair` gives `L_i` a candidate
      proximity pair, and at `open_orders.rs:1240`'s step `s_open_orders` under
      `C_cyc`. Thus a pre-`keep_off` difference cycle (`g_pre_ko_cycle == 1`)
      preempts a Stage D or later refusal at `step > k` **if and only if** some
      earlier layer `L_i` (`i < j`) ran a proximity query (or `L_j` ran one
      before `crowded` at `array_rule.rs:743`, or `open_orders.rs:1240` ran
      before an `open_orders` / post-Stage-D refusal); if no layer `L_i`
      (`i <= j`) had a candidate proximity pair, `L_j`'s `groups_of`/`read`
      refusal has `step` strictly before `B_dec`'s earliest query step and is
      **not** preempted by `g_pre_ko_cycle == 1`, while `decide`'s own
      pre-`keep_off` cycles record solely in **`decide_bypassed`** (never in
      `single_cut_bypassed`), retaining the cycle witness tagged with
      `ActivationGuard { contexts: [C_cyc], mode: GUARD_DECIDE_BYPASS }` when
      `decide` fails.
  - **Co-active classification, propagation closure, and effective guard `g`
    (`keep_off.rs:1542, 1749, 1898, 2031`, `crossing_shape` at
    `keep_off.rs:2312`):** because `holds` (`keep_off.rs:1551, 1560-1562`),
    `clamped` (`keep_off.rs:2374`), and `Rounds::most` (`keep_off.rs:2031`)
    search the full difference graph—both unconditional and site-guarded edges,
    so a pending `q -> p` option can be ruled out by a mixed path
    `p -> a -> b -> q` where only `a -> b` is site-guarded—and `propagated`
    (`keep_off.rs:1898`) adds sole remaining pending options' differences into
    subsequent rounds—including cross-axis implications in `off_each_gate`
    (`keep_off.rs:1749`), where ruling out the last surviving `x` option forces
    a `y` option that prunes another footprint or forms a difference cycle
    (`keep_off.rs:1965`)—build each `keep_off` interaction component as the
    **transitive closure over**:
    1. **all initial difference edges—both unconditional (`keep_off.rs:2031`)
       and site-guarded** (equivalently, incorporating unconditional
       reachability before adding guarded edges and pending-choice hyperedges),
    2. **every pending regular keep-off choice treated as connecting all
       variables across all of its options** (e.g., connecting `off_each_gate`'s
       `x` options and `y` options in one hyperedge, not merely individual
       option edges), and
    3. **every site that determines whether a pending choice exists or which
       options it contains** (the sites reaching initial classification and
       option construction of every footprint in the component, including any
       site appearing in carried `guarded_crossings` for that footprint; when a
       carried `GuardedCrossings` distinguishes `single_cut_bypassed`
       (`g_sc_bypass`), `decide_bypassed` (`g_dec_bypass`), or
       `scope = SINGLE_CUT_STOPPED` vs. `DECIDE_ENTRY` (`g_decide`), `keep_off`
       branches only on the 3-state factored crossing-mode selector alongside
       `C_local`—zero crossings (`g_sc_bypass == 1` or `g_dec_bypass == 1`),
       non-bypassed `SINGLE_CUT_STOPPED` (`g_sc_bypass == 0 && g_decide == 0`),
       and non-bypassed `DECIDE_ENTRY` (`g_decide == 1 && g_dec_bypass == 0`)—
       without pulling external bypass or `single_cut_stopped` components into
       `C_local`:
    - **v1 checked classification and propagation invariance (Option A,
      recommended first):** check across supported combinations of sites in that
      expanded component that no non-owning site's alternative changes either
      (i) `keep_off` classification (`apart`, `across_y`, `across_x`,
      `crossing_shape`, or `crossing_points` spans) or (ii) `propagated`
      outcomes (surviving option sets `alive[k]`, sole-option selections,
      empty-option eliminations, or difference-cycle outcomes at
      `keep_off.rs:1965`) of any unconditional footprint or of any other site's
      footprint; reject (or keep unconditional) any site/component that violates
      this. Every unconditional footprint then has `C = empty`, `g = 1`, and
      every guarded footprint owned by `(s, alt)` classifies and propagates via
      `C = {(s, alt)}` with `g = b[s, alt]`.
    - **Full context-guarded classification and propagation (Option B):** run
      classification, grid checks, and multi-round `propagated` **per joint
      assignment `C`** of the expanded interaction component (which includes
      `(s, alt)` if `f` is site-owned, and any site whose initial differences or
      propagated sole options can reach `(f, band)` even when `f` is
      unconditional). Inside context `C`, active sole options may propagate
      through `Rounds` within `C` without leaking into other contexts:
      - a Stage B2 **grid refusal** (`on_grid` / `crossed_on_grid`,
        `keep_off.rs:626, 2612`, non-recoverable, running only after Stage B0
        and Stage B1 `keep_off.rs:859`) records an explicit
        **`ContextOutcome::Refused(reason)`** for `C` whose effective activation
        is always **`g(C) AND (1 - g_pre_ko_cycle)`** (and Stage A/B0
        survival)—even when the local context is **`C = empty`** (because a
        remote site's Stage A difference cycle can set `g_pre_ko_cycle == 1` and
        bypass Stage B2 completely!). Therefore **never** return
        `Error::Refused` immediately on `C = empty` alone: in `decide` /
        `SingleCut`, record the bypassable exclusion
        **`g(C) <= g_pre_ko_cycle`** (collapsing to `g(C) == 0` only when
        `K_pre_ko_cycle` is empty, and to `g_pre_ko_cycle == 1` when
        `C = empty`) and return `Error::Refused` **if and only if** zero
        surviving assignments avoid the effective refusal guard; across room
        discovery and room build boundaries (`assembly.rs:434`,
        `passes.rs:190`), propagate `ContextOutcome::Refused(reason)` explicitly
        (never conflated with `ConstraintError` and never dropped as a transient
        row on `Constraints::freed`, detailed in `room_of` / `needed_room`
        below);
      - a propagation **empty option list (`!stuck.is_empty()`) or context-local
        difference cycle (`closure.check_differences()` at `keep_off.rs:1965`)**
        is **recorded in `KeptOff.ruled_out` tagged with `C`** (without emitting
        `g(C) == 0` during classification), so `stated_choices` records `C`'s
        full unpruned options with `left = None` and the **`assembly.rs:443` vs.
        `assembly.rs:2662` pass boundary** below decides whether to retain `C`
        for `Constraints::freed` replay (`build_only && !finding`) or emit
        `g(C) == 0` past `assembly.rs:443`. Carry that single effective guard
        `g = ctx_active(K)` (`1` when `K = []`, `g(C)` when `K = [C]`, or the
        mutually exclusive sum `sum_{C in K} g(C)` when `K.len() >= 2` across
        surviving contexts `K` sharing identical classification, spans, crossing
        points, and post-propagation surviving options—always serializing the
        exact `contexts: K` onto `ActivationGuard` on every shared
        `ConflictRow.guard` so empty `K = []` evaluates to `1` and a
        3-alternative `{a, b, c}` merge of `a` and `b` never loses an active
        branch or gains inactive `c`!) uniformly through both emission paths and
        replay below.
  - **Equal-coverage crossing path & branch-local `shares_held` normalization
    (`keep_off.rs:2575-2720, 3030-3112`, `cpsat.cc:219`):** for any classified
    `(f, band)` entry with context `C` and effective guard `g` (`g = 1` when
    unconditional under Option A, `g = b[s, alt]` for a single-site context, or
    `g = g(C)` under Option B):
    - **never move baseline coverage `covered(first, member)` into a linear
      guard term `covered(first, member) * g`:** base `shares_held`
      (`keep_off.rs:3043-3089`) folds `covered(first, member)` into the fixed
      constant and takes `divisor = gcd` over **moving coefficients only**;
      turning a fixed baseline coprime to a large moving slope into a binary
      guard term would collapse `divisor` to `1` and can overflow
      `kMostActivity = 2^62` at `cpsat.cc:225` even under native enforcement!
      Instead, record `(C, f.layer, member, covered(first, member))` in
      per-crossing baseline coverage (folded directly into each branch's
      constant in `shares_held` below);
    - **mirror `keep_off.rs:2643-2645`'s fixed-position early return
      (`crossing_points` at `keep_off.rs:2760-2786`):** when branch `C`'s
      difference closure fixes `at - reference` (`first == last`, so
      `points.len() == 1` and `places_stated` returns empty `places` /
      `inside`), record only the per-crossing baseline coverage
      `(C, f.layer, member, covered(first, member))` and **return immediately
      without emitting `sum_j inside[j] == g`, `past[j]` bounds, the
      position-equality rows, `st.determined`, or `Placing`** (never applying
      `sum_j inside[j] == g` to an empty interval list, which would force
      `0 == g` and exclude a valid active crossing!);
    - **only when `!places.is_empty()` (`points.len() >= 2`):**
      - gate piecewise position variables with `sum_j inside[j] == g` and
        `0 <= past[j] <= width_j * inside[j]`, tagging these rows with full
        pass-scoped
        `ConflictRow.guard = ActivationGuard { contexts: K, mode: GUARD_NON_BYPASSED (SingleCut) / GUARD_DECIDE_ACTIVE (Decide), reach_step: 0, negated: false }`
        (evaluating via the single unified `ctx_active(K)` / `act(G)` evaluator,
        where `K = []` is unconditional `1`, `K = [C]` is `g(C)`, and
        `K.len() >= 2` is `sum_{C in K} g(C)`);
      - **guard the position equality (`keep_off.rs:2667-2699`):** replace the
        unconditional
        `at - reference - sum_j past[j] - sum_j ((points[j] - first)/grid) * inside[j] == first/grid`
        row (which at `g = 0` would otherwise force `at - reference == first`,
        constraining a moving frame/row or making the model infeasible) with two
        tightened big-M inequalities valid over the full moving-frame/row
        domain:
        `-M_lo * (1 - g) <= at - reference - sum_j past[j] - sum_j ((points[j] - first)/grid) * inside[j] - (first/grid) * g <= M_hi * (1 - g)`,
        carrying the same full pass-scoped `ConflictRow.guard`
        (`GUARD_NON_BYPASSED` / `GUARD_DECIDE_ACTIVE`, `negated: false`).
        Include the site binaries determining `g` in `st.determined`'s
        determining variables, record `(C, f.layer, member, place, slope)` in
        per-crossing moving slopes, and emit `Placing` only on active crossings
        / materialized replay;
    - **per-branch `shares_held` constant folding, GCD normalization, and native
      enforcement (`keep_off.rs:3030-3112`):** for each `(layer, i, j)` pair and
      each distinct active crossing subset (representing the mutually exclusive
      set of conjunctive branches `K_B` sharing that exact active crossing
      subset across the sites touching `(layer, i, j)`—at most `|alts(s)|`
      branches under Option A; deduplicated by active crossing set under Option
      B), fold ONLY the crossings active in `K_B` into branch-local baseline
      constants `fixed_B(i)`, `fixed_B(j)` ->
      **`constant_B = fi * fixed_B(i) - fj * fixed_B(j)`**, build `summed_B`
      strictly from the moving slopes `(place, slope)` of crossings active in
      `K_B` (**zero** inactive terms and **zero** baseline guard term!), and
      associate the active guard
      `g_active = ctx_active(K_B) AND (1 - g_pre_ko_cycle)` (using the unified
      `ctx_active` evaluator so empty `K_B = []` is `1`!) and full pass-scoped
      **`ConflictRow.guard = ActivationGuard { contexts: K_B, mode: GUARD_NON_BYPASSED (SingleCut) / GUARD_DECIDE_ACTIVE (Decide), reach_step: 0, negated: false }`**
      (preserving the exact branch disjunction `K_B` on the wire!):
      - when `summed_B.is_empty()` (`keep_off.rs:3065-3085`): if
        `constant_B.abs() > allowed`, emit the exact contradicted 0-term row
        `terms = [], lower = 1, upper = None` with
        **`enforcement_column = g_active`** and that full pass-scoped
        `ConflictRow.guard` (which `Build` at `cpsat.cc:273-330` and
        `conflict_of` at `metric.rs:1364-1388` handle as `g_active == 0` while
        preserving its guarded reason and `when <g_active> = 1:` antecedent);
        otherwise emit nothing for `C_B`;
      - when `!summed_B.is_empty()` (`keep_off.rs:3089-3108`): compute
        **`divisor_B = gcd` over `summed_B`'s moving coefficients only**,
        `lower_B`, `upper_B`, and `unit_B` identically to materialized base
        `shares_held`, run `kept_rows` (`keep_off.rs:736`) on branch `C_B` alone
        (Stage B2 `Refused` strictly for `C_B` on 64-bit overflow), and validate
        exact 128-bit `MostActivity(row_B) <= kMostActivity` before building
        `cpsat::Rows`—submitting `row_B` with
        **`enforcement_column = g_active`** and that full pass-scoped
        `ConflictRow.guard` if it passes, or omitting it into **`E_oversized`**
        at `s_oversized` (below) if it overflows;
    - **guard Stage B2 grid, alignment, and row-construction checks
      (`crossed_on_grid`, `relative`, `kept_rows` at
      `keep_off.rs:736, 2612, 2678`):** if a classified context `C` fails a
      Stage B2 grid, alignment, or 64-bit row-construction check (running only
      after Stage B0 and Stage B1 `keep_off.rs:859`), record
      **`ContextOutcome::Refused(reason)`** for `C` governed by the exact same
      effective activation guard **`g(C) AND (1 - g_pre_ko_cycle)`** (and Stage
      A/B0 survival, `!gates.is_empty()`), **even when `C = empty`** (never
      returning immediately on `C = empty` alone because a remote Stage A
      difference cycle can set `g_pre_ko_cycle == 1` and bypass Stage B2!): in
      `decide`/`SingleCut`, emit **`g(C) <= g_pre_ko_cycle`** (collapsing to
      `g(C) == 0` only when `K_pre_ko_cycle` is empty, and to
      `g_pre_ko_cycle == 1` when `C = empty`), propagate explicitly across room
      boundaries, and return `Error::Refused` **if and only if** zero surviving
      assignments avoid that effective refusal guard;
    - emit one `GuardedCrossing { crossing, context: C, scope }` per conjunctive
      branch `C in K` (keeping every `GuardedCrossing.context` a single
      conjunction for individual scoped filtering!) and project into
      `Decision.crossings` for `draw` iff `g == 1` under the chosen site
      assignment.
  - **Regular keep-off path (`kept_beyond` at `keep_off.rs:516`; `beside_gates`,
    `along_gates`, `off_each_gate` at `keep_off.rs:1583`; `propagated` at
    `keep_off.rs:1930-1984`; `stated_choices` at `keep_off.rs:1794`):** for any
    classified `(f, band)` entry with effective guard `g`:
    - **Guard `kept_beyond` penetration proxy, grid refusals, and shared MP.10
      budget (`keep_off.rs:516-593, 2073, 3150-3210`, `constraints.rs:1891`):**
      `kept_beyond` normally checks `on_grid`, introduces a fresh slack variable
      `$crossing.k` bounded by two 2-variable difference edges around `edge`
      (`0 <= sign * ($crossing.k - (edge.variable + offset)) <= deepest`, where
      `sign = +1` for `into`, `-1` for `!into`, and `deepest` is on-grid per
      `keep_off.rs:591`), returns a **pure 2-variable `Wide` difference**
      against `Expr::new("$crossing.k", 0)`, and pushes
      `length * sign * ($crossing.k - (edge.variable + offset))` into the
      transient `crossed_by[member]` MP.10 1% gate-area budget. Under effective
      guard `g`:
      - record any Stage B2 `on_grid` (`keep_off.rs:626`) or `kept_rows` 64-bit
        row-construction (`keep_off.rs:736`) refusal in context `C` as
        **`ContextOutcome::Refused(reason)`** governed by the exact same
        effective activation guard **`g(C) AND (1 - g_pre_ko_cycle)`** (and
        Stage A/B0 survival, `!gates.is_empty()`), **even when `C = empty`**
        (emitting no `$crossing.k` bounds or budget terms for that option,
        emitting **`g(C) <= g_pre_ko_cycle`** in `decide`/`SingleCut` rather
        than returning immediately on `C = empty`, propagating explicitly across
        room boundaries, and returning `Error::Refused` **if and only if** zero
        surviving assignments avoid that effective refusal guard);
      - **keep `$crossing.k` as `kept_beyond`'s pure 2-variable difference
        proxy** (never replacing it with a 3-variable `edge ± depth_k` option
        row):
        1. keep the exact returned 2-variable `Wide` option edge against
           `$crossing.k` and record the exact two guarded 2-variable difference
           bounds
           `0 <= sign * ($crossing.k - (edge.variable + offset)) <= deepest` in
           `Added::Add` (`add_wide`, `keep_off.rs:549-562`, enforced by
           `enforcement_column = g_proxy` where
           `g_proxy = g(C_proxy) AND (1 - g_pre_ko_cycle)` in the pinned solve
           and by `enforcement_column = g_room` from its `RoomGuard` on
           `Constraints::freed` replay—unconditional when `g_proxy == 1`
           statically) for every `kept_beyond` option (including options later
           pruned in the pinned build). Because `$crossing.k` is a fresh slack
           variable, these bounds place zero constraint on `edge.variable`
           (moving rows or frames), keep `Rounds` (`keep_off.rs:2073`) and
           `Added::OneOf` (`constraints.rs:1891`) 100% 2-variable difference
           compatible, and ensure `Constraints::freed` automatically restores
           the original guarded `[0, deepest]` penetration bounds for every
           active option—including options pruned in the pinned build;
        2. **branch-equivalent transient MP.10 budgets, finite-box-safe inactive
           proxies, and full native `enforcement_column` plumbing
           (`keep_off.rs:3150-3211`, `cpsat.h:38-85`,
           `cpsat.cc:94-105, 195-330, 568-610, 956-964, 1132-1160`,
           `metric.rs:482, 644-749, 835-868, 1007, 1220-1278`,
           `constraints.rs:1543, 1681`, `trace.proto:60-70`, `traces.rs:73`,
           `replay.rs:81, 93`):** never pool mutually exclusive site
           classifications into a single union MP.10 row—because a union row can
           collapse `divisor = gcd(|k_i|)` across branches while
           `cpsat.cc:225`'s `MostActivity` sums maximum column-box activity over
           every term before using the equations that force inactive proxies to
           zero (for example, on a 5 nm grid, two mutually exclusive
           classifications with two proxies each, pinned gate edges, and cover
           lengths `3,000,000,000` vs. `3,000,000,005` normalize individually to
           unit coefficients `-1, -1`, whereas their union normalizes by `5` and
           its four terms exceed `kMostActivity = 2^62`!). And never force an
           absent branch's proxy `$crossing.k` to equal `edge.variable + offset`
           when `g_proxy == 0`: because `$crossing.k` lives in CP-SAT's finite
           box `[-kBox, kBox]` (`cpsat.h:40`, `kBox = 2^31` grid steps), forcing
           `$crossing.k == edge.variable + offset` on an absent classification
           would eliminate a valid sibling assignment whenever that absent
           branch's `edge.variable + offset` lies outside `[-kBox, kBox]`, while
           leaving an absent `$crossing.k` unconstrained would trigger
           `Outcome::kUnanchored` (`cpsat.cc:960`, `metric.rs:1220-1234`)!
           Instead:
           - for every proxy `$crossing.k` with mutually exclusive
             classification branch set `K_proxy` (empty `[]` = unconditional,
             single conjunctive `[C_proxy]`, or exact merged set `K_proxy`) and
             guard **`g_proxy = ctx_active(K_proxy) AND (1 - g_pre_ko_cycle)`**
             (using the single unified `ctx_active` evaluator so empty
             `K_proxy = []` yields `1 - g_pre_ko_cycle`—NEVER `0`!—matching
             `act(ActivationGuard { contexts: K_proxy, mode: GUARD_NON_BYPASSED / GUARD_DECIDE_ACTIVE, reach_step: 0, negated: false })`
             identically!):
             - **preserve base `kept_beyond`'s exact `[0, deepest]` interval on
               every active classification (`keep_off.rs:543-562`):** guard the
               two `add_wide` bounds
               **`0 <= sign * ($crossing.k - (edge.variable + offset)) <= deepest`**
               by **`enforcement_column = g_proxy`** (omitted/unconditional when
               `g_proxy == 1` statically) and full pass-scoped
               **`ConflictRow.guard = ActivationGuard { contexts: K_proxy, mode: GUARD_NON_BYPASSED (SingleCut) / GUARD_DECIDE_ACTIVE (Decide), reach_step: 0, negated: false }`**—do
               **NOT** add a tighter `<= deepest * act_opt` upper bound for
               unchosen or pruned options! Because branch-specific MP.10 rows
               `row(M, K_B)` already exclude absent branches via
               `enforcement_column = g_active`, keeping base `kept_beyond`'s
               exact `[0, deepest]` interval when `g_proxy == 1` both prevents
               negative penetration (`>= 0`, zero negative credit subsidizing
               other crossings!) AND preserves exact base feasibility when an
               active, unchosen/pruned proxy has an edge past `kBox` (for
               example, `sign = -1`, `edge.variable + offset = kBox + 1`, and
               `deepest = kBox/2 + 1`, where base `kept_beyond` lets
               `$crossing.k` sit inside the box at `kBox/2` if the budget allows
               that depth, whereas forcing `$crossing.k == kBox + 1` would make
               a feasible branch infeasible!);
             - whenever `g_proxy` is non-constant, define the complement binary
               **`$binary.proxy_off.<k>`**
               (`$binary.proxy_off.<k> + g_proxy == 1`, registered in
               `Constraints.determined` against `{g_proxy}`) and emit the
               **inactive-proxy pin `0 <= $crossing.k <= 0`** with
               **`enforcement_column = $binary.proxy_off.<k>`** and
               `ConflictRow.guard = ActivationGuard { contexts: K_proxy, mode: GUARD_NON_BYPASSED / GUARD_DECIDE_ACTIVE, reach_step: 0, negated: true }`
               (matching unified `act(...)` identically—collapsing to
               `g_sc_bypass` / `g_decide AND g_dec_bypass` when `K_proxy = []`,
               and evaluating `AND_{C in K_proxy} !g(C)` via De Morgan's Law
               when `K_proxy` is non-empty, and likewise
               `(1 - g_room) => $crossing.k == 0` on `Constraints::freed`
               replay!). Thus when `g_proxy == 0` (classification absent), every
               row coupling `$crossing.k` to `edge.variable + offset` or to an
               MP.10 budget is inactive and `$crossing.k` is pinned to exact
               `0 in [-kBox/2, +kBox/2]`—100% independent of
               `edge.variable + offset` and never `Unanchored`; and when
               `g_proxy == 1` (classification active), the `$crossing.k == 0`
               pin is inactive and the active rows on `$crossing.k` are
               **row-for-row identical to materialized base Ledare**
               (`0 <= sign * ($crossing.k - (edge.variable + offset)) <= deepest`,
               zero negative credit, and full base `[0, deepest]` box slack even
               on unchosen/pruned options);
           - **full native `enforcement_column` plumbing across C++, Rust,
             narrowing, and trace replay:**
             - extend `cpsat::Rows` (`cpsat.h:73`, `cpsat_c.h`, `cpsat_c.cc`,
               `cpsat.rs:71`) with an optional per-row
               **`enforcement: Span<const int32_t>`** (`&'a [i32]` in Rust;
               empty slice = every row unconditional `-1`, keeping siteless
               graphs and call hashes byte-for-byte unchanged; when non-empty,
               length `num_rows()`, where `-1` = unconditional and
               `0 <= col < num_columns()` is validated in `RowsOf` at
               `cpsat.cc:195-232` to have binary bounds
               `column_lower[col] == 0 && column_upper[col] == 1`);
             - in **`Build` (`cpsat.cc:273-330`)**, omit any row whose
               `enforcement` column is fixed to `0`, treat a row whose
               `enforcement` column is fixed to `1` as unconditional, and when
               `enforcement` is still open: if `open` (at least one open
               non-zero linear term), instantiate `variable(col)` (even when
               `only_used == true`), attach
               `constraint->add_enforcement_literal(variable(col))`, and when
               `guarded` also attach the assumption `literal` (OR-Tools CP-SAT
               natively ANDs repeated `enforcement_literal`s); if `!open` and
               `shift` violates `[lower, upper]`, emit `variable(col) == 0`
               (guarded by `literal` when `guarded`) rather than setting
               `built.infeasible`;
             - in **`Settled` (`cpsat.cc:568-610`)**, skip rows with
               `row.enforcement >= 0` when building unconditional equalities and
               difference bounds before tie-breaking (sound, leaving CP-SAT to
               enforce active conditional rows during tie solves);
             - in **`Narrow` (`cpsat.cc:1132-1160`)**, include `row.enforcement`
               in the union-find column grouping
               (`if (row.enforcement >= 0) parent[find(row.enforcement)] = find(row.columns[0]);`—safe
               because `cpsat.cc:1035` already rejects empty `row.columns`), so
               guard-only connections such as `g => x <= 0`, `x >= 1`, and
               `g == 1` unite `g` and `x` into one connected group and prove the
               joint contradiction instead of returning `Outcome::kOptimal` on
               two disjoint feasible groups;
             - in **`Broken` (`cpsat.cc:246`)**, Rust **`metric::Row`**
               (`enforcement: Option<String>`, binary-validated via
               `metric::binary` and added to `Constraints.variables` in
               `one_of`/`transient` (`constraints.rs:947, 971`) and
               `IntegerMetric::names` so `index[col]` always exists), **`Arrays`
               (`metric.rs:644`, `enforcement: Vec<i32>`, empty when every row
               has `enforcement: None`, hashed in `row_hashes` at
               `metric.rs:482` only when non-empty)**, **Rust `Arrays::broken`
               (`metric.rs:738-748`, skipping row `r` when
               `!self.enforcement.is_empty() && self.enforcement[r] >= 0 && point[self.enforcement[r] as usize] == 0`
               in exact 128-bit integer checks)**, and **`Constraints::check`
               (`constraints.rs:1543, 1681-1735`, skipping inactive enforced
               rows)**, check only rows whose enforcement column is absent or
               `1`;
             - in **Rust conflict preprocessing (`metric.rs:1361-1668`:
               `conflict_of`, `metric::constraints`, `certificates`, and
               `chain`)**, preserve enforcement guards end-to-end before and
               after C++ `Narrow`:
               1. include `row.enforcement` (`Option<String>`) in
                  `metric::constraints`'s `Half` key (`metric.rs:1590-1630`) so
                  opposite lower-bound halves merge into an equality **only when
                  their enforcement guards match identically** (never merging
                  `g => x >= 0` and `h => x <= 0` of matching `reason` into
                  `g => x == 0`, which drops `h` and can flip UNSAT to SAT!);
               2. in `conflict_of`'s zero-term check after `at_origin` strips
                  `$zero` (`metric.rs:1364-1388`), treat a violated 0-term row
                  (`!holds_without_terms(&row)`) as an unconditional 1-row
                  contradiction **only when `row.enforcement.is_none()`**; when
                  `row.enforcement == Some(g)` (i.e. `g => false`), retain its
                  implication by passing the equivalent 1-term linear row
                  `g == 0`
                  (`terms: [(g, 1)], lower: 0, upper: Some(0), enforcement: None`)
                  into `Arrays::of` and `Narrow` (avoiding both a false 1-row
                  contradiction and `cpsat.cc:1035`'s empty-row error, and
                  mapping any core hit back to the original guarded row with its
                  `enforcement` column and `ConflictRow.guard`—including
                  `negated: true` for complements like `$binary.proxy_off.<k>`—
                  preserved into `ConflictRow` and rendered with its
                  `when <enforcement> = 1:` antecedent in `metric.py:249-256`!);
               3. include `r.enforcement.iter().cloned()` in `conflict_of`'s
                  column-name `BTreeSet` (`metric.rs:1389-1394`) and in
                  `chain`'s variable sets (`metric.rs:1640`) so guard-only
                  columns survive `Arrays::of` index construction and row
                  chaining;
               4. set
                  `chooses = core.iter().any(|r| r.enforcement.is_some() || r.terms.iter().any(|(n, _)| binary(n)))`
                  (`metric.rs:1478`) so unconditional Farkas
                  `certificates::certificate` and `certificates::in_the_box`
                  (`metric.rs:1488-1514`, whose `algebra` strips `enforcement`)
                  never run on guarded implication rows;
             - in **`trace.proto` (`trace.proto:60-70`)**, add
               **`string enforcement = 10;`** to `message Row` (empty = `None`,
               leaving siteless traces unchanged), round-trip it in
               **`traces::row` (`traces.rs:73`)**, **`replay::row_of`
               (`replay.rs:81`)**, and **`replay::row_message`
               (`replay.rs:93`)**, and update **`replay::feasible`
               (`replay.rs:258-288`, called by `solve_matches_parallel` at
               `replay.rs:331` when `workers > 1`)** to enforce
               `[0, 2 * cpsat::BOX]` on `metric::derived_length` columns and
               honor `row.enforcement` (requiring `at[guard]` to exist and
               skipping the row whenever `at[guard] == 0`), alongside
               `solve_matches_parallel`'s `unanchored_derived_endpoints` check
               (`replay.rs:334-350`), so both single-worker and multi-worker
               trace replay reconstruct the exact `Arrays.enforcement` slice,
               call hashes, feasible guarded points, bounded `$len.<seg>`
               values, and solve / narrow verdicts;
           - **branch-specific transient MP.10 rows and pre-submission
             branch-local `MostActivity` validation (`keep_off.rs:3153-3206`,
             `cpsat.cc:94-105, 195-232`, `metric.rs:1048, 1277`,
             `passes.rs:155, 190`):** for each matched member `M` and each
             distinct active crossing subset `crossed(K_B)` (where `K_B` is the
             mutually exclusive set of conjunctive branches across the sites
             `V_M` touching `M` that share that exact active proxy set—at most
             `|alts(s)|` rows under Option A; deduplicated by proxy set under
             Option B), build **one branch-specific transient MP.10 row
             `row(M, K_B)`** identically to base `keep_off::budgets`
             (`keep_off.rs:3153-3206`—exact same `relative`, exact same branch
             `divisor_B = gcd`, exact same `kept_rows` 64-bit check, exact same
             `row.unit`, **zero** inactive terms, and **zero** big-M term!),
             tagged with the **full pass-scoped disjunctive
             `ConflictRow.guard = ActivationGuard { contexts: K_B, mode: GUARD_NON_BYPASSED (SingleCut) / GUARD_DECIDE_ACTIVE (Decide), reach_step: 0, negated: false }`**
             matching its exact native active guard
             `g_active = ctx_active(K_B) AND (1 - g_pre_ko_cycle)` (using the
             unified `ctx_active` evaluator so empty `K_B = []` is `1`, a
             3-alternative `{a, b, c}` merge with `K_B = [{S=a}, {S=b}]` neither
             loses active `{S=b}` nor gains inactive `{S=c}`, AND a surviving
             assignment matching `K_B` that stopped in `SingleCut` or bypassed
             `Decide` keep-off never activates a `y` term in `row(M, K_B)`
             during `least_gaps::room`!; and using the exact same per-branch
             constant-folding + `enforcement_column` + full pass-scoped
             disjunctive `ConflictRow.guard` encoding in `shares_held` /
             `equal_statements` above):
             - any branch `C_B` whose own row fails `kept_rows` records a Stage
               B2 `Refused` for `C_B` alone without poisoning other branches;
             - **before building `cpsat::Rows`**, validate exact 128-bit
               `MostActivity(row(M, C_B)) <= kMostActivity` (`2^62`, using exact
               `cpsat.cc:94-105` column reaches: `1` for binary columns `[0, 1]`
               and `cpsat::BOX = 2^31` for free columns) in Rust. If it passes,
               submit `row(M, C_B)` with `enforcement_column = g_active` (its
               `MostActivity`, `kept_rows` acceptance, and conflict provenance
               are bit-for-bit identical to materialized base Ledare on branch
               `C_B`). If `MostActivity(row(M, C_B)) > kMostActivity`, **omit
               `row(M, C_B)` from `cpsat::Rows`** (preventing `RowsOf` at
               `cpsat.cc:225` from rejecting the entire joint model and
               poisoning valid sibling branches!) and record
               `(C_B, g_active, fault_text)` in **`E_oversized`**: in
               `build_only` room builds, transient rows drop on
               `Constraints::freed` before any CP-SAT call so `E_oversized`
               never fires; in `SingleCut` and `Decide`, pre-solve
               `array_rule::arrays_near` (`array_rule.rs:603`) and
               `graph_rows::lane_metal` (`graph_rows.rs:676`) have
               `Constraints.metric == None` and dispatch purely to difference
               closure (`constraints.rs:1808-1811`), and right after
               `row_places::span_held` (`assembly.rs:1068`), BOTH
               `Constraints::decide` (`constraints.rs:1211`) and
               `Constraints::solve_by` (`constraints.rs:2085`) execute
               **`self.check_differences()?`** **before** calling
               `self.metric_of().solve(...)`. Therefore assign the final
               difference check its own ordinal **`s_pre_solve_diff`** strictly
               ahead of `E_oversized`
               (**`s_span_held < s_pre_solve_diff < s_oversized < s_solve`**):
               `E_oversized` fires as a non-recoverable `Fault` refusal
               (`E_sc_byp` / `E_dec_byp`) at **`s_oversized`**, strictly
               preempted by any late unqueried difference cycle at
               `s_pre_solve_diff` (such as `K_fixed_cycle` from
               `assembly.rs:599-601`, matching base Ledare!) as well as earlier
               pre-solve `ConstraintError`s and refusals, while excluding
               `E_oversized` contexts from the CP-SAT solve at `s_solve`
               (preventing an invalid point that violates the omitted row),
               letting valid sibling branches solve cleanly, and following the
               **single unified aggregate refusal rule** (`SingleCut` / `Decide`
               stage refusal vs. `NoRoom`): returning the exact base solve-time
               **`Error::Fault`
               (`Failure::Refused { kind: RefusedKind::Fault }`)** matching
               `cpsat.cc:225` / `metric.rs:1277` / `passes.rs:155` **if and only
               if ZERO eligible assignments succeed and ZERO terminate with a
               recoverable `ConstraintError`** (so when `{S=a}` stops with a
               late difference cycle at `s_pre_solve_diff` while `{S=b}` hits
               `E_oversized` at `s_oversized`, `{S=b}` is excluded at
               `s_oversized` and `{S=a}` carries its `ConstraintError` into
               `room_of` rather than aborting the request with `Error::Fault`!);
               and
           - on `Constraints::freed` replay, all branch transient MP.10 /
             `equal_statements` rows drop automatically, while the recorded
             guarded `[0, deepest]` `Added::Add` bounds replay with
             `enforcement_column = g_room` paired with
             `(1 - g_room) => $crossing.k == 0`, restoring every active proxy's
             `[0, deepest]` bounds and unpruned `Added::OneOf` options intact
             while keeping absent proxies pinned to `0`.
    - **Guard `propagated` and `stated_choices`
      (`keep_off.rs:1805-1837, 1927-1984, 2075-2088`, `constraints.rs:831, 889`,
      `assembly.rs:443, 2662, 2674`):** tag each pending keep-off choice with
      its expanded propagation context `C` and effective guard `g`. Under Option
      A, a guarded choice's sole remaining option (`alive[k].len() == 1` with
      `g != 1`) is never added unconditionally to the shared `Rounds` closure
      (and invariance ensures it cannot affect another footprint's options);
      under Option B, `propagated` runs per joint assignment `C` of the expanded
      component, letting `C`'s active sole options propagate across rounds
      inside `C` without leaking into other contexts. **Preserve base
      `propagated`'s exact synchronous whole-graph round order across components
      (`keep_off.rs:1927-1984, 2075-2088`):** in base Ledare, each round
      `r = 0, 1, ...` collects `stuck` (`alive[k].is_empty()`) and `new`
      (`alive[k].len() == 1`) across **all** pending choices first; if **any**
      choice anywhere in the graph is `stuck` in round `r` (`1943`),
      `propagated` returns `Ok((alive, Some(explained)))` immediately **before**
      `rounds.take(&chosen)` (`1961`) and `rounds.closure(r + 1)` (`1964`, where
      `found.add(...)` at `2081` can return `Err(Error::Refused)` on 64-bit
      range overflow—for example, on a 5 nm grid where
      `i64::MAX / 5 < units <= i64::MAX` passes `one_of`'s `859` check yet
      overflows `found.add`!). Therefore, under **both** Option A and Option B,
      record per synchronous round `r`: (i) `K_stuck(r)` (contexts where a
      choice becomes `stuck` at round `r`), (ii) `E_closure_refused(r)`
      (contexts where a sole option taken in round `r` overflows `found.add` at
      `keep_off.rs:2081` while building `closure(r + 1)`), and (iii)
      `K_cycle(r)` (contexts where `closure(r + 1).check_differences()` at
      `1965` hits a difference cycle). Whenever `E_closure_refused` is
      non-empty, define factored whole-assignment round-reach binaries
      **`g_prop_reaches_take(r)`** (`$binary.prop_take.<r> in {0, 1}`: equal to
      `1` iff `g_pre_ko_cycle == 0`, no `C_s in Union_{t <= r} K_stuck(t)`
      holds, and no `C_c in Union_{t < r} K_cycle(t)` holds—note `K_cycle(r)`
      runs at `1965` *after* `closure(r + 1)`'s `2081` `found.add` calls, so
      only `t < r` cycles preempt `E_closure_refused(r)` while `t <= r` `stuck`
      conflicts preempt `E_closure_refused(r)`!) and gate every closure-time
      refusal `(C_ref, r) in E_closure_refused(r)` as a Stage B2 `Refused` under
      **`g_prop_reaches_take(r) AND act(C_ref)`**
      (`g_prop_reaches_take(r) + act(C_ref) <= 1`, serialized across
      `GuardedCrossings` via `single_cut_prop_stops` / `decide_prop_stops`
      `RoundConflict { context, round, stuck, non_room }` records—populated
      whenever EITHER a pass hits a closure `found.add` / `left`-dependent
      `one_of` refusal **OR** `ConstraintFailure.witnesses` carries any
      `kept.ruled_out` witness (`prop_kind != WITNESS_NONE`)!—and
      `StagedContext { step: 0, b2_mode: B2_PROP_TAKE, prop_round: r }`, and
      likewise `B2_NO_KO_CONFLICT` / `B2_ON_KO_CONFLICT` for `left`-dependent
      `one_of` refusals, leaving `prop_stops` empty only when neither occurs).
      On every `K_stuck(r)` and `K_cycle(r)` record set
      `non_room = !least_gaps::across_rows(&conflict, framed)` (matching
      `keep_off.rs:1953`'s strict preference for non-room stuck conflicts within
      round `r`). **Exact union-graph `Rounds::explained` provenance closure
      `V_exp` (`keep_off.rs:1931-1935, 2106-2206`,
      `constraints.rs:1003-1039`):** because `Rounds::explained(last, cycle)`
      emits EVERY option `i` (both taken AND untaken!) of every implicated
      choice `k` (`2138-2158`), tests `option[i]`'s differences **in order** at
      the **first** round `r_prev` that rules `(k, i)` out
      (`1931-1935, 2165-2171`), and follows the longest ruling-out path
      `closure(r_prev).path(&b, &a)` (`2159-2205`, SPFA over `closure(r_prev)`
      at `constraints.rs:1003-1039`), a site can flip
      `across_rows(&explained.shown(), framed)` while leaving the taken cycle
      and `N_r(A)` identical—not only by modifying an untaken option, but also
      by adding an edge `b -> z` (absent from one assignment's closure!) that
      joins an existing `y`-coordinate edge `z -> a` into a stronger longest
      path, OR by ruling out an earlier difference `d_0` before `d_1`, OR by
      ruling out `(k, i)` at an earlier round `r' < r_prev`! Therefore let
      **`E_union(<= r)`** be the **union** of ALL difference edges that can
      appear in `closure(t)` for ANY round `t <= r` across ALL eligible
      co-active site alternatives (all initial differences + all options of all
      pending choices takeable in rounds `< r`), and define the recursive
      fixed-point **explanation-provenance site set `V_exp`** over
      **`E_union(<= r)`** (never a single assignment's closure!, budgeted under
      `Limits` -> `Surviving::BudgetExhausted` -> `WorkLimit`): starting from a
      stuck choice `last` or cycle `cycle`, for every taken-option edge matched
      in `self.by_edge` (`2124, 2187`—including any site whose choice can write
      a matching `(a, b, dist, reason)` key into `self.by_edge`!) and every
      implicated choice `k` pushed onto `todo`, include (a) **full option &
      `by_edge` provenance**: every site whose alternatives alter ANY option `i`
      of `pending[k]` (both taken AND untaken options, their coordinates,
      differences, or reasons, or add/remove choice `k`), and (b) **union-graph
      multi-round proof-path & difference-order provenance**: for **EVERY**
      option `i` of `pending[k]` (even if not ruled out in one assignment!) AND
      **EVERY** difference `d = (a, b, dist)` in `option[i]` (covering every
      possible first-ruled-out `d` and every possible ruling-out round
      `r_prev <= r`!), form the **union-graph directed interval**
      **`I_union(b, a, <= r) = Reach_{E_union(<= r)}(b) ∩ Anc_{E_union(<= r)}(a)`**
      over **`E_union(<= r)`** (so any edge `b -> z` present in *another*
      assignment that joins an existing `z -> a` puts `z in I_union(b, a, <= r)`
      immediately even when `b -> z` is absent from the first assignment's
      closure!), include every site whose alternatives alter ANY edge
      `(u, v, d)` with `u, v in I_union(b, a, <= r)`, and recursively include
      the full option + union-interval proof-path provenance of every choice `j`
      whose taken option can contribute any edge in `I_union(b, a, <= r)`. Bind
      **all sites in `V_exp`** onto EVERY `kept.ruled_out`
      `GuardedConflict.guard` AND `RoundConflict.context` (both
      `WITNESS_PROP_STUCK` and `WITNESS_PROP_CYCLE`, mixed or unmixed!), so any
      untaken-option, cross-assignment proof-path, difference-order, or
      ruling-out-round flip produces distinct `non_room = true` vs. `y`-axis
      witness contexts even when the taken cycle and `N_r(A)` never change.
      **Exact assignment-dependent same-round cycle winner
      (`constraints.rs:2119`, `differences.rs:1106-1225`,
      `keep_off.rs:1971, 2106-2206`):** whenever round `r` has BOTH at least one
      `non_room = true` (`x`-only) cycle AND at least one `non_room = false`
      (`y`-axis) cycle across the union graph of round-`r` `closure(r + 1)`
      edges (never using a fixed component-local rank, because
      `differences::positive_cycle` runs `passes = variables` where `variables`
      is the **total** materialized variable count `N_r(A)` and returns the
      cycle reached from the last variable relaxed on pass `N_r(A) - 1`, so an
      initially slack edge downstream of an `x` cycle—or an outgoing
      `$zero -> z` edge when `$zero` is reachable from a positive cycle!—can
      become the last relaxation only when an unrelated alternative adds enough
      variables!):
      1. let `R` be the set of all vertices forward-reachable (in the round-`r`
         union graph of `closure(r + 1)` edges, treating `$zero` as an ordinary
         vertex) from any vertex lying on any round-`r` positive cycle, and let
         `Anc(R) ⊇ R` be the set of all vertices that can reach `R` via directed
         edges. Define the **cycle-relevant site set `V_cyc(r)`** as the union
         of (a) every site whose alternatives alter any edge `(u, v, d)` with
         `v in Anc(R)` (including co-active cycles, absent cycles, optional
         upstream/downstream acyclic edges touching `Anc(R)`, and any outgoing
         `$zero -> z` edge whenever `$zero in R`, preserving Bellman-Ford
         selection) **PLUS** (b) **`V_exp` of every round-`r` cycle reachable in
         `Anc(R)`** (preserving exact `Rounds::explained` option + proof-path
         provenance and `across_rows` for every selectable cycle!). Every
         remaining vertex lies in `Out = V \ Anc(R) ⊆ V \ R`: no edge enters
         `Anc(R)` from `Out`, and `V \ R` has `<= N_r(A) - 1` vertices, zero
         incoming edges from `R`, and zero positive cycles, so `Out` never
         affects `values`/`parents` in `Anc(R)` and finishes all relaxations by
         pass `<= N_r(A) - 2 < N_r(A) - 1`! Thus sites outside `V_cyc(r)` affect
         neither `Rounds::explained` nor Bellman-Ford edges—they affect
         `positive_cycle(N_r(A), E(A), zero)` **solely** by shifting
         `N_r(A) = base_vars + sum_t t.count * p_t(A)` (exact
         `closure(r + 1).variables.len()` including private coordinates,
         `keep_off` auxiliaries, shared multi-site variables via OR-presence
         indicators `p_t`, and any variables added in rounds `0..=r`);
      2. for each joint assignment `relevant_state` of `V_cyc(r)` in which BOTH
         a `non_room = true` (`x`-only) cycle AND a `non_room = false`
         (`y`-axis) cycle are active in round `r` (budgeted under `Limits` ->
         `Surviving::BudgetExhausted` -> `WorkLimit`), run Bellman-Ford passes
         `p = 0, 1, ...` on `Anc(R)`'s exact ordered edges up to `N_max - 1`
         (stopping early at `p_settle + P - 1` as soon as
         `differences::period(&history, N_max, p_settle, ...)` certifies period
         `P > 0`, matching `differences.rs:1146` with
         `settled_at = p_settle + 1`), tracing `(parents, last)` +
         `rounds.explained(None, Some(&cycle))` at each pass `p`:
         - if witness `w` wins at **every** attainable
           `N_r(A) in [N_min, N_max]` for `relevant_state`, serialize
           `CycleWinPredicate { relevant_state, always_wins: true, period: 0, settled_at: 0, winning_exact: [], winning_residues: [] }`
           onto `w.cycle_wins` (count-independent: needs no `RoundVarCount`!);
         - otherwise, if `w` wins on a non-empty proper subset of
           `[N_min, N_max]`, serialize
           `CycleWinPredicate { relevant_state, always_wins: false, period, settled_at, winning_exact, winning_residues }`
           onto `w.cycle_wins` AND **always** populate the matching
           `RoundVarCount` for `round = r` on
           `GuardedCrossings.{single_cut,decide}_var_counts`! (Omit
           `RoundVarCount` for round `r` strictly when every `CycleWinPredicate`
           in round `r` has `always_wins == true`!). Thus if component `S` gets
           `stuck` in round `r` while unrelated component `T` has a sole option
           whose `found.add` would overflow in `closure(r + 1)`,
           `g_prop_reaches_take(r) == 0` suppresses `T`'s closure-time refusal
           on `(S, T)` both in-process and across serialized `GuardedCrossings`
           so `propagated` returns `Ok((alive, Some(explained)))` and
           `stated_choices` proceeds to `one_of(left = None)`
           (`g_ko_conflict == 1`), whereas an earlier-round
           `E_closure_refused(0)` (before `S` gets `stuck` in round `1`) has
           `g_prop_reaches_take(0) == 1` and refuses at `assembly.rs:434`.
           Collect `K_conflict = Union_r (K_stuck(r) U K_cycle(r))` (on
           non-refused assignments), recording each context's `Explained`
           conflict in `KeptOff.ruled_out` tagged with `C` together with its
           propagation round and kind (`WITNESS_PROP_STUCK` at `round = r` or
           `WITNESS_PROP_CYCLE` at `round = r` with any mixed-cycle
           `cycle_wins`). Then match base Ledare's exact whole-assignment
           `left = None` rule (`keep_off.rs:1812`) and exact three-way
           `assembly.rs:443` / `2662` / `2674` boundary:
      - **during `build_only && !finding`** (`needed_room`'s `build`,
        `single_room` Pass 2, and side-by-side-frames `built`): `discovery`
        returns `Built` *before* checking `kept.ruled_out` (`assembly.rs:443`)—
        **do NOT emit `g(C) == 0`** there. Furthermore, because base
        `stated_choices` (`keep_off.rs:1812`) switches **`left = None` for EVERY
        pending choice across the entire graph** whenever *any* conflict occurs
        (preventing `one_of` at `constraints.rs:889` from recording a
        pinned-pruned sole-option `Added::Add` in an unrelated component `T`
        that would otherwise survive `Constraints::freed` and alter the minimum
        room gap), define one factored binary **`g_ko_conflict`**
        (`$binary.ko_conflict in {0, 1}`, constant `0` if `K_conflict` is empty,
        constant `1` if unconditional, else `g_ko_conflict >= act(C_k)` for all
        `C_k in K_conflict` and
        `g_ko_conflict <= sum_{C_k in K_conflict} act(C_k)`, recorded in `Added`
        and `Constraints.determined`) in each of the three room builds:
        - always record every pending choice's full unpruned `Added::OneOf`
          (`constraints.rs:831`) under its local guard `g_local`;
        - whenever pinned-domain `propagated` prunes a pending choice to a sole
          surviving option (`kept_pruned.len() == 1` at `constraints.rs:889`)
          while unpruned `left = None` does *not* collapse it to that sole
          option (`kept_unpruned.len() != 1`), **gate that sole-option
          `Added::Add` by `g_local AND (1 - g_ko_conflict)`** (and branch Stage
          C `state_held`/`held_sides` at `assembly.rs:450-455` on the single bit
          `g_ko_conflict in {0, 1}` when its difference component touches such a
          sole-option edge). Thus on any assignment where *any* component hits a
          recoverable `keep_off` propagation conflict (`g_ko_conflict == 1`),
          every component replays its full unpruned `Added::OneOf` without any
          spurious pinned-pruned `Added::Add`, while assignments with
          `g_ko_conflict == 0` retain those sole-option `Added::Add` edges—
          matching materialized base Ledare across all three room builds;
      - **in `single_room` Pass 1 (`finding`, `passes.rs:1093`,
        `assembly.rs:2662, 2674`):** do **NOT** emit `g(C) == 0`! Instead,
        record every `kept.ruled_out` context in Stage C (`F_find_C` below),
        which triggers the whole-assignment fallback **`g_held_fallback == 1`**
        to `open_orders::held_orders` and **preempts Stage D `orders_opened`
        (`assembly.rs:2674`) refusals in other components**;
      - **in `decide` and `SingleCut` (`assembly.rs:2662, 2674`,
        `keep_off.rs:1943-1971`):** for each context `C` carrying a Stage B2
        `kept.ruled_out` conflict (active only when `g_pre_ko_cycle == 0`, so
        never short-circuiting a remote bypassed assignment with
        `g_pre_ko_cycle == 1`!), emit the scoped exclusion
        **`g(C) <= g_pre_ko_cycle`** (or `g_decide + g(C) <= 1 + g_dec_bypass`
        in `Decide`, collapsing to `g(C) == 0` when `K_pre_ko_cycle` is empty)
        *before* calling `orders_opened` at `assembly.rs:2674` (recording the
        `Explained` conflict witness in `GuardedConflict` under its exact
        pass-scoped `ActivationGuard` (`GUARD_NON_BYPASSED` /
        `GUARD_DECIDE_ACTIVE`, `reach_step = 0, negated = false`) **PLUS** its
        exact propagation witness metadata `prop_kind` (`WITNESS_PROP_STUCK` /
        `WITNESS_PROP_CYCLE`), `prop_round = r`, and any mixed-cycle
        `cycle_wins`, and ensuring `single_cut_prop_stops` / `decide_prop_stops`
        carries all `RoundConflict` records (plus a matching `RoundVarCount` in
        `*_var_counts` whenever any `CycleWinPredicate` has
        `always_wins == false`) so `least_gaps::room` never lets a round-1 `y`
        witness—or a same-round `y` stuck witness or `y` cycle preempted by a
        non-room stuck conflict or co-active `positive_cycle` winner—open room
        search on an assignment that actually stopped on an earlier or non-room
        round conflict!, skipping excluded contexts in `orders_opened` so a
        `kept.ruled_out` post-discovery conflict in one component preempts an
        `orders_opened` refusal in another component, and returning
        `Error::Constraint` only when every surviving assignment is excluded).
        In `stated_choices` (`keep_off.rs:1805-1837`), emit guarded multi-option
        choices with `sum_i opt[i] == g` (or guard a sole remaining option
        directly by `g`); any `constraints.one_of(...)?` refusal (option
        distance overflow at `constraints.rs:859`, sole-option `add` overflow at
        `891`, or emitted `row` overflow at `921`, evaluated under
        `g_ko_conflict == 0` vs. `1` whenever `left = Some(pruned[k])` vs.
        `None` changes which options or sole-option `add` run) is a **Stage B2
        `Refused`** (gated by `1 - g_pre_ko_cycle`) that exits `kept_off` at
        `assembly.rs:434` *before* `assembly.rs:2662` consumes `kept.ruled_out`
        or Stage C runs—so it strictly preempts any remote `kept.ruled_out`
        conflict in `finding`, `SingleCut`, and `Decide`, and never triggers
        `finding` or framed fallback.
    - **Guard `Constraints::settle` (`assembly.rs:1544`,
      `constraints.rs:936, 1102-1147, 1441, 1738`):** because `SingleCut`
      (`choices_of`) and any solving pass call `Constraints::settle(&solution)`
      before returning, and an inactive guarded keep-off choice has every option
      binary `0` (with `$crossing.k` sitting at the gate edge), base `settle`
      would otherwise fault (`Error::Fault`) if no inactive option holds
      geometrically at `solution`—or pollute the settled proof model by calling
      `self.add(...)` on an inactive option that happens to hold by coincidence.
      Furthermore, both `Constraints::scaled` (`constraints.rs:1738`) and
      `Constraints::check` (`constraints.rs:1441`) pass **grid-scaled** binary
      values (`0` or `grid = i128::from(self.grid)`, e.g. `5` on a 5 nm grid)
      into `settle`, and base unconditional `one_of` (`constraints.rs:936`)
      emits `sum_i opt[i] >= 1` (permitting multiple true option binaries). Tag
      every `Choice` in `Constraints.choices` with `guard: Option<String>`
      (`None` = unconditional; `Some(g)` = effective guard `g(C)` or
      `b[s, alt]`), normalize binary readings by `grid` (`at[v] == 0` -> false,
      `at[v] == grid` -> true, asserting `at[v] % grid == 0` and
      `at[v] / grid in {0, 1}`), and in `Constraints::settle(&solution)`:
      - **`guard: None` (unconditional choice):** preserve base `settle`'s exact
        **first-geometrically-holding option rule** (`constraints.rs:1104`,
        never requiring a unique true binary);
      - **`guard: Some(g)` (guarded choice, where `sum_i opt[i] == g`):**
        - when `at[g] == 0` (normalized `0`): assert every option binary
          `at[b] == 0` and **skip the choice** (neither faulting nor adding any
          of its options' differences to `held`);
        - when `at[g] == grid` (normalized `1`): find the unique option with
          `at[b] == grid` (faulting with `Error::Fault` if not exactly one
          option has `at[b] == grid`), verify all of its differences hold at
          `solution` (faulting with `Error::Fault` if any fails to hold, as in
          base `settle`), and retain only that selected active option's
          differences in `held`.
  - Note: excluding reaches on matched source/drain contacts does not remove
    `keep_off` interaction, because gate straps and other nets' routes still
    cross matched devices' gates.
- **Guarded `access_bounds` (`graph_rows.rs:676, 693`,
  `graph_footprints.rs:3192`, `assembly.rs:594-645, 1397, 2674`,
  `via_rows.rs:606-668`):** in `decide`, `bounds_by_option` runs *after*
  `open_orders` (including `holding_orders` / `state_held`), `keep_off`, and
  `row_places::later` (`assembly.rs:1387-1403, 2674`). Two structural facts
  govern it: (1) `bounds_by_option` (`assembly.rs:597-636`) **first** evaluates
  fixed-pad accesses and inserts their bound edges into `constraints` **before**
  reading cut-dependent accesses, and (2) an access reads pads at `access.pin`,
  `access.landing`, and every via in `access.envelope`
  (`graph_footprints.rs:3192`), which can span **several independent `CutChoice`
  groups** `G_1, ..., G_m`—so `site_picks` enumerates their **joint `Pick`
  tuple**, `via_rows::joint_rows` (`via_rows.rs:606`) guards bound edges by the
  whole tuple, and obstruction bars only that tuple (`via_rows.rs:653`). Inside
  `lane_metal` (`graph_rows.rs:676`),
  `separated(proofs, foot, &theirs, gap, None)` tests whether the active
  constraints already prove the landing clear of native metal; if not,
  `lane_metal` tightens `below`/`above` bounds or reports lane obstruction
  (`graph_rows.rs:693`). Thus a third site's constraints, accepted orders, or
  fixed-access bounds can change an access's bounds or obstruction even when the
  access itself (including an **unconditional** access) and its cut `Pick` stay
  fixed. Define each access `a`'s proof context `C_access` from `a`'s owning
  site (if optional), all cut-choice contexts `C_cut_1, ..., C_cut_m` of
  `CutChoice` groups touching `{a.landing, a.pin} U a.envelope`, and every site
  whose active constraints (site-internal rows, `keep_off` rows, accepted
  `open_orders` `forced`/sole/`late` orders, and—for cut-dependent
  accesses—earlier fixed-pad access bound edges) are reachable through
  unconditional and site-guarded differences to `a`'s landing (`foot`) or the
  native metal's row/frame (`theirs`) at `graph_rows.rs:676`:
  - **Under Option A (checked invariance):** extend Option A's invariance check
    to all three stages of `access_bounds` (Stage 1 fixed-pad access bounds, the
    independent component-level fixed-edge merge check `check_differences` at
    `graph_rows.rs:634` / `least_gaps.rs:334`, and Stage 2 joint `Pick` tuples'
    `lane_metal` `separated` outcomes, resulting `below`/`above` bounds, and
    obstructions) across all supported assignments in `C_access` (both in
    `decide` and—for fixed single-cut bounds—in freed-domain `lowest_room`): for
    every unconditional access (and each of its joint `Pick` tuples),
    `access_bounds` must stay invariant across all site choices; for every
    site-owned access (and each of its joint `Pick` tuples), `access_bounds`
    must depend only on its own owning site alternative and full joint `Pick`
    (never on a third site); and no two distinct sites' fixed-pad access edges
    may form a cross-site merge cycle. Reject (or keep unconditional) any
    violating site/component. An obstructed site-owned fixed-pad access emits
    `b[s, alt] == 0` at its ordered Stage 1 access step; a single-site
    fixed-edge merge cycle records `{s=alt}` in `K_fixed_cycle` / global
    `g_fixed_cycle` and obeys the exact same actual-query / solve-boundary
    emission rule specified in Stage 2 below (never emitting ahead of
    `row_places::span_held` when no intervening difference query runs, and
    running pre-query structural checks `530-572`/`630` first); an obstructed
    joint `Pick` bars **only that full `Pick` tuple** in `option_rows.barred`
    (`assembly.rs:621`, `via_rows.rs:653`).
  - **Under Option B (full proof-context + full joint-`Pick` `access_bounds`):**
    preserve the exact two-stage proof snapshots plus an independent fixed-edge
    merge check (`assembly.rs:597`, `graph_rows.rs:480, 634`,
    `least_gaps.rs:334`):
    1. *Stage 1 — fixed-pad accesses against a frozen pre-bounds snapshot
       (`assembly.rs:597`, `graph_rows.rs:480`):* evaluate every fixed-pad
       access (no `CutChoice` touching `{landing, pin} U envelope` in `C_fixed`)
       against the **same frozen pre-access-bounds snapshot** of `C_fixed`
       (containing site-internal rows, `keep_off` rows, `open_orders` accepted
       `forced`/sole/`late` orders, and `row_places::later` rows, **without**
       mutating any proof view during Stage 1—so fixed-pad accesses never see
       one another's newly produced bound edges). Collect every
       `(C_fixed, edge)` pair across all fixed-pad accesses, guarding each
       emitted edge by `g(C_fixed)` (and emitting **`g(C_fixed) == 0`** on
       obstruction, never aborting other unobstructed contexts or blaming only
       the access's owning site);
    2. *Fixed-edge merge precomputation and return-site emission over co-active
       fixed-edge components (`graph_rows.rs:634`, `assembly.rs:594-635, 1064`,
       `constraints.rs:554`, `least_gaps.rs:334`):* two Stage 1 fixed-pad
       accesses (for example, one under `{S=a}` and another under `{T=b}`) can
       each pass their frozen snapshots and form a negative-weight difference
       cycle only when combined, even when neither fixed access's own context
       contains both edges and no cut-dependent access exists. In base Ledare,
       however, fixed-edge insertion (`assembly.rs:599-601`,
       `constraints.rs:554`) validates each distance (`Refused` on overflow) and
       inserts edges into `constraints.edges` **without** running
       `check_differences()`—leaving cycle detection to the next actual
       difference query or solve boundary (so with zero cut-dependent accesses
       and no intervening difference query, `row_places::span_held` at
       `assembly.rs:1068` refuses *before* the solve discovers a fixed-edge
       cycle!) Therefore, **separate merge precomputation from return-site
       emission**: partition all collected Stage 1 fixed edges and pre-bounds
       difference edges into variable-connected components, and for every
       co-active joint assignment `C_merge` (skipping any `C_merge` already
       excluded by a Stage 1 refusal `C_fixed ⊆ C_merge`), merge the pre-bounds
       closure with every implied Stage 1 fixed edge (`C_fixed ⊆ C_merge`) and
       run `check_differences()` (`graph_rows.rs:634`) to collect every minimal
       cycle context `C_cycle in K_fixed_cycle` and retain its cycle witness
       `Conflict`—defining **one factored global fixed-edge cycle predicate
       `g_fixed_cycle`** (`$binary.fixed_cycle in {0, 1}`: constant `0` if
       `K_fixed_cycle` is empty, constant `1` if `empty in K_fixed_cycle`, else
       `g_fixed_cycle >= g(C_cycle)` for all `C_cycle in K_fixed_cycle` and
       `g_fixed_cycle <= sum_{C_cycle in K_fixed_cycle} g(C_cycle)`, registered
       in `Constraints.determined`)—then **emit its outcome only at the actual
       base return site where the merged graph is queried or solved** (matching
       `constraints.check_differences()` at `constraints.rs:2109`, which checks
       all edges globally across components!):
       - in **`decide` / `SingleCut`**:
         - in Stage 2 cut-dependent accesses (`assembly.rs:607-635`,
           `graph_rows.rs:480-701`), do **not** skip `C_cycle`-implying contexts
           before pre-query checks! Execute `site_picks` (`assembly.rs:608`),
           `access_lane` structural checks (`graph_rows.rs:530-572`), and
           `lane_metal`'s `unjoinable` check (`630`) **first** (even when
           `g_fixed_cycle == 1`), so an access that refuses structurally before
           reaching any difference query returns **`Refused`** ahead of
           `g_fixed_cycle`; then at **each actual difference query** with reach
           guard `G_query`—envelope `proofs.distance` (`576`, when
           `!access.envelope.is_empty()`), `lane_metal` `check_differences()?`
           (`638`, when `!feet.is_empty()`), plus any difference query in
           `held_sides` (`assembly.rs:1408`) or `choose_cuts`
           (`assembly.rs:1421`)—intersect `act(G_query)` with
           **`g_fixed_cycle`** (emitting each consistent `G_query ∩ C_cycle` for
           `C_cycle in K_fixed_cycle` at that query's `step` into
           `F_sc`/`F_dec`, so even an unrelated component's cut-dependent access
           or query whose local sites share nothing with `C_cycle` exposes the
           remote cycle and preempts later refusals, while keeping the local
           proof view for computing bounds when `g_fixed_cycle == 0`!);
         - if **no** Stage 2 cut-dependent access, `held_sides`, or
           `choose_cuts` executes a difference query before
           `row_places::span_held` (`assembly.rs:1068`), do **not** emit
           `g(C_cycle) == 0` or record `C_cycle` in `F_sc`/`F_dec` ahead of
           `span_held`: let `span_held` refuse first (`s_span_held`), and emit
           `K_fixed_cycle`'s exclusion/diagnostic at the final
           `Constraints::check_differences()?` step **`s_pre_solve_diff`**
           (`s_span_held < s_pre_solve_diff < s_oversized < s_solve`,
           `constraints.rs:1211, 2085`—strictly ahead of `E_oversized` and
           `s_solve`, returning `Error::Constraint` with the preserved cycle
           diagnostic when every surviving assignment fails at or past
           `s_pre_solve_diff`);
       - in **freed-domain `lowest_room` (`least_gaps.rs:334-341`)** (where
         `freed.least` runs immediately after fixed `access_bounds` with no
         `held_sides` or `span_held` in between): emit the exact factored
         room-local exclusion for each `C_cycle in K_fixed_cycle` (under its
         `RoomGuard`, see below) right before `freed.least`, and when every
         satisfiable assignment in `S_room` is excluded by fixed-edge merge
         cycles (rather than pure lane obstruction), preserve the cycle's
         conflict diagnostic in
         `Room { gaps: None, conflict: Some(...), undetermined: None }`
         (`unsolved`, `least_gaps.rs:219, 340`);
    3. *Stage 2 — cut-dependent accesses seeing all implied Stage 1 fixed edges
       by full joint `Pick` (`assembly.rs:607`, `via_rows.rs:606`):* for each
       cut-dependent access `a` (in `access_choice` order) and each surviving
       consistent context `C_access` (not disqualified by any Stage 1
       refusal/obstruction `C_fixed ⊆ C_access`, **still running pre-query
       structural checks `530-572` and `unjoinable` `630` even when
       `g_fixed_cycle == 1`** before intersecting actual queries `576`/`638`
       with `g_fixed_cycle` as above!), on `g_fixed_cycle == 0` construct `a`'s
       Stage 2 local proof view by adding **every** collected Stage 1 fixed-pad
       edge `(C_fixed, edge)` whose guard `C_access` implies
       (**`C_fixed ⊆ C_access`**—for example, both an unconditional fixed edge
       `C_fixed = empty` and a `{S=a}` fixed edge are visible to a cut-dependent
       access under `{S=a, T=b}`). Then enumerate every joint tuple
       `Pick = [(G_1, C_cut_1, k_1), ..., (G_m, C_cut_m, k_m)]` across all
       contextual `CutChoice` groups touching `{a.landing, a.pin} U a.envelope`
       in `C_access` (`C_cut_j ⊆ C_access`). Form the joint guard literal set
       `L(C_access, Pick)` consisting of `c[G_j, C_cut_j, k_j]` for every
       multi-option group (`|keep(G_j, C_cut_j)| > 1`) in `Pick`, **conjoined
       with `g(C_access)`** whenever `C_access` is not already implied by those
       active pick literals (including when every group in `Pick` has a single
       option or `C_access` adds proof-context literals beyond
       `Union_j C_cut_j`). Guard every bound edge of `(C_access, Pick)` by the
       **full literal tuple `L(C_access, Pick)`** (`via_rows::joint_rows` form
       `b - a - units_big * sum_{l in L} l >= units - |L| * units_big`,
       `via_rows.rs:638-646`, or an auxiliary conjunction binary registered in
       `Constraints.determined` over `L`). On lane obstruction
       (`graph_rows.rs:693`), bar **only that full tuple `L`**: emit
       **`sum_{l in L} l <= |L| - 1`** (`via_rows.rs:653-665`, returning
       `Error::Geometry` only if `L` is empty; never banning a single group
       literal `c[G_1, C_cut_1, k_1]` while another combination such as
       `(G_1=x, G_2=x)` stays viable);
    4. *Replay projection (`assembly.rs:585, 645, 1398`):* tag `ReadBounds` /
       `LandingBound` with the full **`(C_access, Pick)`** tuple and project
       into `Decision.bounds` (`DecidedBounds`) iff `g(C_access) == 1` **and**
       every `(G_j, C_cut_j, k_j)` in `Pick` is chosen under the solved
       assignment, so `draw`'s `held_bounds` replays the exact `decide`-time
       bounds of the materialized graph.
- **Tie-break order, objective priority, and mandatory decision path for
  site-bearing graphs (`assembly.rs:1083`, `passes.rs:418`):** `$binary.site.*`
  binaries sit in the binary-tie phase (`cpsat.cc:911, 922`) before conditional
  neighbor-order and cut binaries. Once `$binary.site.<s>.<alt>` fixes to `0`,
  PR #312's exact 128-bit propagation in `Settled` settles inactive `z = 0`,
  inactive cut binaries `= 0`, inactive `$len.<seg> = 0`, and inactive
  `$zero`-pinned coordinates without extra CP-SAT solves (falling back cleanly
  to CP-SAT if the propagation step budget runs out). In the objective, the
  existing `lengths` level (`constraints.rs:1184`) combines weighted cell box
  dimensions with wirelength
  (`LENGTHS_K * (box_height + box_width) + wire_length`, with every optional
  segment contributing via guarded `$len.<seg>` and every optional reaching pull
  contributing via guarded transient `$reach.*`); the proposal makes the
  priority between `lengths`, `extent`, and construction preference explicit
  ([Open](#open), 4). **Force `Lowered::Decided` in full `Decide` while
  preserving dry `SingleCut` (`assembly.rs:1083, 1151-1188, 1510-1523`,
  `passes.rs:418, 1283`):** base `assembly.rs:1083` returns `Chosen::Options`
  whenever
  `decision.levels.is_empty() && spans.is_empty() && opened.choices.is_empty() && (choices.is_empty() || drawing)`.
  In full `!dry && !drawing` `Decide`, taking that fast path on a site-only
  graph (zero cut choices, zero free row spans, zero open orders) skips
  `Chosen::Decided`, runs `solve_lengths` (`1521`), and returns `Lowered::Drawn`
  directly (which `passes.rs:418` returns without running `materialize` or
  `draw_pass`). By contrast, dry `SingleCut` (`dry == true`, `passes.rs:1283`)
  **requires** `Lowered::Dried`: in base `decide`, `dry == true` always returns
  `Chosen::Options` (either via the `1083` skip when `spans`/`opened.choices`
  are empty, or after solving rows at `1151` and fixing `free_rows`/
  `own_variables` at `1174-1186` when non-empty), then runs the final dry
  `constraints.solve()` at `1513-1517` and `realized` at `2702` to return
  `Lowered::Dried`. Therefore guard `assembly.rs:1083` specifically with
  **`&& (read.graph.sites.is_empty() || dry || drawing)`**:
  - **full `Decide` (`!dry && !drawing`):** on any graph with sites, always
    enters `constraints.decide` (`1151`) -> `if !dry` (`1162`), optimizes site
    choices, extracts `Decision.site_choices`, returns `Lowered::Decided`, and
    routes through `materialize(graph, decision)` -> `draw_pass`
    (`Constraints::check`, `proofs::lacks`, `drew_checked`);
  - **dry `SingleCut` (`dry == true`, `passes.rs:1283`):** retains its exact
    `Chosen::Options` -> final dry `constraints.solve()` (`1513-1517`) ->
    `realized` (`2702`) -> **`Lowered::Dried`** return contract, and
    `choices_of` extracts the winning site assignment `A = sites(solution)`
    (reading `$binary.site.<s>.<alt> == grid`) directly from that final dry
    `solution` point passed into `realized`.

#### Materialization, `draw` replay, `proofs::lacks`, and `room_of` / `needed_room`

Both the in-process draw path (`passes::first` when rows do not move, always
entered via `Lowered::Decided` when `Graph.sites` is non-empty per
`assembly.rs:1083` / `passes.rs:418`) and the serialized draw path
(`passes::drawing`, `passes.rs:655`) follow a clean **two-stage projection
contract** so `lowering::Decision` needs NO extra context fields on its existing
submessages and passes `values/messages.rs:350`'s unique-key `decision_of`
decoder verbatim:

1. **Pre-encoding `project_decision(graph, solved_state, A*)` at the end of
   `lower_decided` (BEFORE returning or serializing `Decision`,
   `values/messages.rs:350-415`, `values/results.rs:88-160`):** because
   `lower_decided` already holds the winning site assignment `A*`
   (`site_choices`) AND every entry's in-process effective context guard `g(C)`,
   it projects EVERY field of `Decision` onto `A*` **before** returning or
   encoding `lowering::Decision` (and remaps any canonical site-touching run
   keys to `A*`'s materialized `run[0].name`, asserting exact endpoint
   agreement):
   - `site_choices`: one valid `SiteChoice { site, alt }` per `Site` in
     `Graph.sites` (in site order);
   - `choices`, `chosen`, `targets`, `stated` (`passes.rs:695, 706, 736`): keep
     ONLY entries whose effective context guard `g(C)(A*) == 1` (under Option B,
     mapping each active contextual group `(G, C)`'s chosen binary
     `c[G, C, k] == 1` onto its unique materialized key `Decision.chosen[G] = k`
     and keeping only `A*`'s unique `targets`, so `decision_of`'s
     `unique("chosen")` and `unique("targets")` checks at
     `values/messages.rs:362, 390` ALWAYS pass and both `draw_pass` and
     `drew_checked` see the exact materialized sets!);
   - **`clusters` (ALL FOUR fields at `values/results.rs:88-160`):** keep ONLY
     entries whose effective context guard `g(C)(A*) == 1` for
     **`clusters.pairs`**, **`clusters.before`**, **`clusters.tight`**
     (essential because `Clusters::gap` at `results.rs:116` and
     `Clusters::before_gap` at `145` switch from `space` to `past` whenever
     `tight` holds, even when `pairs` and `before` are unchanged!), AND active
     cut-layer **`clusters.gaps`** (containing every cut layer needed by `A*`'s
     active `pairs` and `before` so `Clusters::layer_gaps` never panics and
     inactive layers never leak!);
   - `orders`, `sides`, `bounds`, `crossings`, `discovery` (`ruled_out`): keep
     ONLY entries whose effective context guard `g(C)(A*) == 1`—dropping every
     entry between unconditional objects that existed only under an unchosen
     alternative **before** wire serialization so serialized `draw` never has to
     guess contexts from endpoints alone!—with canonical run keys already
     remapped to `A*`'s materialized `run[0].name`;
   - `row_offsets`, `frame_offsets`, `gaps`, `apart`, `levels`, `work`: `A*`'s
     decided values;
   - `point`: keep ONLY coordinates of `A*`'s materialized graph (dropping
     `$binary.site.*` binaries, auxiliary `$binary.*` context guards/triggers,
     `$len.<seg>` auxiliaries, inactive `$reach.*` auxiliaries, unchosen private
     coordinates, and unchosen auxiliaries), and **explicitly reconstruct every
     active materialized `$reach.*` gap variable (`graph_rows.rs:2539`,
     `constraints.rs:1773`) as `(point[a] - point[b_coord]).abs()`** so
     `Constraints::check` (`constraints.rs:1268`) sees every ordinary variable
     rebuilt by base `at_least_apart` in `draw_pass`.
2. **`materialize(request, decision)` in BOTH in-process and serialized `draw`
   (`passes.rs:655`):**
   - **Replay validation:** verify every `Site` in `Graph.sites` has exactly one
     valid `SiteChoice` in `Decision.site_choices`, no unknown site or
     alternative appears, mirrored sites satisfy `b[s1, alt] == b[s2, T(alt)]`,
     and every entry of the already-projected `Decision` (`members_checked`,
     `rooms_checked`, `sides_checked`, `graph_rows::held_bounds`,
     `clusters.{pairs, gaps, tight, before}`, `orders`, `crossings`, `point`)
     names objects present in the materialized graph;
   - **Graph materialization:** substitute each site's chosen alternative
     subgraph (nodes, segments, accesses, `CopperGroup`s, materialized
     `Correspondence` entries, and public-reference bindings, including
     deduplicated `upper_via` / `lower_via` bindings for `cuts` and
     `no_end_pads(at=...)`, plus run-key endpoint verification), drop
     `Graph.sites` and unchosen alternatives, and pass the materialized graph
     together with the validated, already-projected `Decision` straight into
     `draw_pass`!
3. **Unconditional proof model in `draw`:** `draw_pass` (`passes.rs:508`)
   rebuilds `Constraints` on the materialized graph with the projected
   `Decision` so every selected internal row, `CopperGroup`, `CutChoice`,
   `SideDecided`, `SpatialOrder`, `Crossing`, and `DecidedBounds` becomes an
   **unconditional** row with no activation slack. `Constraints::check(point)`
   (`assembly.rs:1512`) verifies the decided point in exact integers without
   running an optimization solve to place coordinates. `proofs::lacks` then
   proves clearances from those rebuilt unconditional rows (using difference
   longest-path closure first and querying CP-SAT via `Constraints::bound` where
   difference closure does not suffice;
   [decisions/routing.md](../internal/decisions/routing.md),
   `"A clearance proof is sought only where a pass draws ..."`), ensuring
   clearance follows from the constraints rather than from the particular
   coordinates alone.
4. **`room_of` and `needed_room`
   (`passes.rs:970, 1029, 1084, 1134, 1377, 1432, 1482`,
   `assembly.rs:443, 1937, 2729`,
   `keep_off.rs:684, 937, 1542, 1827, 2579, 3209`,
   `lowering.proto:329, 423, 920`, `values/encoding.rs:692`,
   `lowering/messages.py:1392`, `least_gaps.rs:219, 326`,
   `constraints.rs:831, 889, 962, 1849`):** both run without a prior `Decision`
   to find minimum row/frame gaps via `least_gaps::lowest_room`. Because
   `lowest_room` calls `Constraints::freed` (`constraints.rs:1849`) to replay
   only the `Added` operations recorded during the original build with rows and
   frames freed—dropping `transient` rows (`constraints.rs:962`) and
   invalidating big-M bounds tightened against pinned rows/frames—and then
   recomputes fixed single-cut `access_bounds` (`least_gaps.rs:334`), recording
   and replaying context-tagged `Added` operations faithfully is essential:
   - **Exact constraint scope and original-build `Added` recording vs. freed
     replay:**
     - *Graphs without sites (`Graph.sites` empty):* both `needed_room` and
       `room_of` are **byte-for-byte unchanged** (identical constraints, gaps,
       and outcomes).
     - *Graphs with sites (`Graph.sites` non-empty):* both room entry points
       preserve base Ledare's **fixed single-cut room geometry**
       (`how.choices = &[]`: **no** variable `CutChoice` / `via_rows` cut-pick
       modes and **no** generated `open_orders` completion pairs, avoiding
       artificial gap shifts or spurious conflicts). The sole intentional change
       for graphs with sites is keeping `Graph.sites` alternatives open under
       one-hot binaries `b[s, alt]` and effective context guards `g(C)` so
       `lowest_room` can pick a site assignment that minimizes row/frame span or
       avoids a branch-specific conflict or access obstruction (which can
       intentionally yield a smaller minimum gap or turn a single-construction
       conflict into a finite room when another alternative fits).
     - *Record in the original build domain; replay those exact recorded `Added`
       operations with freed-domain bounds (never reclassifying `keep_off` in
       the freed domain):* base Ledare classifies `keep_off` (`apart`,
       `crossing_shape`, `keep_off.rs:1542`) during the **original build**
       (`build` in `needed_room`, `single_room` Pass 2 and side-by-side `built`
       in `room_of`)—where `apart` can skip a footprint-band pair entirely and a
       carried crossing still has to pass `crossing_shape`—and
       `Constraints::one_of` records **both** `Added::OneOf` with the unpruned
       `options` (`constraints.rs:831`) **and** `Added::Add` entries whenever
       the original build leaves a sole surviving option (`kept.len() == 1`,
       `constraints.rs:889`). Reclassifying `keep_off` after freeing rows and
       frames would invent `one_of` choices the original build never recorded or
       lose those sole-option `Added::Add` entries. Therefore, each context `C`
       executes its build in the **original build domain** and records
       context-tagged `Added` operations:
       - **Recorded (`Added`, replayed by `Constraints::freed` with freed-domain
         big-M bounds):** site one-hot rows, fixed single-cut site-internal
         rows, guarded explicit `graph.orders` & `Within`, **authored
         `Stated::Sided` differences** (`held_sides`,
         `assembly.rs:451-455, 1937`, evaluated per context `C` under `g(C)`
         whenever `stating_sides(read)` holds), the entry point's held or
         carried frame orders (below), and **only the `keep_off` operations
         recorded during that original build**—direct keep-off differences
         (`add_wide` -> `constraints.add`, `keep_off.rs:684`), unpruned regular
         keep-off option choices (`Added::OneOf` at `constraints.rs:831` /
         `keep_off.rs:1827`, replayed with `left = None` and freed-domain big-M
         bounds), and any sole-option `Added::Add` differences recorded by
         `one_of` when `kept.len() == 1` (`constraints.rs:889`)—followed in
         `lowest_room` by `gaps_held`, `span_least`, `alike` (`held_alike`), and
         freed-domain fixed single-cut `access_bounds` (`least_gaps.rs:334`).
       - **Transient (`constraints.transient`, NEVER pushed to `Added`, so they
         remain dropped by `Constraints::freed`):** equal-coverage `SameMetal`
         share equations (`equal_statements`, `keep_off.rs:2579`), shared MP.10
         1% gate-area budget rows (`budgets`, `keep_off.rs:3209`), and
         unavoidable-coverage rows (`covered`, `keep_off.rs:937`).
         Context-tagged crossings (`discovery_crossings` in `needed_room` or
         carried `guarded_crossings` in `room_of`) are still passed to
         `keep_off` during the original `build_only` pass so crossing footprints
         are classified as crossings (subject to `crossing_shape`), while the
         equal-coverage and MP.10 budget rows stay transient and are never
         restored in `lowest_room`.
   - **Per-entry-point builds, factored crossing-discovery dispatch, and
     complete-assignment build-boundary fallbacks
     (`passes.rs:1029, 1038-1061, 1084, 1093, 1134, 1377, 1381, 1411, 1432, 1482`,
     `keep_off.rs:1805`, `assembly.rs:405-456, 2630-2692`):**
     - **Structurally eligible, symmetry-consistent `Eligible(graph)`, factored
       `Allowed`, and `S_room`:** define **`Eligible(graph)`** as the set of
       complete site assignments `A` satisfying (i) one-hot choice per site,
       (ii) **pre-solve structural eligibility**—avoiding both individually
       disqualified alternatives and every **joint multi-site structural
       exclusion `C_bad in E_struct_joint`** from pre-solve `graph_orders` /
       `Within` validation (`graph_rows.rs:1427`, recorded in `Added` as
       `g(C_bad) == 0`), and (iii) **every `Correspondence` symmetry equality**
       `b[s1, alt] == b[s2, T(alt)]` (`A[s2] == T(A[s1])`). Evaluate
       component-factored satisfiability on the **symmetry-quotiented component
       hypergraph** of `Eligible(graph)`: each `Correspondence`-coupled symmetry
       group of sites forms a single super-node whose domain is its jointly
       structurally eligible synchronized tuples `(alt_1, ..., alt_r)` (if any
       super-node has an empty domain, `Eligible(graph)` is already empty
       pre-solve), **every joint structural exclusion `C_bad in E_struct_joint`
       is included as a hyperedge connecting the super-nodes it touches**, and
       every dynamic exclusion `C_ex` connects the super-nodes it touches.
       Define plain component-factored availability over `Eligible(graph)` as
       **`Allowed_plain(E) = { A in Eligible(graph) : forall C_ex in E, not (C_ex ⊆ A) }`**,
       and for a factored pass-scoped bypass + ordered-stage + `Decide`-entry
       state
       `(E, B_sc, E_sc_byp, F_sc, E_dec, B_dec, E_dec_byp, F_dec, E_sc_only)`—
       where `E` are unconditional `SingleCut` Stage A / Stage B0 gate-setup
       (`keep_off.rs:824-853`) / `rows_in_solve` exclusions,
       `B_sc = single_cut_bypassed` are `SingleCut`-only Stage B1 pre-`keep_off`
       difference-cycle contexts (`keep_off.rs:859`, only when
       `!gates.is_empty()` and Stage B0 succeeded, defining factored binary
       `g_sc_bypass` = `$binary.sc_bypass`), `E_sc_byp = bypassable_excluded`
       are `SingleCut` Stage B2 (`step = 0`, tagged with `b2_mode` and
       `prop_round`) and ordered post-discovery refusals (`step >= 1`,
       `guard.mode = GUARD_ALL`, with `E_sc_byp_{<= k}(b)` denoting the active
       contexts at `step = 0` for Stage B2 round-stop branch `b` together with
       all `1 <= step <= k` contexts), `F_sc = single_cut_stopped` are ordered
       non-bypassed `SingleCut` `FailedPostDiscovery` `ConstraintError` partial
       contexts (`step >= 1`, `guard.mode = GUARD_ALL`, with
       `F_sc_ctx = { G.context : (G, _) in F_sc }`, defining factored binaries
       `g_sc_reaches(k)` = `$binary.sc_reaches.<k>` equal to `1` iff
       `g_sc_bypass == 0` and no `(G_fp, j) in F_sc` with `j < k` holds—
       collapsing to `1 - g_sc_bypass` whenever no `F_sc` entry has `j < k`—and
       `g_decide` = `$binary.decide_entry` equal to `1` iff `g_sc_bypass == 0`
       and no `(G_fp, j) in F_sc` holds), `E_dec = decide_excluded` are
       `SingleCut` post-solve `realized`/`via_choices` refusals plus `Decide`
       Stage A / Stage B0 gate-setup / `rows_in_solve` / build-only Stage C
       exclusions active only when `g_decide == 1`, `B_dec = decide_bypassed`
       are `Decide`-only Stage B1 pre-`keep_off` difference-cycle contexts
       (defining factored binary `g_dec_bypass` = `$binary.dec_bypass` equal to
       `1` iff `g_decide == 1` and any `C_cyc in B_dec` holds),
       `E_dec_byp = decide_bypassable_excluded` are `Decide` Stage B2 `kept_off`
       refusals (`step = 0`, `guard.mode = GUARD_DECIDE_ACTIVE`, active iff
       `g_decide == 1 && g_dec_bypass == 0`) plus full-`Decide` ordered
       post-discovery refusals (`step >= 1`,
       `guard.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE, GUARD_DECIDE_BYPASS}`,
       active iff `g_dec_reaches(step) == 1 && act(guard) == 1`),
       `F_dec = decide_stopped` (empty in build-only
       `deciding(..., false, true)`) are full-`Decide` ordered post-discovery
       `ConstraintError` guarded contexts (`step >= 1`,
       `guard.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE, GUARD_DECIDE_BYPASS}`:
       `GUARD_DECIDE_ACTIVE` for `kept.ruled_out`, `GUARD_DECIDE_BYPASS` for
       `B_dec` stops at each layer's first proximity query or
       `open_orders.rs:1240`, and exact mode guards for other stops—defining
       factored binaries `g_dec_reaches(k)` = `$binary.dec_reaches.<k>` equal to
       `1` iff `g_decide == 1` and no `(G_df, j) in F_dec` with `j < k` has
       **`act(G_df) == 1`**—collapsing to `g_decide` whenever no `F_dec` has
       `j < k`), and `E_sc_only` are exclusions active only when
       `g_sc_bypass == 0 && g_decide == 0`. Project `E_dec_byp` and `F_dec` by
       compatible `Decide` pass mode:
       `E_dec_byp_bypass = { (G.context, k) : (G, k) in E_dec_byp, G.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_BYPASS} }`
       (automatically excluding `step = 0` `GUARD_DECIDE_ACTIVE` Stage B2),
       `F_dec_bypass = { (G.context, j) : (G, j) in F_dec, G.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_BYPASS} }`
       (automatically excluding `GUARD_DECIDE_ACTIVE` `kept.ruled_out`!),
       `E_dec_byp_active = { (G.context, k) : (G, k) in E_dec_byp, G.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE} }`,
       and
       `F_dec_active = { (G.context, j) : (G, j) in F_dec, G.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE} }`.
       Always evaluate `step = 0` Stage B2 inside `Allowed_SC` / `Allowed_Dec`
       with the **submode-aware Stage B2 evaluator** (regardless of whether
       `single_cut_prop_stops` (`P_sc`) or `decide_prop_stops` (`P_dec`) is
       empty or non-empty!): over its ordered synchronous round branches
       (`no_conflict` avoiding all `P`, where ONLY
       `B2_ALL U B2_PROP_TAKE(*) U B2_NO_KO_CONFLICT` apply—so
       `B2_ON_KO_CONFLICT` is **never** active on `no_conflict`, including when
       `P` is empty!; each `C_s in K_stuck(r)` avoiding
       `K_stuck(< r) U K_cycle(< r)`, where only
       `B2_ALL U B2_PROP_TAKE(< r) U B2_ON_KO_CONFLICT` apply—omitting
       `B2_PROP_TAKE(>= r)` and `B2_NO_KO_CONFLICT`; and each
       `C_c in K_cycle(r)` avoiding `K_stuck(<= r) U K_cycle(< r)`, where only
       `B2_ALL U B2_PROP_TAKE(<= r) U B2_ON_KO_CONFLICT` apply), and in
       `E_enter` (where `g_decide == 1` implies `SingleCut` hit no `F_sc`
       conflict, so `g_sc_ko_conflict == 0` **always**) apply
       **`E_sc_byp_enter = { G.context : (G, k, m, _) in E_sc_byp, k >= 1 || m in {B2_ALL, B2_PROP_TAKE, B2_NO_KO_CONFLICT} }`**
       (always omitting `B2_ON_KO_CONFLICT`, whether `P_sc` is empty or
       non-empty!). With
       `E_enter = E U B_sc U E_sc_byp_enter U F_sc_ctx U E_dec`, define
       **`Allowed(E, B_sc, E_sc_byp, F_sc, E_dec, B_dec, E_dec_byp, F_dec, E_sc_only) = Allowed_SC_Bypass U Allowed_SC U Allowed_Dec_Bypass U Allowed_Dec`**
       (four disjoint, exhaustive partitions):
       - **`Allowed_SC_Bypass = Union_{C_cyc in B_sc} Allowed_plain(E |_{C_cyc})`**
         (`g_sc_bypass == 1`: bypassed `SingleCut` `kept_off` with zero
         crossings, untouched by `E_sc_byp`, `E_sc_only`, `E_dec`, `B_dec`,
         `E_dec_byp`, and `F_dec`),
       - **`Allowed_SC = Union_{(G_fp, k) in F_sc, b in B2(P_sc)} Allowed_plain((E U B_sc U E_sc_byp_{<= k}(b) U E_sc_only) |_{G_fp.context U b})`**
         (`g_sc_bypass == 0 && g_decide == 0`: non-bypassed `SingleCut`-stopped
         at earliest step `k*` on Stage B2 branch `b`—where `B2(P_sc)` consists
         of `no_conflict` avoiding all `P_sc` plus each `K_stuck(r)` and
         `K_cycle(r)` branch, so even when `P_sc` is empty `no_conflict` omits
         `B2_ON_KO_CONFLICT`!—untouched by `E_sc_byp` entries at steps `> k*`
         and untouched by `E_dec`, `B_dec`, `E_dec_byp`, and `F_dec`),
       - **`Allowed_Dec_Bypass`** (`g_decide == 1 && g_dec_bypass == 1`: entered
         `Decide`, then bypassed `Decide` Stage B2 with zero crossings): equal
         to
         `Union_{C_cyc in B_dec} Allowed_plain((E_enter U E_dec_byp_bypass_ctx) |_{C_cyc}) U Union_{(C_df, j) in F_dec_bypass, C_cyc in B_dec} Allowed_plain((E_enter U E_dec_byp_bypass_{<= j}) |_{C_cyc U C_df})`
         (where any `GUARD_DECIDE_BYPASS` stop whose `C_df` already implies a
         `C_cyc in B_dec`—such as `(C_cyc U C_pair, s(L_i, near))` or
         `(C_cyc, s_open_orders)`—collapses its `B_dec` union to the single term
         `|_{C_df}`; the first branch admits every bypass assignment avoiding
         all bypass-mode refusals even when its own stop was pruned from
         `F_dec`, the second branch admits bypass assignments whose earlier
         bypass-compatible stop preempted later bypass-mode refusals, and an
         inactive `GUARD_DECIDE_ACTIVE` `kept.ruled_out` stop is strictly absent
         from `F_dec_bypass` so it never suppresses a bypass-mode refusal;
         collapses to the first branch alone when `E_dec_byp_bypass` or
         `F_dec_bypass` is empty), and
       - **`Allowed_Dec`** (`g_decide == 1 && g_dec_bypass == 0`: entered
         `Decide` with non-bypassed `Decide` crossings): equal to
         `Union_{b in B2(P_dec)} (Allowed_plain((E_enter U B_dec U E_dec_byp_active(b)) |_b) U Union_{(C_df, j) in F_dec_active} Allowed_plain((E_enter U B_dec U E_dec_byp_active_{<= j}(b)) |_{C_df U b}))`
         (evaluating `step = 0` under the exact submode-aware branch
         `b in B2(P_dec)`, collapsing to the `no_conflict` branch when `P_dec`
         is empty and dropping the second term when `F_dec_active` is empty).
         Every emptiness check and every pass-scoped
         **`compatible_with_surviving(guard: ActivationGuard, S)`** check uses
         the exact same unified **`act(guard)`** evaluator (`ctx_active(K)` with
         empty `K = [] => 1` combined with `pass_cond(mode, reach_step)` and
         `negated`):
         - **positive (`guard.negated == false`):** intersects `S` with
           `pass_cond(mode, reach_step)` and tests `ctx_active(guard.contexts)`
           (`true` when `contexts` is empty; `contexts.iter().any(|C| ...)` when
           non-empty—linear in `|K|`, zero Cartesian blowup, losslessly handling
           merged native guards like `{S=a} OR {S=b}` out of `{a, b, c}`!);
         - **negated (`guard.negated == true`):** permitted **strictly on
           `ConflictRow.guard`** with
           **`mode in {GUARD_NON_BYPASSED, GUARD_DECIDE_ACTIVE}` and
           `reach_step == 0`** (rejected by codecs and `room_of` on
           `StagedContext.guard`, `GuardedOrder.guard`, `GuardedConflict.guard`,
           `GUARD_DECIDE_REACHES`, and every other mode!), evaluating
           `1 - ((1 - g_bypass) AND ctx_active(K))` inside its pass:
           - `GUARD_NON_BYPASSED` (`negated = true`) tests
             `(S ∩ Allowed_SC_Bypass)` OR (when `K` is non-empty)
             `(S ∩ (Allowed_SC U Allowed_Dec_Bypass U Allowed_Dec) avoiding EVERY C in K)`;
           - `GUARD_DECIDE_ACTIVE` (`negated = true`) tests
             `(S ∩ Allowed_Dec_Bypass)` OR (when `K` is non-empty)
             `(S ∩ Allowed_Dec avoiding EVERY C in K)` (matching the exact
             native Stage B2 complement `$binary.proxy_off.<k> = 1 - g_proxy`
             with a single component-decomposed exclusion check and zero
             disjunctive blowup!). For `GuardedConflict` witnesses in
             `least_gaps::room`, define both the availability check
             **`witness_compatible_with_surviving(w, S_room, prop_stops, var_counts)`**
             AND its exact corresponding **MILP activation binary `act_wit(w)`**
             matching base `propagated`'s exact round, `across_rows`, and
             whole-assignment `positive_cycle` selection order
             (`keep_off.rs:1943-1971`, `differences.rs:1106-1150`):
         - `w.prop_kind == WITNESS_NONE`: `act_wit(w) = act(w.guard)`;
         - `w.prop_kind == WITNESS_PROP_STUCK` at round `r` (with pass stop list
           `P` = `single_cut_prop_stops` for `GUARD_NON_BYPASSED` or
           `decide_prop_stops` for `GUARD_DECIDE_ACTIVE`): `act_wit(w) == 1` iff
           `act(w.guard) == 1`, NO `(C, t, _, _) in P` with `t < r` holds
           (earlier round stop—stuck OR cycle!), AND NO
           `(C, r, stuck=true, non_room=true) in P` holds (same-round non-room
           stuck conflict strictly preferred by `keep_off.rs:1953`!);
         - `w.prop_kind == WITNESS_PROP_CYCLE` at round `r`: `act_wit(w) == 1`
           iff `act(w.guard) == 1`, NO `(C, t, _, _) in P` with `t < r` holds,
           NO `(C, r, stuck=true, _) in P` holds (same-round stuck conflict
           returning at `keep_off.rs:1943` before `closure(r + 1)` at `1964`!),
           AND **EITHER** (i) NO same-round `(C, r, stuck=false, non_room=true)`
           in `P` holds, **OR** (ii) some `CycleWinPredicate p in w.cycle_wins`
           matches `A`'s exact `Anc(R) U V_exp` cycle-relevant site state
           (`g(p.relevant_state)(A) == 1`) AND **EITHER**
           **`p.always_wins == true`** (matched directly without reading
           `RoundVarCount`!) **OR** (`p.always_wins == false`, reading the
           validated `RoundVarCount` for round `r`!) the exact round-`r`
           materialized variable count
           `N_r(A) = base_vars + sum_t t.count * p_t(A)` satisfies
           `N_r(A) in p.winning_exact` or
           `p.period > 0 && N_r(A) > p.settled_at && (N_r(A) - p.settled_at) % p.period in p.winning_residues`
           (expressed directly as linear/integer constraints over `b[s, alt]`
           via OR-presence binaries `p_t` and
           `N_r(A) = p.settled_at + q * p.period + res`!). Every check
           decomposes by connected components of the symmetry-quotiented
           exclusion hypergraph of `Eligible(graph)` (plus `N_r(A)` coupling
           only when a `CycleWinPredicate` has `always_wins == false`)—avoiding
           Cartesian expansion **across independent components** (`k`
           independent components are solved independently rather than
           multiplied as `2^k`). Because a single connected component with
           `>= 3` alternatives per site and pair exclusions can encode graph
           3-coloring (NP-complete), satisfiability within a connected component
           is **not** claimed polynomial in general: isolated/single-super-node
           components check in `O(|alts|)`, and multi-site connected components
           run an **exact, budgeted Boolean/finite-domain satisfiability check**
           (backtracking with unit propagation or CP-SAT under an explicit
           `Limits` budget slice, returning a three-valued result:
           `Surviving::Some(witness)`, `Surviving::Empty` only when a component
           is proved unsatisfiable, or **`Surviving::BudgetExhausted`**, which
           propagates directly as **`Err(metric::Error::WorkLimit(limited))` /
           `Err(metric::Error::OutOfBudget(limited))`** ->
           `Err(Failed::Metric(error))` (`least_gaps.rs:232`) ->
           **`Stopped::Failed(Failure::WorkLimit { pass, limited, open: None })`**
           (`passes.rs:147-153`, reserving `Room.undetermined` strictly for
           `Unanchored` / `BoxDependent` geometry per `least_gaps.rs:230-231`
           and **never** conflating budget exhaustion with an empty surviving
           set, `NoRoom`, or `Refused`!):
       - **symmetry and joint-structural consistency:** if mirrored sites
         satisfy `S == T` and `{S=b}` is excluded, `S` and `T` share one
         symmetry super-node `{(a, a), (b, b)}`, excluding `{S=b}` leaves only
         `{(a, a)}`, and `compatible_with_surviving({T=b}, S_room)` is
         **`false`**; likewise, if `{S=a}` and `{T=b}` are each individually
         valid but their joint binding `{S=a, T=b}` fails `graph_orders`
         (`E_struct_joint`), `{S=a, T=b}` is excluded from `Eligible(graph)` so
         `compatible_with_surviving({S=a, T=b}, S_room)` is **`false`**—and if a
         witness or row carries
         `ActivationGuard { contexts: [{S=a}], mode: GUARD_DECIDE_ALL }` while
         `S_room` leaves only `(S=a, T=b) in Allowed_SC` (`g_decide == 0`),
         `S_room ∩ (Allowed_Dec_Bypass U Allowed_Dec)` is empty so
         `compatible_with_surviving` is **`false`**—in all three cases, a
         `y`-axis witness or direct guarded `y` row on the inactive or
         ineligible assignment cannot falsely open room search;
       - **stage refusal vs. `NoRoom`:** at any stage with prior surviving set
         `S_prev` (non-empty) and stage-refused subset `R_stage ⊆ S_prev`,
         return **`Stopped::Failed(Refused)`** iff `S_prev \ R_stage` is empty
         (every previously-surviving assignment hit a non-preempted refusal);
         return `NoRoom` iff the post-stage surviving set `S_next` is empty
         while at least one assignment in `S_prev` failed with a non-refusal
         (`ConstraintError` or pre-discovery conflict);
       - **shared `decode_guarded_crossings` decoder & cross-component isolation
         in `Added`:** **`Allowed`**, **`needed_room`'s `built`
         (`passes.rs:1482`)**, and **`room_of` (`passes.rs:970`)** all call one
         shared **`decode_guarded_crossings`** helper over `GuardedCrossings`
         (so assignment membership in `Allowed` and the rebuilt `Added` rows in
         `needed_room` and `room_of` are guaranteed identical by construction!).
         Given `GuardedCrossings`:
         1. record `g(C_ex) == 0` for every `C_ex in excluded` (and every
            `C_bad in E_struct_joint`);
         2. define `$binary.sc_bypass` (`g_sc_bypass`), `$binary.sc_reaches.<k>`
            (for every `k >= 1` referenced by `bypassable_excluded` or any
            serialized `GUARD_SC_REACHES` guard), **`$binary.sc_prop_take.<r>`
            for every round `r` referenced by any `B2_PROP_TAKE` entry in
            `bypassable_excluded`—even when `single_cut_prop_stops` (`P_sc`) is
            empty!** (`g_sc_prop_take(r) == 1` iff `g_sc_bypass == 0`, no
            `(C_s, t, stuck=true) in P_sc` with `t <= r` holds, and no
            `(C_c, t, stuck=false) in P_sc` with `t < r` holds; collapsing
            cleanly to **`1 - g_sc_bypass`** whenever no stop in `P_sc`
            precedes/matches `r`, including when `P_sc` is empty!), and
            **`$binary.sc_ko_conflict` whenever referenced by any
            `B2_NO_KO_CONFLICT` or `B2_ON_KO_CONFLICT` entry in
            `bypassable_excluded`—even when `P_sc` is empty!**
            (`g_sc_ko_conflict == 1` iff `g_sc_bypass == 0` and any
            `(C, _, _) in P_sc` holds; collapsing cleanly to constant **`0`**
            when `P_sc` is empty!);
         3. emit every `(G_b, k, b2_mode, prop_round) in bypassable_excluded` as
            **`g_sc_reaches(k) + g(G_b.context) <= 1`** for `k >= 1`, and for
            `k = 0`: `g(G_b.context) <= g_sc_bypass` (`B2_ALL`),
            **`g_sc_prop_take(r) + g(G_b.context) <= 1`** (`B2_PROP_TAKE(r)`—
            collapsing to `g(G_b.context) <= g_sc_bypass` when `P_sc` is empty),
            `(1 - g_sc_ko_conflict) + g(G_b.context) <= 1 + g_sc_bypass`
            (`B2_NO_KO_CONFLICT`—collapsing to `g(G_b.context) <= g_sc_bypass`
            when `P_sc` is empty), or
            `g_sc_ko_conflict + g(G_b.context) <= 1 + g_sc_bypass`
            (`B2_ON_KO_CONFLICT`—trivially satisfied when `P_sc` is empty), and
            every non-bypassed `SingleCut`-stopped-only exclusion
            `C_s in E_sc_only` as **`g(C_s) <= g_sc_bypass + g_decide`**;
         4. define `$binary.decide_entry` (`g_decide`), record
            **`g_decide + g(C_d) <= 1`** for every `C_d in decide_excluded`,
            define `$binary.dec_bypass` (`g_dec_bypass`),
            `$binary.dec_reaches.<k>` (for every `k >= 1` referenced by
            `decide_bypassable_excluded` or any serialized
            `GUARD_DECIDE_REACHES` guard, testing `1 - act(G_df)` for each
            `(G_df, j) in F_dec` with `j < k`!), **`$binary.dec_prop_take.<r>`
            for every round `r` referenced by any `B2_PROP_TAKE` entry in
            `decide_bypassable_excluded`—even when `decide_prop_stops` (`P_dec`)
            is empty!** (`g_dec_prop_take(r) == 1` iff
            `g_decide == 1 && g_dec_bypass == 0`, no
            `(C_s, t, stuck=true) in P_dec` with `t <= r` holds, and no
            `(C_c, t, stuck=false) in P_dec` with `t < r` holds; collapsing
            cleanly to **`g_decide AND (1 - g_dec_bypass)`** whenever no stop in
            `P_dec` precedes/matches `r`, including when `P_dec` is empty!), and
            **`$binary.dec_ko_conflict` whenever referenced by any
            `B2_NO_KO_CONFLICT` or `B2_ON_KO_CONFLICT` entry in
            `decide_bypassable_excluded`—even when `P_dec` is empty!**
            (`g_dec_ko_conflict == 1` iff `g_decide == 1 && g_dec_bypass == 0`
            and any `(C, _, _) in P_dec` holds; collapsing cleanly to constant
            **`0`** when `P_dec` is empty!);
         5. emit every
            `(G_db, k, b2_mode, prop_round) in decide_bypassable_excluded` as
            **`g_dec_reaches(k) + act(G_db) <= 1`** for `k >= 1`, and for
            `k = 0` (`G_db.mode = GUARD_DECIDE_ACTIVE`): **`act(G_db) == 0`**
            (`B2_ALL`, equivalently
            `g_decide + g(G_db.context) <= 1 + g_dec_bypass`),
            **`g_dec_prop_take(r) + act(G_db) <= 1`** (`B2_PROP_TAKE(r)`),
            `act(G_db) <= g_dec_ko_conflict` (`B2_NO_KO_CONFLICT`), or
            `g_dec_ko_conflict + act(G_db) <= 1` (`B2_ON_KO_CONFLICT`). Thus if
            `{S=a}` causes a `SingleCut` pre-`keep_off` cycle (`B_sc = [{S=a}]`)
            and `{T=b}` causes a Stage B2 off-grid refusal
            (`E_sc_byp = [(GUARD_ALL:{T=b}, 0, B2_ALL)]`), `(S=a, T=b)` has
            `g_sc_bypass == 1` and survives in `Allowed_SC_Bypass` with zero
            crossings, whereas `(S=b, T=b)` has `g_sc_bypass == 0` and is
            forbidden by `g({T=b}) <= g_sc_bypass` across `Constraints::freed`
            replay; if `{S=a}` gets `stuck` at round `r` (`P_sc` / `P_dec`) and
            `{T=b}` has `B2_PROP_TAKE(r)`, **both** `Allowed` and the rebuilt
            `needed_room`/`room_of` rows via `decode_guarded_crossings` admit
            `(S=a, T=b)` (`g_*_prop_take(r) == 0`) while excluding `(S=b, T=b)`;
            and if `{S=a}` passes `SingleCut` and hits a `Decide`-only
            pre-`keep_off` cycle (`B_dec = [{S=a}]`), `{T=b}` has a
            `GUARD_DECIDE_ACTIVE` `kept.ruled_out` stop at `step = 1`, and
            `(S=a, T=b)` refuses in `array_rule::read` at `step = 2` before its
            first proximity query, `act(GUARD_DECIDE_ACTIVE:{T=b}) == 0` on
            `(S=a, T=b)`, so `g_dec_reaches(2) == 1` and **both**
            `Allowed_Dec_Bypass` and the replay MILP row
            `g_dec_reaches(2) + act(G_db) <= 1` reject `(S=a, T=b)` while
            admitting `(S=b, T=b)` in `Allowed_Dec` (where `kept.ruled_out` IS
            active and preempts step 2!).
     - **`needed_room` and full `!dry` `Decide` failure serialization
       (`passes.rs:412, 1134, 1283-1346, 1377, 1381, 1411, 1432, 1482`,
       `keep_off.rs:824-870, 2579, 3150`, `graph_rows.rs:480-701`,
       `assembly.rs:456, 465, 594-637, 1064-1069, 1379-1479, 1513, 2638, 2662, 2674, 2702, 2729`,
       `realization.rs:281`):** `discovery_crossings` (`passes.rs:1410`, using
       build-only `deciding(..., false, true)`) and full `!dry` `Decide` failure
       packaging (`passes.rs:412`, supplying
       `ConstraintFailure.guarded_crossings` to `room_of`) both produce
       `Option<GuardedCrossings>`
       (`GuardedCrossings { excluded, single_cut_bypassed, bypassable_excluded, single_cut_stopped, decide_excluded, decide_bypassed, decide_bypassable_excluded, decide_stopped, crossings }`,
       with `crossings_failed` at `passes.rs:1381` forwarding it verbatim—
       including `Some` with `crossings = []`!) using factored
       `$binary.sc_bypass` (`g_sc_bypass`), `$binary.sc_reaches.<k>`,
       `$binary.decide_entry` (`g_decide`), `$binary.dec_bypass`
       (`g_dec_bypass`), and `$binary.dec_reaches.<k>` predicates
       (`O(|B_sc| + |F_sc| + |B_dec| + |F_dec|)` rows, never enumerating `2^k`
       conjunctions):
       - **`choices_of` complete full-constraint outcome factoring
         (`passes.rs:1283-1346`, `graph_rows.rs:480-701`,
         `assembly.rs:465, 597-601, 1064-1069, 1387-1430, 1513, 2638, 2662, 2674, 2702, 2729`,
         `realization.rs:281`, `keep_off.rs:824-870, 2579, 3150`,
         `open_orders.rs:1083, 1240, 1738`):** `choices_of` returns its
         surviving `choices` together with pre-discovery outcomes
         (`E_sc_refused`, `E_sc_pre`), `SingleCut`-only Stage B1 pre-`keep_off`
         bypass cycles (`B_sc = single_cut_bypassed = K_pre_ko_cycle`),
         monotone-`step`-ordered bypassable refusals/exclusions
         (`E_sc_byp = bypassable_excluded`), `single_cut_crossings`, **ordered
         non-bypassed post-discovery `SingleCut` failure clauses
         `F_sc = single_cut_stopped`**, and post-solve `realized`/`via_choices`
         non-recoverable failures (`E_post_solve_refused`) derived from the
         **full `choices_of` covering-component graph**—the transitive closure
         over **ALL FOUR** dependency layers (ignoring `$zero`):
         1. *Solve & eligibility dependencies:* all `SingleCut`
            `constraints.edges`, `constraints.sums` (including shared MP.10
            gate-area `budgets` at `keep_off.rs:3150`, shared `SameMetal`
            `equal_statements` at `keep_off.rs:2579`, `one_of` choice rows,
            `open_orders` rows, `row_places`/`stated_alike`, and
            `access_bounds`), and `Eligible(graph)` symmetry (`Correspondence`)
            / structural (`E_struct_joint`) edges;
         2. *`realization::filled` dependencies (`realization.rs:157-201`):* any
            two sites touching the same `(net, layer)` (covering `native_joins`,
            `native_notches`, `native_ends`, `joined_gaps`, `proofs::held`,
            `CopperGroup`s, and shared `FirstPass.drawn` metal);
         3. *`via_choices` & `array_rule` interaction dependencies (matching the
            Option A/B interaction graph at `via_choices.rs:363-485, 852`):* any
            two sites reachable to the same conductor root in `room_targets`
            (through `segments`, `Via.on`, `accesses`, `CopperGroup`s, or
            **fixed `$native` metal pieces** on any layer of a shared net!),
            sharing a `Correspondence` / `mirror_groups` / `crossing_groups` /
            `access.envelope` / `coupled_groups` relation, sharing `stated_vias`
            or `cut_choices` rules, or belonging to the same `array_rule`
            interaction component—so two vias on separate coordinate components
            that connect the same fixed `$native` metal pieces are guaranteed to
            be covered jointly in ONE component `K`; AND
         4. *Reference-bearing `Graph` and `Request` records
            (`graph.proto:21-36`, `lowering.proto:42-73`,
            `proofs.rs:213-271, 1031-1130`):* any reference-bearing record
            (`orders`, `exports`, `correspondences`, `accesses`, `spacings`,
            `widths`, `same_metals`, `withins`, `distances`, `copper_groups`,
            and `request.stated` statements) linking multiple routing items or
            placed objects—ensuring **zero** reference-bearing records straddle
            two distinct covering components `K_1 != K_2`! Match
            `assembly.rs:2630-2748`, `graph_rows.rs:480-701`, and
            `passes.rs:1283-1346`'s exact return-site order:
         5. **Pre-discovery failures and refusals (returned through
            `discovery(...)?` at `assembly.rs:2638` *before* the
            `Some(crossings)` wrapper at `assembly.rs:2741`):**
            - Stage A (`reading::read` at `assembly.rs:2601` ->
              `reading::rows_held` at `2603` -> ordered
              `graph_footprints::assembled` at `2604-2620`, including
              `graph_rows::graph_orders`, `graph_rows::correspondences` at
              `graph_rows.rs:1067-1094` `Held::ReflectionGrid`, access names at
              `graph_footprints.rs:3166`, and `proofs::native_joints` at `3384`
              -> ordered `row_places::discovered` at `assembly.rs:405-410`):
              record Stage A `ConstraintError`s (`E_sc_pre`, `excluded`) and
              Stage A `Refused` (`E_sc_refused_A`, `excluded`) with monotone
              Stage A return-site ordinals `s_A0 < s_A1 < ...` so an earlier
              Stage A `ConstraintError` (such as `Held::ReflectionGrid` at
              `graph_rows.rs:1067`) strictly preempts a later Stage A `Refused`
              (such as `row_places::discovered` at `assembly.rs:405-410`) in the
              refusal vs. `NoRoom` check;
            - **Stage B0 gate setup (`keep_off.rs:824-853`: `waivers_checked`,
              `stated_gates`, `intent_gates`, running only on assignments
              avoiding Stage A `E_sc_pre` and `E_sc_refused_A`—so a Stage A
              `ConstraintError` preempts Stage B0 refusals in the refusal vs.
              `NoRoom` check, while Stage B0 is NEVER bypassed by `B_sc`!):**
              `Refused` (including malformed `same_metal` statements!) ->
              `E_sc_refused_B0` (`excluded`); if `gates.is_empty()`
              (`keep_off.rs:851`), Stage B returns `Ok(KeptOff::default())`
              without querying differences;
            - Stage B1 pre-`keep_off` difference cycles (`keep_off.rs:859`,
              running only when `!gates.is_empty()` and Stage A/B0 succeeded):
              `Err(Error::Constraint)` -> **`B_sc = single_cut_bypassed`**
              (bypassing Stage B2 refusals with empty crossings and later caught
              at `open_orders.rs:1240`!), while any non-`Constraint` error at
              `keep_off.rs:869` goes to `E_sc_refused_B0` (`excluded`, NOT
              bypassed);
            - Stage B2 `kept_off` (`keep_off.rs:673, 736, 871+, 1805, 1827`,
              `constraints.rs:859, 891, 921`, active only when
              `!gates.is_empty()` and `g_sc_bypass == 0`): **every** direct
              Stage B2 failure (`on_grid`, `crossed_on_grid`, `relative`,
              `add_wide` at `673`, `kept_rows` at `736`,
              `stated_choices`/`one_of` at `1805, 1827` and
              `constraints.rs:859, 891, 921`—evaluated under
              `g_ko_conflict == 0` vs. `1` where `left`
              applies—`equal_statements`, `budgets`, and `covered`, including
              `C = empty`!) is `Error::Refused` (never `Error::Constraint`!) and
              exits `kept_off` at `assembly.rs:434` *before* `assembly.rs:2662`
              consumes `kept.ruled_out` -> **`E_sc_byp_refused_0`
              (`bypassable_excluded` at `step = 0`, `guard.mode = GUARD_ALL`)**
              so `Allowed_SC_Bypass` stays untouched while strictly preempting
              `kept.ruled_out` (`step = 1`);
            - **`row_places::rows_in_solve` (`assembly.rs:465`)** executes
              inside `discovery(...)?` *before* `assembly.rs:2638` (for both
              `g_sc_bypass == 0` and `g_sc_bypass == 1`): its `ConstraintError`
              goes into **`E_sc_pre` (`excluded`)** and its `Refused` goes into
              **`E_sc_refused` (`excluded`)**—**NOT** into `F_sc`!
         6. **Pre-solve post-discovery failures and refusals inside `attempt`
            (`assembly.rs:2662, 2674, 597-601, 1064-1069, 1387-1430`,
            `graph_rows.rs:480-701`,
            `open_orders.rs:401, 931-1010, 1083, 1240, 1725, 1738`, where
            `ConstraintError` receives `Some(crossed)` at `assembly.rs:2741`
            while `Refused` exits via `crossings_failed` at `passes.rs:1384`):**
            on non-bypassed assignments (`g_sc_bypass == 0`, avoiding `E_sc` and
            Stage B2 `E_sc_byp`), walk every return site in **exact source
            execution order**, assigning strictly increasing monotone
            `step >= 1` ordinals whenever a `ConstraintError` (`F_sc`) and a
            `Refused` (`E_sc_byp`) alternate **before** running the two-phase
            dry-solve loop:
            - **`kept.ruled_out` (`assembly.rs:2662`):** `ConstraintError` ->
              `F_sc`;
            - **`orders_opened` (`assembly.rs:2674`, nested walk in exact source
              order):** (a) `open_orders.rs:1240` `check_differences()?`
              `ConstraintError` -> `F_sc`, (b) candidate discovery
              `gap_of`/`offer` (`1245-1309`, including `candidate_wide_space` at
              `1083`) `Refused` -> `E_sc_byp`, (c) `open_orders` completion walk
              (`931-1010`, in sorted `forced` then sorted `pairs` order):
              interleaving `differences(order)?` (`932, 951, 985`) `Refused` ->
              `E_sc_byp`, `first_ruled_out`/`distance`/`explaining`
              (`933, 934, 952, 961, 992`) `ConstraintError` -> `F_sc` (with
              `1738-1739` attaching `forced`), and `add` (`938, 985`) `Refused`
              -> `E_sc_byp`, and (d) `held_open` (`1725`, `401`) `state_held`
              (`432-433`, `order_differences`/`add`) `Refused` -> `E_sc_byp`
              (`opened.rows` is empty in `dry` `SingleCut`);
            - **`row_places::later` (`assembly.rs:1387`,
              `row_places.rs:616-633, 690, 792-808, 904-1030`,
              `constraints.rs:2291`):** walk in exact source order: (a)
              `stated_gaps` (`631, 800`, `dry = true` skips gap pinning/floors
              only where applicable; any `add` overflow `Refused` -> `E_sc_byp`,
              without checking cycles), (b) when `!placed.frames.is_empty()`,
              **`frames_apart` (`806, 904-1030`)** in
              `(k in 1..frames.len(), i in 0..k)` order—where
              **`constraints.between(&a, &b)?` (`925`)** invokes global
              `check_differences()` (`constraints.rs:2291`), immediately
              exposing any pre-existing cycle in `constraints.edges` as
              `ConstraintError` -> **`F_sc`** *before* `nearer` 64-bit (`934`),
              `readable` (`940`), `within_reach` (`942`), or `facing` `Rules`
              (`951`) `Refused` -> `E_sc_byp`, and *before* `bounds_by_option`
              reads the first access; then for each facing pair `f`,
              `constraints.between(&d.before, &d.after)?` (`965`)
              `ConstraintError` -> `F_sc` and `add`/`one_of` (`978, 981`)
              `Refused` -> `E_sc_byp`, and (c) `stepped_limits` (`632, 807`,
              `690`/`one_of`) `Refused` -> `E_sc_byp`;
            - **Ordered `bounds_by_option` fixed-access walk
              (`assembly.rs:597-598, 1400`, `graph_rows.rs:480-701`):** visit
              each fixed access `a_1, a_2, ...` in **`lanes.graph.accesses`
              order**, completing `a_i`'s `access_lane` -> `lane_metal` ->
              `lane_bounds` before advancing to `a_{i+1}`:
              - `access_lane` structural checks (`530-572`): `Refused` ->
                `E_sc_byp` (before any difference query for `a_i`!);
              - `access_lane` envelope `proofs.distance` (`574-581`): cycle
                `ConstraintError` -> `F_sc`, mismatch `Refused` -> `E_sc_byp`;
              - `lane_metal` (`596-701`, in `drawn` order): `unjoinable` (`630`)
                `Refused` -> `E_sc_byp` before `638`, then
                `if !feet.is_empty() { proofs.check_differences()?; }` (`638`) /
                `separated` (`676`) `ConstraintError` -> `F_sc` (only when
                `!feet.is_empty()`!), `spacing`/`wide_space`/`Error::Geometry`
                obstruction (`657, 660, 693`) `Refused` -> `E_sc_byp`;
              - `lane_bounds` (`491`): `Refused` -> `E_sc_byp`. Thus an earlier
                access `a_1` refusing at `access_lane` or `lane_metal` (with
                `feet.is_empty()` or at `unjoinable` `630`) receives a strictly
                smaller `step` than a later access `a_2`'s
                `check_differences()?` cycle query (`a_1`'s refusal wins!),
                whereas an earlier `a_1` cycle query receives a strictly smaller
                `step` than `a_2`'s refusal (`a_1`'s cycle wins!);
            - **Fixed-edge insertion (`assembly.rs:599-601`, strictly BEFORE
              `held_sides` and `choose_cuts`!):**
              `add(&mut assembled.constraints, e)?` can refuse an out-of-range
              difference (`Refused` -> `E_sc_byp` at step `s_add_ref`), and
              defines the global factored cycle predicate `g_fixed_cycle`
              (`K_fixed_cycle`) while leaving cycle detection on those newly
              inserted fixed edges to the next actual difference query (never
              synthesizing a premature `ConstraintError` at `599-601`!);
            - **`held_sides` (`assembly.rs:1408`):** `Refused` -> `E_sc_byp` and
              difference-query `ConstraintError` (intersecting `act(G_query)`
              with `g_fixed_cycle` even in unrelated components!) -> `F_sc` (at
              steps `> s_add_ref`);
            - **`choose_cuts` (`assembly.rs:1421`):** `Refused` -> `E_sc_byp`
              and difference-query `ConstraintError` (intersecting
              `act(G_query)` with `g_fixed_cycle`!) -> `F_sc`;
            - **`row_places::span_held` (`assembly.rs:1067-1069`,
              `row_places.rs:596-608`, strictly BEFORE final
              `check_differences()` and the first CP-SAT optimization!):**
              single-frame or non-`one_stack` `Refused` -> `E_sc_byp` at step
              **`s_span_held < s_pre_solve_diff < s_oversized < s_solve`**
              (preempted by any earlier `F_sc` conflict, NOT preempted by
              `s_pre_solve_diff` or dry-solve infeasibility at `s_solve`!);
            - **Final `Constraints::check_differences()?`
              (`constraints.rs:1211, 2085`, at `s_pre_solve_diff`, strictly
              BEFORE native `RowsOf` validation at `s_oversized`!):** catches
              any remaining unqueried difference cycle (such as `K_fixed_cycle`
              from `assembly.rs:599-601`, or late edges from
              `held_sides`/`choose_cuts`) as `ConstraintError` -> **`F_sc`** at
              `s_pre_solve_diff`, strictly preempting `E_oversized` (so a branch
              having both a late fixed-edge cycle and an oversized MP.10 row
              stops with `ConstraintError` rather than `Error::Fault`, matching
              base Ledare!);
            - **Pre-submission branch-local `MostActivity` overflow
              `E_oversized` (`cpsat.cc:195-232`, at `s_oversized`, strictly
              after `s_pre_solve_diff` and before `s_solve`):** `Fault` refusal
              -> `E_sc_byp`. All pre-solve refusals
              (`E_pre_solve_refused ⊆ E_sc_byp`, `step >= 1`, including
              `E_oversized`) stay strictly outside `W_K` and outside Phase 2
              cores `F_sc`.
         7. **Complete two-phase `choices_of` covering of every remaining
            non-bypassed assignment (`assembly.rs:1513, 2325-2344, 2702`,
            `realization.rs:157-201, 281`, `passes.rs:145, 1292-1346`,
            `metric.rs:1317-1345`):** within each full `choices_of` covering
            component `K` (sites `V_K`, closed under solve rows, eligibility,
            `realization::filled`, and `via_choices` / `$native`-piece conductor
            roots above; remaining non-bypassed assignments `S_K'` avoiding
            `E_sc`, `B_sc`, **`E_sc_byp_enter`**—the exact submode-aware
            evaluator omitting `B2_ON_KO_CONFLICT` since `g_sc_ko_conflict == 0`
            on every assignment past `kept.ruled_out`, while including all
            active `step = 0` refusals, `E_pre_solve_refused`, and
            `E_oversized`—and pre-solve `F_sc`), a mere feasibility solve is
            insufficient because a satisfiable dry point can return
            **`Error::Unanchored(names)`** in solve 1 or locked solve 2 before
            `realized` runs, OR can be **refused after the dry solve**—either
            during `realized` (`realization.rs:281` returning `Error::Layout`
            when moved native metal no longer covers an access window) OR after
            `Realized::Dried` inside **`choices_of`** during
            **`via_choices::room_targets` (`passes.rs:1297`), `stated_vias`
            (`passes.rs:1299`), or `cut_choices` (`passes.rs:1322`)**—and a
            single solve can miss an infeasible combination such as `{S=a, T=b}`
            at 0.6% + 0.6% MP.10. Partition `S_K'` completely into **four**
            disjoint buckets: **completed-`choices_of` witnesses `W_K`**,
            satisfiable **`Unanchored` assignments `E_unanchored`** (not UNSAT
            and never sent to Phase 2!), post-solve refusals
            **`E_post_solve_refused`**, and **assumption-proven failure clauses
            `F_solve ⊆ F_sc`** (at final step
            `s_solve > s_oversized > s_pre_solve_diff > s_span_held`):
            - *Phase 1 (enumerate assignment-stable completed `choices_of`,
              `Unanchored`, and post-solve-refused outcomes across both dry
              solves, `assembly.rs:1146-1188, 1507-1523, 2325-2344`,
              `realization.rs:157-201`):*\* while `K`'s dry `SingleCut` solve
              (using `SingleCut`'s actual row-span / objective and tie-breaks,
              ordering site choice binaries ahead of `order_ties` /
              `row_ties`)—with temporary Phase 1 blocking clauses
              `{ not A : A in W_K U E_unanchored U E_post_solve_refused } U { g(C_fp) == 0 : C_fp in F_solve }`—is
              **satisfiable** (either `Ok(point)` or
              `Err(Error::Unanchored(names))` carrying `solved.point` via an
              internal solver entry `solve_with_unanchored_point` over
              `cpsat.cc:960-965` and `metric.rs:1283-1345`;
              `Error::WorkLimit`/`Error::OutOfBudget` aborts immediately with
              `Stopped::Failed(Failure::WorkLimit)`):
              - **Handle `Unanchored` from solve 1 or locked solve 2 as an
                explicit typed terminal state:** if solve 1 returns
                `Error::Unanchored(names)` with `solved.point`, extract
                `A_K = sites(solved.point)` (confirming on fixed `A_K` if site
                binaries tied in solve 1), record `(A_K, names)` in
                **`E_unanchored`** (NOT `W_K`, NOT `E_post_solve_refused`, NOT
                `F_solve`), add temporary Phase 1 blocker `not A_K`, and
                continue Phase 1 so succeeding or recoverable-conflict siblings
                are still found! Otherwise, **lock the site assignment across
                both dry solves:** when solve 1 (`assembly.rs:1151`,
                `constraints.decide(..., /*whole=*/false)`) succeeds, extract
                **`A_K = sites(solve_1_point)`** directly from solve 1's
                solution and **pin `b[s, A_K[s]] == 1` for every `s in V_K`
                right alongside `free_rows` and `own_variables` in
                `constraints.release(&[], &[], &held)`
                (`assembly.rs:1175-1186`)** before running solve 2
                (`assembly.rs:1514`, `constraints.solve()`)! Thus solve 2 can
                **never** switch to a different alternative at `A_K`'s pinned
                row offsets (and if solve 1's fast path `Chosen::Options` at
                `assembly.rs:1083` skipped solve 1 with no row pinning, solve 2
                is the sole dry solve so `A_K = sites(solve_2_point)` directly).
                If locked solve 2 returns `Error::Unanchored(names)`, record
                `(A_K, names)` in **`E_unanchored`**, add temporary Phase 1
                blocker `not A_K`, and continue Phase 1! Both solves therefore
                establish the **exact same assignment `A_K`** at `A_K`'s own
                optimal row offsets (confirming on fixed `A_K` before recording
                in `E_post_solve_refused` if site binaries tied with
                `row_ties`);
              - **Build an assignment-filtered view with shared native-shape /
                joint / `held_rows` projection and rebuilt derived run & alias
                state before `realized`, `first_pass`, and `via_choices`
                (`reading.rs:101-131, 204`,
                `realization.rs:157-201, 528-585, 753-785`,
                `assembly.rs:2150-2207, 2238-2251, 2325-2344`,
                `graph_footprints.rs:375, 3384`, `passes.rs:1292-1346`):**
                before invoking `realized` (`assembly.rs:2702`), `first_pass`
                (`assembly.rs:2325`), and
                `via_choices::{room_targets, stated_vias, mirror_groups, coupled_groups, cut_choices, free_axis}`
                (`passes.rs:1292-1339`) on `A_K`'s locked solve-2 point,
                construct
                **`filter_for_assignment(request, read, held_rows, assembled, A_K)`**
                (sharing the same projection logic as `materialize`):
                1. **reference-closed projection of ALL `Graph` and `Request`
                   records consumed by `reading::read` / `proofs::checked`
                   (`graph.proto:21-36`, `lowering.proto:42-73`,
                   `proofs.rs:213-271, 1031-1130`, `reading.rs:188-245`):**
                   project **every** `Graph` field—`nodes`, `segments`,
                   `orders`, `exports`, `correspondences`, `accesses`,
                   `spacings`, `widths`, `same_metals`, **`withins`**,
                   **`distances`**, and `copper_groups` (dropping `sites` and
                   `head_pairs`)—AND **every** reference-bearing `Request`
                   field—`stated`, `cuts`, `no_end_pads`, **`pins`** (retaining
                   every pin referenced by any retained `Pin` node in
                   `graph_A.nodes`), **`objects`** (retaining every placed
                   `Object` referenced by any retained `Within`, `order`,
                   `spacing`, `access`, `correspondence`, or `stated` statement,
                   preserving `Some`/`None` presence), **`parts`** (filtered to
                   retained members), **AND `request.placed.shapes` via one
                   shared native-shape index selection `kept_shape_indices`**
                   selecting every native shape whose net, layer, access, pin,
                   or `$native` conductor root belongs to `K`'s connected
                   partition!—strictly to the closed element set owned by
                   `(s, A_K[s])` for `s in V_K` PLUS the unconditional elements
                   belonging to `K`'s connected partition (omitting every record
                   and element belonging to `K' != K`, which is guaranteed
                   reference-disjoint by layer 4 of the covering-component
                   partition—so e.g. a local `Within`, `Distance`, `Export`, or
                   `Width` wholly inside `K_2` is projected out cleanly along
                   with `K_2`'s via and placed object and NEVER triggers
                   `withins_checked` at `proofs.rs:1031` or `distances_checked`
                   at `1117` when rebuilding `Read` for `K_1`, while site-free
                   unconditional partitions are checked once unconditionally!);
                2. **rebuild derived `Read` state from that projected
                   `(request_A, graph_A)`** (specifically `read_A.base_shapes`
                   from projected `request_A.placed.shapes` at `reading.rs:204`,
                   `read_A.nodes`, `read_A.nets`, **`read_A.runs`**,
                   **`read_A.alias`**, **`read_A.continued`**, `terminals`,
                   `objects`, `incident`, `joined`, `landings`, `boundaries`,
                   `reaching`, `joints`, and `tracks` via `reading::read` / the
                   exact `reading` run-alias-continued builders,
                   `reading.rs:101-131, 204`, `assembly.rs:2240-2248`)—never
                   passing stale joint `read.runs`, `read.alias`, or
                   `read.continued` into `filled_and_proven` (because
                   `native_ends` at `realization.rs:528-585` iterates
                   `given.runs` and `given.alias_of` while `proofs::held` /
                   `one.is_one` at `realization.rs:184, 198` read
                   `given.continued`), and never leaving `request.placed.shapes`
                   unprojected while filtering `assembled.joints` (because
                   `joined_gaps` at `realization.rs:754-759` asserts
                   `given.base_shapes.len() == given.joints.len()` and zips them
                   by index!);
                3. filter `assembled.footprints` (remapping any
                   boundary-changing run footprint's `owner` / `joins` to
                   `read_A.runs`'s canonical `run[0].name`) and
                   `assembled.pad_sets`, **recompute
                   `assembled_A.joints = proofs::native_joints(tech, &graph_A, &read_A.terminals, &assembled_A.footprints, &read_A.base_shapes)?`
                   and
                   `assembled_A.object_joints = proofs::object_joints(&graph_A, &read_A.terminals, &read_A.base_shapes, &read_A.objects)`**
                   on that exact projected `read_A.base_shapes` and
                   `assembled_A.footprints` (`graph_footprints.rs:375, 3384`,
                   guaranteeing
                   `read_A.base_shapes.len() == assembled_A.joints.len()` with
                   exact 1-to-1 positional index alignment and zero stale joint
                   tokens from inactive alternatives or other components!),
                   **project `held_rows_A`** alongside `read_A` (retaining
                   `shape_frames`, `shape_rows`, `shape_tops` for projected
                   `read_A.base_shapes`, `pin_frames`/`pin_rows` for
                   `read_A.terminals`, `object_frames`/`object_rows` for
                   `read_A.objects`, and restricting `free_rows`/`rows_at` to
                   the moving row/frame variables referenced by those projected
                   maps or `assembled_A.footprints`), and strip ONLY inactive
                   private variables from `coordinates` while **explicitly
                   retaining every row and frame coordinate in
                   `held_rows_A.free_rows`** (plus every coordinate referenced
                   by `assembled_A.footprints`) so `moved_with_rows`
                   (`assembly.rs:2150-2207`) never panics on a missing row/frame
                   coordinate at `2158` and moves every projected native shape,
                   terminal, and object identically to the full graph—ensuring
                   `realization::filled` (`native_notches` over `graph.accesses`
                   at `realization.rs:164`, `native_ends` at `528`, and
                   `joined_gaps` at `753`), `first_pass` (`FirstPass.drawn` at
                   `assembly.rs:2330`), and `via_choices` (`graph.nodes` at
                   `passes.rs:1293`, with validated `CopperGroup` connectivity
                   unioned in `room_targets` below!) see ONLY `A_K`'s exact
                   materialized sub-graph, rebuilt runs/aliases/continuations,
                   and footprints (zero inactive access refusals attributed to
                   `A_K`, zero stale-run fills, and zero cut-census
                   contamination!);
              - run filtered **`realized` (`assembly.rs:2702`,
                `realization.rs:157, 281`)** on `A_K`'s locked solve-2 point,
                and on `Ok(Realized::Dried(first))` run filtered
                **`via_choices::room_targets`, `stated_vias`, and `cut_choices`
                (`passes.rs:1296-1324`)**:
              - if `realized` returns `Ok(Realized::Dried(..))` **AND**
                `room_targets`, `stated_vias`, and `cut_choices` all return
                **`Ok`**: add `A_K` to **`W_K`** (`choices_of` `Succeeded`,
                eligible to enter `Decide`);
              - if either filtered `realized` (`realization.rs:281`) OR filtered
                `room_targets`/`stated_vias`/`cut_choices`
                (`passes.rs:1297, 1299, 1322`) returns a non-recoverable
                `assembly::Error` (`Error::Layout` / `Error::Geometry` /
                `Error::Rules` / `Error::Cell` / `Error::Metric`): record `A_K`
                (or its minimal offending site context) **together with its
                original typed `assembly::Error`** in **`E_post_solve_refused`**
                (**NOT `W_K` and NOT `F_solve`**!; preserving the exact error
                variant—including `Error::Rules` ->
                `Failure::Invalid { TechError }` at `passes.rs:82` and
                `Error::Cell` -> `Failure::Invalid { CellError }` at
                `passes.rs:170`, rather than flattening to `Refused`!; because
                both `E_unanchored` and `E_post_solve_refused` occur iff
                `g_sc_bypass == 0` and NO `F_sc` holds—i.e. **iff
                `g_decide == 1`**—every entry in
                **`E_unanchored U E_post_solve_refused`** is placed in
                **`decide_excluded`**, leaving `Allowed_SC_Bypass` and
                `Allowed_SC` completely untouched while blocking both
                `Allowed_Dec` and `Allowed_Dec_Bypass`!);
              - (if a single full `choices_of` covering component exceeds a
                finite covering budget, return
                `Stopped::Failed(Failure::WorkLimit)` or reject coupling under
                Option A rather than silently leaving an assignment
                unclassified);
            - *Phase 2 (traced held-literal deletion minimization with clean
              background fixed, `trace.proto:233, 278`, `replay.rs:490`,
              `cpsat.cc:1184`, `metric.rs:1469`):* each Phase 1 iteration (with
              its active blocking rows `{ not A }`), each locked solve 2 (with
              `b[s, A_K[s]] == 1` pinned alongside `free_rows`), each
              fixed-`A_K` confirmation solve, and each Phase 2 verification /
              deletion trial is recorded as a **self-contained traced
              `trace::Model` + `trace::Solve` sequence** (zero untraced
              assumptions, 100% replayable by `replay::replayed` at
              `replay.rs:490` with zero changes to `trace::Solve` or
              `replay.rs`!). **Never** use base `conflict_of()` / `Narrow`
              (`cpsat.cc:1184`, `metric.rs:1469`) to minimize held literals:
              base `Narrow` deletes background rows as well as held rows (so on
              clean rows `s == 0, s + t <= 1` with `A_K = {s=1, t=1}`,
              `{s==1, t==1, s+t<=1}` is an irreducible row core even though the
              clean background already fails under `s == 1` alone!) AND
              `conflict_of()` can return `Ok(Conflict)` with `stopped` set
              instead of failing on a limit. Instead, once the blocked Phase 1
              model is infeasible, **explicitly remove all temporary Phase 1
              witness-blocking, unanchored, and post-solve refusal clauses
              (`W_K`, `E_unanchored`, `E_post_solve_refused`) from the clean
              model `M_clean`** (none of `E_pre_solve_refused`— already outside
              `S_K'`—`E_unanchored`, or `E_post_solve_refused` enters the Phase
              2 worklist!). Then, while any unclassified assignment
              `A_K in S_K' \ (W_K U covered(E_unanchored) U covered(E_post_solve_refused) U covered(F_solve))`
              remains:
              1. **Verify `M_clean + H(A_K)` UNSAT:** build a self-contained
                 traced `trace::Model` combining ALL rows of `M_clean` intact
                 with explicit 1-term held-literal rows
                 `H = { b[s, A_K[s]] == 1 : s in V_K }`
                 (`terms: [(b[s, A_K[s]], 1)], lower: 1, upper: Some(1), enforcement: None`,
                 tagged with site `s` in `row.names`), and run ordinary traced
                 **`solve(narrow = false)`** (`trace::Solve`, NO background-row
                 deletion!). Initialize `C_fp = H`;
              2. **Deletion-minimize `C_fp` over held-literal rows ONLY with
                 `M_clean` kept 100% fixed (`O(|V_K|)` traced trials):** for
                 each held literal `h in C_fp` (in deterministic site order),
                 build a self-contained traced `trace::Model` combining **ALL of
                 `M_clean` intact** plus `(C_fp \ {h})` and run ordinary traced
                 **`solve(narrow = false)`**:
                 - if `Err(Error::Constraint { .. })` (still UNSAT without `h`):
                   permanently drop `h` from `C_fp` (`C_fp <- C_fp \ {h}`);
                 - if `Ok(_)` or `Err(Error::Unanchored(_))` (satisfiable
                   without `h`): keep `h` in `C_fp` (genuinely needed relative
                   to `M_clean`!);
              3. **Budget-exhaustion contract:** if **ANY** Phase 2 verification
                 or deletion-minimization trial returns `Error::WorkLimit` or
                 `Error::OutOfBudget` (including `ConflictLimit`, mapped to
                 `Error::WorkLimit` at `metric.rs:1350`), **abort Phase 2
                 immediately and propagate `Stopped::Failed(Failure::WorkLimit)`
                 through `passes::failed` (`passes.rs:147-153`)**—never emitting
                 an unverified or non-minimal core and never swallowing
                 `Conflict.stopped`!;
              4. add `(GUARD_ALL:C_fp, s_solve)` to `F_solve ⊆ F_sc`, and repeat
                 until
                 `S_K' = W_K U covered(E_unanchored) U covered(E_post_solve_refused) U covered(F_solve)`.
                 Check `SingleCut` terminal failure vs. `NoRoom`: preserve the
                 **original typed `assembly::Error`** across EVERY
                 non-recoverable terminal bucket (`E_sc_refused`, `E_sc_byp`,
                 `E_oversized`, `E_unanchored`, `E_post_solve_refused`), and in
                 exact return-site order (ordered Stage A `s_A0 < s_A1 < ...` ->
                 Stage B0 preempted by Stage A `ConstraintError` and never
                 bypassed by `g_sc_bypass` -> Stage B1/B2 gated by
                 `1 - g_sc_bypass` using the exact submode-aware `b2_mode` /
                 `P_sc` evaluator -> `rows_in_solve` -> ordered post-discovery
                 `step >= 1` including `E_oversized` -> `E_unanchored` at
                 `s_solve` -> post-solve `E_post_solve_refused`), if **every**
                 assignment in `Eligible(graph)` terminates in a non-recoverable
                 failure (zero assignments succeed in `W_K` AND zero assignments
                 hit a recoverable `ConstraintError` in `E_sc_pre`, `B_sc`, or
                 `F_sc`), route the **winning non-preempted typed
                 `assembly::Error` directly through `passes::failed`
                 (`passes.rs:82, 103-177`)**—preserving
                 `Failure::Invalid { kind: TechError }` for `Error::Rules`,
                 `Failure::Invalid { kind: CellError }` for `Error::Cell`,
                 `Failure::Unanchored(names)` for `Error::Unanchored`,
                 `Failure::Refused { kind: Fault }` for `E_oversized`, and
                 `Failure::Refused { kind: Request | Geometry }` for
                 `Error::Layout` / `Error::Geometry` (matching
                 `crossings_failed` at `passes.rs:1384` identically!); return
                 `None` / `NoRoom` if
                 `S_after_sc = Allowed(E_sc, B_sc, E_sc_byp, F_sc, E_unanchored U E_post_solve_refused, empty, empty, empty, empty)`
                 is empty. Otherwise every surviving non-bypassed assignment
                 completed `choices_of` **if and only if** it hits no
                 `(G_fp, _) in F_sc` and no
                 `C_r in E_unanchored U E_post_solve_refused`:
         - **factored `$binary.sc_bypass` (`g_sc_bypass`),
           `$binary.sc_reaches.<k>`, `$binary.decide_entry` (`g_decide`),
           `$binary.dec_bypass` (`g_dec_bypass`), `$binary.dec_reaches.<k>`,
           build-only vs. full `!dry` `Decide` outcomes, and final scoped
           crossing filtering (`passes.rs:412, 1416`,
           `assembly.rs:456, 1379-1479`):** prune using the **exact same
           submode-aware Stage B2 / `decode_guarded_crossings` evaluator** (so
           pruning, `Decide` entry, `Allowed`, and room replay never disagree!):
           prune any `C_cyc in B_sc` incompatible with `Allowed_plain(E_sc)`,
           any `(G_b, k, b2_mode, r) in E_sc_byp` unreachable under
           `Allowed_plain(E_sc U B_sc U F_sc_{< k})` and (when `k = 0`) its
           `b2_mode` / `P_sc` predicate (e.g., pruning a `B2_ON_KO_CONFLICT`
           entry whenever `P_sc` is empty or disjoint from `G_b.context`), and
           any `(G_fp, k) in F_sc` unreachable under `g_sc_bypass == 0` avoiding
           `E_sc`, avoiding the assignment's active `step = 0` Stage B2 refusals
           under its `P_sc` round branch (NOT raw `E_sc_byp_{<= k}`, which would
           wrongly drop a stop on an assignment where `B2_ON_KO_CONFLICT` or a
           suppressed `B2_PROP_TAKE(r)` was inactive!), and avoiding
           `1 <= step <= k` entries of `E_sc_byp`. Define `$binary.sc_bypass`
           (`g_sc_bypass`: `0` when `B_sc` is empty; else `1` iff any
           `C_cyc in B_sc` holds), `$binary.sc_reaches.<k>` (`1 - g_sc_bypass`
           when `F_sc_{< k}` is empty; else `1` iff `g_sc_bypass == 0` and no
           `(G_fp, j) in F_sc_{< k}` holds, only for steps `k` present in
           `E_sc_byp`), and `$binary.decide_entry` (`g_decide`: `1` when `B_sc`
           and `F_sc` are empty; else `g_decide <= 1 - g_sc_bypass`,
           `g_decide <= 1 - g(G_fp.context)` for `(G_fp, _) in F_sc`, and
           `g_decide >= 1 - g_sc_bypass - sum_{(G_fp, _) in F_sc} g(G_fp.context)`—all
           registered in `Constraints.determined` and recorded in `Added`):
           **`g_decide(A) == 1`** iff `g_sc_bypass(A) == 0` AND `A` hits no
           `(G_fp, _) in F_sc`. Enter `Decide` **only when
           `Allowed_plain(E_sc U B_sc U E_sc_byp_enter U F_sc_ctx U E_unanchored U E_post_solve_refused)`
           is non-empty** (using the **submode-aware `E_sc_byp_enter`**—omitting
           `B2_ON_KO_CONFLICT` because `g_sc_ko_conflict == 0` on
           `g_decide == 1`, matching `decode_guarded_crossings` and `Allowed`
           identically!—and enforcing `g_decide == 1` alongside the exact
           `decode_guarded_crossings` rows and `g(C_ex) == 0` for
           `E_unanchored U E_post_solve_refused`):
           - *Discovery stages common to both `deciding(..., false, true)`
             (`passes.rs:1416`) and full `!dry` `Decide` (`passes.rs:412`):*
             - every `Decide` Stage A (walked in exact monotone return-site
               order `s_A0 < s_A1 < ...` from `reading::read` through
               `assembled` / `graph_rows.rs:1067` `Held::ReflectionGrid` to
               `row_places::discovered` at `assembly.rs:405-410` so earlier
               Stage A `ConstraintError`s preempt later Stage A refusals in
               refusal vs. `NoRoom`) / Stage B0 gate-setup
               (`keep_off.rs:824-853`) `ConstraintError` or `Refused` (including
               malformed `same_metal` statements, never bypassed!) is recorded
               **once** in `decide_excluded` (alongside
               `E_unanchored U E_post_solve_refused`; folded into `excluded`
               when `B_sc` and `F_sc` are both empty);
             - every `Decide` Stage B1 pre-`keep_off` difference cycle
               (`keep_off.rs:859`, only when `!gates.is_empty()` and Stage B0
               succeeded) is recorded **solely in `B_dec = decide_bypassed`**
               (NEVER mutating `single_cut_bypassed`!), defining factored binary
               **`$binary.dec_bypass`** (`g_dec_bypass`: `0` when `B_dec` is
               empty; else `g_dec_bypass <= g_decide`,
               `g_dec_bypass >= g_decide + g(C_cyc) - 1` for `C_cyc in B_dec`,
               and `g_dec_bypass <= sum_{C_cyc in B_dec} g(C_cyc)`), bypassing
               `Decide` Stage B2 with zero `Decide` crossings (non-`Constraint`
               errors at `keep_off.rs:869` go to `decide_excluded`);
             - every `Decide` Stage B2 `kept_off`
               (`keep_off.rs:673, 736, 871+, 1805, 1827`,
               `constraints.rs:859, 891, 921`, active iff
               `g_decide == 1 && g_dec_bypass == 0`, including `C = empty`!)
               failure (`on_grid`, `crossed_on_grid`, `relative`, `add_wide`,
               `kept_rows`, `stated_choices`/`one_of`—evaluated under
               `g_ko_conflict == 0` vs. `1` where `left`
               applies—`equal_statements`, `budgets`, and `covered`) is
               **`Refused`** (never `ConstraintError`!) and exits `kept_off` at
               `assembly.rs:434` before `assembly.rs:2662` consumes
               `kept.ruled_out`; record it **once** in
               **`E_dec_byp = decide_bypassable_excluded` at `step = 0` with
               `guard.mode = GUARD_DECIDE_ACTIVE`**;
           - *In room crossing discovery's
             `deciding(..., completing = false, build_only = true)`
             (`passes.rs:1416`, returning `Discovered::Built(kept.crossed)` at
             **`assembly.rs:456` before Stage D ever runs**):* record Stage C
             `state_held` / `held_sides` (`assembly.rs:450-455`)
             `ConstraintError` / `Refused` in `decide_excluded` (on assignments
             not already refused at Stage B2 `step = 0`), leave `F_dec = empty`,
             and stop at `assembly.rs:456`.
           - *In full `!dry` `Decide` (`passes.rs:412`, `build_only = false`,
             when every assignment fails and
             `ConstraintFailure.guarded_crossings` feeds `room_of`):*
             - **`row_places::rows_in_solve` (`assembly.rs:465`):** runs inside
               `discovery(...)?` before `assembly.rs:2741` (for both
               `g_dec_bypass == 0` and `g_dec_bypass == 1`); its
               `ConstraintError` and `Refused` go into **`decide_excluded`**;
             - **Ordered post-discovery full-`Decide` stages
               (`assembly.rs:2662, 2674, 500-570, 594-637, 1064-1069, 1162-1170, 1379-1479`,
               `graph_rows.rs:480-701`, `array_rule.rs:605, 678-804`,
               `open_orders.rs:401, 931-1010, 1240, 1717-1750`,
               `row_places.rs:1511`):** walk every return site in exact source
               order with strictly increasing monotone `step >= 1` ordinals and
               explicit **`StagedContext.guard`** pass-mode guards
               (`GUARD_DECIDE_ALL`, `GUARD_DECIDE_ACTIVE`, or
               `GUARD_DECIDE_BYPASS`):
               01. `kept.ruled_out` (`2662`, **`GUARD_DECIDE_ACTIVE`** — active
                   iff `g_decide == 1 && g_dec_bypass == 0`!) -> `F_dec`;
               02. `array_rule::selected` per-layer `by` walk (`500`,
                   `array_rule.rs:678-748`, `L_1, L_2, ...`): `groups_of`
                   (`703`) / `read` (`716`) `Refused` -> `E_dec_byp`,
                   `arrays_near` (`720`, when `L_i` has a proximity candidate
                   pair, catching `B_dec` under `C_cyc U C_pair` with
                   **`GUARD_DECIDE_BYPASS`**!) `ConstraintError` -> `F_dec`,
                   `crowded` (`743`) `Refused` -> `E_dec_byp`;
               03. `array_rule::selected` cluster-order restatement
                   (`array_rule.rs:774-804`, running after the per-layer walk
                   and before `opened_orders`): `graph_rows::order_differences`
                   (`798`) and `constraints.add` (`799`) `Refused` ->
                   `E_dec_byp` (and any `ConstraintError` -> `F_dec`);
               04. `opened_orders` (`559`, nested walk in exact source order):
                   (a) `open_orders.rs:1240` `check_differences()?` (catching
                   remaining `B_dec` under `C_cyc` with
                   **`GUARD_DECIDE_BYPASS`**!) -> `F_dec`, (b) `gap_of`/`offer`
                   (`1245-1309`, `candidate_wide_space` at `1083`) `Refused` ->
                   `E_dec_byp`, (c) `open_orders` completion walk (`931-1010`,
                   sorted `forced` then sorted `pairs`) interleaving
                   `differences(order)?` (`932, 951, 985`) `Refused` ->
                   `E_dec_byp`, `first_ruled_out`/`distance`/`explaining`
                   (`933, 934, 952, 961, 992`) `ConstraintError` -> `F_dec`
                   (attaching `forced` at `1738-1739`), and `add` (`938, 985`)
                   `Refused` -> `E_dec_byp`, (d) `held_open` (`1725`, `401`)
                   `state_held` (`432-433`) `Refused` -> `E_dec_byp`, and (e)
                   `r.kept()?` row narrowing (`1744-1750`, 64-bit coefficient /
                   bound overflow on `opened.rows` + `images`) `Refused` ->
                   `E_dec_byp`;
               05. `array_rule::gaps_held` (`568`) `Refused` -> `E_dec_byp`;
               06. `near_pairs` (`1381`) `Refused` -> `E_dec_byp`,
                   `ConstraintError` -> `F_dec`;
               07. **`row_places::later` (`assembly.rs:1387`,
                   `row_places.rs:616-633, 690, 792-808, 904-1030`,
                   `constraints.rs:2291`):** walk in exact source order: (a)
                   `stated_gaps` (`631, 800`) and (when
                   `!placed.frames.is_empty()` in `!dry` `Decide`)
                   `between_frames` (`804`) `add` overflow `Refused` ->
                   `E_dec_byp` (adding gap/frame edges without querying cycles),
                   (b) when `!placed.frames.is_empty()`, **`frames_apart`
                   (`806, 904-1030`)** in `(k, i)` frame-pair order—where
                   **`constraints.between(&a, &b)?` (`925`)** calls global
                   `check_differences()` (`constraints.rs:2291`), immediately
                   exposing any pre-existing cycle (including from
                   `open_orders`/`held_open`, `stated_gaps`, `between_frames`,
                   or an earlier `frames_apart` sole-option `add` at `978`) as
                   `ConstraintError` -> **`F_dec`** ahead of `nearer` (`934`),
                   `readable` (`940`), `within_reach` (`942`), `facing` `Rules`
                   (`951`) `Refused` -> `E_dec_byp`, and ahead of
                   `bounds_by_option`; then per facing pair `f`, `965` `between`
                   `ConstraintError` -> `F_dec` and `978`/`981` `add`/`one_of`
                   `Refused` -> `E_dec_byp`, followed by `pinned` `1016`/`1018`
                   `add`/`one_of` `Refused` -> `E_dec_byp`, and (c)
                   `stepped_limits` (`632, 807`, `690`/`one_of`) `Refused` ->
                   `E_dec_byp`;
               08. **`bounds_by_option` (`594-637, 1400`)**: (a) fixed accesses
                   in `lanes.graph.accesses` order (`graph_rows.rs:480-701`,
                   `access_lane` -> `lane_metal` with `unjoinable` `630` before
                   `638` -> `lane_bounds`, preserving exact per-access refusal
                   vs. difference-query order into `E_dec_byp` vs. `F_dec`), (b)
                   fixed-edge insertion (`599-601`, `constraints.rs:554`, `add`
                   overflow `Refused` -> `E_dec_byp`; defines global
                   `g_fixed_cycle` / `K_fixed_cycle` while leaving cycles for
                   the next actual query/solve—never emitting ahead of
                   `span_held`!), and (c) cut-dependent option accesses
                   (`607-635`, running `site_picks`, `access_lane` structural
                   checks `530-572`, and `unjoinable` `630` **first** even when
                   `g_fixed_cycle == 1`, then intersecting actual queries `576`
                   and `638` with **`g_fixed_cycle`** so even an unrelated
                   component's query exposes a remote cycle into `F_dec`, while
                   `Error::Geometry` drops the pick at `620` and non-`Geometry`
                   `Refused` goes to `E_dec_byp`);
               09. `held_sides` (`1408`) `Refused` -> `E_dec_byp`,
                   difference-query `ConstraintError` (intersecting
                   `act(G_query)` with `g_fixed_cycle`!) -> `F_dec`;
               10. `choose_cuts` (`1421`) `Refused` -> `E_dec_byp`,
                   difference-query `ConstraintError` (intersecting
                   `act(G_query)` with `g_fixed_cycle`!) -> `F_dec`;
               11. `row_places::span_held` (`1068`) `Refused` -> `E_dec_byp`
                   (`s_span_held`);
               12. Final `Constraints::check_differences()?`
                   (`constraints.rs:1211, 2085`, at **`s_pre_solve_diff`** with
                   `s_span_held < s_pre_solve_diff < s_oversized < s_solve`):
                   catches any unqueried late difference cycle (such as
                   `K_fixed_cycle` from `assembly.rs:599-601`, or late edges
                   from `held_sides`/`choose_cuts`/`assembly.rs:1121`) as
                   `ConstraintError` -> **`F_dec`**, strictly preempting
                   `E_oversized` at step 13 (matching base Ledare, where both
                   `decide` and `solve_by` check differences before calling
                   `metric_of().solve(...)`!);
               13. Pre-submission branch-local `MostActivity` overflow
                   **`E_oversized`** (`cpsat.cc:195-232`, at **`s_oversized`**
                   strictly after `s_pre_solve_diff` and before `s_solve`):
                   `Fault` refusal -> `E_dec_byp` (omitted from `cpsat::Rows` so
                   valid sibling branches solve cleanly; returning base
                   `Error::Fault` only under the unified aggregate refusal rule
                   when every `Decide`-entering assignment ends in a
                   non-preempted refusal with `E_oversized` winning AND no
                   `Allowed_SC_Bypass`/`Allowed_SC` assignment survives!),
                   followed by CP-SAT solve (`1090-1523`) `ConstraintError` (at
                   **`s_solve`**; needed in `F_dec` only if a mode-compatible
                   post-solve refusal at step 14 follows, proved via the exact
                   same clean-model-fixed traced `trace::Model` + explicit
                   `b[s, A_K[s]] == 1` deletion minimization with
                   `solve(narrow = false)` and immediate `Failure::WorkLimit` on
                   budget exhaustion!) and solve-time `Error::Unanchored(names)`
                   (handled symmetrically to `SingleCut`: extract
                   `A_K = sites(solved.point)`, record
                   `(A_K, Error::Metric(Error::Unanchored(names)))` in
                   `E_dec_unanchored` -> excluded at `s_solve` in `E_dec_byp` so
                   `room_of` never considers `A_K`, block `not A_K` in a fresh
                   traced `trace::Model` and re-solve to find any succeeding or
                   recoverable-conflict sibling, routing the winning terminal
                   typed error through `passes::failed` when zero assignments
                   succeed and zero recoverable-conflict assignments survive in
                   `S_after_sc`!);
               14. Post-solve decision construction from the selected point
                   (`assembly.rs:1162-1170, 1469`, `row_places.rs:1511`):
                   `decided_levels` (`1167`, objective levels past 64 bits),
                   `decided_pass` (`1168`, calling `row_places.rs:1511` gap
                   conversion past 64 bits), and `sides_decided` (`1469`)
                   `Refused` -> `E_dec_byp` (in exact order
                   `s_solve < s_dec_levels < s_dec_pass < s_sides_decided`,
                   classified from the solved point via the same Phase 1/Phase 2
                   covering loop whenever a feasible solve hits a post-solve
                   refusal). **Mode-compatible & consumer-preserving pruning:**
                   retain each reachable `(G_df, j) in F_dec` iff **EITHER** (i)
                   at least one **mode-compatible** refusal
                   `(G_db, k) in E_dec_byp` has `k > j` (where
                   `{GUARD_DECIDE_ACTIVE, GUARD_DECIDE_BYPASS}` are
                   incompatible), **OR** (ii) at least one serialized
                   **`GUARD_DECIDE_REACHES`** guard appearing anywhere on the
                   outgoing `ConstraintFailure` / `RoomRequest` payload
                   (`guarded_orders[*].guard`, `conflict.rows[*].guard`, or
                   `witnesses[*].guard`) has **`reach_step > j`**! Thus pruning
                   never alters the meaning of any carried reach guard—for
                   instance, with zero `step >= 1` refusals in `E_dec_byp`, a
                   `kept.ruled_out` stop at `step = 1` is still retained in
                   `F_dec` whenever `guarded_orders` carries a `step = 4`
                   `GUARD_DECIDE_REACHES` order, keeping `g_dec_reaches(4) == 0`
                   on assignments that stopped at `kept.ruled_out` so framed
                   `built` is never spuriously triggered (while any assignment
                   whose own stop is past both the last mode-compatible refusal
                   and every serialized `GUARD_DECIDE_REACHES` horizon still
                   survives cleanly via the first branch of `Allowed_Dec_Bypass`
                   or `Allowed_Dec`!). Likewise prune
                   `(G_db, k, b2_mode, r) in E_dec_byp` only if unreachable
                   under the exact same submode-aware `decode_guarded_crossings`
                   evaluator (respecting `G_db.mode`, `b2_mode`, `prop_round`,
                   and `P_dec`, so an earlier `GUARD_DECIDE_ACTIVE`
                   `kept.ruled_out` stop never prunes a `GUARD_DECIDE_ALL`
                   refusal still reachable in `Allowed_Dec_Bypass`, and
                   `B2_ON_KO_CONFLICT` is pruned when `P_dec` is empty!). Define
                   `$binary.dec_reaches.<k>` (`g_dec_reaches(k)`: `g_decide`
                   when no `F_dec` has `step < k`; else
                   `g_dec_reaches(k) <= g_decide`,
                   `g_dec_reaches(k) <= 1 - act(G_df)` for `(G_df, j) in F_dec`
                   with `j < k`, and
                   `g_dec_reaches(k) >= g_decide - sum_{j < k} act(G_df)`) for
                   every `k` referenced by `E_dec_byp` **or** any serialized
                   `GUARD_DECIDE_REACHES` guard. Thus any assignment refused in
                   full `Decide` (at `array_rule` cluster order restatement,
                   nested `open_orders`/`held_open`/`r.kept()?`, framed
                   `row_places::later`, `bounds_by_option`, `near_pairs`,
                   `held_sides`, `choose_cuts`, `span_held`, `decided_levels`,
                   `decided_pass`, or `sides_decided`) is explicitly excluded
                   from `Allowed_Dec` (and `Allowed_Dec_Bypass` if before its
                   mode-compatible cycle query, never suppressed by an inactive
                   `GUARD_DECIDE_ACTIVE` `kept.ruled_out` stop!) in
                   `ConstraintFailure.guarded_crossings` so `room_of` never
                   considers it!
           - route the winning non-preempted typed `assembly::Error` directly
             through **`passes::failed(winning_error, pass)`
             (`passes.rs:82, 103-177`)** (preserving
             `Failure::Invalid { TechError | CellError }`,
             `Failure::Unanchored`, and `Failure::Refused { kind }`!) iff every
             assignment in `S_after_sc` hits a non-preempted `Decide`
             non-recoverable failure or `E_dec_unanchored` (i.e., NO
             `Allowed_SC_Bypass`, `Allowed_SC`, or `Allowed_Dec_Bypass`
             assignment survives AND every `Decide`-entering assignment hit a
             non-preempted `Decide` non-recoverable failure or
             `E_dec_unanchored`);
           - **final scoped crossing filtering before finalizing/serializing
             `GuardedCrossings`:** compute
             `S_final = Allowed(excluded, B_sc, E_sc_byp, F_sc, decide_excluded, B_dec, E_dec_byp, F_dec, empty)`
             (pruning unreachable entries and returning `None` / `NoRoom` if
             `S_final` is empty and not every assignment in `S_after_sc` hit a
             non-preempted `Decide` refusal). Then filter every candidate
             crossing by final scoped compatibility before emitting or
             serializing:
             - keep each `SingleCut` crossing `(x, C)` with
               `scope = SINGLE_CUT_STOPPED` (when `F_sc` is non-empty) **only if
               `compatible_with_surviving(C, Allowed_SC)`** (never active on
               `Allowed_SC_Bypass` where `kept_off` bypassed, and dropping
               unreachable records like `{S=a}` when
               `F_sc = [(GUARD_ALL:{S=b}, k)]`);
             - keep each `Decide` crossing `(x, C_x)` with
               `scope = DECIDE_ENTRY` (or `ANY` when `B_sc` and `F_sc` are
               empty) **only if `compatible_with_surviving(C_x, Allowed_Dec)`**
               (never active on `Allowed_Dec_Bypass` where `Decide` `kept_off`
               bypassed, and zero `2^k` replication even across `k` components
               in `B_sc U F_sc U B_dec U F_dec`);
             - keep any shared `ANY` crossing `(x, C)` **only if
               `compatible_with_surviving(C, Allowed_SC U Allowed_Dec)`**. This
               guarantees every produced `GuardedCrossings` satisfies
               `room_of`'s reader validation invariant by construction.
       - Then `built` (`passes.rs:1482`) invokes the shared
         **`decode_guarded_crossings`** helper above to record every factored
         predicate and exclusion row in `Added` (defining `$binary.sc_bypass`,
         `$binary.sc_reaches.<k>`, `$binary.sc_prop_take.<r>`,
         `$binary.sc_ko_conflict`, `$binary.decide_entry`, `$binary.dec_bypass`,
         `$binary.dec_reaches.<k>`, `$binary.dec_prop_take.<r>`, and
         `$binary.dec_ko_conflict` and emitting the exact `b2_mode`-aware
         `bypassable_excluded` / `decide_bypassable_excluded` rows so the
         rebuilt rows match `Allowed` identically!), then runs `build`
         (`build_only && !finding`) in the original build domain over component
         contexts compatible with `S_final` (branching at most on the **3-state
         factored crossing-mode selector** for any component whose carried
         crossings differ by mode: zero-crossing mode
         `g_sc_bypass + g_dec_bypass == 1`, non-bypassed `SINGLE_CUT_STOPPED`
         `g_sc_bypass == 0 && g_decide == 0`, and non-bypassed `DECIDE_ENTRY`
         `g_decide == 1 && g_dec_bypass == 0`), applying Stage A
         (`assembly.rs:405-410`) first, then Stage B0 gate setup
         (`keep_off.rs:824-853`, gated by avoiding Stage A `ConstraintError`s
         and never bypassed by `g_pre_ko_cycle`), followed by the
         whole-assignment **`g_pre_ko_cycle`** bypass (`keep_off.rs:859`, only
         when `!gates.is_empty()` and Stage A/B0 succeeded: gating all Stage B2
         `kept_off` refusals—including `C = empty`, `add_wide` at `673`,
         `propagated` closure `found.add` at `2081` gated by
         `g_prop_reaches_take(r)`, and `stated_choices`/`one_of` at
         `1805, 1827`, `constraints.rs:859, 891, 921` under `g_ko_conflict`
         where `left` applies—and `keep_off` `Added` ops by `1 - g_pre_ko_cycle`
         while continuing to Stage C and returning `Built`) and the
         whole-assignment factored **`g_ko_conflict`** switch
         (`keep_off.rs:1812`, `constraints.rs:889`, gating pinned-pruned
         sole-option `Added::Add` by
         `g_local AND (1 - g_pre_ko_cycle) AND (1 - g_ko_conflict)` without
         emitting `g(C) == 0` during `build_only`). Follow `assembly.rs`'s exact
         stage order
         (`Stage A: ordered reading::read -> rows_held -> assembled/graph_rows (including graph_rows.rs:1067 Held::ReflectionGrid) -> row_places::discovered at monotone ordinals s_A0 < s_A1 < ...`
         -> `Stage B0: kept_off gate setup` gated by avoiding Stage A
         `ConstraintError`s, never bypassed by `g_pre_ko_cycle` ->
         `Stage B2: kept_off` bypassed when `g_pre_ko_cycle == 1`, all direct
         Stage B2 errors `Refused` -> `Stage C: state_held/held_sides`, gating
         each stage's/step's `Refused` by avoiding earlier Stage A
         `ConstraintError`s—including earlier Stage A `ConstraintError`s
         preempting later Stage A `Refused` in the refusal vs. `NoRoom` check—
         and gating Stage B2's `Refused` additionally by `1 - g_pre_ko_cycle`):
         record any `ContextOutcome::Refused(reason)` (`on_grid` /
         `crossed_on_grid` / `relative` / `add_wide` / `kept_rows` /
         `propagated` closure `found.add` gated by `g_prop_reaches_take(r)` /
         `stated_choices` `one_of` at
         `keep_off.rs:626, 673, 736, 1805, 1827, 2081, 2612`,
         `constraints.rs:859, 891, 921`, `assembly.rs:434`, `passes.rs:190`) or
         Stage A/C `ConstraintError` in `Added` under its exact crossing mode
         (`g(C) == 0` if mode-independent, `g_decide + g(C) <= 1 + g_dec_bypass`
         if non-bypassed `DECIDE_ENTRY`-only, `g(C) <= g_sc_bypass + g_decide`
         if non-bypassed `SINGLE_CUT_STOPPED`-only,
         `g(C) + g_sc_bypass + g_dec_bypass <= 1` if zero-crossing-mode-only,
         gated by `g_build_reaches_B0` for Stage B0 refusals and
         `g_build_reaches_B` for Stage B2 refusals). Return
         **`Stopped::Failed(Refused)`** if every previously-surviving assignment
         hits a `build` refusal (while not already stopped by an earlier-stage
         `ConstraintError` or bypassed by `g_pre_ko_cycle`), return `None` /
         `NoRoom` if the post-build surviving set `S_build` is empty, and
         otherwise replay the recorded `Added` operations in
         `Constraints::freed`.
     - **`room_of` (`passes.rs:190, 970, 1029-1121`,
       `assembly.rs:405-465, 2630-2692`):** invoke the **exact same shared
       `decode_guarded_crossings`** helper over `RoomRequest.guarded_crossings`
       to initialize
       `S_0 = Allowed(E_0, B_sc, E_sc_byp_0, F_sc, E_dec_0, B_dec, E_dec_byp_0, F_dec, empty)`
       (honoring `single_cut_prop_stops`, `decide_prop_stops`, and every
       `StagedContext`'s `b2_mode` / `prop_round`) and record the exact matching
       factored predicates and `b2_mode`-aware exclusion rows in `Added`,
       returning `Lowered::NoRoom` if `S_0` is empty. Carry
       `ContextOutcome::Refused(reason)` explicitly through every build
       boundary—because `room_failed` (`passes.rs:190`) catches only
       `Error::Constraint`, a `Refused` **never** triggers a fallback and
       returns `Stopped::Failed(Refused)` whenever every previously-surviving
       assignment is refused. Both constraint-error fallbacks in `room_of`
       operate **over the complete assignment via factored trigger/fallback
       binaries** (matching base Ledare's whole-graph `single_room` and
       `room_made` semantics at `passes.rs:1043, 1093` without mixing builds
       across components on the same assignment, without `2^k` Cartesian blowup,
       and never triggered retroactively by a later freed-domain conflict inside
       `lowest_room`):
       1. *Complete-assignment `single_room` and pin gate
          (`passes.rs:190, 1029-1037, 1074-1121`, `keep_off.rs:1805`,
          `assembly.rs:405-465, 2630-2692`):* run guarded `finding`
          (`dry: true, free_gaps: true, completing: true`, fixed single-cut)
          across every component (conditioned on the **3-state factored
          crossing-mode selector** where crossings depend on mode; write
          `act(C, d_scope)` for `g(C)` when mode-independent,
          `g(C) AND g_decide AND (1 - g_dec_bypass)` when non-bypassed
          `DECIDE_ENTRY`, `g(C) AND (1 - g_sc_bypass) AND (1 - g_decide)` when
          non-bypassed `SINGLE_CUT_STOPPED`, and
          `g(C) AND (g_sc_bypass + g_dec_bypass)` when in zero-crossing mode
          `Allowed_SC_Bypass U Allowed_Dec_Bypass`) in `assembly.rs`'s exact
          **four-stage** order (`Stage A: graph_rows + row_places::discovered`
          at `assembly.rs:405` -> `Stage B: kept_off` at `assembly.rs:434` ->
          `Stage C: rows_in_solve + kept.ruled_out` at `assembly.rs:465, 2662`
          -> `Stage D: orders_opened` at `assembly.rs:2674`):
          - **Stage A (`assembly.rs:2601-2620, 405-410`,
            `graph_footprints.rs:3143-3390`, `graph_rows.rs:1067-1094`), Stage
            B0 gate setup (`keep_off.rs:824-858`), and Stage B1 pre-`keep_off`
            bypass (`keep_off.rs:859-870`):**
            - in **Stage A**, walk return sites in **exact source execution
              order** with monotone Stage A step ordinals `s_A0 < s_A1 < ...`
              (`reading::read` at `assembly.rs:2601` -> `reading::rows_held` at
              `2603` -> ordered `graph_footprints::assembled` at `2604-2620`,
              including `graph_rows::graph_orders`,
              `graph_rows::correspondences` at `graph_rows.rs:1067-1094` where
              `twice_total % 2 != 0` returns
              `Error::Constraint(Held::ReflectionGrid)` and `reflected`/`equal`
              can fail, access unique-name checks at `3166`, and
              `proofs::native_joints` at `3384` -> ordered
              `row_places::discovered` at `assembly.rs:405-410`): put each Stage
              A `ConstraintError` `(C, d_scope, step)` into ordered
              **`F_find_A`** (whole-assignment fallback to
              `open_orders::held_orders`, **preempting every strictly later
              Stage A refusal `k > step`—such as `row_places::discovered` after
              `Held::ReflectionGrid`—as well as Stage B0, B2, C, and D
              refusals!**); put each Stage A `Refused` `(C, d_scope, step)` into
              ordered **`E_find_refused_A`**;
            - in **Stage B0/B1** (`keep_off.rs:824-870`, running **only** on
              assignments avoiding `F_find_A` and `E_find_refused_A`!), any
              Stage B0 gate-setup `Refused` (`keep_off.rs:824-853`, e.g.
              malformed `same_metal` statement) or Stage B1 non-`Constraint`
              error (`keep_off.rs:869`) puts `(C, d_scope)` into a separate set
              **`E_find_refused_B0`** (preempted by `F_find_A`, **NEVER**
              bypassed by `g_pre_ko_cycle_find`!); and only when
              `!gates.is_empty()` and Stage A/B0 succeeded does any Stage A
              difference cycle in `constraints.edges` detected at
              `keep_off.rs:859` set **`g_pre_ko_cycle_find == 1`**
              (`K_pre_ko_cycle_find`), bypassing Stage B2 `kept_off` across
              every component (so a cycle in `S` prevents even an unconditional
              `C = empty` or component-`T` Stage B2 refusal from ever being
              evaluated!);
          - **Stage B2 (`assembly.rs:434-442`,
            `keep_off.rs:673, 736, 871+, 1805, 1827, 2081`,
            `constraints.rs:859, 891, 921`):** on assignments with
            `!gates.is_empty()` avoiding `F_find_A` and
            `E_find_refused_A U E_find_refused_B0` **with
            `g_pre_ko_cycle_find == 0`**, **every** direct Stage B2 `kept_off`
            failure (`on_grid`, `crossed_on_grid`, `relative`, `add_wide` at
            `673`, `kept_rows` at `736`, `propagated` closure `found.add` at
            `2081` gated by `g_prop_reaches_take(r)`, `stated_choices`/`one_of`
            at `1805, 1827` and `constraints.rs:859, 891, 921`—evaluated under
            `g_ko_conflict_find == 0` vs. `1` where `left`
            applies—`equal_statements`, `budgets`, and `covered`, including
            `C = empty`!) is `ContextOutcome::Refused(reason)` (never
            `ConstraintError`!) and exits `kept_off` at `assembly.rs:434`
            *before* `assembly.rs:2662` consumes `kept.ruled_out`: put
            `(C, d_scope)` into **`E_find_refused_B`** (never falling back, and
            strictly preempting Stage C `kept.ruled_out` fallback even when
            another component has a recoverable propagation conflict!);
          - **Stage C (`assembly.rs:465, 2662` — strictly BEFORE
            `orders_opened`!):** on assignments avoiding `F_find_A` and
            `E_find_refused_A U E_find_refused_B0 U E_find_refused_B`,
            `rows_in_solve` `Refused` puts `(C, d_scope)` into
            `E_find_refused_C`, and either `rows_in_solve` `ConstraintError` or
            **`kept.ruled_out` (`assembly.rs:2662`, active only when
            `g_pre_ko_cycle_find == 0` and NEVER emitting `g(C) == 0` in Pass
            1!)** puts `(C, d_scope)` into **`F_find_C`** (whole-assignment
            fallback to `held_orders`, **preempting Stage D `orders_opened`
            refusals in other components**);
          - **Stage D (`assembly.rs:2674`,
            `open_orders.rs:401, 931-1010, 1240, 1725`, ordered nested walk):**
            on assignments avoiding `F_find_A U F_find_C` and
            `E_find_refused_A U E_find_refused_B0 U E_find_refused_B U E_find_refused_C`,
            walk `orders_opened` in **exact source execution order** with
            monotone Stage D step ordinals `s_D0 < s_D1 < ...` into ordered
            `F_find_D` (`ConstraintError` -> fallback) and ordered
            `E_find_refused_D` (`Refused` -> never falling back): (a) entry
            check `open_orders.rs:1240` (`constraints.check_differences()?`) at
            `s_D0` immediately catches **`g_pre_ko_cycle_find == 1`**
            (`K_pre_ko_cycle_find` -> `F_find_D` at `s_D0`, triggering
            `g_held_fallback == 1` and preempting all later Stage D refusals!),
            (b) `gap_of`/`offer` (`1245-1309`, `candidate_wide_space` at `1083`)
            `Refused` -> `E_find_refused_D`, (c) `open_orders` completion walk
            (`931-1010`, sorted `forced` then sorted `pairs`) interleaving
            `differences(order)?` (`932, 951, 985`) `Refused` ->
            `E_find_refused_D`, `first_ruled_out`/`distance`/`explaining`
            (`933, 934, 952, 961, 992`) `ConstraintError` -> `F_find_D`, and
            `add` (`938, 985`) `Refused` -> `E_find_refused_D`, and (d)
            `held_open` (`1725`, `401`) `state_held` (`432-433`) `Refused` ->
            `E_find_refused_D` (`opened.rows` is empty in `dry` `finding`). Thus
            inside Stage D, an earlier `ConstraintError` triggers
            `g_held_fallback == 1` and preempts every later Stage D refusal,
            while an earlier Stage D refusal fires before a later Stage D
            conflict!
          - record factored refusal exclusions in `Added` gated by avoiding all
            earlier stages'/steps' fallback conflicts and the `keep_off` bypass
            where applicable (**`g_find_reaches_A(k) + act(C_r) <= 1`** for each
            `(C_r, d_scope, k) in E_find_refused_A`, where
            **`$binary.find_reaches_A.<k>`** (`g_find_reaches_A(k)`) equals `1`
            iff no `(C_fb, d_scope, j) in F_find_A` with strictly earlier
            `j < k` holds—collapsing to constant `1`, i.e. `act(C_r) == 0`, when
            no earlier Stage A conflict precedes `k`, while suppressing a later
            `row_places::discovered` refusal whenever an earlier
            `graph_rows.rs:1067` `Held::ReflectionGrid` conflict already stopped
            Stage A!; **`g_find_reaches_B0 + act(C_r) <= 1`** for
            **`E_find_refused_B0`**, where `$binary.find_reaches_B0`
            (`g_find_reaches_B0`) equals `1` iff no `F_find_A` holds—
            **independent of `g_pre_ko_cycle_find`** so Stage A conflicts
            preempt Stage B0 refusals while Stage B1 cycles never bypass Stage
            B0!; `g_find_reaches_B + act(C_r) <= 1` for `E_find_refused_B`,
            where `g_find_reaches_B == 1` iff `g_find_reaches_B0 == 1` **and
            `g_pre_ko_cycle_find == 0`** (and further gated by
            `g_prop_reaches_take(r)` / `g_ko_conflict_find` for closure or
            `left`-dependent `one_of` refusals);
            `g_find_reaches_C + act(C_r) <= 1` for `E_find_refused_C`, where
            `g_find_reaches_C == g_find_reaches_B0`; and
            **`g_find_reaches_D(k) + act(C_r) <= 1`** for each
            `(C_r, d_scope, k) in E_find_refused_D`, where
            `$binary.find_reaches_D.<k>` (`g_find_reaches_D(k)`) equals `1` iff
            no `F_find_A U F_find_C` holds **and** no
            `(C_fb, d_scope, j) in F_find_D` with `j < k` holds—automatically
            including `g_pre_ko_cycle_find == 0` via `s_D0 < k`—each collapsing
            to constant `1` whenever its gating sets are empty), returning
            `Stopped::Failed(Refused)` iff every assignment in `S_0` hits a
            non-preempted refusal (checking Stage A `E_find_refused_A` at step
            `k` only under `g_find_reaches_A(k) == 1`, so an assignment stopped
            earlier by `F_find_A` takes `g_held_fallback == 1` instead!);
          - define one factored binary **`g_held_fallback`**
            (`$binary.held_fallback`, recorded in `Added` and
            `Constraints.determined`: constant `0` if
            `F_find_all = F_find_A U F_find_C U F_find_D` is empty, constant `1`
            if unconditional, else `g_held_fallback >= act(C_fb)` for all
            `C_fb in F_find_all` and
            `g_held_fallback <= sum_{C_fb in F_find_all} act(C_fb)`): **the
            entire assignment** holds stated orders via `held_as_drawn` under
            `1 - g_held_fallback` and via `open_orders::held_orders` under
            `g_held_fallback` (never mixing `held_as_drawn` in one component
            with `held_orders` in another on the same assignment). Then run Pass
            2 (`build_only && !finding`, `free_gaps: true`,
            `how.holding = Some(...)`) in the original `free_gaps` build domain
            across every component over non-refused assignments (running Stage A
            first, then Stage B0 gate setup at `keep_off.rs:824-853` gated by
            avoiding Stage A `ConstraintError`s without bypass, then—when
            `!gates.is_empty()`—applying both the whole-assignment
            **`g_pre_ko_cycle_single`** bypass at `keep_off.rs:859` on
            `Err(Error::Constraint)`—gating all Stage B2 refusals including
            `C = empty`, `add_wide`, `propagated` closure `found.add` gated by
            `g_prop_reaches_take(r)`, and `stated_choices`/`one_of` under
            `g_ko_conflict_single` where `left` applies, and all `keep_off`
            `Added` ops by `1 - g_pre_ko_cycle_single` while continuing to Stage
            C—and the whole-assignment **`g_ko_conflict_single`** switch at
            `keep_off.rs:1812` / `constraints.rs:889`, conditioning Stage C
            `state_held` / `held_sides` at `assembly.rs:450-455` on the single
            bits `g_held_fallback in {0, 1}`, `g_pre_ko_cycle_single in {0, 1}`,
            and `g_ko_conflict_single in {0, 1}` where applicable, NOT emitting
            `g(C) == 0` for recoverable `keep_off` conflicts), recording any
            Pass 2 `Refused` (including every Stage B0 and Stage B2 failure) or
            Stage A/C `ConstraintError` exclusions in `Added` in ordered Stage A
            (`s_A0 < s_A1 < ...`, so an earlier `assembled` `ConstraintError`
            preempts a later `row_places::discovered` `Refused` in refusal vs.
            `NoRoom`) -> B0 (gated by avoiding Stage A `ConstraintError`s, never
            bypassed by `g_pre_ko_cycle_single`) -> B2 (gated additionally by
            `1 - g_pre_ko_cycle_single`) -> C order (where a Pass 2
            `ConstraintError` excludes that assignment without falling back, and
            an earlier-stage/step `ConstraintError` preempts a later-stage/step
            `Refused`; returning `Stopped::Failed(Refused)` if every
            previously-surviving assignment hits a non-preempted Pass 2
            refusal). **Require a successful `single_room` (`S_single`
            non-empty) with `!found.constraints.pinned.is_empty()`
            (`passes.rs:1035`) before attempting any side-by-side-frames build**
            (returning `None` / `NoRoom` immediately otherwise);
       2. *Complete-assignment side-by-side-frames build and whole-assignment
          fallback (`passes.rs:190, 1038-1061`, `assembly.rs:405-456`,
          `keep_off.rs:859`):* only after `single_room` succeeds (`S_single`
          non-empty) with pins and when `!native.frames.is_empty()`:
          - let **`O_ctx`** be the set of distinct `ActivationGuard`s `o.guard`
            of carried orders in `RoomRequest.guarded_orders` compatible with
            `S_single` (`compatible_with_surviving(o.guard, S_single)`). If
            `O_ctx` is empty, no assignment enters framed `built`
            (`S_room = S_single` and every component keeps its `single_room`
            `Added` operations).
          - Otherwise, define the **complete-assignment framed trigger binary
            `g_framed`** (`$binary.framed_trigger in {0, 1}`, constant `1` if
            unconditional `GUARD_ALL` with empty context is in `O_ctx`, else
            `g_framed >= act(G_o)` for all `G_o in O_ctx` and
            `g_framed <= sum_{G_o in O_ctx} act(G_o)`, registered in
            `Constraints.determined` and recorded in `Added`):
            **`g_framed(A) == 1`** iff `A` has **at least one** active carried
            order anywhere in `A` (matching `if framed && !orders.is_empty()` at
            `passes.rs:1043` over the complete assignment, so a `Decide`-only
            carried order never triggers framed `built` on a `SingleCut`-stopped
            assignment).
          - Run **pinned-row framed `built`** (`build_only && !finding`,
            **`free_gaps: false`**, with carried `guarded_orders` and
            `guarded_crossings`, running Stage B0 gate setup at
            `keep_off.rs:824-853` first without bypass, then—when
            `!gates.is_empty()`—applying both its own whole-assignment
            **`g_pre_ko_cycle_framed`** bypass at `keep_off.rs:859` on
            `Err(Error::Constraint)`—gating Stage B2 refusals including
            `C = empty` and all framed `keep_off` `Added` ops by
            `1 - g_pre_ko_cycle_framed` while continuing to Stage C and
            returning `Built`—and its own whole-assignment
            **`g_ko_conflict_framed`** switch so recoverable `keep_off`
            propagation conflicts omit pinned-pruned sole-option `Added::Add`
            across all components while returning `Built`!) across **every
            component of the graph—including components carrying zero
            `guarded_orders` of their own—** for assignments in `S_single`
            compatible with `g_framed == 1`, in `assembly.rs`'s exact
            three-stage order
            (`Stage A: graph/carried orders + row_places::discovered` ->
            `Stage B0: kept_off gate setup` gated by avoiding `F_framed_A`,
            never bypassed by `g_pre_ko_cycle_framed` -> `Stage B2: kept_off`
            bypassed when `g_pre_ko_cycle_framed == 1` ->
            `Stage C: state_held + held_sides`):
            - in **Stage A** (`assembly.rs:2601-2620, 405-410`,
              `graph_footprints.rs:3143-3390`, `graph_rows.rs:1067-1094`), walk
              return sites in **exact source execution order** with monotone
              Stage A step ordinals `s_A0 < s_A1 < ...` (`reading::read` ->
              `reading::rows_held` -> ordered `assembled` including
              `graph_rows::correspondences` `Held::ReflectionGrid` at
              `graph_rows.rs:1067` -> ordered `row_places::discovered` at
              `assembly.rs:405-410`): put each Stage A `ConstraintError`
              `(C, d_scope, step)` into ordered **`F_framed_A`**
              (whole-assignment fallback to `single_room`, **preempting every
              strictly later Stage A refusal `k > step` as well as Stage B0, B2,
              and C refusals in other components!**); put each Stage A `Refused`
              `(C, d_scope, step)` into ordered **`E_framed_refused_A`**;
            - in **Stage B0/B1** (`keep_off.rs:824-870`, running **only** on
              `g_framed == 1` assignments avoiding `F_framed_A` and
              `E_framed_refused_A`!), any Stage B0 gate-setup `Refused`
              (`keep_off.rs:824-853`, e.g. malformed `same_metal` statement) or
              Stage B1 non-`Constraint` error (`keep_off.rs:869`) puts
              `(C, d_scope)` into **`E_framed_refused_B0`** (preempted by
              `F_framed_A`, **NEVER** bypassed by `g_pre_ko_cycle_framed`!); and
              only when `!gates.is_empty()` and Stage A/B0 succeeded does any
              Stage A difference cycle in `constraints.edges` detected at
              `keep_off.rs:859` set **`g_pre_ko_cycle_framed == 1`** (which
              bypasses Stage B2 across all components—including even an
              unconditional `C = empty` or order-free component-`T` Stage B2
              refusal—and proceeds to Stage C);
            - on `g_framed == 1` assignments with `!gates.is_empty()` avoiding
              `F_framed_A` and `E_framed_refused_A U E_framed_refused_B0` **with
              `g_pre_ko_cycle_framed == 0`**, **every** direct Stage B2
              `kept_off` failure (`on_grid`, `crossed_on_grid`, `relative`,
              `add_wide` at `keep_off.rs:673`, `kept_rows` at `736`,
              `propagated` closure `found.add` at `2081` gated by
              `g_prop_reaches_take(r)`, `stated_choices`/`one_of` at
              `1805, 1827` and `constraints.rs:859, 891, 921`—evaluated under
              `g_ko_conflict_framed == 0` vs. `1` where `left`
              applies—`equal_statements`, `budgets`, and `covered` in pinned-row
              `built` after passing free-gap `single_room`, `assembly.rs:434`,
              including `C = empty`!) is `ContextOutcome::Refused(reason)`
              (never `ConstraintError`!): put `(C, d_scope)` into
              **`E_framed_refused_B`** (**never** falling back—catching a
              pinned-grid, `add_wide`, or `stated_choices`/`one_of` refusal in
              an order-free component `T` whenever another component `S`
              activates a carried order, and strictly preempting Stage C
              `F_framed_C` even when a remote component has a recoverable
              `keep_off` propagation conflict!);
            - on `g_framed == 1` assignments avoiding `F_framed_A` and
              `E_framed_refused_A U E_framed_refused_B0 U E_framed_refused_B`
              (still running when `g_pre_ko_cycle_framed == 1`), any Stage C
              `Refused` puts `(C, d_scope)` into **`E_framed_refused_C`** and
              any Stage C `ConstraintError` puts `(C, d_scope)` into
              **`F_framed_C`**.
          - Define factored binaries (recorded in `Added`,
            `Constraints.determined`, `O(|F_framed| + |K_pre_ko_cycle_framed|)`
            rows):
            - **`g_reaches_A(k)`** (`$binary.reaches_A.<k> == 1` iff
              `g_framed == 1` and no `(C_fb, d_scope, j) in F_framed_A` with
              strictly earlier `j < k` holds—collapsing to `g_framed` when no
              earlier Stage A conflict precedes `k`), **`g_reaches_B0`**
              (`$binary.reaches_B0 == 1` iff `g_framed == 1` and no `F_framed_A`
              holds—**independent of `g_pre_ko_cycle_framed`**!),
              **`g_reaches_B`** (`1` iff `g_reaches_B0 == 1` **and
              `g_pre_ko_cycle_framed == 0`**), and **`g_reaches_C`**
              (`g_reaches_C == g_reaches_B0`, independent of
              `g_pre_ko_cycle_framed`);
            - **`use_framed`** (`use_framed <= g_framed`,
              `use_framed <= 1 - act(C_fb)` for
              `C_fb in F_framed_A U F_framed_C`, and
              `use_framed >= g_framed - sum_{C_fb in F_framed_A U F_framed_C} act(C_fb)`):
              **`use_framed(A) == 1`** iff `A` has an active carried order AND
              **no** component of `A` hit a framed build `ConstraintError`.
          - Record framed-refusal exclusions in `Added`:
            **`g_reaches_A(k) + act(C_r) <= 1`** for every
            **`(C_r, d_scope, k) in E_framed_refused_A`** (preempted by strictly
            earlier `F_framed_A_{< k}`, collapsing to `g_framed + act(C_r) <= 1`
            when none precedes `k`!), **`g_reaches_B0 + act(C_r) <= 1`** for
            every **`C_r in E_framed_refused_B0`** (preempted by `F_framed_A`,
            never bypassed by `g_pre_ko_cycle_framed`!),
            `g_reaches_B + act(C_r) <= 1` for every `C_r in E_framed_refused_B`
            (further gated by `g_prop_reaches_take(r)` / `g_ko_conflict_framed`
            where applicable), and `g_reaches_C + act(C_r) <= 1` for every
            `C_r in E_framed_refused_C`. Return **`Stopped::Failed(Refused)`**
            iff **every** assignment in `S_single` is refused by framed `built`
            (checked over `Eligible(graph)` via the factored branch split:
            `g_framed == 0`, each `(C_fb, j) in F_framed_A` with
            `g_framed == 1 & act(C_fb) == 1` avoiding ONLY
            **`E_framed_refused_A_{< j}`** (strictly earlier Stage A refusals!),
            `g_reaches_B0 == 1 & g_pre_ko_cycle_framed == 1` avoiding
            `E_framed_refused_A U E_framed_refused_B0 U E_framed_refused_C`, and
            `g_reaches_B == 1` avoiding
            `E_framed_refused_A U E_framed_refused_B0 U E_framed_refused_B U E_framed_refused_C`
            under the exact submode-aware Stage B2 evaluator; note that Stage
            A/C `ConstraintError` fallbacks keep assignments alive via
            `single_room` and never remove them from `S_room`). Otherwise
            **`S_room`** is the exact non-refused subset of `S_single` (tested
            cleanly by `compatible_with_surviving(..., S_room)` over the same
            factored branches on the symmetry-quotiented component hypergraph of
            `Eligible(graph)` with zero cross-component Cartesian expansion and
            exact budgeted per-component satisfiability checks propagating
            `Stopped::Failed(Failure::WorkLimit)` via
            `Err(Failed::Metric(WorkLimit / OutOfBudget))` on budget
            exhaustion).
          - **Whole-assignment `Added` selection via `use_framed`:** every
            component's pinned-row framed `built` `Added` operations are guarded
            by **`act(C) AND use_framed`** (with Stage B framed `keep_off`
            `Added` ops further gated by `1 - g_pre_ko_cycle_framed` and
            pinned-pruned sole-option `Added::Add` further gated by
            `1 - g_ko_conflict_framed`), and every component's `single_room`
            `Added` operations are guarded by **`act(C) AND (1 - use_framed)`**
            (with Stage B `single_room` `keep_off` `Added` ops further gated by
            `1 - g_pre_ko_cycle_single` and pinned-pruned sole-option
            `Added::Add` further gated by `1 - g_ko_conflict_single`;
            simplifying directly to `act(C)` where `use_framed` /
            `g_pre_ko_cycle` / `g_ko_conflict` are constant or both builds
            produce identical operations—never splicing one component's framed
            build with another component's `single_room` build on the same
            assignment, and never triggered retroactively by a later
            freed-domain conflict inside `lowest_room`).
   - **Carrying context predicates, factored crossing exclusions, and
     row-sensitivity guards/witnesses through `Error::Constraint`,
     `ConstraintFailure`, and `RoomRequest` (`assembly.rs:2729`,
     `passes.rs:1381`, `draw/lowering.rs:1997`, `least_gaps.rs:179-209`,
     `lowering.proto:329, 423, 473, 920`, `values/encoding.rs:692`,
     `lowering/messages.py:1392`):** because an *unconditional* footprint can
     cross a matched band—or have an `opened.stated` order—only in one site
     assignment while keeping the exact same `(owner, layer, band)` or
     `SpatialOrder`, because one component can fail pre-discovery, stop
     post-discovery in `SingleCut`, or be refused while another enters `Decide`,
     and because a narrowed joint `Conflict` can contain either pure-binary
     exclusion rows (hiding coordinate axes—whether plain `g(C) == 0` OR
     pass-/mode-scoped such as `g_decide + g(C) <= 1`) or direct guarded `y`
     rows from a context/pass mode later dropped by `room_made` (or ineligible
     under `Correspondence` symmetry, joint structural `E_struct_joint`, or a
     different pass partition such as `g_decide == 1` when `S_room` leaves only
     `Allowed_SC`), predicates, factored exclusions, `Decide`-entry scopes,
     pass-scoped row guards, and pass-scoped geometric witnesses must survive
     the entire failure-to-room wire path:
     - **serialized `ActivationGuard` scope vs. in-process `RoomGuard`:**
       serialized **`ActivationGuard`** (`lowering.proto`) governs specifically
       the **`SingleCut`/`Decide` -> `ConstraintFailure` -> `RoomRequest` ->
       `least_gaps::room` wire boundary** (where room-build predicates such as
       `use_framed` do not yet exist!). At that wire boundary, every guarded row
       in `Conflict.rows` carries its full **`ActivationGuard guard = 10`**
       (`lowering.proto:473`, encoding both its `SiteContext` and its
       `GuardMode` / `reach_step`; unset = unconditional `GUARD_ALL` with empty
       context), and every `SingleCut`/`Decide` pass that lowers a geometric
       contradiction into **any** exclusion row—both plain `g(C) == 0` rows
       **and pass-/mode-scoped exclusion rows** (`g_decide + g(C) <= 1`,
       `g_decide + g(C) <= 1 + g_dec_bypass`, `g_sc_reaches(k) + g(C) <= 1`,
       `g_dec_reaches(k) + act(G) <= 1`, `g(C) <= g_sc_bypass + g_decide`,
       `g(C) + g_sc_bypass + g_dec_bypass <= 1`: `keep_off` `Explained` past
       `assembly.rs:443` in `decide`/`SingleCut`, `open_orders`
       required/per-shape exclusions, pre-`keep_off` cycles, fixed-edge merge
       cycles)—retains that exclusion's original geometric witness `Conflict`
       tagged with its exact `ActivationGuard` (and, for Stage B2
       `kept.ruled_out` exclusions, its exact `WitnessPropKind`, `prop_round`,
       and any mixed-cycle `cycle_wins` matching `keep_off.rs:1943-1971` and
       `differences.rs:1106-1225`, ensuring `single_cut_prop_stops` /
       `decide_prop_stops` carries the pass's `RoundConflict` list plus a
       matching `RoundVarCount` in `*_var_counts` whenever any
       `CycleWinPredicate` has `always_wins == false`!). **Narrowing-proof
       witness attachment (`differences.rs:1123`):** never let CP-SAT conflict
       narrowing (`Narrow`) discard a winning `y`-axis pre-solve or same-round
       cycle witness (for example, when two co-active same-round cycles—one
       `x`-only and one `y`-axis—justify the same algebraic exclusion row, OR
       when `Narrow` retains `{S=a}`'s `x`-only exclusion row and drops
       `{T=a}`'s co-active `y`-axis exclusion row even though materialized
       `positive_cycle` selects the `y` cycle on `(S=a, T=a)`!):
       1. whenever multiple conflicts back the same algebraic exclusion row,
          associate **all** potentially selected witnesses with that row (never
          dropping duplicates to one arbitrary witness before `Narrow`);
       2. for every **pre-solve `ConstraintError`** stop (which terminates an
          assignment deterministically BEFORE CP-SAT runs: `B_sc`/`B_dec`
          pre-`keep_off` cycles, Stage B2 `kept.ruled_out` stops, and
          `F_sc`/`F_dec` pre-solve stops at `step < s_solve`), attach EVERY
          `S_final`-satisfiable `y`-axis pre-solve witness directly to
          `Error::Constraint` / `ConstraintFailure.witnesses` under its exact
          deterministic activation predicate (`GUARD_SC_BYPASS` /
          `GUARD_DECIDE_BYPASS` for `B_sc`/`B_dec`, `act_wit(w)` with
          `CycleWinPredicate`s for Stage B2 `kept.ruled_out`, and step-preempted
          `GUARD_SC_REACHES(k)` / `GUARD_DECIDE_REACHES(k)` for `F_sc`/`F_dec`
          step `k >= 1`)—**independent** of which duplicate or co-active
          exclusion row CP-SAT's `Narrow` happened to keep! (Because
          `act_wit(w)` / `GUARD_*_REACHES(k)` is exact, an attached pre-solve
          witness activates on `A in S_room` **if and only if** materialized
          base Ledare actually stopped at and returned that witness on `A`!);
       3. for CP-SAT solve-time exclusions (`s_solve`, active only on
          assignments avoiding all pre-solve stops), attach all witnesses
          associated with every plain or scoped exclusion row retained in the
          narrowed joint `Conflict` core! Inside
          `needed_room`/`room_of`/`lowest_room` (strictly in-process, never
          serialized back onto `RoomRequest`!), every room-local exclusion and
          geometric witness carries an **in-process factored
          `RoomGuard { base: ActivationGuard, room_bits: Vec<(RoomBit, bool)> }`**
          conjoining `base` with any active room-build predicate literals
          (`use_framed`, `g_held_fallback`,
          `g_pre_ko_cycle_{build, single, framed}`,
          `g_ko_conflict_{build, single, framed}`) so two assignments sharing
          the same local context and crossing mode can differ on `use_framed`
          (or another room bit) without conflating their exclusions or
          witnesses;
     - `Error::Constraint` (`assembly.rs:2729, 2736`,
       `open_orders.rs:1735-1740`) carries pass-and-context-tagged
       `GuardedOrder { order, guard: ActivationGuard }` matching
       `if orders.is_empty() { opened.stated } else { orders }`: using guarded
       **`forced`** orders when completion fails inside `open_orders`
       (`open_orders.rs:1739`) before `opened.stated` exists (preserving the
       carried orders that trigger `room_of`'s framed build at
       `passes.rs:1043`), and guarded **`opened.stated`** when completion
       succeeded; `Option<GuardedCrossings>` (`None` when no eligible assignment
       completed discovery;
       `Some(GuardedCrossings { excluded, single_cut_bypassed, bypassable_excluded, single_cut_stopped, decide_excluded, decide_bypassed, decide_bypassable_excluded, decide_stopped, crossings })`
       when
       `S_final = Allowed(excluded, single_cut_bypassed, bypassable_excluded, single_cut_stopped, decide_excluded, decide_bypassed, decide_bypassable_excluded, decide_stopped, empty)`
       is non-empty, including `crossings = []` on bypassed/zero-crossing
       post-discovery failures, with `crossings` pre-filtered against final
       scoped compatibility
       `Allowed_SC U Allowed_Dec`/`Allowed_Dec`/`Allowed_SC`), and
       `Vec<GuardedConflict>` (`witnesses`);
     - `ConstraintFailure` (`lowering.proto:920`) adds
       `repeated GuardedOrder guarded_orders = 8;`, submessage
       `GuardedCrossings guarded_crossings = 9;` (unset = `None`, set = `Some`
       with `excluded` + `single_cut_bypassed` + `step`-ordered
       `bypassable_excluded` (with `b2_mode`/`prop_round`) + `step`-ordered
       `single_cut_stopped` + `decide_excluded` + `decide_bypassed` +
       `step`-ordered `decide_bypassable_excluded` (with `b2_mode`/`prop_round`)
       \+ `step`-ordered `decide_stopped` + `single_cut_prop_stops` +
       `decide_prop_stops` + scoped `crossings`), and
       `repeated GuardedConflict witnesses = 10;` (keeping fields `6`/`7`
       unchanged for siteless graphs), encoded and decoded by Rust
       (`values/encoding.rs:692`, `constraint_message`) and Python
       (`lowering/messages.py:1375-1420`, `_constraint_failure_message` /
       `_constraint_error_of`, preserving `HasField("guarded_crossings")`,
       `excluded`, `single_cut_bypassed`, `bypassable_excluded` (with `guard`
       and `step`), `single_cut_stopped` (with `guard` and `step`),
       `decide_excluded`, `decide_bypassed`, `decide_bypassable_excluded` (with
       `guard` and `step`), `decide_stopped` (with `guard` and `step`),
       `GuardedCrossing.scope`, `ActivationGuard` on `ConflictRow.guard`,
       `GuardedOrder.guard`, `GuardedConflict.guard`, and `StagedContext.guard`,
       and `witnesses`);
     - `crossings_failed` (`passes.rs:1381`) forwards `Option<GuardedCrossings>`
       verbatim (including `Some` with empty `crossings`), and callers such as
       `draw/lowering.rs:1997` construct a `RoomRequest` whenever
       `ConstraintFailure.guarded_crossings` is `Some` (with `S_final`
       non-empty, even when `crossings` is empty), copying `guarded_orders` into
       `RoomRequest.guarded_orders` (field 5), `guarded_crossings` into
       `RoomRequest.guarded_crossings` (field 6), and `witnesses` into
       `RoomRequest.witnesses` (field 7, `lowering.proto:423`, keeping fields
       `3`/`4` unchanged for siteless graphs);
     - `room_of` validates every `SiteContext` in `guarded_crossings.excluded`,
       `single_cut_bypassed`, `decide_excluded`, `decide_bypassed`,
       `single_cut_prop_stops`, and `decide_prop_stops`, every `RoundVarCount`
       and `VarCountTerm` in `single_cut_var_counts` / `decide_var_counts`
       (requiring non-empty `present_when` with valid `SiteContext`s and unique
       rounds), every `StagedContext`'s `guard` (`ActivationGuard`, requiring
       `guard.contexts.len() <= 1`, `guard.negated == false`, and
       `guard.reach_step == 0`), `step`, `b2_mode`, and `prop_round` in
       `bypassable_excluded`, `single_cut_stopped`,
       `decide_bypassable_excluded`, and `decide_stopped` (requiring
       `guard.mode == GUARD_ALL` in `bypassable_excluded`/`single_cut_stopped`,
       `guard.mode in {GUARD_DECIDE_ALL, GUARD_DECIDE_ACTIVE, GUARD_DECIDE_BYPASS}`
       in `decide_bypassable_excluded`/`decide_stopped`,
       `guard.mode == GUARD_DECIDE_ACTIVE` at `step = 0` in
       `decide_bypassable_excluded`, `step >= 1` in
       `single_cut_stopped`/`decide_stopped`, `b2_mode == B2_ALL` and
       `prop_round == 0` whenever `step >= 1`, and `prop_round == 0` unless
       `b2_mode == B2_PROP_TAKE`), every crossing's `context` and `scope`
       (requiring compatibility with `Allowed_SC U Allowed_Dec` for `ANY`,
       `Allowed_SC` for `SINGLE_CUT_STOPPED`, and `Allowed_Dec` for
       `DECIDE_ENTRY`, guaranteed by the producer's final scoped filter), every
       `GuardedConflict` witness (`prop_round == 0` when
       `prop_kind == WITNESS_NONE`; `cycle_wins` empty unless
       `prop_kind == WITNESS_PROP_CYCLE`; for every `CycleWinPredicate p` in
       `cycle_wins`: valid `relevant_state`, when `p.always_wins == true`
       requiring
       `period == 0 && settled_at == 0 && winning_exact.is_empty() && winning_residues.is_empty()`,
       and when `p.always_wins == false` requiring
       `!winning_exact.is_empty() || (period > 0 && !winning_residues.is_empty())`,
       `(period == 0 => settled_at == 0 && winning_residues.is_empty())`,
       `(period > 0 => all r in winning_residues satisfy r < period)`, **AND** a
       matching `RoundVarCount` for `round == w.prop_round` in the pass's
       `*_var_counts`!; and `prop_kind != WITNESS_NONE` requiring
       `guard.mode in {GUARD_NON_BYPASSED, GUARD_DECIDE_ACTIVE}`,
       `guard.reach_step == 0`, and `guard.negated == false`), and every
       **`ActivationGuard`** (`contexts`—every element non-empty, and when
       `contexts.len() >= 2` pairwise mutually exclusive!—`mode`, `reach_step`,
       `negated`, requiring `reach_step >= 1` iff
       `mode in {GUARD_SC_REACHES, GUARD_DECIDE_REACHES}`, **rejecting
       `negated == true` on `StagedContext.guard`, `GuardedOrder.guard`, and
       `GuardedConflict.guard`**, and permitting `negated == true` **strictly on
       `ConflictRow.guard`** with
       `mode in {GUARD_NON_BYPASSED, GUARD_DECIDE_ACTIVE}` and
       `reach_step == 0`) on `guarded_orders`, `ConflictRow.guard`, and
       `witnesses` against `room.request.graph.sites`, applies each
       `GuardedOrder` under the **canonical unified activation predicate
       `act(o.guard)`** (identical for both availability and application—since
       `o.guard.negated == false` is strictly validated at the boundary,
       evaluating
       `pass_cond(o.guard.mode, o.guard.reach_step) AND ctx_active(o.guard.contexts)`,
       honoring BOTH empty `contexts: [] => 1` AND `mode`/`reach_step`!) and
       each scoped `GuardedCrossing` directly under its carried guard alongside
       the recorded factored bypass and exclusion rows, rejects legacy untagged
       `orders`/`crossings` when `Graph.sites` is non-empty, and passes
       `conflict`, `witnesses`, `single_cut_prop_stops` / `decide_prop_stops`,
       `*_var_counts`, and the surviving assignment set **`S_room` (over
       `Eligible(graph)`, retained after `room_made` and its complete-assignment
       build-boundary fallbacks)** (`passes.rs:985`) to `least_gaps::reported`
       -> `least_gaps::room` (`least_gaps.rs:157-209`). **Unified
       room-eligibility AND solve restriction (`S_qual ⊆ S_room`,
       `least_gaps.rs:157-193`):** let
       `Q_rows = { r.guard : r in conflict.rows, row_across_rows(r, framed) }`
       and `Q_wits = { w : w in witnesses, across_rows(&w.conflict, framed) }`,
       and define the **qualifying row-sensitive subset `S_qual ⊆ S_room`**:
       **`S_qual = { A in S_room : exists q in Q_rows with act(q)(A) == 1  OR  exists w in Q_wits with act_wit(w)(A) == 1 }`**
       (with every positive keep-off / MP.10 / equal-coverage / post-discovery
       row carrying its full pass-, stage-, and exact-disjunction-scoped
       `ActivationGuard`, and every `kept.ruled_out` witness honoring exact
       round, `across_rows`, and whole-assignment `positive_cycle` preemption
       via `act_wit(w)`!):
       1. if `S_qual` is empty (`Surviving::Empty` across every `q in Q_rows`
          and `w in Q_wits`), return **`Ok(None)` (`Lowered::NoRoom`)**
          (propagating `Stopped::Failed(Failure::WorkLimit)` on
          `Surviving::BudgetExhausted`);
       2. **carry `S_qual` into BOTH the `hold = true` held-gap solve
          (`least_gaps.rs:164`) AND the `hold = false` free-gap solve
          (`least_gaps.rs:171`)**—and restrict freed `Added` replay and freed
          `access_bounds` survival checks to `S_qual`!—by adding the linear
          qualifying constraint
          **`sum_{q in Q_rows} act(q) + sum_{w in Q_wits} act_wit(w) >= 1`**
          into the freed `Constraints` model (omitted only when an unconditional
          `GUARD_ALL` empty-`contexts` row or non-preempted unconditional
          witness belongs to `Q_rows U Q_wits`, where `S_qual == S_room`
          statically). Thus an `x`-only assignment `{S=b}` with a cheaper
          feasible freed build can **never** hijack a room search opened by a
          `y`-sensitive sibling `{S=a}` in either the held-gap or free-gap
          solve!
   - **Freed-domain `Added` replay, ordered fixed single-cut `access_bounds`,
     fixed-edge insertion, and merge check under exact `RoomGuard`
     (`constraints.rs:1858-1909`, `least_gaps.rs:219-271, 334-346`,
     `graph_rows.rs:480-701`):** tag every recorded `Added` operation (`Add`,
     `Reflected`, `Summed`, `ReflectedAbout`, `OneOf`, `AtLeastApart`) with its
     exact in-process **`RoomGuard { base: ActivationGuard, room_bits }`**
     (covering `use_framed`, `g_held_fallback`, `g_pre_ko_cycle_*`,
     `g_ko_conflict_*`).
     1. *`Added` replay (`constraints.rs:1858-1909`, `least_gaps.rs:262-271`):*
        during `Constraints::freed` replay of `self.added[..until]` in exact
        recorded order (`i = 0..until`, with freed-domain big-M bounds and every
        recorded factored trigger, bypass, exclusion, and `room_of`
        row-sensitivity qualification row defining `S_qual`—or `S_build` in
        `needed_room`!):
        - whenever operation `i` (guarded by `RG`) fails during replay,
          **never** emit bare `g(C) == 0`—emit the exact factored **`RoomGuard`
          exclusion** (e.g., **`act(RG.base) + use_framed <= 1`** when `RG`
          carries `use_framed == 1`, leaving an assignment with the same local
          context and crossing mode on `single_room` `use_framed == 0`
          completely untouched!), and preserve base `least_gaps::freed`'s exact
          outcome distinction in replay order (`least_gaps.rs:262-271`):
          - a replay **`ConstraintError`** (`Held::ReflectionGrid` /
            `Held::OwnImage` in `Reflected` at `constraints.rs:717, 722` or
            `Held::OffGrid`/`Held::NotWhere` in `Summed` at `763, 767`) records
            `(RG, i)` in `F_freed_replay` (preempting later replay `Refused` ops
            on assignments where `RG` holds);
          - a replay **`Refused`** (64-bit unpinned overflow in `Add` at `591`,
            `Reflected` at `715`, `Summed` at `761`, or `OneOf` at
            `859, 891, 921`) records `(RG, i)` in `E_freed_replay_refused`,
            gated by avoiding earlier `F_freed_replay` entries (`j < i`);
        - let **`S_entry`** be the room-solve entry set (`S_qual` in `room_of`,
          `S_build` in `needed_room`). If **no** assignment in `S_entry`
          (refined by active `room_bits`) survives `Added` replay: return
          **`Stopped::Failed(Refused)`** (matching `least_gaps.rs:269`
          `Err(Failed::Metric(error))`) iff every assignment in `S_entry` hit a
          non-preempted replay `Refused`, and return **`Lowered::NoRoom`**
          (matching `least_gaps.rs:268` `Ok(None)`) iff at least one assignment
          in `S_entry` failed with a replay `ConstraintError` (not preempted by
          an earlier replay `Refused`).
     2. *Ordered freed-domain fixed single-cut `access_bounds`, fixed-edge
        insertion, and merge check (`least_gaps.rs:219-255, 334-346`,
        `graph_rows.rs:480-701`):* on the post-replay surviving set
        `S_after_replay ⊆ S_entry`, precompute any pre-existing freed difference
        cycles (`K_freed_pre_cycle` -> factored global `$binary.freed_pre_cycle`
        / `g_freed_pre_cycle`), then walk every fixed single-cut access
        `a_1, a_2, ...` (`None, None`, no cut picks) in **`lanes.graph.accesses`
        order** against the **same frozen pre-bounds freed-domain snapshot**
        (branching on `use_framed`, `g_held_fallback`, `g_pre_ko_cycle`,
        `g_ko_conflict`, `g_sc_bypass`, `g_dec_bypass`, or `g_decide` only when
        `a_i`'s pre-bounds view depends on that factored bit) under the Option A
        invariance / Option B proof-context `C_access` contract, assigning
        strictly increasing monotone freed-walk ordinals `r_0 < r_1 < ...` and
        tagging every outcome with its exact in-process **`RoomGuard`** `RG`:
        - for each access `a_i`, complete `access_lane` -> `lane_metal` ->
          `lane_bounds` before advancing to `a_{i+1}` (matching
          `least_gaps::unbounded` at `least_gaps.rs:241-255`):
          - `access_lane` structural checks (`530-572`, `Layout` refusal) and
            `lane_metal` `unjoinable` (`630`, `Rules` refusal) run **first**
            even when `g_freed_pre_cycle == 1` -> **`E_freed_refused`**
            (`Failed::Layout` / `Failed::Rules`);
          - `access_lane` envelope `proofs.distance` (`574-581`, when
            `!a_i.envelope.is_empty()`) and `lane_metal`
            `if !feet.is_empty() { proofs.check_differences()?; }` (`638`) /
            `separated` (`676`): intersect `act_room(RG_query)` with
            `g_freed_pre_cycle` -> **`F_freed_conflict`** (retaining `conflict`,
            preempting later refusals on `RG`!), and on `g_freed_pre_cycle == 0`
            record envelope mismatch (`579`, `Layout`) or
            `spaced.between`/`wide_space` (`657, 660, 667`, `Rules`) ->
            **`E_freed_refused`**;
          - `lane_metal` `Error::Geometry` obstruction (`693`) ->
            **`F_freed_obstructed`** (non-refusal `unbounded` stop, preempting
            later refusals on `RG`!);
          - `lane_bounds` (`491`) `Layout` / `Rules` / metric `Refused` ->
            **`E_freed_refused`**. Thus an earlier access `a_1`'s
            `Layout`/`Rules` refusal at step `k` precedes and wins over a later
            access `a_2`'s cycle query at step `j > k`, whereas an earlier `a_1`
            cycle or `Error::Geometry` obstruction at step `j < k` preempts
            `a_2`'s refusal!
        - **fixed-edge insertion (`least_gaps.rs:338-342`):** for every
          collected Stage 1 fixed edge `(RG, edge)`, check `freed.add`'s 64-bit
          unpinned range (`constraints.rs:591`): any overflow records
          `(RG, s_freed_add)` in **`E_freed_refused`** (`Failed::Metric`, gated
          by avoiding all earlier `F_freed_conflict U F_freed_obstructed` stops
          at `step < s_freed_add`, strictly **ahead of** fixed-edge merge cycles
          at `s_freed_least > s_freed_add`!);
        - **component-level fixed-edge merge check (`least_gaps.rs:343`):** on
          assignments avoiding
          `E_freed_refused U F_freed_conflict U F_freed_obstructed`, check
          co-active fixed-edge components and record every merge-time cycle
          `(RG, s_freed_least)` in **`F_freed_conflict`** with its conflict
          diagnostic. Emit exact factored **`RoomGuard`** exclusions for every
          `E_freed_refused`, `F_freed_conflict`, and `F_freed_obstructed` entry
          (e.g. `act(base) + use_framed <= 1`, leaving an assignment with the
          same local context and crossing mode on `single_room`
          `use_framed == 0` completely untouched!). If zero assignments in
          `S_after_replay` (split by active `room_bits`) reach `freed.least`:
          - propagate **`Stopped::Failed(Refused)`** (`Failed::Layout`,
            `Failed::Rules`, or `Failed::Metric`, matching
            `least_gaps.rs:232, 251, 253, 340`) iff **every** assignment in
            `S_after_replay` hit a non-preempted refusal in `E_freed_refused`
            (zero assignments stopped earlier in
            `F_freed_conflict U F_freed_obstructed`);
          - else return
            **`Room { gaps: None, conflict: Some(...), undetermined: None }`**
            (`unsolved`, `least_gaps.rs:219, 252, 345`) iff at least one
            assignment hit a non-preempted `F_freed_conflict` (pre-bounds or
            fixed-edge merge cycle);
          - else return
            **`Room { gaps: None, conflict: None, undetermined: None }`**
            (`unbounded`, `least_gaps.rs:241-250`) when every non-refused
            assignment hit `F_freed_obstructed`.
   - **Preserve all existing `NoRoom`, `Refused`, and `Room` outcome classes
     (`passes.rs:190, 1029`, `least_gaps.rs:179-271, 334-346`):**
     - return `Stopped::Failed(Refused)` (propagating `Failed::Layout` /
       `Failed::Rules` / `Failed::Metric`) whenever every previously-surviving
       assignment in `S_prev` (over `Eligible(graph)`) hits a non-preempted
       `ContextOutcome::Refused` (`on_grid` / `crossed_on_grid` / `add_wide` /
       `propagated` closure `found.add` / `stated_choices` `one_of` / etc., i.e.
       `S_prev \ R_stage` is empty) at `SingleCut` discovery, `Decide`
       discovery, `build`, `finding`, `single_room` Pass 2, framed `built`,
       **`Constraints::freed` `Added` replay** (`least_gaps.rs:269`), or
       **freed-domain `access_bounds` / fixed-edge `freed.add`
       (`least_gaps.rs:251, 253, 334-342`)** (matching `crossings_failed` /
       `room_failed` at `passes.rs:190, 1384`);
     - keep `Lowered::NoRoom` for every existing case: non-native rows; in
       `needed_room`, `< 2` rows with no frames or `built` returning `None` (no
       surviving assignment in `discovery_crossings` or `S_build` empty after
       build `ConstraintError`s); in `room_of`, `S_0` empty or `room_made`
       returning `None` (`S_single` empty after `ConstraintError`s or
       `found.constraints.pinned.is_empty()`—no pinned variables,
       `passes.rs:1035`), `< 2` rows (`least_gaps.rs:186`), or neither any
       `S_room`-compatible raw row in `conflict.rows` nor any
       `S_room`-compatible core witness in `witnesses` relating coordinates
       across rows (`least_gaps.rs:189`, i.e. `S_qual` is empty); and in both,
       `freed` failing across all assignments in `S_entry` (`S_qual` in
       `room_of`, `S_build` in `needed_room`) during `Added` replay with at
       least one non-preempted replay `ConstraintError` (`least_gaps.rs:268`
       `Ok(None)`);
     - keep every existing `Lowered::Room` outcome class: feasible
       `Room { gaps: Some(...), .. }`; freed-domain conflict across all site
       alternatives—including when every non-refused assignment hits a
       freed-domain access-walk cycle or fixed-edge merge cycle
       (`least_gaps.rs:252, 345`)—preserving its conflict diagnostic in
       `Room { gaps: None, conflict: Some(...), undetermined: None }`
       (`unsolved`, `least_gaps.rs:219`); freed-domain undetermined
       (`Room { gaps: None, conflict: None, undetermined: Some(...) }`); and
       freed-domain access-lane obstruction
       (`Room { gaps: None, conflict: None, undetermined: None }`, `unbounded`,
       `least_gaps.rs:241-250`) when every non-refused satisfiable joint
       assignment is ruled out by freed-domain `Error::Geometry` obstruction
       (with no non-preempted conflict).

### 3. Generalizing the three lowering primitives

To avoid adding a new bespoke flag per construction family, generalize three
lowering primitives under strict geometric contracts:

1. **General `CopperGroup` (superseding hardcoded `Junction.joint`):**

   - **Validated membership:** because `proofs::one_conductor` returns `true` on
     a shared join token before checking net or layer (`proofs.rs:1833`),
     `reading` / `proofs` must validate that every member of a `CopperGroup`
     exists, draws on `group.layer`, and belongs to `group.net` (refusing
     mixed-net or cross-layer groups).
   - **Run ownership and overlapping groups:** join tokens are stamped onto the
     *physical run footprint* owning each member segment
     (`segment -> run[0].name`, as in `joint_regions`,
     `graph_footprints.rs:2030`) plus member via pads and covering rectangles.
     Distinct groups never merge transitively unless explicitly united in one
     group, preserving spacing between unrelated same-net shapes.
   - **Unconditional whole-group connectivity before join-token stamping
     (`proofs.rs:1825-1835`):** because `proofs::one_conductor` (`1833`)
     immediately returns `true` on any shared join token before checking
     anything else, same net, same layer, and local overlap per covering
     rectangle are insufficient (they still allow two disconnected member
     subsets inside one `CopperGroup` to skip spacing!). Therefore, **before
     stamping a group's join token onto any footprint—unconditionally, even when
     no minimum-area waiver is requested**—`reading` / `proofs` must validate
     that every covering rectangle's edges are valid `Expr` expressions over
     member pad/segment edges with non-negative extent and **prove that all
     token-bearing footprints of the `CopperGroup` (every member segment's
     owning physical run footprint, every member via pad on `group.layer`, and
     every covering rectangle of the group) form one single connected same-layer
     overlapping union across every admitted cut mode of member vias** (refusing
     any `CopperGroup` whose overlap graph can split into `>= 2` disconnected
     components!). Every covering rectangle is emitted as a full `Footprint`
     participating in `open_orders`, `keep_off`, `proofs::lacks`,
     `realization::filled`, and `finish`.
   - **Cut-census connectivity (`via_choices::room_targets`,
     `via_choices.rs:363-395, 440-485`):** because `room_targets` builds its
     conductor union-find (`parent`) from `graph.segments`, `Via.on`,
     `graph.accesses`, and native pin pieces (reading `first.drawn` only to
     count cuts!), two cuts sharing an upper conductor whose lower pads are
     bridged solely by a validated `CopperGroup`'s covering rectangle would
     otherwise be counted as two separate unique targets (`vias.len() == 1`).
     Therefore, inside `via_choices::room_targets`, **union all member vias
     (`key(standing(nodes, &v), &group.layer)`) and member segments
     (`key(standing(nodes, &s.start), &group.layer)`) of every validated
     `CopperGroup` on `group.layer`** into one conductor root alongside
     `graph.segments`, `Via.on`, and `graph.accesses`!
   - **Connected-union minimum area:** building on that unconditional
     whole-group connectivity proof, a member segment may waive its individual
     `least_length` only when a **proved lower bound on the area of that
     connected same-layer union** (accounting for overlap among member shapes
     and covering rectangles across all allowed cut ways, or proved overlap with
     a qualifying native-metal component of the same net and layer) meets
     `tech.min_area(layer)`.

2. **Bounded free-end overhang (evaluated against directed tails):**

   - [decisions/routing.md](../internal/decisions/routing.md)
     (`"A run meets its minimum area with the pads at its ends"`) rejected
     unconstrained variable run extensions because moving edges need their own
     clearance orders. The unmerged follow-up (`ee575d697`) already introduces a
     concrete baseline (directed tails on 2-join wires).
   - Any lowering-level free-end overhang must enforce:
     - **Finite grid domain:** `0 <= overhang <= max_overhang` (capped at the
       worst-case area/pin-landing requirement on the grid so discovery boxes
       stay bounded).
     - **Eligible endpoints:** only an unconstrained free end of a straight run
       (never an internal stop, collinear continuation, or boundary-pinned end).
     - **Full physical participation:** the physical footprint edge incorporates
       `± overhang` across `discovery`, `open_orders`, `near_sides` (pad-side
       checks), `cell_box` and frame extents, `Decision.point` replay, and
       exported pin geometry (explicit policy: `Export` includes the overhang
       when the extension is what provides the required `pin_lengths` landing
       area).

3. **Interval `access_lane` (optional / staged, lifting `one_place`):**

   - Reserving the full bounding strip
     `[low_x + landing.x0, high_x + landing.x1]` in `lane_metal` is
     conservative: an obstacle at one side of a wide window can reject the whole
     strip even when clear `x` values remain. The implementation must choose
     explicitly between accepting that conservative restriction (with a clear
     refusal naming the obstacle) or modeling clear subintervals / obstacle
     disjunctions.
   - Must validate non-empty, on-grid `[low_x, high_x]` intervals, track
     relative row/frame motion, handle `envelope` vias honestly (`access_lane`
     at `graph_rows.rs:573-580` currently proves only common `y`, not each
     envelope via's `x` reach relative to `landing` from the pin window—so
     interval access must either derive envelope `x` reach from constraints or
     restrict interval access when envelope `x` is uncoupled), and project the
     selected landing and room bounds by `(site, chosen_alt, cut_option)` into
     `Decision.bounds`.

### 4. Failure explanation across disjunctions

`Parts` narrowing in `cpsat.cc:1040` is best-effort (capped at
`kPartTrials = 32` trials per level and half the diagnostic budget); rows with
no part membership survive a level, and dropping either part removes a row
shared by two parts. Moreover, `Members::of_row` (`conflicts.rs:158`) looks up
`row.names` and `point_of(var).0` in `part.members`, so a variable named
`$binary.site.S.alt` will **not** match a part whose member list only contains
`S`.

The diagnostic contract therefore specifies:

1. **Explicit row provenance:** every site one-hot row, activation row, guarded
   order/coverage row, and cross-site symmetry row records its owning site
   name(s) explicitly in `row.names`, so `Members::of_row` maps them accurately.
2. **Focus first, then re-narrow each branch with full branch semantics held:**
   - Run normal `Parts` + row narrowing on the full problem to focus the
     contradiction and inspect the final narrowed core's row provenance.
   - **No site implicated:** report the ordinary contradiction directly (zero
     per-alternative solves).
   - **One site `S` implicated:** do *not* pin `b[S, alt] = 1` inside the
     already-UNSAT core (which can only return UNSAT without explaining `alt` or
     may rediscover an independent contradiction). Instead, start from the
     retained contextual rows of the `Parts`-focused problem and, for each
     allowed alternative `alt` of `S`:
     - **Resolve known `enforcement` guards first, then substitute inactive
       variables and absent proxies (`0`) with full provenance:** before calling
       `Narrow` (`cpsat.cc:990`), either:
       1. resolve known binaries (`b[S, alt] = 1`, `b[S, alt'] = 0`, every
          auxiliary context guard `g(C)` containing `(S, alt')` to `0`, any
          single-site `g({(S, alt)})` to `1`, and determined complements such as
          `$binary.proxy_off.<k> = 1 - g_proxy`) against every retained row's
          **`row.enforcement` guard FIRST**: **drop** any row whose
          `enforcement` column resolved to `0` (vacuously satisfied—including
          inactive branch MP.10 / `equal_statements` rows, inactive
          `$crossing.k` penetration bounds, and active proxies'
          `$binary.proxy_off.<k>` zero pins), **strip `row.enforcement = None`**
          and tag the row as **branch-modified** (recording `col == 1`) when its
          `enforcement` column resolved to `1`, and preserve
          `row.enforcement = Some(col)` intact when `col` remains open;
       2. then substitute those known binaries, `0` for every private variable
          and auxiliary (`inside`, `past`, `z`, `opt`, `c[G, C, k]`, private
          coordinates) guarded by `(S, alt')` or an inactive `g(C) = 0`, and
          **`$crossing.k -> 0` for every absent crossing proxy whose `g_proxy`
          resolved to `0`** (matching the solve's inactive zero pin
          `$binary.proxy_off.<k> => $crossing.k == 0`, so every inactive zero
          pin simplifies cleanly to `0 == 0` with zero false contradictions even
          when `edge.variable + offset` is non-zero or outside `[-kBox, kBox]`,
          while active classifications' `g_proxy = 1` unchosen/pruned options
          keep their now-unconditional penetration bounds intact!), tagging
          every retained row whose terms or bounds were altered by substitution
          as **branch-modified** (recording which fixed literals modified it);
       3. or retain every inactive auxiliary's zeroing and
          `$binary.proxy_off.<k> => $crossing.k == 0` rows as non-droppable
          assumptions. Never delete an inactive branch's zeroing rows while its
          variables remain in shared equalities such as `SameMetal` equal
          coverage;
     - **Handle 0-term rows guard-awarely before `Narrow` (`cpsat.cc:1034`,
       `metric.rs:1375`):** `Narrow` rejects rows with no terms
       (`columns.empty()`). After resolving known enforcement guards and
       substituting fixed literals, filter all 0-term rows before invoking
       `Narrow`: drop satisfied 0-term rows (each finite bound holding at `0`);
       if a 0-term row is violated (`0 < lower` or `0 > upper`) and
       **unconditional (`row.enforcement.is_none()`)**, report that original row
       and the fixed branch literals directly as a 1-row contradiction without
       calling `Narrow` (branch-dependent if `(S, alt)`-owned or
       branch-modified, branch-independent only if already unconditional and
       0-term in the unmodified model); if a violated 0-term row still carries
       an **open guard (`row.enforcement == Some(open_col)`)**, do **not**
       report a 1-row contradiction—rewrite it as the equivalent 1-term linear
       row `open_col == 0` (matching `conflict_of`) before calling `Narrow`;
     - **Re-narrow** the substituted problem (or the un-substituted problem with
       `b[S, alt] == 1` and all inactive-auxiliary zeroing rows held as
       non-droppable assumptions) under a bounded slice of diagnostic budget;
     - **Sound branch-independence and feasibility fallbacks:** a branch's
       narrowed core is branch-independent **only** when every row in the core
       is verbatim unmodified from the original model—neither `(S, alt)`-owned
       nor branch-modified under substitution, and using neither
       `b[S, alt] == 1` nor any inactive-auxiliary zeroing assumption under the
       assumption-held variant (verified directly against the original
       unmodified rows if needed). Only then stop per-alternative blaming and
       report that unmodified core directly; if a branch subproblem is feasible
       within the `Parts`-focused slice (for example, because the true
       contradiction needed rows outside the `Parts` slice), fall back to the
       full joint narrowed core. Otherwise render why each alternative failed in
       the diagram's words.
   - **Multiple interacting sites implicated:** report the joint narrowed core
     naming the implicated sites (no combinatorial cross-product).
   - **Budget exhaustion or post-solve failure:** if diagnostic budget expires,
     report kept `Parts` and any completed per-alternative findings in the
     standard budget-stopped format; if a feasible solve later fails
     `proofs::lacks` or `finish` on the materialized graph, surface the ordinary
     unconditional proof/finish diagnostic (and treat it as a model defect to
     fix).

### 5. Scoped completeness and per-PDK qualification

Rather than making unbounded completeness claims, the proposal separates three
verifiable guarantees:

1. **Catalogue structural proofs (PDK-independent unit tests):** verify symmetry
   involution closure (`T(T(alt)) == alt` for `mirror_x`, `mirror_y`,
   `half_turn`), typed public-reference bindings, and inactive-auxiliary pinning
   to `0`/`$zero` across the catalogue schema.
2. **Model-level exactness and independent oracle:** when CP-SAT concludes
   within its work and conflict limits, it is exact for the encoded linear/
   integer model (a budget stop yields `WorkLimit`/`OutOfBudget`, and a feasible
   model can still fail `proofs::lacks`, `realization`, `finish`, or foundry DRC
   if a rule is omitted from the model). To verify that the guarded encoding
   itself misses no legal catalogue solution and invents no illegal one, small
   fixtures are checked against an **independent reference oracle** that:
   - enumerates **joint site assignments** (the Cartesian product of allowed
     alternatives across interacting sites, filtered by symmetry bijections
     where mirrored) and supported cut modes through the ordinary materialized
     lowering;
   - scores every enumerated branch with the **exact same full lexicographic
     objective tuple** as guarded lowering—adding back any cut-room cost that
     `via_rows.rs:846` drops as a constant when a single-option `CutChoice`
     emits no binary, plus any construction-preference tier;
   - **aligns model feasibility with the hard per-shape exclusion:** because
     ordinary `open_orders` (`open_orders.rs:987`) leaves an all-ruled-out pair
     to `proofs::lacks` (allowing a `decide` model to stay feasible and fail
     only later at `draw`), whereas guarded lowering excludes a proved
     single-rectangle non-`one_conductor` same-layer 4-direction impossibility
     at the draw-proof-required lower-bound gap (`proofs.rs:3207`, using
     individual rectangle static width rather than connected-piece width at
     `open_orders.rs:1070`) via `g(C) == 0` *before* the solve, the oracle
     independently evaluates that same per-shape exclusion rule on each
     enumerated materialized reference branch before comparing model feasibility
     and optimal full objective against guarded lowering; and
   - **verifies proof/realization outcomes separately:** for every enumerated
     branch excluded by the per-shape rule, check ordinary materialized
     `decide`: if ordinary `decide` is already infeasible, record ordinary
     infeasibility separately (no `draw` point exists); if ordinary `decide`
     produces a point, assert that ordinary `draw` / `proofs::lacks` fails with
     a separation failure for the identified shape pair (confirming the
     exclusion never discards a proof-legal branch). Separately assert that the
     winning guarded solution passes `materialize` + `draw_pass`
     (`Constraints::check`, `proofs::lacks`, `drew_checked`, `realization`,
     `finish`), so any model defect is caught without being conflated with model
     infeasibility.
3. **Bounded per-PDK finite-grid qualification suite:** each PDK package
   (`gf180mcuD`, `sky130A`, and each future PDK) qualifies each construction
   family across a **stated, bounded fixture matrix**:
   - **Offset axis (concrete endpoints):** every `5 nm` manufacturing grid point
     from `0 nm` to `2500 nm` on `gf180mcuD` (`501` points, crossing a `2000 nm`
     coarse envelope boundary) and `0 nm` to `2000 nm` on `sky130A` (`401`
     points, crossing a `1500 nm` coarse envelope boundary)—testing **both
     sides** of the hand-off to unconditional `two_vias` (exact envelope cutoffs
     confirmed in [Open](#open), 3).
   - **Matrix dimensions stated explicitly:** window widths (1-escape-wide in
     v1; wider windows only once interval `access_lane` is qualified), track
     heights and row/frame gap settings, cut modes (`1-cut`, `2-cut x/y`,
     matched enclosures, `no_end_pads`), stack depths (`m1 -> m2` in v1; taller
     stacks qualified separately), pin forms (`pin = True`, edge pins,
     2-join-only and multi-stop wires), and neighbor contexts (clear, m1
     crossing escape, adjacent track, and interacting pairs of sites).
   - **Lowering vs. DRC:** lowering + `proofs::lacks` + `drew_checked` run
     exhaustively across every point of the stated fixture matrix; foundry DRC
     runs on transition boundaries and sampled points (sampled DRC establishes
     DRC compliance on the sampled points, not unrun combinations).

## What was measured

Two sets of local measurements informed this proposal:

1. **Exact 128-bit bound propagation in `Settled` (open PR #312, not yet merged
   on `main` `8bfb8b69c`):** decide-pass trace replays (`-c opt`,
   `kTieRun = 24`, bit-for-bit identical tie outcomes) reduced `folded_cascode`
   (`gf180mcuD`) from 24.25 s to 11.98 s (1,040 → 130 coordinate tie solves,
   52.34 → 19.68 deterministic units), `current_dac` (`gf180mcuD`) from 12.42 s
   to 5.59 s (632 → 0, 33.52 → 9.90 units), and `mirror_bank` (`gf180mcuD`) from
   3.54 s to 1.91 s (437 → 8, 10.59 → 5.47 units).
2. **Synthetic trace-replay stress probe (uncommitted local probe in
   `scratch/construction-choice/probe.cc`, `-c opt`, not independently
   reproducible from this PR's diff):** replayed `lower --trace` decide-pass
   traces of `folded_cascode_gf180mcuD`, `current_dac_gf180mcuD`, and
   `mirror_bank_gf180mcuD` while injecting 20 synthetic 3-way construction sites
   (`reach_u` / `reach_l` / `two`) attached to real via anchors, each with 4
   nearest real neighbors and 4-way conditional separation on both reach-bar and
   second-via shapes (`+720` binaries in the uncontested regime: `20 × 4 = 80`
   site binaries plus `20 × 4 × 8 = 640` conditional neighbor-order binaries;
   `+740` in the contested regime adding `10 × 2 = 20` obstacle-clearance
   binaries on even sites):
   - Lead optimization levels on `folded_cascode_gf180mcuD` moved from 10.4 s
     (40 conflicts) to 13.4 s (36 conflicts), with similar modest growth on
     `mirror_bank_gf180mcuD` (1.3 s → 1.8 s, 8 conflicts) and
     `current_dac_gf180mcuD` (~8.2 s, 11 conflicts).
   - Tightened big-M matched or beat native CP-SAT `enforcement_literal` by 5–20
     % across those synthetic replays (both on injected sites and on converted
     baseline big-M rows).
   - Leaving inactive neighbor-order binaries unconstrained (`sum(z) >= b`)
     inflated binary tie-breaking 3×–11×, whereas exact gating
     (`sum(z) == b_active`) eliminated phantom tie-breaks.
3. **Multi-frame scaling lesson ([frame_fill.md](frame_fill.md), Step 4b):**
   lowering five frames of `fd_ota` flat stalled on thousands of cross-frame
   `open_orders` choices, showing why coarse symmetry-orbit envelope gating and
   hierarchical subcells (`frame_fill.md`, Steps 6–7) are essential.

## What it deletes, and what stays

This proposal is held to leaving materially fewer expansion rules than it finds.
Rebased after the unmerged Rule-E follow-up (`ee575d697`, which already removes
step 5's keeper heuristics and adds directed tails):

- **Deleted:** `expansion/facing.rs`'s tight PDK pad/cut/margin bounds and
  `hand_off`; `expansion/reach.rs`'s two-pass candidate matching, `unlike`
  symmetry rollback, and the reach rollback loop (`today` / `Once::Again`)
  inside `expand_freeing` (`expand.rs:214`, keeping `expand_freeing` itself for
  `stick_expand --free=` track-order search); `Expanded.apart` and its consumer
  plumbing in `failure_words.rs` and `diagram.py`; and bespoke `Junction.joint`
  / `j.piece` checks once superseded by `CopperGroup`.
- **Stays:** `Lack.unseparated` (a general proof diagnostic in `lowering.proto`
  distinguishing separation failures from corner/unfilled failures, independent
  of `Expanded.apart`); design-intent filtering in expansion (`excepted` on
  source/drain contacts, `cuts` compatibility, explicit author statements); and
  the sweep, NAND, and `drains_reached` qualification fixtures.

## Steps

Nothing touches `stick/expansion/` until PR #312, the unmerged Rule-E follow-up
(`ee575d697`), and the active expansion PRs in [frame_fill.md](frame_fill.md)
(`#302`, `#306`, `#310`) have merged.

0. **Gate — Stage 2 lowering-only vertical slice (throwaway prototype).** Wire
   `opposing_joins_on_track` through `choices_of`, `graph_footprints`,
   `discovery`, `open_orders`, `keep_off`, `decide`, and `materialize` +
   `draw_pass` on top of PR #312, without editing `stick/expansion/`. Verify
   **architectural correctness first, then performance**:

   - **Step 0 expectation matrix by `## Open` sign-off choice:** because
     [Open](#open) leaves architectural scope choices for user sign-off before
     Step 0 begins, each sign-off choice fixes an unambiguous executable Step 0
     expectation for every fixture below (so no fixture silently passes by
     miscompiling an unsupported case). **Precedence rule (conjunctive
     acceptance):** a fixture MUST pass by joint modeling + materialized-oracle
     agreement **if and only if EVERY applicable selected choice in
     [Open](#open) supports it**; whenever **ANY** selected choice in
     [Open](#open) excludes a feature present in the fixture, **explicit
     validator rejection takes precedence** (verifying the corresponding
     validator rejects that site or interacting component with a clear
     diagnostic and never silently miscompiles it!):
     - **`## Open` #1 — Option A (checked invariance restriction) vs. Option B
       (full contextual `g(C)` joint modeling):**
       - *Invariant, non-boundary-changing fixtures* (all single-site offset,
         symmetry, independent-component, room/replay, `CycleWinPredicate`,
         `S_qual`, `filter_for_assignment` multi-component native-metal, Phase
         2, `CopperGroup`, `$len.<seg>`, difference-only dry boxed-domain,
         `enforcement_column`, `RoomGuard`, serialized `Decision`, and 5 nm
         `settle` regressions, plus Option A single-site fixed-edge actual-query
         cycles—explicitly **excluding** the single-site pre-existing
         upper-terminal parallel-via fixture under Option A and the single-site
         3-stop end-of-track external-run fixture under Fixed External Run
         Boundaries!): **MUST pass by joint modeling and match the materialized
         reference oracle under BOTH Option A and Option B** (subject to the
         precedence rule above).
       - *Invariance-violating single-site AND multi-site fixtures* (any fixture
         where a site changes another site's or non-site via's `room_targets`,
         `coupled_groups`, cut options, preferred axes,
         `Clusters.{pairs, before, tight, gaps}` including guarded
         difference-edge proximity, pad sides, `lane_metal` `separated` /
         multi-group joint `Pick`, `open_orders` filtering/pruning/per-shape
         exclusion, or `keep_off` classification/propagation—specifically: the
         **single-site pre-existing upper-terminal parallel-via fixture**, the
         two-site fixed-`$native` parallel-via `room_targets` fixture, the
         contextual `CutChoice` group-switch fixture, the third-site
         `Clusters.{pairs, before, tight, gaps}` & pad-side fixtures, the
         third-site `lane_metal` `separated` & multi-group `Pick` fixtures, and
         the multi-site `open_orders`/`keep_off` interaction fixtures): **under
         Option B, MUST pass by joint contextual `g(C)` modeling and match the
         materialized oracle; under Option A, MUST pass by explicit
         checked-invariance rejection of the violating site or interacting
         component (naming the violated invariant and never silently
         miscompiling stale targets, groups, clusters, or orders!).**
     - **`## Open` #2 (bullet 1) — Canonical run key + guarded endpoints +
       replay remap vs. Fixed external run boundaries (v1):**
       - *2-join-only wires owned entirely by the site (boundary/existence
         varying across alternatives, including `native_ends` rebuilt
         `runs`/`alias`/`continued`):* **MUST pass by guarded-endpoint modeling
         and match the materialized oracle under BOTH choices** (subject to
         `## Open` #1 precedence).
       - *External boundary-changing straight runs (single-site OR multi-site,
         where a site alters an external multi-stop run's `run[0].name` or outer
         endpoint—specifically the single-site 3-stop end-of-track
         `Export.run`/`Width`/`Within` fixture, external `native_ends`, and
         external `CopperGroup` run-owner remapping):* **under Canonical Run
         Key, MUST pass by guarded-endpoint modeling + `materialize` run-owner
         remap; under Fixed External Run Boundaries, MUST pass by explicit
         validation rejection of the boundary-changing site (taking precedence
         over general single-site modeling and never silently miscompiling with
         stale `run[0].name`!).**
     - **`## Open` #2 (bullets 2–3) — One-sided `cuts` & `brackets`:** one-sided
       `cuts` on a shared via passes by inheritance onto the shared via
       (`reach.rs:268-274`) if inheritance is selected or by omitting single-via
       sharing if excluded; bracketed joins pass by explicit
       exclusion/unconditional fallback in v1 unless per-alternative bracketed
       modeling is selected.
   - **Independent reference oracle (concrete Step 0 fixture values):** run on
     `gf180mcuD` and `sky130A` (5 nm grid) across the **site-bearing boxed
     CP-SAT domain** (active coordinates anchored within `[-kBox/2, +kBox/2]`,
     matching base Ledare's `constraints.decide` domain; difference-only
     coordinates past `kBox/2` are tested explicitly by the difference-only dry
     anchoring fixture below!), enumerating **joint site assignments** on
     interacting fixtures, scoring every branch with the full lexicographic
     objective including constant single-option cut costs (`via_rows.rs:846`),
     applying the same independently evaluated per-shape exclusion rule (using
     the draw-proof-required gap at `proofs.rs:3207`) to each enumerated
     reference branch before comparing model feasibility/cost (recording
     ordinary `decide` infeasibility separately, asserting a separation failure
     for the identified shape pair whenever an excluded branch produces an
     ordinary `decide` point, and separately asserting that the guarded winner
     passes `materialize` + `draw_pass` / `proofs::lacks` / `finish`):
     - single-site offset fixtures at `0, 100, 520, 1000, 1800, 2200 nm` on
       `gf180mcuD` (spanning a `2000 nm` envelope) and
       `0, 100, 400, 800, 1400, 1700 nm` on `sky130A` (spanning a `1500 nm`
       envelope) covering all four alternatives, `1-cut` / `2-cut x/y`, matched
       enclosures, and `no_end_pads(at=...)`;
     - 2-join-only (modeled under both [Open](#open) #2 choices) and 3-stop
       end-of-track `Export` / `Export.run` / `Width` / `Within` fixtures
       (modeled under Canonical Run Key vs. explicitly rejected under Fixed
       External Run Boundaries) verifying stable run ownership and replay, plus
       an explicit `SpatialOrder` naming both `upper_via` and `lower_via`
       (`graph_rows.rs:1427`) verifying that shared-via alternatives are
       disqualified before `SingleCut`/`decide` while `two_vias` stays eligible;
     - a branch-local `open_orders` pruning fixture where an active alternative
       fixes a column between two boxes of another object (`open_orders.rs:931`)
       so all whole-object orders are ruled out under branch differences while
       per-shape clearance succeeds, plus a multi-context interaction exercising
       `one_conductor` (`CopperGroup`/join-token toggling on already-active
       footprints in both `sides.rs:371` and `open_orders.rs:1598`, including a
       stated order in `held` whose candidate is filtered out by `one_conductor`
       and must still be enforced via guarded `late`, `open_orders.rs:512`),
       `graph_rows::joined` layer changes (`open_orders.rs:1780`, including a
       stated order in `held` whose choice exists with mismatched `layers` and
       must fall through to guarded `late` without barring all choice binaries,
       `open_orders.rs:511`), `offer` filtering, sequential closure updates,
       per-shape exclusion vs. `proofs::lacks`, context-indexed `holding_orders`
       (`open_orders.rs:455`), and symmetry linking (`order_terms`,
       `open_orders.rs:697`);
     - `SameMetal` equal-coverage crossing (including (i) a **fixed-position
       equal-coverage crossing** where `at - reference` is fixed by branch
       differences so `crossing_points` at `keep_off.rs:2760` returns one point
       and `places_stated` at `keep_off.rs:2643` returns empty `places`—
       verifying active baseline coverage folds into branch `C_B`'s constant
       `fixed_B(m)` (emitting `enforcement_column = g_active => 0 >= 1` when
       `summed_B.is_empty()` and `constant_B.abs() > allowed`,
       `keep_off.rs:3065-3085`, while staying feasible rather than emitting
       `0 == g` when within tolerance, and contributing `0` on the inactive
       branch!), (ii) a **coprime baseline/moving GCD normalization regression
       (`keep_off.rs:3043-3108`, `cpsat.cc:219`)** where a branch's fixed
       baseline `covered(first, member)` is coprime to a large moving slope
       coefficient so moving it into a linear guard term would drop
       `divisor = gcd` to `1` and overflow `kMostActivity = 2^62`—verifying
       folding active baselines into `constant_B` keeps
       `divisor_B = gcd(moving_only)` identical to materialized base
       `shares_held` and passes `RowsOf` cleanly under
       `enforcement_column = g_active`, and (iii) a crossing whose fixed overlap
       holds under branch-local differences and a 2-site / shared-track
       classification switch where an unconditional or site-owned footprint
       changes path and a grid refusal in one joint assignment leaves other
       assignments with the same owner alternative feasible, `keep_off.rs:1542`)
       and regular `keep_off` (including MP.10 1% gate-area budget with an
       inactive branch, multi-round `propagated` sole-option expansion across
       footprints, and a context-local difference cycle at `keep_off.rs:1965`),
       plus a branch-specific off-grid crossing test;
     - 2-site symmetry (`mirror_x`, `mirror_y`, `half_turn`), 2-site unmirrored
       interacting neighbor fixtures (enumerating all up to 16 joint
       assignments), pad-side fixtures covering both an Option-A invariant
       non-site via approaching a site-only footprint (`via_rows.rs:968`) and a
       third site changing cluster gap or eliminating all sides of an
       unconditional via-neighbor pair in only one assignment
       (`sides.rs:385, 463`), and transitive `arrays_near` fixtures covering
       `Clusters.pairs` (site block pushing two unconditional vias across
       `n * n`), `Clusters.before` (unconditional via vs. pre-existing cuts,
       `array_rule.rs:724`), and difference-closure proximity changed by a
       site's guarded difference edge on shared coordinates without adding a cut
       block (`assembly.rs:500`, `array_rule.rs:602`, `constraints.rs:1808`,
       matching the materialized reference oracle);
     - a freed-domain fixed-single-cut room-replay fixture (`needed_room` and
       `room_of`, covering resolvable site switch, original-build `Added`
       recording replayed via `Constraints::freed` without reclassifying
       `keep_off` (`keep_off.rs:1542`), authored `Stated::Sided` preservation
       (`assembly.rs:443, 1937`), `one_of` recording both unpruned
       `Added::OneOf` and sole-option `Added::Add` (`constraints.rs:831, 889`)
       with equal-coverage/MP.10 rows kept transient
       (`keep_off.rs:1827, 2579, 3209`), the 2-variable `$crossing.k` proxy
       preserving `Rounds` propagation (`keep_off.rs:2073`), preserving base
       `kept_beyond`'s exact `[0, deepest]` interval (`keep_off.rs:543-562`) on
       active classifications (`g_proxy == 1`) via
       `enforcement_column = g_proxy`—explicitly testing **BOTH** that an active
       unchosen proxy cannot take negative penetration (`>= 0`) to subsidize
       another active crossing past MP.10's 1% budget (`keep_off.rs:3150`)
       **AND** an **active, unchosen/pruned MP.10 proxy regression**
       (`sign = -1`, `edge.variable + offset = kBox + 1`,
       `deepest = kBox/2 + 1`, budget allowing that depth—verifying
       `$crossing.k` can sit inside the box at `kBox/2` identically to base
       `kept_beyond` instead of being falsely forced outside
       `[-kBox, kBox]`)—while pinning absent classifications (`g_proxy == 0`) to
       `$crossing.k == 0` via `$binary.proxy_off.<k>` (explicitly testing an
       **absent-branch finite-box proxy & per-alternative diagnostic
       regression** where an absent branch's `edge.variable + offset` lies
       outside `[-kBox, kBox]`, `cpsat.h:40`, verifying the active sibling
       branch remains feasible with zero `Outcome::kUnanchored` at
       `cpsat.cc:960`, passes Rust `Arrays::broken` at `metric.rs:738`, and in
       per-alternative diagnostics resolves `enforcement` guards first and
       substitutes `$crossing.k -> 0` without producing a false 1-row
       contradiction), **derived-length `$len.<seg>` & guarded `$reach.*`
       anchoring & parallel replay regressions** (`cpsat.cc:951-964`,
       `metric.rs:148, 684-702, 1283-1345`, `replay.rs:263, 334-350`: anchored
       endpoints at `-3*kBox/8` and `+3*kBox/8` yielding
       `$len.<seg> = 3*kBox/4 > kBox/2` matching the materialized `Optimal`
       result via `[0, 2 * cpsat::BOX]` native bounds AND passing
       **`replay::solve_matches_parallel`** (`workers > 1`) via
       `metric::derived_length` + `unanchored_derived_endpoints`; endpoints
       fixed by metric rows at `-3*kBox/4` and `+3*kBox/4` yielding
       `$len.<seg> = 3*kBox/2` staying **feasible** through CP-SAT (not clipped
       into `Infeasible`!) and returning exact `Error::Unanchored` naming both
       endpoints in BOTH solve and trace replay even when `whole = false`;
       active unanchored optional endpoints at `+3*kBox/4` and `+3*kBox/4 + 10`
       returning `Unanchored`; a **difference-only dry `SingleCut` anchoring
       fixture (`constraints.rs:2084`, `cpsat.cc:951`)** with zero non-site sums
       and zero extent (only site one-hot rows + differences) verifying (i)
       anchored endpoints at `-3*kBox/8` and `+3*kBox/8`
       (`$len.<seg> = 3*kBox/4`) succeed identically to base `least_optimum`,
       and (ii) a difference-anchored coordinate at `3*kBox/4` (outside
       `[-kBox/2, +kBox/2]`) returns `Error::Unanchored` consistently across
       solve 1, locked solve 2, and `Decide` under the site-bearing boxed-domain
       contract (routing via `E_unanchored` rather than diverging across
       passes!); and guarded optional `$reach.*` matching base anchoring when
       active while never triggering `Unanchored` when inactive at `0`),
       **per-branch `enforcement_column` MP.10 numeric-acceptance, branch-local
       `MostActivity` rejection, `conflict_of` / `Narrow` / `ConflictRow`
       guard-aware preprocessing & formatting, and single-/multi-worker
       `trace.proto` round-trip regressions** (`keep_off.rs:3150-3211`,
       `cpsat.cc:195-232, 1132-1160`, `metric.rs:482, 738, 1361-1668`,
       `metric.py:249-256, 872`, `constraints.rs:1211, 1808, 2085`,
       `lowering.proto:473`, `trace.proto:60`, `traces.rs:73`,
       `replay.rs:81, 93, 258, 331`: (i) two mutually exclusive classifications
       on a 5 nm grid with two proxies each, pinned gate edges, and cover
       lengths `3,000,000,000` vs. `3,000,000,005`—individually normalizing to
       unit coefficients while their union normalizes by `5` and exceeds
       `kMostActivity = 2^62`—verifying branch-specific
       `enforcement_column`-enforced rows pass `RowsOf` and match the
       materialized oracle, (ii) one oversized branch exceeding
       `kMostActivity = 2^62` omitted from `cpsat::Rows` into `E_oversized` so
       its valid sibling branch solves cleanly while an all-oversized graph
       returns the exact base solve-time `Error::Fault`
       (`Failure::Refused { kind: RefusedKind::Fault }`), **plus BOTH a
       same-alternative combined late-cycle + oversized-row regression** (a
       single branch with an unqueried fixed-edge cycle at `s_pre_solve_diff`
       and an oversized MP.10 row at `s_oversized` returning the cycle
       `ConstraintError` first) **AND a mixed-alternative late-cycle +
       oversized-row regression** (`{S=a}` stopped by a late fixed-edge cycle at
       `s_pre_solve_diff` while `{S=b}` hits `E_oversized` at `s_oversized`,
       verifying `{S=b}` is excluded while `{S=a}` carries its `ConstraintError`
       into `room_of` instead of returning `Error::Fault`!), (iii) a
       **guard-aware `IntegerMetric::conflict_of`, `Narrow`, `ConflictRow`
       codec, & Python formatter regression** covering: guard-only connection
       (`g => x <= 0`, `x >= 1`, `g == 1`) uniting `g` and `x` via
       `row.enforcement` in `Narrow` and preserving guard-only columns in
       `conflict_of`'s `names` construction to return the exact 3-row core
       rather than `Outcome::kOptimal`; opposite halves with distinct guards
       (`g => x >= 0`, `h => x <= 0`, matching `reason`, `g = 0`, `h = 1`,
       `x >= 1`) staying unmerged in `metric::constraints` (`metric.rs:1600`)
       and remaining infeasible; a guarded constant row after `$zero` stripping
       (`g => $zero >= 1`) retaining its implication `g == 0` instead of
       returning a false unconditional 1-row contradiction, round-tripping
       `ConflictRow.enforcement` and `ConflictRow.guard` (including
       `negated: true` on `GUARD_NON_BYPASSED`/`GUARD_DECIDE_ACTIVE` for a
       multi-site `$binary.proxy_off.<k>` complement, a **3-alternative
       merged-guard disjunction round trip** where `{a, b}` out of `{a, b, c}`
       share a classification / deduplicated MP.10 proxy set carrying
       `ActivationGuard { contexts: [{S=a}, {S=b}], mode: GUARD_DECIDE_ACTIVE, negated: false }`
       (and `negated: true` on its `$binary.proxy_off.<k>` zero pin)—verifying
       `S_room = {(S=b)}` activates the positive row while `S_room = {(S=c)}`
       rejects the positive row and activates the negated proxy-off pin—an
       **empty-disjunction (`contexts: []`) unified `ctx_active` / `act(G)`
       regression** verifying an unconditional proxy classification
       (`K_proxy = []`, `GUARD_NON_BYPASSED` / `GUARD_DECIDE_ACTIVE`) activates
       its `[0, deepest]` penetration bounds (`1 - g_pre_ko_cycle`, never `0`)
       and activates `$binary.proxy_off.<k>` strictly on bypass, while an
       unconditional carried order (`contexts: []`, `GUARD_DECIDE_REACHES(4)`)
       applies under `g_dec_reaches(4)` rather than `0` or bare `1`, and
       rejecting `negated: true` on `GuardedOrder.guard`,
       `GuardedConflict.guard`, `StagedContext.guard`, `GUARD_DECIDE_REACHES`,
       and every other disallowed mode!) through Rust and Python codecs,
       rendering `when <enforcement> = 1:` in `metric.py:249-256` / `_relation`
       (never printing unconditional `0 >= 1`), and checking
       `compatible_with_surviving` with `negated: true` in `room_of`; and
       `conflict_of` setting `chooses = true` to skip unconditional Farkas
       `certificates` whenever any core row carries `enforcement: Some(_)`, and
       (iv) a **`trace.proto` `Row.enforcement` & Phase 2 clean-background-fixed
       held-literal deletion-minimization single-worker and parallel
       (`workers > 1`) round trip** (`trace.proto:60, 233, 278`,
       `replay.rs:81, 93, 258, 331, 490`, `cpsat.cc:1184`, `metric.rs:1469`)
       verifying `traces::row` -> `replay::row_of` reconstructs
       `Arrays.enforcement`, matches `row_hashes`, checks exact 128-bit
       `Arrays::broken`, honors `row.enforcement` in `replay::feasible` /
       `solve_matches_parallel` on a valid guarded point (`g = 0`, `x = 1`,
       `g => x <= 0`), records each Phase 2 verification and deletion trial as a
       self-contained `trace::Model` + `trace::Solve(narrow = false)` keeping
       ALL clean background rows intact—explicitly testing Sol's clean rows
       `s == 0, s + t <= 1` with `A_K = {s=1, t=1}` to prove exact minimal core
       `C_fp = {s=1}` rather than `{s=1, t=1}` and testing budget exhaustion on
       a Phase 2 deletion trial propagating
       `Stopped::Failed(Failure::WorkLimit)` via `passes::failed` without
       swallowing `Conflict.stopped`—and replays identically in both
       single-worker and multi-worker `replay.rs`), and restoring active
       proxies' original guarded `[0, deepest]` depth bounds on
       `Constraints::freed` replay even for a pinned-pruned option
       (`constraints.rs:1891`) while keeping absent proxies pinned to `0`, a
       **budgeted component-availability exhaustion regression** (verifying a
       tight budget cap on a multi-site component satisfiability check returns
       `Stopped::Failed(Failure::WorkLimit)` via
       `Err(Failed::Metric(WorkLimit / OutOfBudget))` at `least_gaps.rs:232` /
       `passes.rs:147-153`—never `Room.undetermined`, `NoRoom`, or
       `Stopped::Failed(Refused)`!), a **same-round Stage B2 `propagated`
       closure-reach, empty-stop-list, conflict-only refusal, & wire-round-trip
       regression** (`keep_off.rs:1927-1984, 2075-2088`: (i) component `S`
       becomes `stuck` in round `r` while unrelated component `T` has a sole
       option whose `found.add` at `2081` overflows 64 bits in `closure(r + 1)`
       on a 5 nm grid—verifying `g_prop_reaches_take(r) == 0` suppresses `T`'s
       closure-time refusal on `(S, T)` so base `one_of(left = None)` runs
       instead, and asserting across the full `GuardedCrossings` ->
       `needed_room` / `room_of` wire round trip via `decode_guarded_crossings`
       **BOTH** `Allowed` membership **AND** CP-SAT feasibility of the rebuilt
       `Added` rows on `(S=a, T=b)` alongside infeasibility on `(S=b, T=b)`,
       whereas an earlier-round `found.add` overflow in `T` at round `0` before
       `S` becomes `stuck` in round `1` still refuses at `assembly.rs:434`, (ii)
       an **empty `prop_stops` list + `B2_PROP_TAKE(r)` regression** where no
       choice becomes `stuck` and no cycle occurs while `{T=b}` overflows
       `found.add`, verifying `decode_guarded_crossings` still defines
       `g_*_prop_take(r)` as `1 - g_sc_bypass` /
       `g_decide AND (1 - g_dec_bypass)` so `{T=b}` is excluded on non-bypassed
       assignments and admitted on bypassed assignments, and (iii) a
       **`B2_ON_KO_CONFLICT` conflict-only refusal regression** where `{S=a}`
       hits a keep-off conflict while `{S=b}` does not and `{T=b}`'s
       `one_of(left = None)` overflows only under `g_ko_conflict == 1`,
       verifying `(S=a, T=b)` is Stage B2 refused while `(S=b, T=b)` survives
       pruning and `S_K'`, enters `Decide` via `E_sc_byp_enter`, and matches
       `Allowed` and `decode_guarded_crossings` replay identically), a
       **whole-assignment `stated_choices` `g_ko_conflict` room-replay test**
       across all three room builds (`needed_room`'s `build`, `single_room` Pass
       2, and side-by-side-frames `built`, `keep_off.rs:1805-1837`,
       `constraints.rs:889`, `assembly.rs:443`: component `S=a` hits a
       recoverable pinned-domain `keep_off` propagation `Explained` conflict
       while `S=b` has none and unrelated component `T=a` is pruned to a sole
       surviving option in the pinned domain—verifying `(S=a, T=a)` sets
       `g_ko_conflict == 1` and omits `T=a`'s pinned-pruned sole-option
       `Added::Add` during `Constraints::freed` replay without emitting
       `g(C) == 0` or triggering framed fallback, while `(S=b, T=a)` sets
       `g_ko_conflict == 0` and retains it—and verifying end-to-end from a
       failed `decide` pass whose narrowed core contains only `g(C) == 0` and
       one-hot rows backed by `y`-axis `ConstraintFailure.witnesses` ->
       `RoomRequest.witnesses` passing `least_gaps::across_rows`
       (`least_gaps.rs:179-209`) to recover a finite `Room` after
       `Constraints::freed` widens the gap), contrasted with a mixed-context
       witness-gate test (context `A`'s `y`-axis witness dropped in
       `single_room` Pass 2 while surviving context `B` has only an `x`-only
       non-framed witness), a mixed-core direct guarded `y`-row test
       (`ConflictRow.guard` for dropped context `A` plus `x`-only exclusion for
       surviving context `B`), a **pass-scoped `ActivationGuard`,
       `kept.ruled_out` witness-selection, & `S_qual` room-solve restriction
       test** (`keep_off.rs:1943-1971`, `differences.rs:1106-1150`,
       `least_gaps.rs:157-193`: (a) a `y`-axis witness from a scoped exclusion
       row `g_decide + g({S=a}) <= 1`, a direct `ConflictRow` carrying
       `ActivationGuard { contexts: [{S=a}], mode: GUARD_DECIDE_ALL }`, AND an
       inactive **`Decide` MP.10 budget row carrying a `y` term with
       `ConflictRow.guard = ActivationGuard { contexts: K_B, mode: GUARD_DECIDE_ACTIVE, reach_step: 0, negated: false }`**
       when `S_room` leaves only assignments in `Allowed_SC` (stopped in
       `SingleCut`), `Allowed_Dec_Bypass` (bypassed `Decide` keep-off), or
       outside `K_B`, (b) **`kept.ruled_out` round, `across_rows`, and
       assignment-dependent `positive_cycle` preemption regressions** across the
       full `ConstraintFailure` -> `RoomRequest` -> `room_of` wire round trip:
       `{S=a}` stops on a round-0 `x`-only stuck conflict
       (`RoundConflict { round: 0, stuck: true, non_room: true }`) while `{T=b}`
       carries a round-1 `y`-axis stuck witness
       (`WITNESS_PROP_STUCK, prop_round: 1`), a same-round `r = 0` `y`-axis
       stuck witness (`keep_off.rs:1953`), or a round-0 `y`-axis cycle witness
       (`WITNESS_PROP_CYCLE, prop_round: 0`)—PLUS (1) a **same-round mixed
       `x`/`y` cycle variable-count-switching regression
       (`differences.rs:1106-1225`)** where an initially slack edge downstream
       of the `x` cycle becomes the final pass's last relaxation only when an
       unrelated alternative adds enough variables to `N_r(A)`, verifying
       `CycleWinPredicate` (`always_wins: false` + validated `RoundVarCount`)
       admits the small-`N_r(A)` `y`-winning assignment and excludes the
       large-`N_r(A)` `x`-winning assignment, (2) a **constant mixed-cycle full
       wire round-trip regression** where a `y` witness wins at EVERY attainable
       `N_r(A)` in a mixed-cycle state (`always_wins: true`, NO `RoundVarCount`
       emitted, round-tripped through `ConstraintFailure` -> `RoomRequest` ->
       `room_of` and admitted cleanly—plus validator rejection of malformed
       predicates missing `RoundVarCount` when `always_wins == false` or
       carrying non-empty count fields when `always_wins == true`), AND (3) an
       **equal-`N_r(A)` `Rounds::explained` provenance-only & union-graph
       proof-path regressions (`keep_off.rs:1931-1935, 2130-2206`)** covering
       (i) a site changing ONLY an untaken option of an implicated choice from
       an `x`-only constraint to a `y`-axis constraint while keeping the taken
       edge, ordered `closure(r + 1)` edges, and `N_r(A)` identical, (ii) a
       **cross-assignment winning-proof-path regression** where assignment `A_1`
       has an `x`-only ruling-out path `b -> a` (`b -> z` ABSENT from `A_1`'s
       closure!) while assignment `A_2` adds `b -> z` joining an existing
       `y`-coordinate edge `z -> a` into a stronger longest path (plus switching
       which difference `d_0` vs. `d_1` or earlier round `r' < r_prev` rules out
       option `i`)—verifying `V_exp` over `E_union(<= r)` produces distinct
       `non_room = true` (`NoRoom`) vs. `y`-axis (opens room search) witness
       contexts!—AND (4) a **duplicate & co-active cycle-exclusion
       narrowing-proof wire round-trip regression (`differences.rs:1123`)**
       where two co-active same-round cycles (`c_x` `x`-only and `c_y` `y`-axis)
       justify the SAME exclusion row (plus separate `{S=a}` `c_x` and `{T=a}`
       `c_y` exclusion rows) so CP-SAT `Narrow` would retain only the `x`-only
       row while materialized `positive_cycle` selects `c_y`—verifying
       `ConstraintFailure.witnesses` retains `c_y` with its `CycleWinPredicate`
       through `RoomRequest` -> `room_of` and opens room search!—verifying
       `witness_compatible_with_surviving` returns `false` on
       `S_room = {(S=a, T=b)}` so non-framed `room_of` returns
       `Lowered::NoRoom`, while admitting `(S=b, T=b)` when `S=b` has no
       preempting round stop, AND (c) **`S_qual` held-gap and free-gap solve
       restriction regression (`least_gaps.rs:157-193`)**: `{S=a}` has a
       qualifying `y` witness requiring a wider gap while `{S=b}` has an
       `x`-only conflict and a cheaper feasible freed build—verifying
       `sum_{q in Q_rows} act(q) + sum_{w in Q_wits} act_wit(w) >= 1` excludes
       `{S=b}` in **BOTH** the `hold = true` held-gap solve (`164`) and the
       `hold = false` free-gap solve (`171`) so `room_of` reports `{S=a}`'s gap
       instead of `{S=b}`'s, and verifying scoped exclusion rows attach their
       geometric witnesses just like plain `g(C) == 0` rows), a **mirrored-site
       `Eligible(graph)` / `S_room` symmetry test** (`S == T` via
       `Correspondence`, `{S=b}` excluded -> `(S=a, T=b)` ineligible, so a
       `{T=b}` `y`-axis witness or direct guarded `y` row is rejected by
       `S_room`), and a **joint structural `graph_orders` `Eligible(graph)`
       test** (`graph_rows.rs:1427`: `{S=a}` and `{T=b}` are each individually
       valid while only their joint binding `{S=a, T=b}` fails
       `graph_orders`—verifying `{S=a, T=b} in E_struct_joint` is excluded from
       `Eligible(graph)` / `S_room` so its `y`-axis witness or direct guarded
       `y` row is rejected by `S_room`, all five returning `NoRoom`,
       `passes.rs:985`, `least_gaps.rs:195`), a **two-component
       complete-assignment framed room-dispatch & `finding` stage-order test**
       (`passes.rs:1038-1061, 1093`, `assembly.rs:405-465, 2662, 2674`: on
       side-by-side frames, `{S=a}` carries an order, `{S=b}` has zero orders,
       and component `T` carries zero orders of its own—verifying (i) when
       `{T=b}` hits pinned-row `on_grid` `ContextOutcome::Refused` in framed
       `built` while passing free-gap `single_room`, `(S=a, T=b)` is
       **refused/forbidden** via `g_reaches_B + b[T, b] <= 1` while `(S=a, T=a)`
       runs framed `built` on both `S` and `T`, `(S=b, T=a)` and `(S=b, T=b)`
       stay on `single_room`, and refusing all alternatives of `T` with an
       unconditional carried order returns `Stopped::Failed(Refused)`, (ii) when
       `{T=b}` instead hits a pinned-row `ConstraintError` in framed `built`,
       **both** `S=a` and `T=b` fall back together to `single_room` via
       `use_framed == 0` without splicing framed and `single_room` builds across
       components, (iii) in both `finding` (`single_room` Pass 1) and framed
       `built`, **ordered Stage A return-site precedence**
       (`assembly.rs:2601-2638, 405-410`, `graph_rows.rs:1067`): a
       correspondence in `S` returning `Held::ReflectionGrid` inside `assembled`
       (`graph_rows.rs:1067`) strictly preempts a later Stage A
       `row_places::discovered` placement refusal in `T` (`assembly.rs:405-410`,
       gated by `g_find_reaches_A(k)` / `g_reaches_A(k)`, falling back to
       `held_orders` / `single_room` instead of returning
       `Stopped::Failed(Refused)`, and classifying as `NoRoom` rather than
       `Refused` in `SingleCut`/`Decide`/`needed_room`/`single_room` Pass 2,
       contrasted with an earlier Stage A refusal before `correspondences`,
       which still refuses), and any Stage A `ConstraintError` in `S` strictly
       preempts **BOTH** a Stage B0 gate-setup refusal in `T`
       (`keep_off.rs:844`, gated by `g_find_reaches_B0` / `g_reaches_B0` and
       falling back to `held_orders` / `single_room` instead of returning
       `Stopped::Failed(Refused)`) **AND** a Stage B2 `keep_off` refusal in `T`
       (`assembly.rs:410, 434`), (iv) a **two-component whole-assignment
       `kept_off` gate-setup, Stage B2 `add_wide`/`stated_choices` refusal,
       pre-`keep_off` difference-cycle bypass, & per-layer Stage D query-order
       regression** (`keep_off.rs:673, 824-870, 1805, 1827`,
       `constraints.rs:859, 891, 921`,
       `open_orders.rs:401, 931-1010, 1240, 1717-1750`,
       `array_rule.rs:605, 678-748`, `passes.rs:412, 1416`,
       `assembly.rs:434, 456, 2662`: (a) a malformed `same_metal` statement in
       Stage B0 (`keep_off.rs:844`) still refuses even when a Stage A difference
       cycle exists (never bypassed by `g_pre_ko_cycle`), (b) an unconditional
       `C = empty` Stage B2 grid, `add_wide` (`keep_off.rs:673`), `kept_rows`
       (`keep_off.rs:736`), or `stated_choices`/`one_of`
       (`keep_off.rs:1805, 1827`, `constraints.rs:859, 891, 921`) refusal
       (`keep_off.rs:871+`) does **not** return immediately when another site
       alternative sets `g_pre_ko_cycle == 1`, surviving on the bypassed
       assignment and returning `Refused` only when zero surviving assignments
       avoid the effective guard; and on non-bypassed assignments
       (`g_pre_ko_cycle == 0`), a Stage B2 `add_wide` or
       `stated_choices`/`one_of` refusal in `T` exits `kept_off` at
       `assembly.rs:434` *before* `assembly.rs:2662` consumes a remote
       `kept.ruled_out` propagation conflict in `S`, so `(S, T)` is refused
       rather than falling back in `finding` or framed `built`, (c) a Stage A
       difference cycle in `{S=a}` sets `g_pre_ko_cycle == 1` /
       `single_cut_bypassed = [{S=a}]`, preventing an off-grid `keep_off`
       refusal in `{T=b}` (`bypassable_excluded = [(GUARD_ALL:{T=b}, 0)]`) from
       firing across `finding`—which then hits `open_orders.rs:1240` and sets
       `g_held_fallback == 1`—as well as across `single_room` Pass 2, framed
       `built`, `needed_room`'s `build`, `SingleCut` (where `(S=a, T=b)`
       survives in `Allowed_SC_Bypass` with zero crossings and an independent
       `T` crossing stays inactive on `(S=a, T=a)` across serialized
       `GuardedCrossings` without Cartesian expansion), and `Decide`—where a
       `Decide`-only pre-`keep_off` cycle records strictly in `decide_bypassed`
       (never modifying `single_cut_bypassed`), leaving `Allowed_Dec_Bypass`
       disjoint from `Allowed_SC_Bypass` with zero `Decide` crossings, (d) in
       full `!dry` `Decide`, a layer `L_1` with a proximity candidate pair
       (`(!arrays.is_empty() && vias.len() >= 2) || blocks.len() >= 2`) catches
       `g_pre_ko_cycle == 1` inside `arrays_near` (`array_rule.rs:605, 720`)
       before layer `L_2`'s `read` refusal (`array_rule.rs:716`) fires, whereas
       a layer `L_1` with *no* candidate proximity pair skips difference queries
       so `L_2`'s `read` refusal is **not** preempted by `g_pre_ko_cycle == 1`,
       (e) a **serialized `StagedContext.guard` wire round-trip regression**:
       `{S=a}` is in `B_dec` (`g_dec_bypass == 1`), `{T=b}` has a
       `GUARD_DECIDE_ACTIVE` `kept.ruled_out` stop at `step = 1`, and
       `(S=a, T=b)` refuses in `array_rule::read` at `step = 2` before its first
       proximity query—verifying across the full `ConstraintFailure` ->
       `RoomRequest` -> `room_of` wire round trip that
       `act(GUARD_DECIDE_ACTIVE:{T=b}) == 0` on `(S=a, T=b)`, so **both**
       `Allowed_Dec_Bypass` and replay MILP `g_dec_reaches(2) + act(G_db) <= 1`
       reject `(S=a, T=b)` while admitting `(S=b, T=b)` in `Allowed_Dec` (where
       `kept.ruled_out` IS active and preempts step 2), (f) a **serialized
       carried-order reach-guard retention regression with zero later refusals**
       (`passes.rs:1043`): full `Decide` has **zero** `step >= 1` refusals in
       `E_dec_byp`, `{S=a}` stops at `kept.ruled_out` (`step = 1`,
       `GUARD_DECIDE_ACTIVE`), and `{T=a}` emits a carried order at
       `orders_opened` (`GUARD_DECIDE_REACHES, reach_step = 4`)—verifying
       `decide_stopped` retains `(GUARD_DECIDE_ACTIVE:{S=a}, 1)` across the full
       `ConstraintFailure` -> `RoomRequest` -> `room_of` wire round trip so
       `g_dec_reaches(4) == 0` on `(S=a, T=a)` (never spuriously triggering
       framed `built`), while `(S=b, T=a)` has `g_dec_reaches(4) == 1` and
       triggers framed `built`, and (g) a **serialized bypass-after-last-refusal
       regression**: one assignment refuses at early `array_rule` `read` step
       `k` (past both the maximum bypass-compatible refusal step in `E_dec_byp`
       and every serialized `GUARD_DECIDE_REACHES` horizon), while a bypass
       assignment passes step `k` and hits its first difference query at `j > k`
       (pruned from `F_dec`)—verifying `Allowed_Dec_Bypass`'s no-retained-stop
       branch still admits the bypass assignment with present empty crossings,
       omitting all Stage B2 `keep_off` `Added` ops while letting `build_only`
       return `Built`), (v) in `single_room` Pass 1 (`finding`,
       `passes.rs:1093`), (a) a Stage C `kept.ruled_out` conflict in `S` at
       `assembly.rs:2662` sets `g_held_fallback == 1` rather than emitting
       `g(C) == 0` and preempts a Stage D `orders_opened` refusal in `T` at
       `assembly.rs:2674`, and (b) inside **ordered `finding` Stage D**
       (`open_orders.rs:401, 931-1010, 1725`), an earlier Stage D
       `ConstraintError` (`first_ruled_out`/`distance`/`explaining` in `forced`
       or an earlier `pairs` entry) triggers `g_held_fallback == 1` via
       `g_find_reaches_D(k)` before a later Stage D `differences`/`add` or
       `held_open` `state_held` refusal can fire, whereas an earlier Stage D
       refusal fires ahead of a later Stage D conflict, and (vi) an
       `open_orders` completion conflict (`open_orders.rs:1735-1740`) carrying
       guarded `forced` orders (before `opened.stated` exists) through
       `ConstraintFailure.guarded_orders` -> `RoomRequest.guarded_orders` to
       trigger `room_of`'s framed build at `passes.rs:1043`), a **factored
       `Decide`-entry predicate (`g_decide`), scoped crossing filter, ordered
       `SingleCut` pre-solve / post-solve precedence, and full `!dry` `Decide`
       post-Stage-D refusal test** (`passes.rs:412, 1283-1346, 1411`,
       `keep_off.rs:3150`, `graph_rows.rs:480-701`, `array_rule.rs:774-804`,
       `open_orders.rs:401, 931-1010, 1717-1750`, `row_places.rs:1511`,
       `assembly.rs:465, 594-637, 1064-1069, 1162-1170, 1379-1479, 1513, 2674, 2702, 2729`,
       `realization.rs:281`: (i) `k >= 2` independent components each with 2
       `SingleCut` `Succeeded` alternatives and 1 `FailedPostDiscovery`
       alternative—verifying `O(k)` factored `single_cut_stopped` / `g_decide`
       encoding with zero `2^k` replication, a `DECIDE_ENTRY`-scoped crossing
       active iff `g_decide == 1 && g_dec_bypass == 0`, a `decide_excluded`
       refusal forbidding an assignment iff `g_decide == 1` without excluding or
       refusing `SingleCut`-stopped assignments, and a `build`-time
       `DECIDE_ENTRY` `on_grid` refusal leaving `SingleCut`-stopped assignments
       intact, (ii) single-site `S` where `{S=a}` succeeds with a crossing and
       `{S=b}` stops post-discovery—verifying the producer filters out the
       unreachable `{S=a}` `SINGLE_CUT_STOPPED` record before serialization so
       `room_of` validation accepts `GuardedCrossings`, (iii) two otherwise
       difference-disconnected routes `{S=a}` and `{T=b}` each using 0.6% of the
       same matched member's MP.10 1% budget—verifying the two-phase
       completed-`choices_of` witness + clean-model Phase 2 assumption-core loop
       removes Phase 1 witness blockers before proving assumption-backed
       `single_cut_stopped = [(GUARD_ALL:{S=a, T=b}, s_solve)]` so `(S=a, T=b)`
       stays on `SingleCut`-stopped crossings and never enters `Decide`, while
       `(S=a, T=a)`, `(S=b, T=b)`, and `(S=b, T=a)` enter `Decide`, (iv) an
       **ordered `SingleCut` pre-solve access-walk & return-site precedence
       regression** (`graph_rows.rs:480-701`,
       `assembly.rs:597-601, 1068, 1408, 1421`, `constraints.rs:2109`):
       verifying (a) when fixed access `a_1` refuses at `access_lane` or
       `lane_metal` (with `feet.is_empty()` or `unjoinable` `630`) before later
       access `a_2` queries `check_differences()?` (`638`), `a_1`'s refusal wins
       (`step(a_1) < step(a_2)`) and stays out of `W_K` and `F_sc`, whereas when
       `a_1` queries a cycle before `a_2` refuses, `a_1`'s cycle wins, (b)
       fixed-edge `add` (`assembly.rs:599-601`) runs before `held_sides` and
       `choose_cuts` (catching out-of-range overflow as `Refused` and leaving
       cycles for later queries), (c) a **fixed-only merge cycle followed by
       `row_places::span_held` (`assembly.rs:1068`) refusal** (zero
       cut-dependent accesses, no intervening difference query) lets `span_held`
       refuse first rather than prematurely emitting a merge-check
       `ConstraintError`, and (d) **Stage 2 global `g_fixed_cycle` query &
       pre-query structural regressions**: an unrelated component's
       cut-dependent access (sharing zero sites with `C_cycle`) exposes
       `g_fixed_cycle == 1` at `576`/`638` (`constraints.rs:2109`) ahead of
       later refusals, while a Stage 2 access active in `C_cycle` that fails a
       pre-query structural check (`graph_rows.rs:530-572` or `unjoinable`
       `630`) returns **`Refused`** ahead of `g_fixed_cycle`, (v)
       **assignment-stable dry `SingleCut` solve-1 -> solve-2 witness,
       `E_unanchored`, `filter_for_assignment`, & typed post-solve `choices_of`
       failure regressions** (`reading.rs:101-131`,
       `assembly.rs:1146-1188, 1507-1523, 2238-2251, 2325-2344`,
       `realization.rs:157-201, 281, 528-585`,
       `passes.rs:82, 103-177, 1292-1346`, `via_choices.rs:395, 459`,
       `metric.rs:1317-1345`): (a) `{S=a}` wins solve 1 (`spans`) while `{S=b}`
       has shorter `wire_length` at `{S=a}`'s pinned row offsets—verifying
       pinning `A_K = sites(solve_1_point)` right alongside `free_rows` at
       `assembly.rs:1175-1186` locks solve 2, `realized`, and `via_choices` to
       `{S=a}` and classifies `{S=b}` at `{S=b}`'s own row offsets in the next
       Phase 1 iteration, (b) **dry `SingleCut` `E_unanchored` terminal-state
       regressions** (including the `-3*kBox/4 .. +3*kBox/4` `$len.<seg>`
       fixture): sole eligible assignment returning typed
       `Stopped::Failed(Failure::Unanchored(names))` rather than
       `Refused`/`NoRoom`/Phase-2 UNSAT; sibling succeeding in `W_K` entering
       `Decide` while `A_K` is excluded via `decide_excluded`; and sibling
       hitting recoverable `ConstraintError` proceeding into `room_of` while
       `A_K` is excluded via `decide_excluded`, (c) **`filter_for_assignment`
       isolation, shared native-shape / `joints` / `held_rows` projection,
       rebuilt `runs`/`alias`/`continued`, & post-solve `$native` conductor-root
       covering-partition regression**: winning assignment `A_K` paired with (1)
       an inactive alternative `(s, alt')` carrying an access that would fail
       `native_notches` (`realization.rs:165, 281`) at `$zero` and a footprint
       overlapping a live via's room target, (2) a boundary-changing alternative
       where `native_ends` (`realization.rs:528-585`) depends on `read.runs`,
       `read.alias`, and `read.continued` (2-join-only wire modeled under both
       [Open](#open) #2 choices; external multi-stop run modeled under Canonical
       Run Key vs. explicitly rejected under Fixed External Run Boundaries), (3)
       **two independent covering components `K_1, K_2` that BOTH contain native
       metal (`request.placed.shapes`) on moving rows/frames, with a local
       `Within` (plus local `Distance` / `Export` / `Width`) wholly inside
       `K_2`** (`reading.rs:204`, `proofs.rs:1031-1130`, `realization.rs:753`,
       `assembly.rs:2150`—verifying `filter_for_assignment` performs the full
       reference-closed `Graph`/`Request` projection so `K_2`'s `Within`,
       `Distance`, `Export`, `Width`, and placed object are projected out
       cleanly when rebuilding `Read` for `K_1` without tripping
       `withins_checked` at `proofs.rs:1031` or `distances_checked` at `1117`
       while `K_2`'s projection retains them intact, AND projects
       `request.placed.shapes` -> `read_A.base_shapes`, `assembled_A.joints`
       (`proofs::native_joints`), `held_rows_A`, and retained row/frame
       coordinates together so `moved_with_rows` never panics at `2158`,
       `joined_gaps`'s `assert_eq!` at `754` passes with exact 1-to-1
       shape-joint correspondence, and zero cross-component joint metadata
       leaks!), AND (4) two sites `S` and `T` with **zero** shared `SingleCut`
       solve rows whose optional vias connect the same pair of fixed `$native`
       metal pieces (`via_choices.rs:395, 459`)—verifying under Option B that
       the full `choices_of` covering partition merges `S` and `T` into ONE
       component `K` (so `room_targets` sees `vias.len() == 2` and marks neither
       a target on `(S=via, T=via)` while marking one target on
       `(S=via, T=no_via)`!), and under Option A that checked invariance
       explicitly rejects that interacting component rather than silently
       miscompiling it!—and verifying `filter_for_assignment` rebuilds
       `runs`/`alias`/`continued` from `graph_A` and strips inactive accesses,
       footprints, nodes, and segments before `realized`, `first_pass`, and
       `via_choices` so `A_K` suffers no false `Error::Layout` refusal, gets the
       exact required `native_ends` fill with zero stale-endpoint fill, and has
       zero cut-census contamination, and (d) post-solve `choices_of`
       non-recoverable failures from either filtered `realized`
       (`realization.rs:281` moved native metal no longer covering an access
       window) OR post-`Realized::Dried` filtered **`via_choices::room_targets`,
       `stated_vias`, or `cut_choices` (`passes.rs:1297, 1299, 1322`)** kept out
       of `W_K` and `F_sc` and routed into `decide_excluded` (leaving
       `Allowed_SC_Bypass` and `Allowed_SC` untouched while blocking both
       `Allowed_Dec` and `Allowed_Dec_Bypass`), explicitly asserting that when
       `Error::Rules` (`passes.rs:82`) or `Error::Cell` (`passes.rs:170`) is the
       winning terminal failure across all eligible assignments,
       `passes::failed` returns
       **`Stopped::Failed(Failure::Invalid { kind: TechError | CellError, .. })`**
       rather than flattening to `Failure::Refused`!, (vi) a **full `!dry`
       `Decide` post-Stage-D refusal-to-`room_of` & nested `opened_orders`
       test** (separate from build-only `deciding(..., false, true)` at
       `passes.rs:1416`): two assignments complete `SingleCut`
       (`g_decide == 1`), full `Decide` (`passes.rs:412`) refuses one at (a)
       `array_rule::selected` cluster-order restatement
       (`array_rule.rs:774-804`), (b) nested `open_orders` `forced`/`pairs`
       `differences`/`add` (`open_orders.rs:931-1010`), `held_open` late order
       restatement (`1725`, `401`), or `r.kept()?` 64-bit row narrowing
       (`1747`)—preserving exact interleaving against earlier
       `first_ruled_out`/`distance`/`explaining` `ConstraintError`s, (c) a fixed
       access lane in `bounds_by_option` (`assembly.rs:1400`,
       `graph_rows.rs:693`), or (d) post-solve `decided_levels` / `decided_pass`
       (`assembly.rs:1167-1168`, `row_places.rs:1511`) from the selected point,
       while the other hits a recoverable post-discovery conflict—verifying
       `ConstraintFailure.guarded_crossings` records the refusal in
       `decide_bypassable_excluded` (and any earlier mode-compatible
       `ConstraintError` in `decide_stopped`) so `room_of` excludes the refused
       assignment from `Allowed_Dec` and never considers it during room replay,
       (vii) a `rows_in_solve` failure (`assembly.rs:465`) routed to
       pre-discovery `excluded` (in `SingleCut`) or `decide_excluded` (in full
       `Decide`), and (viii) a Stage D `orders_opened` `ConstraintError`
       (`assembly.rs:2674, 2729`) recorded in `single_cut_stopped` with its
       `SingleCut` crossings attached), mixed factored crossing exclusions
       across the full serialized `ConstraintFailure` -> `draw/lowering.rs:1997`
       -> `RoomRequest` -> `room_of` wire path (including both a post-discovery
       `ConstraintFailure` carrying `Some(empty)` and an unconditional footprint
       crossing a band only under one site alternative), unresolvable
       `Room { gaps: None, conflict }`, access obstruction
       `Room { gaps: None, conflict: None, undetermined: None }`, `NoRoom`, and
       build-boundary fallbacks where a later freed-domain conflict inside
       `lowest_room` never triggers framed fallback), `access_bounds` fixtures
       covering (i) an unconditional access where a third site's accepted order
       proves native metal clear via `lane_metal` `separated`
       (`graph_rows.rs:676`) in one assignment and leaves the lane obstructed or
       tightly bounded in another (verified in both `decide` + `held_bounds`
       replay and freed-domain `room_of`/`needed_room`), (ii) a multi-group
       joint `Pick` (`graph_footprints.rs:3192`, `graph_rows.rs:480`,
       `assembly.rs:597`, `via_rows.rs:606`) where `(G1=x, G2=y)` is obstructed
       while `(G1=x, G2=x)` stays viable, Stage 1 fixed-pad accesses read only
       the frozen pre-bounds snapshot without seeing one another's new edges,
       and a Stage 1 fixed edge under `{S=a}` is visible to a Stage 2
       cut-dependent access under `{S=a, T=b}`, (iii) a **fixed-only**
       merge-time difference-cycle fixture (zero cut-dependent accesses,
       verified in both `decide`—emitting at the solve boundary after
       `span_held`—and freed-domain `lowest_room`, `graph_rows.rs:634`,
       `assembly.rs:617, 1068`, `least_gaps.rs:334`) where a fixed bound under
       `{S=a}` and another under `{T=b}` each succeed against the frozen
       snapshot yet contradict when combined under `{S=a, T=b}` (excluding
       `g({S=a, T=b}) == 0` at the solve/freed boundary while other assignments
       stay viable, and preserving the cycle conflict diagnostic in
       `Room { gaps: None, conflict: Some(...), undetermined: None }` when all
       assignments cycle), (iv) a **framed `row_places::later`
       cycle-before-access & Option A single-site fixed-edge actual-query
       regression** (`row_places.rs:925`, `constraints.rs:2291`): verifying in
       both `SingleCut` and full `Decide` that a pre-existing difference cycle
       exposed by `frames_apart`'s `constraints.between(&a, &b)?` (`925`)
       preempts later `frames_apart`, `stepped_limits`, and `bounds_by_option`
       access refusals, and verifying Option A's single-site fixed-edge merge
       cycles obey the exact same actual-query / post-`span_held` rule as Option
       B, and (v) a **shared-mode framed vs. `single_room` `RoomGuard` & ordered
       freed-access refusal test at `Constraints::freed` `Added` replay, freed
       `access_bounds`, and fixed-edge insertion/merge** (`constraints.rs:1858`,
       `least_gaps.rs:241-271, 334-346`, `graph_rows.rs:480-701`): `(S=a, T=a)`
       and `(S=a, T=b)` share the same local context `{S=a}` and crossing mode
       (`GUARD_DECIDE_ACTIVE`), `{T=a}` triggers framed replay
       (`use_framed == 1`), and `{T=b}` stays on `single_room`
       (`use_framed == 0`)—verifying (a) when framed replay (`use_framed == 1`)
       hits a `Constraints::freed` `Added` replay `ConstraintError`
       (`Reflected`/`Summed` `Held::*` at `717, 722, 763, 767`), a
       `Constraints::freed` `Added` replay `Refused` (64-bit unpinned overflow
       in `Add`/`Reflected`/`Summed`/`OneOf`), a freed `access_bounds`
       `Layout`/`Rules` refusal or fixed-edge `freed.add` (`338-342`) overflow,
       OR a freed-domain fixed-edge merge cycle, `RoomGuard` emits
       `act(base) + use_framed <= 1` (never bare `g({S=a}) == 0`!) so
       `(S=a, T=b)` on `single_room` (`use_framed == 0`) survives cleanly and
       yields a finite `Room`, (b) when every surviving assignment in `S_entry`
       (`S_qual` in `room_of`, `S_build` in `needed_room`) fails during
       `Constraints::freed` `Added` replay, a non-preempted replay `Refused`
       propagates **`Stopped::Failed(Refused)`** (`least_gaps.rs:269`), whereas
       a replay `ConstraintError`—including one preceding a later replay
       `Refused` in recorded `Added` order—returns **`Lowered::NoRoom`**
       (`least_gaps.rs:268`), and (c) across the ordered freed fixed-access walk
       (`334`) and fixed-edge insertion (`338-342`), an earlier access `a_1`
       `Layout`/`Rules` refusal wins over a later access `a_2` cycle query
       (propagating `Failed::Layout`/`Failed::Rules` when all assignments
       refuse), fixed-edge `freed.add` overflow (`338-342`) wins ahead of a
       fixed-edge merge cycle (`343`, propagating `Failed::Metric`), and an
       earlier access `a_1` cycle or `Error::Geometry` obstruction preempts a
       later access `a_2` refusal, a contextual `CutChoice` group-switch fixture
       where an active via changes `coupled_groups` across two contexts of a
       second site (modeled under Option B verifying `sum_k c[G, C, k] == g(C)`
       across `Within`, pad sides, `access_bounds`, objective, and replay, and
       verifying that `Settled` does not prematurely fix shared pad edges when
       an inactive contextual group settles to zero, `cpsat.cc:647, 900`;
       explicitly rejected by checked invariance under Option A!), and a
       single-site infeasible fixture testing substitution-held per-alternative
       narrowing (shared equal-coverage equality modified by substitution,
       0-term constant contradiction, and branch-independent background
       contradiction).
   - **Single-cut & replay tests:** include an active optional via with a
     `CutChoice` / pad-side choice, a `choices_of` test on a **5 nm grid**
     covering (i) an active guarded `keep_off` choice (scaled binary value `5`,
     verifying `Constraints::settle` at `assembly.rs:1544`,
     `constraints.rs:1102, 1441, 1738` retains its selected option's
     differences), (ii) an inactive site alternative whose guarded `keep_off`
     options all fail geometrically at the winning point plus one where an
     inactive option holds by coincidence (verifying `settle` skips inactive
     choices without faulting or leaking inactive differences), and (iii) an
     unconditional (`guard: None`) choice with multiple true option binaries
     retaining base `settle`'s first-geometrically-holding rule
     (`constraints.rs:936`), a **site-only graph** (zero `CutChoice` groups,
     zero free row spans, zero `open_orders` choices) verifying `metric::binary`
     (`metric.rs:148, 684`) enforces `[0, 1]` bounds on `$binary.site.*`
     (forbidding integer solutions such as `(2, -1)`), dry `SingleCut`
     (`passes.rs:1283`, `assembly.rs:1083, 1513`) retains its `Chosen::Options`
     -> final dry `solve()` -> `Lowered::Dried` contract and extracts the
     winning assignment from that dry realization point, and full `Decide`
     bypasses the `assembly.rs:1083` / `passes.rs:418` fast-path `Drawn`,
     returns `Lowered::Decided` with `Decision.site_choices`, and runs
     `project_decision` -> `materialize` -> `draw_pass` (explicitly exercising
     the full **serialized `Decision` wire round-trip through
     `values/encoding.rs` -> `values/messages.rs:350` (`decision_of`) ->
     `passes::drawing`** on (a) an unconditional-endpoint `SpatialOrder` active
     only under an unchosen alternative, verifying `project_decision` drops it
     before encoding, (b) contextual `CutChoice` options under one group key,
     verifying `decision_of`'s unique `chosen` and `targets` checks at
     `362, 390` pass cleanly, and (c) **`Clusters.tight` and active layer
     `Clusters.gaps`** changing across site alternatives while `pairs` and
     `before` stay unchanged, verifying `Clusters::gap` / `before_gap` at
     `results.rs:101-160` match the materialized oracle in both `decide` and
     serialized `draw`!), an **optional segment connected to a moving shared
     endpoint plus optional `$reach.*` pull** (`graph_footprints.rs:1684`,
     `graph_rows.rs:2028, 2539`, `constraints.rs:1268, 1773`) verified against
     the materialized oracle for exact `wire_length` (`$len.<seg> == 0` and
     `$reach.* == 0` when inactive without forcing endpoints equal, exact active
     values when chosen, transient drop across `Constraints::freed` during room
     replay, and explicit active `$reach.*` gap reconstruction
     `(point[a] - point[b_coord]).abs()` during `project_decision` so
     `Constraints::check` at `constraints.rs:1268` succeeds in `draw_pass`) and
     `bounded_edges` / `cell_box` agreement, a site whose upper terminal already
     has another via to the same track (testing Option A's target/group
     invariance rejection vs. Option B's joint indexing), and both in-process
     and serialized `draw` replay (`Constraints::check`, `proofs::lacks`,
     `drew_checked`).
   - **Performance benchmarks:** measure real `discovery` → `open_orders` binary
     count and wall time on `folded_cascode`, `current_dac`, `mirror_bank`,
     `double_tail`, and downstream ADC blocks (`latch_amp`, `sar_logic`,
     `sampler`), comparing coarse-envelope gating against all-pairs open. Stop
     and revise the design if any correctness gate fails or coarse-gated solve
     time regresses materially on real blocks.

1. **Generalize lowering primitives.** Implement validated `CopperGroup` (with
   covering rectangles, run-owner token stamping, **unconditional whole-group
   same-layer connected-union proof across every admitted cut mode before
   stamping any join token—tested with a disconnected-subset rejection case even
   without a minimum-area waiver—plus unioning validated group members on
   `group.layer` inside `via_choices::room_targets`'s conductor union-find at
   `via_choices.rs:363-395, 440-485` tested with two cover-bridged cuts sharing
   an upper conductor**, and connected-union min-area) and bounded free-end
   overhang (evaluated against the follow-up's directed tail); optionally lift
   `access_lane` to intervals ([Open](#open), 5). All existing block goldens
   stay unchanged.

2. **`Graph.sites`, `Decision.site_choices`, single-cut integration, replay, and
   `Parts`-focused disjunctive diagnostics.** Update Rust and Python codecs for
   `Graph.sites` (field 13), `Decision.site_choices` (field 19),
   `ConflictRow.guard` / `enforcement` (fields 10–11), `trace.proto`
   `Row.enforcement` (field 10), `ConstraintFailure.guarded_orders` /
   `guarded_crossings` / `witnesses` (fields 8–10), and
   `RoomRequest.guarded_orders` / `guarded_crossings` / `witnesses` (fields
   5–7); implement effective context guards `g(C)`, the decided single-cut and
   cluster contract (with per-alternative cut census, difference-closure
   proximity and transitive `Clusters.{pairs, before, tight, gaps}` invariance
   or joint guarding, and context-gated `act_cut AND g(C)` pad-side eligibility
   and pruning), pre-solve public-slot statement validation and guarded bindings
   (`Within`, `SpatialOrder` including repeated-item disqualification, `cuts`,
   `no_end_pads(at=...)`), guarded `open_orders` (co-active `offer` filtering,
   sequential `forced`/`choices` closure updates, effective-guard `g(C)`
   emission/exclusion/`ruled_out`, context-indexed `holding_orders` and
   `order_terms` symmetry linking, and guarded `Opened::chosen`), guarded
   `keep_off` (expanded classification and propagation invariance or joint
   context guard `g` carried through equal-coverage crossings, regular keep-off
   penetration/MP.10 budget/multi-round `propagated`/cycle handling/`one_of`,
   and `Decision.crossings` replay), full `Correspondence` projection,
   pre-encoding `project_decision` (including `Decision.stated`,
   `Decision.clusters.{pairs, gaps, tight, before}`, `Decision.orders`, and
   unique `chosen`/`targets` projection before wire encoding) + `materialize`
   for in-process and serialized `draw` plus freed-domain
   `room_of`/`needed_room` rebuilds, and substitution-provenance per-alternative
   narrowing (with 0-term constant-row handling).

3. **Declarative catalogue and per-PDK finite-grid qualification suite.** Add
   the catalogue definition, its structural unit tests (symmetry involution,
   public-reference bindings, inactive pinning), the independent enumeration
   oracle tests, and the bounded per-PDK qualification matrix for `gf180mcuD`
   and `sky130A`.

4. **Switch `stick/expansion/` opposing joins to the catalogue and delete legacy
   rules.** Replace `facing.rs` tight bounds, `reach.rs`'s two-pass/rollback
   machinery, and `Expanded.apart` (updating links if `shared_via_any_offset.md`
   has moved to `docs/proposals/done/`). Verify the uncontacted NAND,
   `drains_reached`, every block golden (documenting any intentional moves), and
   both PDKs' qualification suites.

5. **Follow-on construction families (separate PRs as designs need them).** Plug
   additional families into the same catalogue: facing capacitor-unit feet
   (`feet.rs`), wider windows (with interval `access_lane`), taller multi-metal
   via stacks (`m2 -> m3`+), rail-end/strap joins (`frame_fill.md` Step 5b), and
   local m1 jogs.

## Open

Decisions for the user before Step 0 begins (highest-impact architectural
contracts first):

1. **Single-cut, cluster, and co-active invariance contract for v1:** start with
   Option A (per-alternative `CutChoice` on site-owned vias plus checked
   invariance refusing/keeping unconditional any interacting site component that
   changes a non-site via's targets, `coupled_groups`, cut options, preferred
   axes, difference-closure/transitive `Clusters.pairs`/`Clusters.before`
   selection, or pad-side eligibility/pruning, or changes another pair's
   `open_orders` filtering/pruning/per-shape exclusion or another footprint's
   `keep_off` classification/propagation), or build Option B (effective context
   guards `g(C)` indexing targets, groups, cut options, axes,
   `Clusters.pairs`/`Clusters.before`, pad sides, `open_orders`, and `keep_off`
   across full interacting components) from the start?
2. **External-reference, via-statement, and run-ownership contract (`Export`,
   `Width`, `Within`, `cuts`, `no_end_pads(at=...)`, `brackets`):**
   - use the canonical stable run key + guarded endpoints + replay remap for
     boundary-crossing straight runs, or restrict v1 to fixed external run
     boundaries (outside 2-join-only wires);
   - inherit one-sided `cuts` onto a shared via (matching `reach.rs:268-274`,
     while excluding conflicting `cuts` and asymmetric `no_end_pads(at=...)`),
     or exclude one-sided `cuts` from single-via sharing in v1; and
   - exclude bracketed joins in v1, or model bracketed column ranges per
     alternative from the start?
3. **Candidate ownership and envelope policy:** keep the unique-candidate
   restriction in v1 (at most one opposing-join site per terminal) and apply the
   coarse envelope per symmetry orbit, or model shared-terminal clusters in v1?
4. **Supported v1 legality domain and objective priority:** confirm v1's
   qualified domain (`m1 -> m2`, 1-escape-wide windows unless interval access is
   in Step 1) and the explicit priority between `constraints::lengths`
   (`LENGTHS_K * (box_height + box_width) + wire_length`), `extent`, and
   construction preference when multiple constructions tie (`aligned` >
   `two_vias` > `reach` to minimize m1 crossing obstruction and stub length vs.
   `aligned` > `reach` > `two_vias` to minimize via count)?
5. **Secondary implementation choices (after 1–4):**
   - Catalogue storage: `.txtpb` data files parsed from a proto vs. Rust `const`
     specs checked against the same proto schema.
   - Step 1 scope: include interval `access_lane` alongside `CopperGroup` and
     free-end overhang, or defer interval `access_lane` to Step 5.
   - Step 0 timing: start immediately after PR #312 merges, or wait for the
     unmerged Rule-E follow-up (`ee575d697`) to merge as well.

## Rejected

- **Declarative selection tables by PDK formulas.** Moving `facing.rs`'s bounds
  into a `.txtpb` table still asks expansion to predict lowering legality from
  partial PDK figures, keeping the same approximation drift across PDKs.
- **Completeness proved against a separate SMT model.** A standalone model of
  lowering/DRC rules can drift from what `proofs.rs`, fills, and foundry DRC
  enforce. Exhaustive grid sweeps on a stated fixture matrix against the
  lowering plus DRC stay tied to the real implementation.
- **Native CP-SAT `enforcement_literal` overhaul in `cpsat.cc`.** Synthetic
  trace replays on `folded_cascode`, `mirror_bank`, and `current_dac` found
  tightened big-M equal or 5–20 % faster than `enforcement_literal`, so
  `cpsat.cc` needs no indicator-constraint overhaul.
- **Retry-after-failure lowering.** Trying two vias first and re-running on
  failure pays multiple slow solves, fails ambiguously when another constraint
  caused infeasibility, and cannot coordinate adjacent sites jointly.
- **Exposing reach/jog constructions as stick-diagram keywords.** Offsets follow
  from device sizing and PDK rules, not author intent; putting them in `.stk`
  syntax would force per-PDK and per-sweep conditional diagrams.
