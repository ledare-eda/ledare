<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Site lowering internals

Internal API contract, solver structure, and explicit scope boundaries for
lowering routing graphs that carry construction choices (`Graph.sites`). For the
plain-graph lowering pipeline see [lowering.md](lowering.md); for the design
rationale see
[lowering_construction_choices.md](../proposals/done/lowering_construction_choices.md).

## Pipeline overview

Plain graphs with an empty `Graph.sites` never enter this layer and follow the
unchanged `passes::first` path. When `Graph.sites` is non-empty,
`passes::sites_first` runs:

1. **Validation (`values/sites.rs`):** Checks site/slot/alternative names,
   object shadowing, reserved names (`existing geometry`), slot-only reference
   boundaries, symmetry bijections (`SiteImage`), and per-alternative exclusion
   invariants (including shared-via cut conflicts and asymmetric `no_end_pads`
   scopes).
2. **Unconditional base census & model (`D_uncond`):** Materializes the base
   graph without site alternatives, runs one `SingleCut` census (with fallback
   on `Constraint` failure plus `site_nets` coverage), and builds one
   unconditional base model (`found`) and frozen difference copy (`frozen`).
3. **Per-orbit local assembly (`program/site_locals.rs`):** Groups sites linked
   by `Graph.correspondences` into symmetry orbits (independent sites are 1-site
   orbits) and assembles each `(orbit, alternative)` once against `D_uncond` —
   O(orbits × alternatives) total. Local failures are classified as structural
   or geometric (`DeadKind`), while solver limits, internal faults, and PDK
   `Error::Rules` propagate immediately. The alternative's own accesses
   (`Read.site_accesses`) land narrower than a plain graph's
   (`proofs::native_joints`): each joins its own pin's native piece and the
   pieces of its net that hold no pin, never a piece that holds another pin and
   not its own, so open-order discovery keeps the access's pad apart from the
   strap of another pin of its net, such as the other row's strap across a
   channel. The alternative's model states only the stated orders that name one
   of its own items (`private_items`, `base_stated`), and so does a multi-orbit
   combination's (`combo_base_option_rows`), so that the pairs that their
   discovery proves apart are those that the draw pass proves apart. Of each
   stated order of two base items, each model keeps its differences as its own
   shapes stand them, whole and of the items' own shapes (`base_orders`,
   `BaseOrder`). The decide pass holds them in step 4.
4. **Joint single-pass decide (`program/site_decide/`):** Merges all live
   alternatives into one CP-SAT solve:
   - Orbit one-hot, orbit-linked equality, and self-mirrored elimination
     (`site_symmetry`).
   - LP-visible private difference edges (`b - a - units * g >= 0`), private
     coordinate bounds (`lo * g <= v <= hi * g`), and wirelength/extent delta
     bounds (`$site_length`, `$site_extent`). A side of a private coordinate
     that the alternative's probe leaves open, such as a via's height on a track
     between rows whose gap is free, is held at `reach`
     (`site_decide/locals.rs`'s `reach_of`: `placing::big` plus any stated
     row/frame gap and latch-up margins, past the farthest edge from the origin
     of the shapes, terminals, placed objects, and row/frame envelopes, in grid
     steps), so that `g == 0` still pins the coordinate at 0 and the relaxation
     sees its bound. An enforced `v == 0` alone, a row of one variable under a
     literal, is one that CP-SAT's relaxation drops; it is left only where a
     bound exceeds CP-SAT's `2^62` row-activity guard (`MAX_LP_BOUND`).
   - Authored `width` statements unused by `D_uncond` get a coverage row
     `sum_{g uses w} g >= 1` (or fail immediately if no live alternative uses
     them).
   - Base-via `$room.*`/`$pad.*` overrides are reconciled across single- and
     multi-orbit states (`combo_base_option_rows`), and stale `D_uncond`
     `edge_bounds` are relaxed via `Constraints::relax_edges` on both
     `found.constraints` and `frozen` **before** keep-off and open-order
     discovery.
   - Guarded keep-off (`keep_off::kept_off_guarded`) accumulates both the 1%
     `NO_UNRELATED_CONDUCTORS` budget (LP-gated `$crossing.*` slacks) and shared
     `Shares` equal-coverage balances across all orbits.
   - Stated orders of base items (`base_orders_held`), once `D_uncond`'s
     completion has held each stated order (`Opened.held`): each alternative's
     `BaseOrder`s where its binary is 1, and each combination's where its state
     literal is 1, in the form in which the draw pass holds the order
     (`open_orders::held_as_drawn`): of the items' own shapes where the
     completion holds the statement by a relation of its own, else whole. Each
     difference that `D_uncond`'s rows or its frozen copy already hold is left
     out, and the rest are guarded as the alternative's own differences are
     (`guarded_edge`).
   - Open orders (`site_orders`) handle base pairs (with widened room bounds),
     local pairs (`offered_held`, including `changed_base_vias` and deduplicated
     against base orders), cross-orbit pairs (`cross_held`), cross-orbit
     cut-array Rules 1 and 2 via exact co-active component witnesses
     (`cross_clusters`), and cross-orbit slot-bearing `distances`, `orders`,
     `correspondences.pairs`, and `Sided` statements (`cross_orbit_relations`).
   - Joint cut choices and pad sides (`via_rows::choose_cuts_guarded`) handle
     private choices, wide cut arrays (`natural_single_cuts`), conditional mixed
     base/private coupling (`CoupledGroup`), and `Stated::SingleCuts`
     exemptions.
