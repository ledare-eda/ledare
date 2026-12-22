<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: declarative construction catalogues chosen by the lowering

Status: done on 2026-12-22 (proposed on 2026-12-07, decided on 2026-12-08).
Steps 1 to 4 and step 5's families are built and merged on main, and the main
decisions are recorded in
[decisions/routing.md](../../internal/decisions/routing.md), the principle below
as "Where a routing topology is a design choice, the layout states it; ...". No
result of step 0, a throwaway prototype, was recorded. Three things are left out
([Left out](#left-out)): a jog of one pin's drop, local m1 jogs as a family of
their own, and the full grid of qualification for families other than two rows'
facing joins. The sections below keep the proposal's text as written before and
during the work, its citations of the code as they stood then.

Built across these pull requests, in step order:

- **#314 (`a275ebfb8`):** the proposal.
- **#382 (`c09b29c99`), step 1:** copper groups, bounded overhang of a free end
  and a landing's layer.
- **#379 (`d2d5bc247`), step 2a:** the rows' enforcement literals.
- **#391 (`26efc1bb4`), step 2b-1a:** `Graph.sites`, their validation, symmetry
  orbits and materialization.
- **#393 (`fd824c4d6`), step 2b-1b:** the joint `decide` solve.
- **#394 (`7e5bc6580`), step 2b-2:** rooms with the sites open, and a conflict
  explained by alternative.
- **#398 (`317721b54`) and #401 (`52aa21636`), step 3:** the catalogue, its
  oracle and the per-PDK qualification, and the dead zones that it found
  ([Step 3's qualification](#step-3s-qualification)).
- **#417 (`d253656e2`) and #419 (`eed7d9de3`), step 4a:** Stick's expansion on
  the catalogue ([Step 4a](#step-4a)).
- **#433 (`cdce9d689`), step 4b:** `Junction.joint` retired
  ([Step 4b](#step-4b)).
- **#440 (`e68184733`), after step 4:** `stick_pin` and
  `cut_choices("heuristic")` retired ([After step 4](#after-step-4)).
- **#441 (`11ea4a4cc`), step 5, family 1:** aligned pairs where one plain via
  may be wrong or crowded ([below](#step-5-family-1)).
- **#443 (`759a6611a`), step 5, family 2:** a landing anywhere across a wide
  window ([below](#step-5-family-2)).
- **#445 (`71ca6043e`), step 5, family 3:** capacitor units' facing feet
  ([below](#step-5-family-3)).
- **#447 (`c596e38a0`), step 5, family 5a:** a join's stepped via stack
  ([below](#step-5-family-5a)).
- **#448 (`58fb14954`), step 5, family 4:** a rail's end joined to a strap
  ([below](#step-5-family-4)).
- **#550 (`118bd55c0`), a follow-up:** facing pairs in one wire's brackets.

Stick diagrams state topology and design intent, while the lowering solves exact
coordinates against a PDK's actual rules
([stick_format.md](../../stick_format.md#what-a-stick-diagram-does-not-say)).
Today that boundary leaks in two places: stick expansion commits to local
routing topologies before geometry is known (re-deriving PDK lower bounds,
hand-picked margins, and re-expansion fallbacks), and the lowering's proof and
area rules special-case individual graph patterns (such as `Junction.joint`)
rather than general geometric primitives.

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
#247, #254, #266, #270, #272, and PR #320) and [frame_fill.md](frame_fill.md)
(Step 5b) shows the same structural failure mode repeating across features:

1. **Expansion guesses geometry before geometry exists.** Every rule added for
   two rows' joins on one wire approximated the lowering's rules from PDK
   descriptor figures—and failed at edges the lowering knows about and expansion
   does not:

   | Expansion rule | What it guesses | Where the guess broke |
   | -- | -- | -- |
   | Band refusal (#206) | "two vias don't fit" | Lower bound only; matched pads and strap metal failed past it |
   | Step 1 per-via bound | Same, with matched enclosures | Still missed the 520 nm unmatched strap/pad notch on gf180mcuD |
   | Step 5 hand-off margin | "two vias might still fail" | Hand-picked `+ 1 metal space`, needing two passes and rollback loops |
   | Keeper rules | "which join keeps the via" | Needed marks, `cuts`, `no_end_pads`, a NAND heuristic, and still fails cramped-neighbor (`cuts = "two_x"`) and symmetric `mirror_y(columns = ...)` cases (PR #320) |
   | "The wire keeps a run" | "a run exists and is legal" | Short 2-join wires failed metal 2 least area from 10–180 nm on gf180mcuD, needing a synthetic `>= 5 nm` `.tail` segment (PR #320) |
   | Rail-end / strap check (Step 5b) | "metal 1 stays separate" | Needed another `Expanded` failure note (`RunOnUnder`) |

   PR #320 (the Rule-E follow-up to
   [shared_via_any_offset.md](shared_via_any_offset.md)) simplified the keeper
   rule to "stops alone decide" and closed the 15,316-placement sweep, yet still
   hit the fundamental ceiling of expansion-time keeper selection on two refused
   corner cases: a matched pair with `cuts = "two_x"` next to another net's gate
   strap (where *any* fixed keeper rule puts the wide via in the cramped lane
   for one mirror orientation), and a 4-row
   `mirror_y(columns = {c1: c2, d1: d2})` layout with paired columns on both
   sides (where the stops tie-breaker maps a keeping strap to a reaching strap
   and refuses all four joins). Each fix added another approximation or
   workaround, and scaling to additional PDKs (with different width, spacing,
   matched-enclosure, min-area, end-of-line, and via-stack ratios) compounds
   that brittleness.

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
  with no reach alternative if slightly offset. Opened by
  [Step 5, family 3](#step-5-family-3).
- **`expansion/joins.rs` (`RunOnUnder`):** carries another `Expanded` note when
  a rail's metal 1 runs past a strap's landing without a same-layer join.
  Retired by [Step 5, family 4](#step-5-family-4).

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
  Lifted by [Step 5, family 2](#step-5-family-2).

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

Record in [decisions/routing.md](../../internal/decisions/routing.md):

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
     every site alternative's via(s) land **on** `W`
     (`W.left.x <= v.x <= W.right.x`, `v.y == W.y`;
     `lowering/passes/graph_footprints.rs:1054`). Existing `Via.on` only looks
     up tracks on `Via.bottom` (`lowering/passes/graph_rows.rs:130`,
     `lowering/rules/via_choices.rs:371`) and requires both track endpoints to
     be vias (`lowering/passes/proofs.rs:381`), whereas
     `opposing_joins_on_track` attaches an `m1 -> m2` via onto an `m2`
     (`Via.top`) run that may end at a `Junction` or `Boundary`. Step 1
     therefore extends `Via.on` (`Landing`) with an explicit attachment `layer`
     (`Via.bottom` or `Via.top`, defaulting to `Via.bottom` when unset) and
     allows `Junction`/`Boundary` endpoints beside `Via`—carrying that layer
     consistently through track lookup, endpoint validation, pad sizing,
     footprint joins, and `via_choices::room_targets`. `Export`, `Within`, and
     `SpatialOrder` targeting `W`—and `Width` scoped by `(net, layer)`—then
     apply to that one unconditional run with no boundary-crossing run
     remapping. When a site sits at an unconstrained end of `W`, minimizing
     wirelength pulls `W.left`/`W.right` tight to the active outermost via while
     still allowing bounded free-end overhang when min-area requires it.
   - **2-join-only wires without a `wire_layer` export or `width`:** the entire
     connection lives inside the site. When no other stop, `wire_layer` export,
     `wire_layer` `width`, or via-requiring statement (`cuts`,
     `no_end_pads(at=...)`, or a `SpatialOrder`/`Within` naming a via slot)
     requires a via on `m2`, `aligned` and `reach` connect directly on `m1`
     (binding no `upper_via`/`lower_via` slot, zero vias, avoiding short-wire
     `m2` min-area altogether), while `two_vias` carries its `m2` bridge with
     bounded overhang as a fallback whenever an `m1` crossing blocks the direct
     bridge ([Decided](#decided)).
   - **Via-naming statements (`cuts`, `no_end_pads(at=...)`, `Within`,
     `SpatialOrder`):** in `two_vias`, `upper_via` and `lower_via` bind to
     distinct vias; in single-via alternatives, both bind to the shared via;
     via-free direct `m1` alternatives bind neither slot and are omitted
     whenever any statement requires a via slot. Join-level `cuts` and
     `no_end_pads(at=...)` constrain *the via serving that join*:
     - **Conflicting `cuts`** (`"one"` vs. `"two_x"`, or `"two_x"` vs.
       `"two_y"`) or asymmetric `no_end_pads(at=...)` omit single-via
       alternatives upfront while keeping `two_vias` eligible—no expansion-time
       refusal.
     - **One-sided `cuts`** (e.g., `cuts = "two_x"` on only one join of the
       pair) applies to the shared via under `aligned`, `reach_upper`, and
       `reach_lower`, and to that join's own via under `two_vias`. In PR #320's
       cramped-neighbor case, `reach_lower` is blocked by the neighbor beside
       the lower strap, so the solver places the shared `two_x` via at the
       unobstructed upper strap (`reach_upper`) in one solve.
     - Explicit `SpatialOrder` or `Within` targeting a site's public slots
       resolves per alternative before the solve; if an alternative collapses an
       explicit order's two distinct slots onto the same shared via, that
       alternative is cleanly disqualified (`b[S, alt] <= 0`) while valid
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
     stayed unconditional in v1. *(Follow-up: same-bracket opposing pairs—for
     both `opposing_joins_on_track` and `facing_feet_on_track`—were subsequently
     enabled within each family's envelope using base anchor junctions on the
     straight run, reusing `<wire>.left`/`.right` or existing stops when
     available; cross-bracket pairs stay plain.)*
   - **Coarse envelope applied by symmetry orbit:** expansion opens a
     multi-alternative site only when opposing joins lie within a generous
     coarse envelope derived from the PDK's own layer pitch (e.g., `6 ×` the
     escape metal/via pitch—about 2–3 µm on `m1`/`m2`). The decision is
     evaluated per **symmetry orbit**: if any pair in an orbit enters the
     envelope (and intent allows), every pair in the orbit opens as a site, so
     symmetry never pairs an open site with an unconditional `two_vias`. Distant
     pairs emit plain unconditional `two_vias` so `discovery` and `open_orders`
     stay lean on large blocks.

#### Catalogue layout, schema sketch, and PDK boundary

The catalogue is **100 % framework-owned and PDK-independent**, living in
`ledare/layout/routing/` beside `graph.proto` (`constructions.proto`,
`constructions.txtpb` parsed from that proto, and `constructions.rs` for
instantiation and structural validation of slot/node IDs and symmetry
involutions). Expansion instantiates a symbolic family into a concrete
`Graph.Site` by substituting names and filtering design-intent preconditions;
the lowering reads **only** `Graph.sites` and never depends on Stick family
names.

Sketch of `opposing_joins_on_track` (zero PDK numbers):

```protobuf
families {
  name: "opposing_joins_on_track"
  slots {
    pins: ["upper_pin", "lower_pin"]
    vias: ["upper_via", "lower_via"]
    runs: ["wire_run"]
    layers: ["escape", "wire"]
  }
  envelope { axis: X pitch_multiple: 6 fallback_alternative: "two_vias" }

  alternatives {
    name: "aligned"
    preference_tier: 0
    requires_intent: [SHARED_VIA_ALLOWED]
    vias { id: "v" bottom: "$escape" top: "$wire" on_run: "$wire_run" on_layer: "$wire" }
    accesses { id: "a_u" pin: "$upper_pin" landing: "v" side: DOWN }
    accesses { id: "a_l" pin: "$lower_pin" landing: "v" side: UP }
    bind_via { slot: "upper_via" target: "v" }
    bind_via { slot: "lower_via" target: "v" }
  }
  alternatives {
    name: "two_vias"
    preference_tier: 1
    vias { id: "v_u" bottom: "$escape" top: "$wire" on_run: "$wire_run" on_layer: "$wire" }
    vias { id: "v_l" bottom: "$escape" top: "$wire" on_run: "$wire_run" on_layer: "$wire" }
    accesses { id: "a_u" pin: "$upper_pin" landing: "v_u" side: DOWN }
    accesses { id: "a_l" pin: "$lower_pin" landing: "v_l" side: UP }
    bind_via { slot: "upper_via" target: "v_u" }
    bind_via { slot: "lower_via" target: "v_l" }
  }
  alternatives {
    name: "reach_upper"   # reach_lower is its symmetric mirror
    preference_tier: 2
    requires_intent: [SHARED_VIA_ALLOWED, REACH_FROM_LOWER_ALLOWED]
    vias { id: "v" bottom: "$escape" top: "$wire" on_run: "$wire_run" on_layer: "$wire" }
    junctions { id: "turn" layer: "$escape" }
    accesses { id: "a_u" pin: "$upper_pin" landing: "v" side: DOWN }
    # Reaching join uses a straight escape segment to `turn` (not NativeAccess,
    # since `access_lane` requires a Via landing; `expansion/run.rs:1898`).
    segments { id: "esc_l" layer: "$escape" start: "$lower_pin" end: "turn" direction: UP }
    segments { id: "piece" layer: "$escape" start: "turn" end: "v" axis: X }
    copper_groups {
      layer: "$escape"
      members: ["a_u", "esc_l", "piece", "v"]
      cover_rect { x_span: ["esc_l", "v"] y_span: ["esc_l.end", "v.lower_edge"] }
    }
    bind_via { slot: "upper_via" target: "v" }
    bind_via { slot: "lower_via" target: "v" }
  }

  symmetries {
    transform: MIRROR_Y   # HALF_TURN likewise swaps reach_upper <-> reach_lower
    map { from: "aligned"     to: "aligned"     nodes { a: "v" b: "v" } }
    map { from: "reach_upper" to: "reach_lower" nodes { a: "v" b: "v" } nodes { a: "turn" b: "turn" } }
    map { from: "reach_lower" to: "reach_upper" nodes { a: "v" b: "v" } nodes { a: "turn" b: "turn" } }
    map { from: "two_vias"    to: "two_vias"    nodes { a: "v_u" b: "v_l" } nodes { a: "v_l" b: "v_u" } }
  }
}
```

**Interaction with per-PDK data and node scaling:** `pdks/<pdk>/<pdk>.txtpb`
adds **no** construction-selection fields or offset formulas. All legality and
sizing come from existing `Pdk.layout` rules via `Tech`, the coarse envelope
scales automatically from `Tech`'s layer pitch, and each PDK package
(`pdks/<pdk>/BUILD.bazel`) runs the finite-grid qualification suite against its
own `PdkInfo` and foundry DRC. Down through ~65–40 nm (and partially into 28/22
nm FDSOI depending on `m1` 2D restrictions), the 2D `CopperGroup` reach applies
directly; at 1D-restricted lower metals (28/22 nm and ≤ 16 nm FinFET), the same
`Graph.Site` solver stays intact while layer capability flags filter out
2D-merge alternatives in favor of 1D alternatives (orthogonal hops, staggered
vias, or MOL bridges).

### 2. First-class site lowering: one joint solve, plain `draw` replay, and cleaner rooms

Ledare already separates `decide` (which solves discrete choices and coordinates
and writes a `Decision`) from `draw` (which checks the solved point in exact
integers, runs `proofs::lacks` and `realization::filled`, and solves nothing;
[lowering.md](../../internal/lowering.md#lowering-a-request)). That split lets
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
  assumptions (`cpsat.cc:316`). Carrying an optional
  `(enforcement_column, negated)` guard through Rust row construction, the C
  ABI, traces, `Build`, `Settled`, `Narrow`, and `Broken` lets site-local
  structural rows, symmetry rows, conditional `Within` / `keep_off` /
  `array_rule` rows, and inactive coordinate pinning (`!b[S, alt] => x == 0`)
  use CP-SAT's native half-reification directly:
  - **Zero big-M constants** on conditional site geometry or free row/frame gaps
    (no `i64` overflow, no `kBox` finite-box distortion, no artificial domain
    bounds).
  - When `b[S, alt] == 0`, every structural row of `alt` is inactive and every
    private coordinate of `alt` is pinned to `0`—zero free coordinates, zero
    phantom unanchored variables, zero wasted coordinate tie-breaks.
  - When `b[S, alt] == 1`, every structural row holds as an exact linear
    constraint, and `Settled` (PR #312) propagates bounds through it normally.
  - In `Build`, a row whose open terms all fixed to a violated constant while
    its enforcement literal is still open emits `enforcement == 0` (rather than
    failing the whole model); in `Narrow`, a row's enforcement literal and its
    diagnostic assumption literal both guard the constraint; and `Broken` checks
    only rows whose enforcement holds.
  - Plain models without enforcement literals take the unchanged fast path. When
    integrated on top of the in-flight `cpsat.cc` exact simplification (row
    dedup, opposite-sign equality merging, and 2-variable affine elimination),
    those transforms skip rows with an *open* enforcement literal until
    `Settled` fixes it true—while eliminating mirrored site equalities
    `b[S1, alt] == b[S2, T(alt)]` before `Build` for free.
- **Exact gating and sound slacks on dense `open_orders` clearances:** existing
  pairwise separation rows in `open_orders` keep their tightened big-M
  formulation (which Stage 1 benchmarked 5–20 % faster than
  `enforcement_literal` on dense pairwise orders) with exact binary gating:
  - Guarded shape `(S, alt)` vs. unconditional shape:
    `sum_dir z_dir == b[S, alt]`.
  - Two guarded shapes from distinct sites `(S1, a1)` and `(S2, a2)`: introduce
    one auxiliary binary `b_both` (`b_both <= b1`, `b_both <= b2`,
    `b_both >= b1 + b2 - 1`) and `sum_dir z_dir == b_both`.
  - Two shapes from mutually exclusive alternatives of the **same** site are
    never paired.
  - **Sound inactive slacks:** because `open_orders` tightens big-M slacks from
    difference-graph lower bounds (`lowering/passes/open_orders.rs:956`), a
    bound proved with an alternative active can cease to hold when
    `b_active == 0` pins private coordinates to `0` (or when row/frame gaps are
    freed). Every guarded big-M `M` must cover all states with `z_dir = 0`,
    including inactive coordinates at `0` and freed gaps; whenever no safe `M`
    fits in 64-bit integer range, that row falls back to native
    `enforcement_literal` (`z_dir`).
- **Tie-break order:** `$site.*` binaries sit in the binary-tie phase *before*
  conditional cut, side, and order binaries. As soon as `$site.<S>.<alt>` fixes
  to `0`, PR #312's `Settled` propagation forces every inactive cut/side/order
  binary and every inactive private coordinate to `0` without extra CP-SAT
  solves.

#### Simplified `SingleCut` + `CutChoice` (no per-assignment covering)

Plain graphs without sites run the existing `SingleCut -> Decide -> Draw`
pipeline unchanged. On site-bearing graphs:

1. **`SingleCut` runs once as a 1-cut census solve, not a fail-fast
   relaxation:** because `least_length` computes a run's minimum area from the
   union of the wire and its end pads (`lowering/passes/graph_rows.rs:2439`), a
   short pinned run can satisfy area with larger 2-cut pads while failing with
   1-cut pads. Therefore, if the 1-cut census solve succeeds, unconditional vias
   read their `room_targets` from it; if it hits a constraint conflict (without
   a proof that its rows relax every admitted cut mode), lowering does **not**
   fail fast—it falls through to `Decide` offering admitted `CutChoice`s to
   every topologically single-connection via.
2. **Unconditional vias** take their `room_targets` from that 1-cut census (or
   all topologically single-connection unconditional vias on census fallback),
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
5. **Conservative `targets` for `drew_checked`:** on materialization, the
   `targets` map handed to `proofs::check_single_cuts`
   (`lowering/passes/proofs.rs:3304`) is the union of unconditional census
   targets (or fallback targets), conservatively offered site-net unconditional
   vias, and active site-owned single-connection vias—so every via offered a
   `CutChoice` is registered in `targets` and `drew_checked` never faults on an
   unlisted single-cut connection.

#### Sound pre-solve pruning + exact CP-SAT enforcement

Pre-solve difference-graph pruning (`open_orders`, `keep_off`, `array_rule`,
`sides`) becomes strictly a **sound speedup** rather than a semantic dependency:

- Build the unconditional difference graph `D_uncond` once and keep it frozen
  while probing alternatives (with bounding-box pre-filtering before difference
  queries, so per-alternative probes do not trigger repeated `Tied` cache
  rebuilds in `constraints.rs`—which becomes ~45 % of `lower` wall time once
  `cpsat.cc` simplification lands).
- Check each alternative `(S, alt)`'s own rows against `D_uncond`: if an
  alternative is locally contradictory (e.g., `aligned` when `upper_pin` and
  `lower_pin` x-windows do not overlap), emit `b[S, alt] <= 0` with its exact
  human-readable reason instead of aborting the whole lowering. Tag every
  derived `b_active == 0` exclusion whose proof relied on pinned-row geometry so
  `room_of` does not lose track of row/frame dependencies.
- **`open_orders`:** unconditional pairs prune against `D_uncond` as today. Any
  pair involving a guarded shape prunes only against `D_uncond` plus its own
  alternative's rows. If all 4 separation directions are proved impossible for a
  co-active non-`one_conductor` pair, emit `b_active == 0` right inside CP-SAT
  (ruling out the colliding alternative cleanly instead of deferring a
  guaranteed short to `proofs::lacks`, tagged if it depended on pinned-row
  geometry); otherwise emit the gated `z_dir` order binaries and let CP-SAT
  decide them jointly with sites.
- **`keep_off`, `array_rule`, `sides`:** unconditional footprints follow today's
  logic. Guarded footprints gate each footprint's contribution (while keeping
  the aggregate equal-coverage constraint over all active contributors, noting
  that `check_kept_off` measures the drawn union when co-active shapes overlap),
  gate array-spacing rows by `b[S, alt]` / `b_both`, and emit gated pad-side
  binaries (`sum_side s == b_active`). No per-assignment Bellman–Ford or
  multi-round context tables are needed.
- **Objective:** existing lexicographic priorities (fewest single cuts, fewest
  line ends, `rows_between`, `lengths`, wirelength, bounded reach) stay ahead of
  construction preference—so cases like the uncontacted NAND pick `reach`
  automatically whenever it saves feasibility, single cuts, height, or
  wirelength. When two constructions tie on every higher level, the explicit
  tie-break prefers **`aligned` > `two_vias` > `reach`**: `aligned` gives one
  symmetric via with no stub, and on an exact tie `two_vias` avoids an
  asymmetric `m1` stub, keeps `m1` clear for crossings, and halves per-via
  current. Electrical and matching intent (`resistance_critical`, matched
  devices, or any future intent constraint) gates *eligibility* directly rather
  than flipping a global preference knob.

#### Pure materialization, unchanged `Draw`, and cleaner `room_of` / `needed_room`

- **Pure `materialize(request, site_choices) -> (Graph, Stated)`:** once
  `Decide` finishes, substitute each site's winning alternative into `Graph`,
  resolve site public-slot references in `Request.stated` (`single_cuts`,
  `two_cuts`, `no_end_pads`, etc.) onto the winning concrete via names, drop all
  unchosen alternatives, and project `Decision` (`chosen`, `targets`, `orders`,
  `sides`, `bounds`, `clusters`, `crossings`, `point`) onto the winning plain
  graph.
- **`Draw` and post-solve proofs require zero optional-shape logic:** both the
  in-process `draw_pass` (when rows did not move) and `passes::drawing` (after
  the caller re-places widened rows) run completely unchanged on the
  materialized plain graph and resolved `Request.stated`. `Constraints::check`,
  `proofs::lacks`, `array_rule::check_clusters`, `keep_off::check_kept_off`,
  `proofs::check_single_cuts`, `realization::filled`, `cuts`, and `finish`
  independently verify every drawn shape, cut, and clearance on the materialized
  graph.
- **Cleaner, better `room_of` and `needed_room`:** on a conflict over pinned
  native rows, `room_of` triggers the freed-gap solve whenever
  `least_gaps::across_rows(&room.conflict, framed)` holds **or** `room.conflict`
  contains any pinned-geometry derived site exclusion (preventing binary-only
  cores from silently suppressing room search). Inside `room_of` and
  `needed_room`, derived exclusions are rebuilt with gaps free and `lowest_room`
  runs with **both site choices and their admitted cut modes open** (not fixed
  1-cut, so branches requiring `two_x`/`two_y` or 2-cut pad area still solve
  cleanly). Because sites and admitted cut modes stay open, the lowering reports
  the true minimum row/frame gaps across all allowed constructions with zero
  legacy Bellman–Ford conflict-winner emulation.

### 3. Generalizing the three lowering primitives

To stop future construction families from adding bespoke flags inside the
lowering:

1. **General `CopperGroup` (superseding hardcoded `Junction.joint`):**

   - An alternative (or plain graph) may declare a same-layer `CopperGroup`
     naming its member segments/vias and optional covering rectangle(s)
     expressed over member pad/segment edges.
   - **Strict validation before stamping join tokens:** because
     `proofs::one_conductor` (`lowering/passes/proofs.rs:1833`) short-circuits
     on a shared join token before checking net or layer, `reading` / `proofs`
     validates that every member exists on `group.layer` and `group.net`, that
     covering rectangles have valid non-negative `Expr` bounds, and that all
     token-bearing footprints (member runs, member via pads, and covering
     rectangles) form **one connected same-layer overlapping union** across
     every allowed placement and admitted cut mode.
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

3. **Interval `access_lane` (deferred to Step 5, lifting `one_place`):**

   - Extend `graph_rows::access_lane` from `low_x == high_x` to an on-grid
     interval `[low_x, high_x]` (reserving
     `[low_x + landing.x0, high_x + landing.x1]` in `lane_metal`, bounding the
     escape's `x` within `[low_x, high_x]`, and checking `envelope` via x-reach
     honestly). Reserving the full strip is conservative when an obstacle clips
     only one side of a wide window; deferred to Step 5 to keep the initial
     vertical slice smaller ([Decided](#decided)).

### 4. Failure explanation across disjunctions

When no alternative fits, a raw UNSAT core mixes `sum_alt b == 1` with conflict
rows from every alternative. Building on `Parts` narrowing (`cpsat.cc:1040`,
`Members::of_row` at `lowering/values/conflicts.rs:166`):

1. **Explicit row provenance and `Parts` membership:** every site is registered
   in `Parts` (`part.members` includes the site name), and every site one-hot
   row, enforced structural row, guarded order/coverage row, and cross-site
   symmetry row includes its owning site name(s) in `row.names`, so `Parts`
   drops unrelated frames and items cleanly.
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

### 6. Impact on Stick (`stick_format.md`, `cuts`, and `stick_pin`)

Moving local geometric constructions into the lowering simplifies the Stick
language rather than adding syntax to it:

- **Deleting lowering heuristics from the Stick spec:** the ~165 lines of
  PDK-specific nm bounds (`520–960 nm` on `gf180mcuD`, `400–540 nm` on
  `sky130A`), two-pass rules, keeper tie-breakers, and `.tail` workarounds in
  [Wires and joins](../../stick_format.md#wires-and-joins) collapse to one rule:
  opposing joins on one wire share an aligned via, reach a shared via, or take a
  via each—chosen by the lowering subject to symmetry, matching,
  `resistance_critical`, and `cuts`.
- **Intent, not construction keywords:** `.stk` gains no `reach` / `two_vias` /
  `jog` keywords (which would force `pdk()`-conditional diagrams). If a future
  block needs to constrain construction choice beyond `resistance_critical` and
  matched-device intent, Stick should express the electrical/matching intent
  rather than naming an alternative.
- **Reconsidering `stick_pin` and `cuts = "two_x"` / `"two_y"` as a whole:**
  pinning the lowering's choices (`stick_pin`, retired
  [after step 4](#after-step-4)) was added as a search-space lockfile when the
  solver sat near build limits—inflating `folded_cascode.stk` from 457 to 764
  lines and `sampler.stk` from 91 to ~400 lines with `if pinned` boilerplate
  that also freezes stale gaps and orientations across edits. Between PR #312,
  the in-flight lowering speedups (~3.8× less CP-SAT deterministic work, 10–15×
  fewer multi-frame `open_orders`), and frame subcells, `stick_pin` may no
  longer earn its keep. Rather than building construction-site pinning into
  `stick_pin` (keep site-owned vias unpinned during Step 4), we will re-measure
  unpinned heavy blocks after Step 4 and the lowering speedups land, and
  reconsider retiring `stick_pin`—along with evaluating whether solver-steering
  `cuts = "two_x"` / `"two_y"` and `cut_choices("heuristic")` are still needed
  beside genuine design-intent single-cut exceptions (`cuts = "one"`,
  `head_cuts = "one"`, `single_cuts(nets)`).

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
  `hand_off`; `expansion/reach.rs`'s two-pass candidate matching, keeper rules,
  `unlike` symmetry rollback, the reach rollback loop inside `expand_freeing`
  (`expand.rs`, keeping `expand_freeing` itself for `stick_expand --free=`
  track-order search), and PR #320's synthetic `.tail` segment plumbing in
  `run.rs` / `symmetry.rs`; `Expanded.apart` and its consumer plumbing
  (`failure_words.rs`, `diagram.py`); ~165 lines of PDK-threshold and keeper
  rules in [stick_format.md](../../stick_format.md#wires-and-joins); and bespoke
  `Junction.joint` / `j.piece` lowering checks once superseded by `CopperGroup`
  (with `stick_pin` and solver-steering `cuts` evaluated for retirement after
  Step 4).
- **Stays:** `Lack.unseparated` (a general proof diagnostic in
  `lowering.proto`), design-intent filtering in expansion (`resistance_critical`
  and matched contact exclusions, `cuts` and `no_end_pads` compatibility,
  explicit author statements), generalized `CopperGroup` geometry, and the NAND
  and `drains_reached` qualification fixtures. PR #320's 32-target sweep goes
  with the reach it swept, superseded by Step 3's qualification
  ([Step 4a](#step-4a)).

## Steps

PR #312 (`bfad44e52`), the `frame_fill.md` expansion PRs (`#302`, `#306`,
`#310`, `#327`), PR #320 (`280275b08`, moving `shared_via_any_offset.md` to
`done/` and landing the 32-target sweep baseline), and PR #330 (`2acd0bf36`,
`cpsat.cc` exact simplification) are on `main`, so Step 0 is unblocked. Nothing
touches `stick/expansion/` until Steps 0–3 pass.

0. **Gate — Stage 2 lowering-only vertical slice (throwaway prototype).** Add
   optional per-row `enforcement_literal` to `cpsat.h`/`cpsat.cc` (on top of the
   exact-simplification PR) and wire `opposing_joins_on_track` through
   `graph_footprints`, `open_orders`, `keep_off`, `decide`, and `materialize` +
   `draw_pass` without editing `stick/expansion/`. Verify:

   - the small-fixture joint-enumeration oracle (soundness + optimal objective +
     clean `draw_pass` / `proofs::lacks`, including a co-active `keep_off`
     overlap case with `CopperGroup` covers);
   - the `gates_offset` grid sweep on both PDKs (zero gaps, matched pads,
     automatic fallback to `two_vias` or the opposite keeper when an m1 crossing
     escape blocks one reach), plus PR #320's two refused corner cases (cramped
     neighbor with `cuts = "two_x"` and 4-row
     `mirror_y(columns = {c1: c2, d1: d2})`);
   - real `discovery` → `open_orders` binary count, Rust pre-solve time, and
     CP-SAT wall time on `folded_cascode`, `current_dac`, `mirror_bank`,
     `double_tail`, and the downstream ADC blocks (`latch_amp`, `sar_logic`,
     `sampler`), comparing coarse-envelope gating against all-pairs open (and
     confirming `OnlyEnforceIf` on sparse site-local rows adds no solve-time
     regression). Stop and reconsider if coarse-gated solve time regresses
     materially on real blocks.

1. **Generalize lowering primitives.** Introduce validated `CopperGroup`
   (whole-group connectivity, `room_targets` unioning, connected-union
   min-area), bounded free-end overhang, and layer-aware `Via.on` attachment
   (`Via.bottom` or `Via.top`, supporting `Junction`/`Boundary` track endpoints
   beside `Via`), deferring interval `access_lane` to Step 5. All existing block
   goldens stay unchanged.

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
   rollback machinery, PR #320's `.tail` workaround, `Expanded.apart`, and the
   corresponding `stick_format.md` rules with site emission under the
   symmetry-orbit coarse envelope. Verify the uncontacted NAND,
   `drains_reached`, PR #320's two previously refused cases (now drawing
   cleanly), every block golden (documenting any intentional moves), and both
   PDKs' qualification suites. Afterwards, re-measure unpinned heavy blocks
   (`folded_cascode`, `sampler`, etc.) to decide whether to retire `stick_pin`
   and simplify solver-steering `cuts` / `cut_choices("heuristic")`.

5. **Follow-on construction families (separate PRs as real designs need them).**
   Plug additional local-interconnect families into the same catalogue without
   new expansion heuristics: facing capacitor-unit feet (`feet.rs`;
   [family 3](#step-5-family-3)), wider windows (with interval `access_lane`),
   taller multi-metal via stacks (`m2 -> m3`+; [family 5a](#step-5-family-5a)),
   rail-end/strap joins (`frame_fill.md` Step 5b), and local m1 jogs.

## Step 3's qualification

The full run of `//pdks/<pdk>:construction_qualification_test` at every 5 nm
(2026-12-10, on `main` with the lowering's fixes of #401, 12 jobs) passed all 98
shards in 12 minutes: of 22,920 placements on gf180mcuD (40 configurations of
573 offsets) and 16,040 on sky130A (40 of 401), it drew, proved and finished
22,134 and 15,514, ran DRC 1,583 and 1,186 times, at the transitions and in each
stretch with no mandatory violation, and met no dead zone, work limit, proof's
lack or refusal of `finish`, as did a second run. gf180mcuD's 50 shards took at
most 232 s, a mean of 104 s, over the two runs, and sky130A's 48 at most 118 s,
a mean of 56 s; 2.2 CPU-hours a run, about 0.2 s a placement, of which the
lowering's program took 0.07 s.

The other 786 and 526 placements have no construction, and the lowering's
conflict there is clean, naming each alternative's reason: conflicting cuts
below 775 nm on gf180mcuD and 555 nm on sky130A; the crossing neighbour beside
the on-track family, gf180mcuD 525–1515 nm and sky130A 445–1115 nm; and the
cramped neighbour with `two_x`, gf180mcuD 1165–2535 nm and sky130A 965–1795 nm;
in each of the last two the neighbour's escape or via stands in the lower join's
lane.

The first run (10 jobs, stopped at a 4-hour bound with 76 of the 98 shards
finished) found these dead zones of `opposing_joins_on_track`, each a lowering
failure where a neighbouring offset draws, which #401 fixed in the lowering:

| Cause | Where (offsets in nm) |
| -- | -- |
| The proof: `two_vias`' via's m1 pad meets the other strap's metal corner to corner, or faces it across a notch | sky130A 400–410 (clear single and pairs, free cuts, `two_y`, each marking), 560–570 (`mirror_y`, `half_turn`); gf180mcuD 520–525 (`one`, `two_y`, adjacent, `mirror_x`), 780–785 (`one_sided`, conflicting) |
| The decide pass's work limit, at its fewest-single-cuts level (once its lengths', once its pads' line ends') | `two_x` at both joins, the lower right: gf180mcuD 1250 (a 250 nm sample; that shard didn't finish at 5 nm); one-sided `two_x`: sky130A 720–785, 860, 950–995, gf180mcuD 1025–1035, 1270–1280, 1365; the cramped neighbour with `two_x`: gf180mcuD 10, 90–140, 515–590, sky130A 95 |
| The proof: a diode's m1 strap of the joined net and the site's native join, neither joined nor kept apart | gf180mcuD's cramped neighbour, 1125–1160 and 2540–2590 |

That run's placements cost about 1 s each, most of it a stand-in script for the
`lower` program written afresh for each lowering (the cases' `wire_checked`),
whose first run on macOS took 0.1–0.4 s; the qualification now runs the program
as the runfiles give it.

## Step 4a

Step 4a (2026-12-10) switches Stick's expansion to the catalogue
(stick/expansion/opposing.rs;
[decisions/routing.md](../../internal/decisions/routing.md), "Two rows'
contacts, or two rows' gate straps, that face each other on one wire are joined
as the construction catalogue offers, ..."): two rows' facing joins that can't
share one aligned via, each the other's nearest, are a site of
`opposing_joins_on_track`, or of `opposing_joins_direct` for a wire of the two
alone, its envelope judged by symmetry orbit, its intents by
`resistance_critical` and matched groups, and its via slots named by the joins'
`cuts` and `no_end_pads`; beyond the envelope, or where a correspondence maps a
pair to a plain join, the family's fallback. `facing.rs`, `reach.rs`, the reach
rollback of `expand_freeing`, the `.stop` and `.tail` plumbing and
`Expanded.apart` are gone; `draw_lowering` resolves the drawing's statements'
slots before `finish` (internal/site_lowering.md, "Slots in the drawing's
statements"); `stick_pin` leaves a construction's rooms open
(`Expanded.constructions`); Python's graph and choices carry sites, copper
groups, overhangs and landings' layers whole.

Aligned pairs are left as they were: **they share one via unconditionally**,
outside the catalogue. One via over both fits by the lowering's own rule of an
escape's place, so the expansion guesses nothing there, and no block has a
facing pair that isn't aligned, so a site of every aligned pair would add its
alternatives' binaries to every block's solve for no drawing that didn't draw
before. Kept so, step 4a moves no block golden; opening every aligned pair of
every block as a site moved eight of them when measured on 2026-12-10. The
`aligned` alternative stays in the catalogue for a later step that measures a
gain.

The uncontacted NAND draws on both PDKs (`uncontacted_refusals_test`): on
sky130A its gate straps still align; on gf180mcuD each gate's pair is a site, of
which the lowering takes the PMOS strap's via (`reach_upper_left` of `a`,
`reach_upper_right` of `b`), the rows as near as with the contact kept (2,325 nm
between the actives), and the cell passes DRC. Each construction's vias land on
the run, so the lowering keeps the room of each one's G13 end pad on both sides;
the two sites' pads, cuts and rooms on m2 are held apart by one order of each
pair of objects on that layer (`site_orders.rs`'s `cross_held`, #419), where a
split order of them refused it before.

PR #320's two refused cases draw (`opposing_joins_tests.rs`): the `mirror_y` of
four rows with paired columns on both sides, and the cramped neighbour, both
straps marked and stating `cuts = "two_x"` beside another net's strap, which
takes one via of two cuts along x at either strap 260 nm apart, and the lower
strap's, which the upper one reaches, where the upper strap stands near enough
the neighbour that its via would stand nearer the neighbour's strap than metal
1's space (1000 nm on gf180mcuD, 900 nm on sky130A), each cell clean by DRC.

The legacy sweeps of the reach go with it: `reaching_margin_tests.rs`, PR #320's
32 targets of both passes' sweeps, `reaching_tests.rs` and
`reaching_contacts_tests.rs`. Step 3's `construction_qualification_test`, 98
shards at every 5 nm on both PDKs, each placement drawn or its lack of a
construction proved, and `opposing_joins_tests.rs`, the latch, the symmetries
and PR #320's cases through production `draw_lowering` and `finish`, supersede
them.

Step 4b, a separate change after this one, retires the lowering's
`Junction.joint` mark and its `j.piece` checks, which no expansion makes now
([Step 4b](#step-4b)).

## Step 4b

Step 4b (2026-12-11) retires the joint's mark
([decisions/routing.md](../../internal/decisions/routing.md), "A reach of two
rows' joins on one via is drawn with one cover, ..."). A script's `reach`, the
last word that marked a turn, writes a plain junction and the copper group of
the catalogue's reach of its ways, `<name>.group` (procedural/things.rs,
`copper_group`; decisions/routing.md, "A script writes a reach with one word,
`reach`, ..."): the keeping access's escape, the reach's escape, its piece and
the via, the piece in `area_waived`, and the turn's cover, whose edges are
`reach_upper_right`'s, `reach_upper_left`'s, `reach_lower_right`'s or
`reach_lower_left`'s as the reach leaves its terminal and turns. Its public
words are unchanged; an image copies the group with the reach, its ways and so
its cover's edges reflected as the catalogue's symmetries map the four, and
refuses a reach's part without the reach as it refused one without its access.

With no producer left, graph.proto reserves `Junction`'s field 4 and its name,
`joint`, and graph.py, graph_messages.py and the expansion's text drop it. The
lowering's `Joint`, `Checked.joints`, `joints_checked`, the region
`joint_regions`, the overhang check's refusal at a marked turn and the piece's
`pieced` area exemption are deleted, with the mark's own tests: draw's
`joints.rs`, `joints_tests.rs` and their six targets, `reaching.rs`' helpers of
the marked graph and the helpers that only those tests used, and the passes'
test of a marked piece in a copper group. The group's piece now takes its least
area from the other metal only where the lowering proves that metal meets it,
where the mark took it whatever the other metal's area.

The four procedural blocks of `framework_tests/private`'s `gates_reached`
(`gates_reached`, `gates_reached_long`, `gates_reached_marked` and
`gates_reached_long_marked`, on both PDKs) draw and sign off with the group,
their drawn GDS byte for byte as with the mark (2026-12-11), and the host's
fixture `reach.stk.star`'s expansion's golden gains the group and its provenance
and loses the mark.

## After step 4

With step 4 and the lowering's speedups on `main`, the unpinned heavy blocks
were measured again (2026-12-11, `-c opt`): the most work of a single frame's
solve was `folded_cascode`'s, 4.35 of the build's 50.0 CP-SAT units;
`current_dac` without its pins took 1.67 units and drew 740 nm less wire;
`fd_ota_top_to_bottom`'s subcell `input_stage` without its pins drew in 1.63 s
on gf180mcuD and 4.27 s on sky130A, and the slowest subcell in 6.91 s; and no
block in `blocks/` used `stick_pin` or `cut_choices("heuristic")`. So both are
retired ([decisions/routing.md](../../internal/decisions/routing.md), "No tool
pins what a free lowering chose back into a diagram, ..."): a block's
`<block>_stick_pin` and its package `ledare/layout/stick/pin`, and the statement
`cut_choices` with its heuristic mode, the exact solve now the only one.
statements.proto reserves `Statement`'s field 18, and lowering.proto
`RoomTaken.Mode`'s `HEURISTIC` and `OpenChoices.heuristic_rooms`. The statements
of design intent and of a choice stay: `cuts = "one"`, `cuts = "two_x"` and
`"two_y"`, `head_cuts = "one"`, `two_cuts` and `single_cuts`. No block's layout
moves.

## Step 5, family 1

Step 5's first family (2026-12-11) opens the catalogue's `aligned` and
`aligned_m1` where one plain via may be wrong or crowded
([decisions/routing.md](../../internal/decisions/routing.md), "Two rows'
contacts, or two rows' gate straps, that face each other on one wire are joined
as the construction catalogue offers, ..."). An aligned pair, each with the
other alone, pairs as any two do where its joins' `cuts` differ (which the
expansion previously refused as one via stated two ways) or their effective
`no_end_pads` releases on the via's stack differ (which previously merged onto
the shared via), or where another net's escape into the gap stands within twice
the escapes' pitch of the overlap and the windows differ across or the wire is
the two alone; else it keeps one plain via. A symmetry partner of an opened pair
opens with it, and a pair whose orbit can't open keeps its via, by another pass
of the expansion (stick/expansion/opposing.rs, `Aligned`). No block's expansion
or layout golden moves.

Rows place a transistor's contacts and gate straps one escape wide across, so
two aligned windows are one window today, and the partial-overlap trigger opens
nothing until rows place wider ones. Of one window, a crowded wire of the two
alone joins them on metal 1 (`aligned_m1`, no via) on gf180mcuD, where MH0's
strap of another net stands 790 nm off, and a `mirror_x` of two such wires, one
crowded, opens both; `cuts` two ways open a site whose two vias the lowering
finds no room for, its conflict naming them (`opposing_joins_tests.rs`).

## Step 5, family 2

Step 5's second family (2026-12-11) lifts the fixed lane of a native access
(section 3's "Interval `access_lane`";
[decisions/routing.md](../../internal/decisions/routing.md), "A native access's
landing stands anywhere across its window that the escape's end fits, ...").
`access_lane` gives the landing's x as an interval, the pin's window shrunk by
the escape's end pad, and refuses only a window narrower than that pad. Rather
than reserve the whole swept lane, as section 3 planned, `lane_metal` reads
another net's metal beside the window against the whole interval: metal that
leaves neither side clear obstructs, as before; metal that leaves both splits
the lane and is refused; metal that leaves one side bounds the landing to it,
graph.proto's new `AccessBound.Side` `LEFT` and `RIGHT`, held from the
obstacle's frame's offset (one tightest bound per frame on each side) as a bound
below or above is from its row's. Opposite bounds in the same frame that cross
are refused, while bounds from different frames are both emitted so the solver
or room can widen the frame gap; metal below and above the window, and metal of
the net that the landing would join by a sliver (`unjoinable`, by the overlap's
concavity in x), are pruned against the narrowed part only when the side
blockers and vertical obstacle move with the pin's frame. A fixed lane reads
same-frame side metal and vertical overlaps as before (while also allowing a
cross-frame obstacle strictly beside the window to emit a frame-relative bound),
so no block's layout golden moves.

Rows still place a transistor's contacts and gate straps one escape wide, so
Stick's accesses keep fixed lanes, and family 1's partial-overlap trigger opens
nothing until rows place wider windows. The new paths are exercised by requests:
`graph_rows_relations_tests.rs` (the bounds beside a wide window, their order,
the lane split, closed or obstructed, the concave overlap, and `held_bounds`
moving a bound beside the window with its frame), `sites_tests.rs`'s
`dead_zones` (a site's landing kept right of another net's strap beside a wide
window, and PR #441's trigger of two aligned straps whose wide windows differ
beside a crowding strap, each drawn on both PDKs through the decide and draw
passes, the decide pass's room reading the bounds with the rows free) and
`native_access_applied_tests.rs` (a collector of two 1.2 um windows, another
net's metal beside one, applied, finished and clean by the repository's DRC on
both PDKs).

## Step 5, family 3

Step 5's third family (2026-12-11) joins two rows of capacitor units' facing
feet as the catalogue offers
([decisions/routing.md](../../internal/decisions/routing.md), "Two rows of
capacitor units' feet that face each other on one wire are joined as the
construction catalogue offers, ..."). The catalogue's `facing_feet_on_track` is
`opposing_joins_on_track`'s six alternatives on `$plate`, the bottom plates'
metal, each foot's stub a plain segment with no access, its vias landed on the
wire's run; its symmetries are the on-track family's. Two feet whose windows
overlap keep the shared plain via that `feet.rs` gave them unless their windows
differ across, their `cuts` or `no_end_pads` ask two ways, or a symmetry partner
opens; two that face each other apart, each the other's nearest, are a site
within six times the plates' metal's pitch (3360 nm on gf180mcuD, 3600 nm on
sky130A) and keep a via each, stops of the run, beyond it, so no fixture or
block whose feet stand a unit's pitch apart moves. A matched capacitor's foot,
or one on a resistance-critical net, never reaches. The feet's orders name the
slots, below the upper row's bound and above the lower row's on every layer and
beyond the other row's on the plates' metal, and `unit_feet::check` holds every
alternative, a reach's turn by the via that its piece reaches.

The lowering needed one change: for site alternatives
(`open_orders::offered_pairs`), `kept_spaces` now skips a netless bound's own
rectangle when `constraints` prove the routing shape overlaps it in every
admitted placement (while still offering any physical shape held by that bound,
any pair whose overlap can break under row or frame motion, and leaving plain
graphs' `opened_orders` unchanged so ruled-out failure diagnostics keep every
relation), matching the proof's rule that keeps no space between a shape and a
netless bound that it overlaps. Without it, a site's foot stub starting inside
its row's bound had no separating relation and ruled every construction of feet
out.

Rows place units at their pattern's places, a unit's pitch apart, so a diagram
offsets two facing feet by giving the rows' capacitors different widths; images
under `mirror_y` and `half_turn` stand aligned. `facing_feet_test` draws feet
600 nm apart by a reach, 1500 nm apart by a via each, 4000 nm apart by a via
each outside the catalogue, 300 nm apart (which the shared plain via couldn't on
sky130A) opened, `cuts` two ways opened and refused for want of room, matched
feet offered no reach, and a `mirror_x` of two sites each the other's image,
each cell clean by DRC on both PDKs; the oracle holds sites at three offsets,
two on one track, a pair under each transform and cuts two ways.

The branching gate (`catalogue_oracle_tests.rs`'s ignored
`feet_branching_benchmark`, `-c opt`, one CP-SAT worker, 2026-12-11): rows of N
pairs of facing feet on one track, 4 µm apart, each pair a site of six
alternatives, lowered jointly; all-offset, each pair 900 nm apart, plain and
under a `mirror_x` that makes the halves' sites images, and mixed, 600 nm and
2000 nm in turn. Every run drew, no call reached its work limit, and the most
CP-SAT work of a run, one native call's, was 1.514 of the build's 50.0 units a
solve (gf180mcuD, mixed, N = 16), growing about linearly in N:

| PDK | regime | N | wall ms | CP-SAT units |
| -- | -- | -: | -: | -: |
| gf180mcuD | all-offset | 1 | 53 | 0.046 |
| gf180mcuD | all-offset | 4 | 219 | 0.215 |
| gf180mcuD | all-offset | 16 | 877 | 0.815 |
| gf180mcuD | all-offset `mirror_x` | 4 | 205 | 0.181 |
| gf180mcuD | all-offset `mirror_x` | 16 | 1267 | 1.109 |
| gf180mcuD | mixed | 1 | 40 | 0.047 |
| gf180mcuD | mixed | 4 | 231 | 0.228 |
| gf180mcuD | mixed | 16 | 1570 | 1.514 |
| sky130A | all-offset | 1 | 29 | 0.027 |
| sky130A | all-offset | 4 | 107 | 0.111 |
| sky130A | all-offset | 16 | 691 | 0.683 |
| sky130A | all-offset `mirror_x` | 4 | 124 | 0.105 |
| sky130A | all-offset `mirror_x` | 16 | 779 | 0.574 |
| sky130A | mixed | 1 | 24 | 0.026 |
| sky130A | mixed | 4 | 91 | 0.098 |
| sky130A | mixed | 16 | 684 | 0.674 |

gf180mcuD took a reach at 900 nm and at 600 nm, a via each at 2000 nm; sky130A,
whose vias fit nearer, a via each throughout. No block's expansion or layout
golden moved (`//blocks/cdac/...`, Stick's suites and `units_feet_cases_test`
among them), as no block's facing feet stand within the envelope apart or partly
overlapping.

## Step 5, family 4

Step 5's fourth family (2026-12-11) is the rail-end / strap join,
`rail_end_strap_join`, which Per chose as Option A
([decisions/routing.md](../../internal/decisions/routing.md), "A strap that
lands on a rail's end, where the rail's metal 1 is taken on beyond that end to a
column that the strap doesn't list, standing under the strap's run, is a site of
the construction catalogue's `rail_end_strap_join`, ..."). Its alternatives are
the text's own pieces, `separate_left` or `separate_right` at tier 0, and the
column on the strap's run at tier 1: `on_strap` on the strap's own layer, or
`on_strap_from_below` or `on_strap_from_above` by a via at the column's station.
The catalogue gains what a family along one line needs, which the two-pin
families don't: no pin slots, node slots that a segment may end at and a via
stand at (`ConstructionVia.at`), segments that continue a rail
(`ConstructionSegment.continues`), no envelope, and a writer's bindings of
widths, alternatives left out by the placement and nodes that are the
alternatives' own (routing/constructions.rs, `Bindings`). Several columns beyond
one end are one chained site (`chained`, `chained_images`). So are the columns
beyond both ends of one span of the strap, where both its landings are on rails'
ends taken on toward each other: in their site's `separate` each column takes
its own side's separate alternative (`chained_taking`, `Taking`,
`chained_image_taking`). Stick's expansion opens the site after the statements
are written (stick/expansion/rail_end.rs). The front end's refusal,
`Expanded.run_on` and `RunOnUnder`, and the drawing's `run_on_notes` are gone.
The lowering's single-cut census of the graph without its sites now falls back
where a node that only a site anchors leaves it unanchored, as it does on a
conflict.

`fd_ota`'s draft, three frames whose rails two straps on m2 join end to end, the
middle one's taken on to columns beyond each end, which the front end refused,
draws with its columns on the straps on both PDKs: on m2 on the m2 straps, on m3
by a via down to them (`rail_end_joins_test`), and the stick case
`landings_run_on`, its columns on m2, passes DRC and LVS. `landings_strap_over`
opens its site through its track's order of the strap's piece, which now names
the landing's via. It keeps the text's pieces on gf180mcuD byte for byte. On
sky130A the lowering takes the column on the strap at 10 µm, as the rail's m1 to
the column is wire that the objective counts before the tier, which moves its
golden; with `separate_left` alone it draws as before, byte for byte. Sol's rail
under a strap from another column draws on both PDKs. No block's layout golden
moves, as no block has such a strap.

`derived_gaps_test` draws each case again with its gaps pinned and every open
choice of its drawing stated. Stating `landings_strap_over`'s open orders, which
name only its base items, once made the draw pass refuse it on both PDKs. The
decide pass's model of each alternative stated those orders too, so it proved
the site's via apart on m2 from the landing on `ground`. It then offered no
order for that pair, and the draw pass, which holds base-to-base orders on their
own, found the pair near. An alternative's model now states only the stated
orders that name one of its own items (`site_locals::local`,
`site_decide::combo_base_option_rows`), and the redraw draws on both PDKs. The
model keeps the differences of each order of two base items as its shapes stand
them, and the decide pass holds them where it takes the alternative, in the form
in which the draw pass holds the order (`site_decide::base_orders_held`). An
alternative that widens an ordered base item, such as a station's via that a
bound's order to the column includes, is then taken only where it holds the
order (catalogue_oracle_tests.rs's
`a_stated_order_of_base_items_holds_as_the_alternative_draws_it`).

A strap whose two landings at the ends of one span both have columns beyond
their rails' ends made a site of each landing, each rebuilding the whole span
with its own columns alone. Each site's model of the strap's run kept the other
site's column, unjoined there, off the strap, so `landings_strap_over` with a
column beyond each end refused on both PDKs. The two landings now make one site
(`rail_end.rs`, `spans_joined`), which draws on both PDKs with the strap on m2
and on m3, 10 µm apart and with no gap stated (`rail_end_joins_test`).

## Step 5, family 5a

Step 5's family 5a (2026-12-11) is the catalogue's first family of one join,
`stepped_via_stack`
([decisions/routing.md](../../internal/decisions/routing.md), "A join's escape
up to a track two metals or more above its contact stacks its vias, ..."): an
escape from `$pin` on `$bottom` to a track on `$top`, two metals or more above,
past `$mid`, by one stacked via (`stacked_down`, tier 0) or by two vias, the
lower onto `$mid` and the upper onto the track, joined by a step on `$mid`: the
lower via lifted toward the pin and the step running on to the track
(`lifted_down`), or both vias on the track and the step along it
(`step_right_down`, `step_left_down`), each step a copper group on `$mid` with
the step in `area_waived` and no cover, and requiring the new intent
`STEP_ALLOWED`. Each comes again for a pin below its track (`*_up`). The
catalogue's checks gained what one join needs: one pin slot, via slots that are
a stack's levels, which no transform exchanges, the pin's side said by its
escape's direction (`constructions::pin_escape`), which the writer chooses by
`Bindings::pin_below`, and a fallback of the pin above its track, its `MIRROR_Y`
image below.

The lowering needed no change. The oracle holds the family on both PDKs, m1 to
m3 and m2 to m4: clear; another net's wire on `$bottom` between the pin and the
track, which only the lifted via passes, its step on `$mid` over it; the track's
run held short of the pin, which only a step along it reaches, left or right;
two cuts along x at `low_via` and along y at `high_via`, drawn so, two vias each
with its own cuts; `no_end_pads` at `low_via` alone, which leaves the stacked
via out; a pair of sites under each transform, each the other's image; and a
clean conflict where no alternative fits. Where nothing crowds the stack the
objective may still prefer a step, a shorter track or a smaller box, so a writer
opens a site only where the stack may be crowded.

Stick opens a wire's join that escapes from its row to a track two metals or
more above its contact's metal as a site where another net's wire on the
contact's metal is written on a track between the row and the join's track
(stick/expansion/stepped.rs), keeping its stacked via otherwise, where its net
is resistance-critical or its row's MOSFET is matched, and where its symmetry
orbit can't open whole. The written order of two tracks on different metals
doesn't hold their places, so the lowering may stand the other wire elsewhere;
an `above` that holds it between leaves only a step. `stepped_via_stack_test`
(draw/lowering_cases) draws a gate strap so crossed, the lifted via's step on
m2, the same written between alone, and a `mirror_x` of two, each the other's
image, each cell clean by DRC on both PDKs. No block's layout golden moved (the
33 `*_layout_golden` targets, their expansions byte for byte), nor any of
Stick's fixtures, as none writes another net's wire on a contact's metal between
a row and a track two metals above it.

## Left out

- **A jog of one pin's drop** isn't planned. Where two child pins on one metal
  stand too near for a straight drop each, one drop could step aside on its own
  metal first. The downstream SAR ADC's logic (`sar_logic` and its `control`)
  writes such jogs on m5 by hand in its scripts, which measure the pins to
  choose which drop jogs and which way, by widths and spaces that the scripts
  state themselves (`control` jogs every pin too short to hold a drop, near
  another's or not); with `sar_logic`'s jogs left out, the lowering refuses its
  straight drops as the script states them (2026-12-22, on gf180mcuD, at the
  ADC's pin of Ledare, `5ecc22b17`): the pins of `t0b` and `up` in a bit slice
  let two stand at most 1.04 um apart, and the relaxed space and the end pads'
  room ask 1.17 um. Whether they draw with `no_end_pads` there wasn't tried. A
  family of one pin, a straight drop or a jog left or right, would make this
  choice without the script, but the user judged against it (2026-12-22): where
  two drops don't fit, moving the child's pins or changing the order of the
  tracks may be the right answer, which a jog that the lowering takes unasked
  would hide. The refusal names the pins and what they lack, and a script can
  then write the jog (`junction` and `segment`).
- **Local m1 jogs**, which step 5 lists, get no family of their own. A wire of
  two facing joins alone has them (`opposing_joins_direct`'s `jog_left` and
  `jog_right`), other facing pairs have the reaches, and no design met so far
  jogs a single contact's or gate strap's escape on m1.
- **The full grid of qualification for the later families**, which §5 asks for
  every family, isn't planned: the user judged the structural tests, the oracle
  and the drawn cases checked by DRC enough for them (2026-12-22).

## Decided

Design choices settled on 2026-12-08:

1. **Objective tie-break:** after single cuts, line ends, `rows_between`,
   `lengths`, wirelength, and bounded reach, prefer `aligned` > `two_vias` >
   `reach` (using `reach` whenever it wins on feasibility, cuts, height, or
   wirelength, and preferring `two_vias` on an exact tie for clean `m1` and
   lower per-via current), with electrical/matching intent gating eligibility
   directly.
2. **2-join-only wires without an `m2` export or `width`:** allow `aligned` and
   `reach` to connect directly on `m1` (zero vias, avoiding short `m2` min-area
   altogether), alongside `two_vias` + bounded overhang whenever an `m1`
   crossing blocks the direct bridge.
3. **Scope of Step 1 lowering primitives:** keep Step 1 focused on `CopperGroup`
   and bounded free-end overhang; defer interval `access_lane` to Step 5 so the
   first vertical slice stays smaller.
4. **Catalogue storage:** store family specs as `.txtpb` files parsed from
   `constructions.proto` (matching Ledare's protobuf data convention), with unit
   tests checking slot/node IDs and symmetry involutions.
5. **Sequencing and `stick_pin`:** wait for the in-flight lowering speedup work
   (`cpsat.cc` exact simplification) and PR #320 before starting Step 0, and
   re-evaluate retiring `stick_pin` (plus solver-steering `cuts = "two_x"` /
   `"two_y"` and `cut_choices("heuristic")`) once Step 4 and the lowering
   speedups land.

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
