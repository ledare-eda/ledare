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
  (`Kept::{Either, Lower, Upper, Neither}`), `unlike` symmetry rollback,
  `expand_freeing` full re-expansion loops, synthetic `<wire>/<contact>.stop`
  junctions with 0-distance holds, and `Expanded.apart` note plumbing
  (`failure_words.rs`, `diagram.py`). (Note: the unmerged follow-up at
  `ee575d697` already removes step 5's keeper heuristics, adds directed tails,
  and moves `shared_via_any_offset.md` into `docs/proposals/done/`; Step 4's
  deletion list and links rebase onto it once merged.)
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
   runs, and shapes—not just points:

   - `Export` and `Export.run` reference a segment on `wire_layer` (checked by
     `pin_lengths` at `graph_footprints.rs:2848`);
   - `Width` sizes segments by net and layer;
   - `Within` holds a via's or segment's shapes (or points where `points` is
     set);
   - `SpatialOrder` and `brackets.rs` reference track stops and vias.

   Each family therefore declares **typed public reference slots**—for
   `opposing_joins_on_track`: `upper_pin`, `lower_pin`, `track_y`, `stop_upper`,
   `stop_lower`, and `wire_run_segment` (a segment on `wire_layer` whenever the
   wire requires an exportable or sized run). Every allowed alternative binds
   each required slot explicitly:

   - If a 2-join-only wire requires an exportable or `Width`-sized run on
     `wire_layer`, an `aligned` alternative whose two joins coincide has no
     zero-length run unless it includes an explicit bounded-overhang segment on
     `wire_layer`; otherwise `aligned` is omitted when no exportable run exists.
   - `Within` and `SpatialOrder` targeting a site's public slot resolve to the
     selected alternative's bound object during materialization.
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
     `reach.rs:246`'s unique-candidate restriction); explicit multi-terminal
     cluster ownership is deferred ([Open](#open), 3).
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
  `bounds`, `clusters`, `crossings`, and `point`.
- **Codecs:** update both Rust (`reading.rs`, `lowering_rust_proto`,
  `results_messages`) and Python (`graph.py`, `graph_messages.py`, `results.py`)
  graph and decision codecs to round-trip and validate `sites` and
  `site_choices`.
- **Stable naming:** every internal node, segment, via, access, and
  `CopperGroup` of `(site, alt)` carries a deterministic, collision-free name
  scoped by `(site.name, alt.name, local_name)` and validated against
  `unreserved`. Public references keep their graph names.

#### Single-cut pass contract (`passes::first` → `choices_of`)

In `passes.rs:221`, `first` runs `choices_of` (`Pass::SingleCut`) *before*
`lower_decided` (`Pass::Decide`): it realizes single-cut geometry, derives
`room_targets` (`via_choices.rs:324`) from actual conductor connectivity and
rooms, builds `CutChoice` groups from correspondences, crossings, and access
envelopes, and later `drew_checked` (`proofs.rs:3304`) checks realized
single-cut connections against those targets.

Neither a dry pass on a bare graph (which misses site vias or fails when one
construction is infeasible), nor a dry pass on the union of alternatives (which
invents parallel connectivity), nor a dry pass on one arbitrary alternative
(which derives wrong targets for another) is sound. The single-cut contract is:

1. **Construction-aware `Pass::SingleCut`:** `choices_of` runs with
   `Graph.sites` active at 1 cut per via (using the same guarded site encoding
   as `decide`, without 2-cut room options), so `Pass::SingleCut` succeeds
   whenever *any* alternative fits at 1 cut.
2. **Per-alternative target derivation (never on the union):** compute conductor
   connectivity and single-cut target eligibility **per alternative** (using
   each alternative's materialized connectivity). Two v1 options are open for
   user decision ([Open](#open), 1):
   - **Option A (checked v1 restriction, recommended first):** allow sites whose
     alternatives do not change the single-cut target status of any *non-site*
     via on the same net/cut layer (which holds whenever the site's two joined
     terminals are disconnected on `escape_layer`, so every site via is a target
     for its own branch and neighboring vias are unaffected). Refuse or keep
     unconditional any site that would change a non-site via's target status
     under a static connectivity check. For the site's *own* optional vias,
     every alternative's target vias enter `CutChoice` guarded by `b[s, alt]`:
     `sum_way c[v, w] == b[s, alt]`, with array clusters and pad-side choices
     guarded by `b[s, alt]`.
   - **Option B (full joint target eligibility):** generate alternative-indexed
     target sets, cut groups, cut options, array clusters, and pad-side choices
     jointly with construction activation for both site vias and affected
     neighboring vias, and project the active target set into `Decision.targets`
     for `drew_checked`.

#### Inside `decide`

- **One-hot site binaries:** each site `s` gets binaries `$site.<s>.<alt>` with
  `sum_alt b[s, alt] == 1`.
- **Tightened big-M activation and canonical inactive pinning:** internal rows
  of alternative `alt` are activated by `b[s, alt]` via tightened big-M
  (matching `open_orders.rs` and `via_rows.rs`, requiring no
  indicator-constraint rewrite in `cpsat.cc`). When `b[s, alt] == 0`, private
  coordinates of `alt` are pinned to **`$zero`** (fixed constant 0, not a moving
  anchor), so exact propagation fixes them immediately once `b[s, alt] == 0` is
  settled without waiting for a moving anchor to fix.
- **Full symmetry (`Correspondence`):** for mirrored sites `(s1, s2)` under
  transform `T`, add `b[s1, alt] == b[s2, T(alt)]`, conditional coordinate
  reflection rows for internal nodes, and pair the corresponding internal vias
  in `CutChoice` so cut counts, cut axes, pad dimensions, and `CopperGroup`
  regions mirror identically. Materialized `Correspondence` entries preserve the
  statement's exact `transform`, `free` axes, and `about` pins so per-frame fill
  axis heights (`frame_fill.md` Step 2) stay consistent.
- **Guarded `open_orders` (`open_orders.rs:931-1000`):** `discovery` takes the
  union of alternatives' footprints tagged with `(site, alt)`. Every path in
  `open_orders`—including its existing shortcuts—must respect activation guards:
  - **Intra-site mutual exclusion:** skip pairs of shapes belonging to different
    alternatives of the same site `s`.
  - **Forced orders (`forced` loop):** guard each forced order involving
    `(s, a)` by `b[s, a]`; if `first_ruled_out` rejects it, add `b[s, a] == 0`
    rather than failing unconditionally.
  - **Sole remaining relation (`holds.is_some() || taken.len() == 1`):** when
    guarded, emit the sole relation under its co-activation guard (`b[s, a]`, or
    `b[s1, a1] + b[s2, a2] - 1` for two sites) rather than calling `add`
    unconditionally (unless `holds.is_some()` holds unconditionally across all
    coordinates).
  - **All relations ruled out (`taken.is_empty()`):** for a required pair with
    guarded shape(s), forbid co-activation (`b[s, a] == 0`, or
    `b[s1, a1] + b[s2, a2] <= 1`) rather than recording an unconditional
    `ruled_out` failure.
  - **General multi-direction pair:** `sum_dir z_dir == b[s, a]` (against an
    unconditional shape), or `sum_dir z_dir >= b[s1, a1] + b[s2, a2] - 1`,
    `sum_dir z_dir <= b[s1, a1]`, `sum_dir z_dir <= b[s2, a2]` (across two
    sites).
  - **Big-M domain bounds:** bound every guarded row's big-M slack from domains
    valid when the relation is disabled, including moving rows/frames and
    bounded overhangs, checked against `kMostActivity`.
- **Guarded `keep_off` (`SameMetal` equal coverage, `keep_off.rs:2590`):**
  `crossing_stated` currently adds each crossing footprint's baseline coverage
  `covered(first, member)` into the constant `st.fixed` before piecewise
  position selection. For a guarded footprint `(s, alt)`:
  - move the baseline from `st.fixed` into a linear term
    `covered(first, member) * b[s, alt]`;
  - guard piecewise position variables with `sum_j inside[j] == b[s, alt]` and
    `0 <= past[j] <= width_j * inside[j]`, so an inactive shape contributes zero
    baseline and zero delta;
  - tag each crossing record with `(s, alt)` so only active crossings project
    into `Decision.crossings` for `draw`.
  - Note: excluding reaches on matched source/drain contacts does not remove
    `keep_off` interaction, because gate straps and other nets' routes still
    cross matched devices' gates.
- **Tie-break order and objective priority:** `$site.*` binaries sit in the
  binary-tie phase before conditional neighbor-order and cut binaries. Once
  `$site.<s>.<alt>` fixes to `0`, PR #312's exact 128-bit propagation in
  `Settled` settles inactive `z = 0`, inactive cut binaries `= 0`, and inactive
  `$zero`-pinned coordinates without extra CP-SAT solves (falling back cleanly
  to CP-SAT if the propagation step budget runs out). In the objective, the
  existing `lengths` level (`constraints.rs:1184`) combines weighted cell box
  dimensions with wirelength
  (`LENGTHS_K * (box_height + box_width) + wire_length`); the proposal makes the
  priority between `lengths`, `extent`, and construction preference explicit
  ([Open](#open), 4).

#### Materialization, `draw` replay, `proofs::lacks`, and `room_of` / `needed_room`

Both the in-process draw path (`passes::first` when rows do not move) and the
serialized draw path (`passes::drawing`, `passes.rs:655`) use the exact same
deterministic projection `materialize(graph, decision)`:

1. **Replay validation:** verify every `Site` in `Graph.sites` has exactly one
   valid `SiteChoice` in `Decision.site_choices`, no unknown site or alternative
   appears, mirrored sites satisfy `b[s1, alt] == b[s2, T(alt)]`, and every
   projected cut member (`members_checked`), room (`rooms_checked`), side
   (`sides_checked`), and access bound (`graph_rows::held_bounds`) names an
   object present in the materialized graph.
2. **State projection:** substitute each site's chosen alternative subgraph
   (nodes, segments, accesses, `CopperGroup`s, materialized `Correspondence`
   entries, and public-reference bindings) and drop `Graph.sites` and unchosen
   alternatives. Project `Decision` fields identically:
   - `choices`, `chosen`, `targets`: keep unconditional and chosen-alternative
     vias/targets (verified by `drew_checked`);
   - `clusters`, `sides`, `bounds`, `orders`, `crossings`: keep entries whose
     referenced objects belong to unconditional geometry or chosen alternatives;
   - `row_offsets`, `frame_offsets`, `gaps`, `apart`: preserved unchanged;
   - `point`: keep coordinates of the materialized graph (dropping `$site.*`
     binaries, unchosen private coordinates, and unchosen auxiliaries).
3. **Unconditional proof model in `draw`:** `draw_pass` (`assembly.rs:1480`)
   rebuilds `Constraints` on the materialized graph with the projected
   `Decision` so every selected internal row, `CopperGroup`, `CutChoice`,
   `SideDecided`, `SpatialOrder`, `Crossing`, and `DecidedBounds` becomes an
   **unconditional** row with no activation slack. `Constraints::check(point)`
   verifies the decided point in exact integers without running an optimization
   solve to place coordinates. `proofs::lacks` then proves clearances from those
   rebuilt unconditional rows (using difference longest-path closure first and
   querying CP-SAT via `Constraints::bound` where difference closure does not
   suffice; [decisions/routing.md](../internal/decisions/routing.md),
   `"A clearance proof is sought only where a pass draws ..."`), ensuring
   clearance follows from the constraints rather than from the particular
   coordinates alone.
4. **`room_of` and `needed_room` (`passes.rs:970, 1134`):** both run without a
   prior `Decision` to find minimum row/frame gaps via `least_gaps`:
   - `needed_room` builds constraints with `Graph.sites` active (guarded
     encoding) so `least_gaps::lowest_room` finds minimum gaps achievable by at
     least one legal site selection.
   - `room_of` builds the single-cut guarded model with `Graph.sites` active
     (applying `room.orders` / `room.crossings` only where their referenced
     objects exist under the active guard), returning `NoRoom` if even with all
     alternatives open the constraints contradict.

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
   - **Covering rectangles and continuity:** each covering rectangle's edges are
     validated `Expr` expressions over member pad/segment edges, checked to have
     non-negative extent and to guarantee physical overlap (continuity across
     every allowed cut way of member vias). Every covering rectangle is emitted
     as a full `Footprint` participating in `open_orders`, `keep_off`,
     `proofs::lacks`, `realization::filled`, and `finish`.
   - **Connected-union minimum area:** a member segment may waive its individual
     `least_length` only when a **proved lower bound on the area of the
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
`$site.S.alt` will **not** match a part whose member list only contains `S`.

The diagnostic contract therefore specifies:

1. **Explicit row provenance:** every site one-hot row, activation row, guarded
   order/coverage row, and cross-site symmetry row records its owning site
   name(s) explicitly in `row.names`, so `Members::of_row` maps them accurately.
2. **Focus first, then re-narrow each branch with its assumption held:**
   - Run normal `Parts` + row narrowing on the full problem to focus the
     contradiction and inspect the final narrowed core's row provenance.
   - **No site implicated:** report the ordinary contradiction directly (zero
     per-alternative solves).
   - **One site `S` implicated:** do *not* pin `b[S, alt] = 1` inside the
     already-UNSAT core (which can only return UNSAT without explaining `alt` or
     may rediscover an independent contradiction). Instead, start from the
     retained contextual rows from the `Parts`-focused problem (excluding `S`'s
     other alternatives' rows), **hold the branch assumption `b[S, alt] == 1`**
     while re-narrowing each allowed alternative `alt` of `S` under a bounded
     slice of diagnostic budget, and render why each alternative failed in the
     diagram's words.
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
   fixtures are checked against an **independent reference oracle** that
   enumerates every allowed alternative and supported cut mode through the
   ordinary materialized lowering and compares feasibility and optimal cost
   against guarded lowering.
3. **Bounded per-PDK finite-grid qualification suite:** each PDK package
   (`gf180mcuD`, `sky130A`, and each future PDK) qualifies each construction
   family across a **stated, bounded fixture matrix**:
   - **Offset axis:** every manufacturing grid point from `0` through and past
     the coarse envelope boundary (testing **both sides** of the hand-off to
     unconditional `two_vias`).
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
  symmetry rollback, and `expand_freeing` re-expansion loops; `Expanded.apart`
  and its consumer plumbing in `failure_words.rs` and `diagram.py`; and bespoke
  `Junction.joint` / `j.piece` checks once superseded by `CopperGroup`.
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

   - **Independent reference oracle:** on small fixtures covering all four
     alternatives, cut modes, `SameMetal` equal coverage, `Export`/`Within`,
     symmetry, and both sides of the coarse envelope, compare guarded lowering
     against enumerating every alternative through the ordinary materialized
     lowering (asserting identical feasibility and optimal cost).
   - **Single-cut & replay tests:** include an active optional via with a
     `CutChoice` / pad-side choice, a site that changes a neighboring via's
     single-cut target status, and both in-process and serialized `draw` replay
     (`Constraints::check`, `proofs::lacks`, `drew_checked`).
   - **Performance benchmarks:** measure real `discovery` → `open_orders` binary
     count and wall time on `folded_cascode`, `current_dac`, `mirror_bank`,
     `double_tail`, and downstream ADC blocks (`latch_amp`, `sar_logic`,
     `sampler`), comparing coarse-envelope gating against all-pairs open. Stop
     and revise the design if any correctness gate fails or coarse-gated solve
     time regresses materially on real blocks.

1. **Generalize lowering primitives.** Implement validated `CopperGroup` (with
   covering rectangles, run-owner token stamping, and connected-union min-area)
   and bounded free-end overhang (evaluated against the follow-up's directed
   tail); optionally lift `access_lane` to intervals ([Open](#open), 5). All
   existing block goldens stay unchanged.

2. **`Graph.sites`, `Decision.site_choices`, single-cut integration, replay, and
   `Parts`-focused disjunctive diagnostics.** Update Rust and Python codecs for
   `Graph.sites` (field 13) and `Decision.site_choices` (field 19); implement
   the decided single-cut contract, guarded `open_orders` (including forced,
   sole-relation, and all-ruled-out shortcuts), guarded `keep_off` equal
   coverage, full `Correspondence` projection, `materialize` for in-process and
   serialized `draw` plus `room_of`/`needed_room`, and assumption-held
   per-alternative narrowing.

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

1. **Single-cut target contract for v1:** start with Option A (per-alternative
   `CutChoice` on site-owned vias plus a checked restriction refusing/keeping
   unconditional sites that change a non-site via's single-cut target status),
   or build Option B (full joint target eligibility for both site and neighbor
   vias) from the start?
2. **External-reference contract (`Export`, `Within`, `brackets`):** require
   every allowed alternative of an exported or `Width`-sized wire to bind a real
   `wire_layer` run (using bounded overhang if needed, else omitting `aligned`)
   and exclude bracketed joins in v1, or model bracketed column ranges per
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