5. **Direct projection to `draw_pass`:** Projects the winning `site_choices`,
   cut choices, open orders, sides, clusters, crossings, and point directly onto
   `sites::materialized(..., complete = true)` — each side and each order of the
   solve's own as it holds of the chosen graph's whole items, which several
   alternatives may make (`site_decide/whole.rs`), and merged collinear straight
   runs canonicalized (`canonicalize_merged_runs`) — and hands the result to
   either `Lowered::Decision` or the unchanged `draw_pass`
   (`Constraints::check`) with no second decide solve. The materialized graph is
   a plain graph, whose accesses land as any plain graph's do: the draw pass,
   and a drawing request's, draw the decide pass's point with its orders, which
   already keep a site's access pad apart from another pin's strap, so the
   proof's wider joints there find nothing left to fill.

## Slots in the drawing's statements

The lowering resolves a statement's slot onto the chosen alternative's node for
itself (`sites::materialized`). The drawing's statements, which `finish`'s
checks read, name the slots as stated, so `draw_lowering` resolves them too once
a request draws (`lowering.rs`, `slots_resolved`): of each statement that names
a slot of the graph's sites, as a statement of cuts' or a no_end_pads' `at`, or
an order or a side, each slot becomes the node that the chosen alternative
(`Drawn.choices.sites`) binds to it (`sites::bound`), a slot that it leaves
unbound is dropped, and so is a statement left naming none
(`sites::stated_resolved`), each record keyed again. A graph without sites
leaves the statements as they are.

## Rooms of a graph of sites

`passes::room_of` and `passes::needed_room` take site-bearing requests
(`site_room_of`, `site_room_built`). Plain graphs keep the unchanged `room_made`
/ `built` / `least_gaps::lowest_room` path.

- **When `room_of` asks for room:** on native rows that are two or more, where
  `least_gaps::site_room_asked` holds of the failure's conflict: the plain
  `across_rows` test, a term of a row's offset (`$row.*`) or, of frames side by
  side, a frame's (`$frame.*`), or a row whose `source` is
  `conflicts::SITE_GEOMETRY`. `site_decide` gives that source to the row
  `$site.<S>.<k> == 0` of an alternative that `site_locals` ruled out by its own
  geometry (`DeadKind::Geometry`), so that a conflict of the sites' binaries
  alone still asks for room. A structural exclusion (`DeadKind::Structural`) has
  no source and asks for none.
- **The build:** the graph without its sites (`site_base`), its census (which
  falls back to every via every way on a refusal of its single-cut pass's solve,
  such as a lone frame's span, as well as on a conflict), and the decide pass's
  model of the sites (`site_decide::built`). `Given.room` carries the offsets
  that the room's solve frees (`least_gaps::room_free`), which
  `site_locals::room_freed` frees in `D_uncond`'s rows and in each alternative's
  before anything is assembled. Every derived exclusion and every row of the
  solve's own is then made with them free, as `Constraints::freed` replays only
  `Constraints.added` and drops what `add_row` and `transient` gave. The build
  stops after `choose_cuts_guarded`, with every site's choice and every admitted
  way of every via's cuts open. It states neither the rows' span in the solve
  (`rows_in_solve`) nor the statements' row-gap bounds (`stated_gaps`), which
  the room's solve holds its own way. It does state the frames' stated least
  gaps (`between_frames`, with no gap pinned), the rules between frames side by
  side's shapes (`frames_apart`, such as their n-wells' space), and the rows'
  stepped latch-up limits (`stepped_limits`) via `row_places::room_rules`.
