<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Site lowering internals

Internal API contract, solver structure, and explicit scope boundaries for
lowering routing graphs that carry construction choices (`Graph.sites`). For the
plain-graph lowering pipeline see [lowering.md](lowering.md); for the design
rationale see
[lowering_construction_choices.md](../proposals/lowering_construction_choices.md).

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
   `Error::Rules` propagate immediately.
4. **Joint single-pass decide (`program/site_decide.rs`):** Merges all live
   alternatives into one CP-SAT solve:
   - Orbit one-hot, orbit-linked equality, and self-mirrored elimination
     (`site_symmetry`).
   - LP-visible private difference edges (`b - a - units * g >= 0`), private
     coordinate bounds (`lo * g <= v <= hi * g`), and wirelength/extent delta
     bounds (`$site_length`, `$site_extent`).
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
   `sites::materialized(..., complete = true)` — canonicalizing merged collinear
   straight runs (`canonicalize_merged_runs`) — and hands the result to either
   `Lowered::Decision` or the unchanged `draw_pass` (`Constraints::check`) with
   no second decide solve.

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

Callers (such as `stick/expansion/` and the construction catalogue) should rely
on the guarantees above and be aware of the following deliberate boundaries:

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
  `via_rows::coupled_rows` does not re-derive `line_axis` from materialized
  co-active segments.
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
- **Open-site `room_of` and per-alternative `Narrow` (deferred):** Site-bearing
  `RoomRequest`s are currently refused by `room_of`; open-site room queries and
  `Parts`-focused per-alternative `Narrow` diagnostics are planned for the next
  step (Step 2b-2).