- **The solve:** `least_gaps::least_room`, the tail of `lowest_room`, on those
  constraints. `room_of` solves once with the pinned gaps held where the layout
  lets some gaps widen (`Constraints::duplicate` of the build) and keeps that
  room where it widens a gap, else solves with every gap free, as
  `least_gaps::reported` does. `needed_room` holds the pinned gaps. The
  accesses' bounds come from the build, made with the rows free, so `least_room`
  makes none again. The least gaps are taken over every allowed construction and
  cut mode at once.
- **Failures:** a conflict of the build gives no room, as `room_failed` gives
  for a plain build. An orbit whose every alternative is ruled out structurally
  is refused, as in `first`. A conflict of the room's solve gives a room of none
  with its conflict. Work limits, faults and refusals end the entry. The build's
  metrics serve the entry's recorder and limits, with the request's parts
  extended by the sites (`sited_parts`).

## Failure explanation across disjunctions

`site_diagnosis::diagnosed` rewrites the joint solve's narrowed conflict before
`sites_first` reports it. A conflict whose narrowing stopped stays as it is. A
room of no gaps has its conflict explained the same way, on the rows that the
room solved (`passes::site_least_room`, `site_diagnosis::explained`).

- **Provenance:** `conflicts::point_of` reads `$site.<S>.<k>` as site `S`'s
  point (`conflicts::site_of`; the sites' own `$site.$*` binaries are no
  site's), so `Members::of_row` puts every row with a site's binary among its
  terms or as its enforcement literal in the parts that list the site.
  `passes::sited_parts` adds each site, with its alternatives' items, to every
  part that holds an item that its alternatives name (a segment's end, an
  access's pin or envelope, a via's `at` or `on`, a copper group's member or a
  cover's owner or edge) or one of its slots.
- **No site implicated:** the conflict is unchanged.
- **Several orbits implicated:** the conflict gets a `SiteConflict` that lists
  their sites, with no alternatives tried.
- **One orbit implicated:** each of its alternatives is tried in turn. An
  alternative ruled out before the solve reports why. Any other is tried on a
  slice of the joint rows: every row of the orbit's sites, plus every row whose
  parts at each level that the narrowing reached were all kept, as the native
  narrowing drops a row with any of its parts (all rows where it narrowed by
  none). The orbit's binaries are resolved there (`site_diagnosis::taken`,
  images included): a row whose literal is false is dropped, one whose literal
  is true is held always, and the binaries' terms move into the bounds. A row
  left with no term whose bounds exclude 0 is that alternative's one-row
  conflict, so the solver never sees an empty row. The rest is solved and
  narrowed under a share of the narrowing's work limit
  (`Limits.narrow / live alternatives`), which the branch metric carries in as
  its budget's spent part, so its trace keeps the request's limits. A branch
  core that no resolved row changed and that names none of the orbit's sites is
  reported alone. A branch that holds, whose share runs out, or whose narrowing
  stops before each of its rows is shown needed (`Conflict.stopped`) reports the
  joint conflict with its site named.
- **Records:** `Conflict.sites` (lowering.proto's `SiteConflict` and
  `AlternativeConflict`; metric.py's records of the same names) goes both ways
  through the Rust and Python codecs. `Conflict::unwritable` and `check_text`
  read each alternative's conflict. A message's rows carry no enforcement
  literal. `failure_words::describe` (and metric.py's `describe`) add, after the
  rows, either each alternative and why it fails, its conflict said one level
  further in, or the sites that the conflict joins. A conflict without sites
  reads as before.

## Objective and tie-breaking

The joint solve preserves the exact plain-lowering lexicographic objective:

1. `connections_by_one_cut`
2. `line_ends`
3. `rows_between`
4. `LENGTHS_K * (box_height + box_width) + wire_length`
5. `bounded_edges`
6. `choices_not_preferred`
7. `sum_S preference_tier(alt_S)` (strictly below all physical levels)

`$site.*` tie-break binaries are ordered ahead of conditional cut, order, and
side binaries.

## Known scope boundaries and limitations

Callers (such as `stick/expansion/` and the construction catalogue,
`ledare/layout/routing/constructions.rs`) should rely on the guarantees above
and be aware of the following deliberate boundaries:

- **Per-orbit `room_targets` parallel-via elimination:** Single-cut target
  detection (`via_choices::targets_from`) runs per symmetry orbit against
  `D_uncond`. Parallel vias within a single orbit (or a private via paralleling
  a base via, for the private via's own target) incur zero single-cut penalty.
  Two *independent* orbits adding parallel vias between the exact same pair of
  already-connected conductors — or a private via making an existing base via's
  `CutChoice` redundant — do not dynamically disable `CutChoice`s across orbits.
  Upper levels avoid emitting cross-orbit parallel vias between identical
  conductor pairs; even if triggered, `Decide -> Draw` still produces a valid
  DRC/LVS layout because `draw_pass` honors `Decision.choices` directly.
- **Linear footprint coverage in `covered_equally`:** Inside CP-SAT,
  `keep_off::kept_off_guarded` sums each crossing footprint linearly across a
  matched band (matching plain lowering), while `check_kept_off` measures the
  exact 2D drawn union after the solve and refuses overlapping-footprint
  discrepancies with a clear diagnostic.
- **Co-active coupled `line_axis` fallback:**
  `via_rows::merge_coupled_component` preserves the earliest member via's `line`
  axis in graph order (matching `via_choices::line_axis`). For a free-standing
  base via that is not an access landing, `Via.at` pin, or `Via.on` track
  landing, if a second independent orbit simultaneously re-wires that earliest
  via's lower layer to flip its wire-direction fallback axis,
  `via_rows::coupled::coupled_rows` does not re-derive `line_axis` from
  materialized co-active segments.
- **Eliminated `D_uncond` base-via G13 end-pad rooms:** When a site alternative
  modifies or widens a base via's `$room.*`/`$pad.*` bindings, Decide reconciles
  all reachable states and relaxes `D_uncond`'s `edge_bounds`. When an
  alternative *completely eliminates* a base via's `D_uncond` G13 end-pad room
  (for example, turning an existing base line-end into a through-run),
  `D_uncond`'s conservative room footprint remains on `$box` during Decide.
- **Bounded heterogeneous multi-orbit state spaces:** Multi-orbit coupled cut
  components whose members share the same canonical `base_choices`, `line`, and
  exemption class (including collector-track `access.envelope` groups with
  arbitrarily many orbits) use an O(|comp|) linear encoding (`any_active`,
  `any_not_x`, `any_not_y`). Heterogeneous multi-orbit coupled components and
  multi-orbit `$room.*`/`$pad.*` overrides on one `(via, layer)` cap their
  Cartesian product at `256` states and return a `LayoutError` above that bound.
- **Rooms of frames side by side ignore the failed lowering's orders:** a site
  room's build discovers its own orders and crossings, as the decide pass does,
  rather than stating `RoomRequest.orders` and `RoomRequest.crossings` as a
  plain room of frames side by side does.
- **Narrower landings in the decide pass than in the drawing:** A site's own
  access joins no other pin's native piece in the decide pass, which keeps its
  pad apart from that metal, while the plain graph that the choice makes takes
  the pad and the metal as one conductor by their net. Its draw pass draws the
  decided point with the decided orders, so the two agree on what is drawn; a
  caller that lowers a materialized choice as a plain request of its own (the
  oracle's `lowered_plain`) may draw that pad nearer the other strap than the
  site lowering would, and can meet the plain proof's notches there.
- **Shapes drawn before the routing that no object holds:** As in plain lowering
  (`open_orders`), no order keeps a site's metal off such a shape
  (`existing geometry`); the proof judges it after the solve. A site may so
  choose an alternative that crosses one and fail at the proof where another
  alternative would draw. Rows' metal is held by its objects and is kept off.
- **Diagnosis of one orbit at a time:** a conflict that implicates several
  orbits only names their sites. Trying combinations of their alternatives would
  multiply, so it doesn't.
