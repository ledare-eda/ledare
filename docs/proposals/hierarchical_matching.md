<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: hierarchical matching checks and interference-scoped measurement

Status: proposed on 2026-12-15 (based on `main` at `7be21b111`); nothing is
built.

A downstream 12-bit SAR ADC project filed a bug report against a layout probe of
its converter top level (`//blocks/sar_adc/probe`, placing `cdac`, `dac_driver`,
and `sampler` and declaring no matched groups of its own): at Ledare `35571c24d`
(before PR #78's matching solver/cache fixes and PRs #94–#173's
[scalable sign-off mesh](done/scalable_signoff_mesh.md)),
`probe_gf180mcuD_matching_report` ran for **2,131 s** and peaked at **18.8 GB**
RSS. The specific pre-quadtree blow-up on the 1,024-unit MIM array itself was
resolved by PR #78 and the quadtree mesh (`cdac_gf180mcuD_matching_report`
dropped from >24.4 GB OOM to 3.7 s / 0.38 GB downstream, and
`//ledare/signoff:mim_array_scaling_test` runs in ~1.84 s / 192 MiB).

Even so, the bug report exposes two deeper problems that remain on `main` at
`7be21b111` and will surface sharply on full chip-scale parents such as the
complete `sar_adc` (which adds `comparator`, with ~25–30 matched groups sharing
`vss` and `avdd`, and `sar_logic`, with thousands of digital transistors):

1. **The parent's matching task itself is partly nonsensical for verified tested
   children.** A parent with zero matched groups of its own still flattens the
   entire layout, re-measures all 18 geometric rules of every descendant matched
   group—including 8 rules that are rigid-transform invariant and mathematically
   impossible for a parent to alter—and runs flat `equal_wiring` over global
   power grids (`vss`, `avdd`) and internal signal nets (`top`), where
   `wiring.rs`'s pinless fallback (`node = others`) actively breaks semantics by
   shorting sibling devices *inside* the child to ground.
2. **The implementation still does redundant full-chip work and quadratic
   scans.** `matching_cell::read_with_modules` flattens the whole cell four
   times, runs `tree_fingers` twice, eagerly reads every tested child cell up
   front before measuring a single rule, and evaluates `contact_places`,
   `covered`, `unrelated_conductors`, and passive `end_dummies` with unindexed
   linear scans.

## What

Redesign how `matching_report` checks verified tested direct children and how
`matching_cell` / `matching_measures` index geometry, in four ordered,
independently shippable steps:

1. **Shared 2D `StaticBvh`, single-pass `tree_fingers`, and indexed `Measured`
   (zero semantic change).** Expose `StaticBvh` for reuse by
   `matching_measures`, index `Measured`'s `metal`, `under`, `diffusion`,
   `contacts`, `fingers`, and passive `units` (sorting hits by original index
   for bit-exact outputs), and pass `matching_cell`'s already-recognized fingers
   into `inlets_holding_with_modules` instead of running `tree_fingers` twice.
2. **Scope `equal_wiring` to own and untested/parent-owned groups, and fix the
   pinless-port `others` bug.** Verified tested direct children inherit
   `equal_wiring` from their own standalone measurement—matching
   [symmetry and drops](../internal/decisions/signoff.md#the-symmetry-test),
   which already check only the block's own groups. For untested / parent-owned
   subcells and sweeps where `equal_wiring` still runs on placed groups, when a
   group's shared net is a **port** of its own module and has no top-level pin
   (`has_pins == false`), exclude sibling terminals inside that same placement
   from `others`.
3. **Carry child matching baselines on `LedareChildBaselinesInfo` and record
   multi-component `parts` and `cell_fingerprint` on `MatchingReport`.** Store
   each rule's multi-component comparison values (`MatchingRule.parts`,
   populated only for the four multi-part geometric rules) and top-cell
   fingerprint (`MatchingReport.cell_fingerprint`) in the child's report. Pass
   laid-out direct children's `matching_report.binpb` files to the parent's
   `_matching_report` action via `--child-report=<path>` (through
   `LedareChildBaselinesInfo`), eliminating eager `subtree()` re-reads and
   re-measurements while keeping `--tested`-only direct callers semantically
   identical via a lazy standalone fallback.
4. **Inherit intrinsic rules and run interference-scoped local-frame checks on
   verified tested direct children.** Compute bottom-up per-cell and per-layer
   bounding boxes over `Tree` without flattening. For each verified tested
   direct child placement `H`:
   - Inherit all 8 strictly intrinsic rules (`unit_devices`, `gate_direction`,
     `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`,
     `common_centroid`, `equal_second_moments`) and `equal_wiring` directly from
     `H`'s baseline report.
   - For the 9 surroundings-sensitive geometric rules, test exact non-`H`
     geometric interference (parent shapes, sibling placements overlapping `H`'s
     trigger box or +20 µm n-well halo, and port aliasing). Inherit untouched
     rules verbatim from `H`'s baseline; evaluate *only* triggered rules in
     `H`'s local coordinate frame against `H` plus the interfering non-`H`
     geometry, comparing failing rules against `H`'s baseline `parts` via
     `adds()`—never flattening unrelated siblings such as digital logic.

## Why

### 1. Re-measuring all 18 rules on verified tested children is both wasteful and wrong

When a direct child placement `H` matches the exact cell fingerprint of its
block's own tested layout (`--tested`), `H`'s internal geometry is bit-for-bit
identical to what `H`'s own `<child>_<pdk>_matching` test already checks.
Looking across all 18 geometric rules in
`ledare/signoff/matching/matching_measures.rs`, `passives.rs`, and `wiring.rs`:

| Category | Rules | Can a parent change it on a verified tested child `H`? |
| -- | -- | -- |
| **Intrinsic (8)** | `unit_devices`, `gate_direction`, `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`, `common_centroid`, `equal_second_moments` | **No.** Rigid-transform invariant (translation, mirror, 90° rotation; see [Design §1](#1-rule-classification-and-semantics-on-verified-tested-direct-children) for mixed-axis `current_direction` and `detail` wording). |
| **Surroundings-sensitive (6)** | `equal_metal_coverage`, `no_unrelated_conductors`, `no_mim_above`, `equal_well_edges`, `compact_placement`, `same_well` | **Yes.** Parent routing over/under `H`, MIM above `H`, parent/sibling n-well within 20 µm or overlapping `H`, or another device inside `H`'s group bbox. |
| **Active-overlap-only (3)** | `equal_diffusion_lengths`, `same_contact_positions`, `end_dummies` | **Only on overlap/abutment** (`diff`, `poly`, contacts, or passive shapes touching/overlapping `H`'s bbox; non-overlapping siblings outside `H`'s bbox cannot worsen `end_dummies`). |
| **Wiring (1)** | `equal_wiring` | **Broken / ill-scoped flat across hierarchy** (details below). |

Historically, [proposals/done/matching.md](done/matching.md) originally proposed
measuring placed blocks *only* by the rules their surroundings can change. That
choice was rejected in
[decisions/signoff.md](../internal/decisions/signoff.md#the-matching-test) for
one specific reason: a cell placed at sizes that no test of its own checks (a
parent-owned unit cell or a sweep variant) can fall short of any rule. Once
`--tested` and `untested` enforcement were added, `matching_report` already knew
which level-1 cells are verified tested children (`own` in `report.rs:1172`) vs.
untested cells. Keeping all-18-rule flat measurement on verified tested children
was an accidental carryover from before `--tested` existed.

### 2. Four specific failures of flat `equal_wiring` on verified tested children

`equal_wiring` is the **only** matching rule that invokes
`signoff_electromigration::Flat`, `inlets_holding_with_modules`, `em_network`
meshing, and sparse LU factorization. Running it flat on verified tested
children causes four concrete failures:

1. **Active semantic bug on internal parent nets (`has_pins == false`):** In
   `ledare/signoff/matching/wiring.rs:1419-1479`, `same_wiring` chooses
   `node = if has_pins { pins } else { others }`, where `others` is **every
   non-member, non-body terminal on the flat net**.

   - In `cdac` alone, `top` is a port (`has_pins == true`), so `C2..C11` is
     measured to `cdac`'s `top` pin (11.6% spread, accepted in `cdac`'s
     exceptions).
   - In `sar_adc`, `top` is an **internal net** connecting `XDAC.top`,
     `XCMP.inn`, and `XDRV.top` (`has_pins == false`).
   - Because `has_pins` is `false`, `wiring.rs` grounds `XDAC/CS` (the 1,024th
     filler capacitor standing *inside* the capacitor array), `XDAC/C0`,
     `XDAC/C1`, `XDAC/CD`, `XDRV`'s reset switch, and `XCMP`'s comparator input
     gate all shorted together to 0 V! For `XDAC/C0+C1+CD`, `others` shorts all
     1,023 plates of `C2..C11` right above them to 0 V.
   - `blocks/dac_comparator` in this repository never hit this only because it
     re-exports `topp`/`topn` as top-level ports and its `cdac` has no `CS` or
     second matched group on `top`. Any real parent that hides a child's signal
     port internally will fabricate huge `equal_wiring` parent failures.

2. **Whole-chip power-grid meshing for deep leaf groups:** In `sar_adc`,
   `XCMP/XLATCH` has `moderate_match` pairs (`MIP+MIN`, `MRP+MRN`, `MPBP+MPBN`,
   `MNBP+MNBN`, etc.) whose sources share `vss` or `avdd`. Flat `equal_wiring`
   on `sar_adc` must mesh and sparse-factor the **entire chip's `vss` and `avdd`
   power grids**—joining `XDAC`, `XDRV`, `XSH`, `XCMP`, and all of digital
   `XSAR`—even though `sar_adc` declares zero matched groups of its own and no
   electromigration activity. This contradicts the stated cost model of matching
   ([layout.md](../layout.md#checks): *"takes about a second however long the
   layout takes to draw"*).

3. **Child-internal nets and single-pin series-resistance distortion:**

   - For a shared net internal to a child (not a port), the parent cannot attach
     to it at all; meshing it in the flat parent duplicates the child's work.
   - For a child port with a single compact pin (such as `cdac`'s single `top`
     pin), external parent wire resistance $R\_{\\text{parent}}$ is common-mode
     outside the port. Because `wiring.rs` solves each unit independently with
     $R\_{\\text{parent}}$ in series and combines units via harmonic mean
     (`per_unit`), adding common series resistance shrinks relative spread on
     1:1 pairs and can *artificially create* a failure on ratioed groups: for
     example, member A (1 unit at $5,\\Omega$) and member B (2 units at
     $3,\\Omega$ and $15,\\Omega$, harmonic mean $5,\\Omega$) have **0%** spread
     alone, but adding $R\_{\\text{parent}} = 10,\\Omega$ to every unit moves
     B's harmonic mean to $17.11,\\Omega$ against A's $15,\\Omega$, creating a
     **12.3%** failure (past the 10% limit) from a purely external common-mode
     wire.

4. **Asymmetry with `symmetry` and `drops`:** Ledare's electrical matching
   checks (`equal_coupling_per_unit` and `wiring_drop_match`) already check only
   the block's own groups and never re-check placed children's groups
   ([decisions/signoff.md](../internal/decisions/signoff.md#the-symmetry-test)).

**Trade-off acknowledged:** Skipping `equal_wiring` on verified tested direct
children means a parent that asymmetrically taps a **multi-pin or long
distributed bar pin** of a tested child (for example, tapping only one corner of
a child's full-width `vdd` pin bar that the child's own test grounded uniformly)
will not be flagged by the parent's `equal_wiring` check. Post-layout extracted
simulation and parent electromigration / IR checks still measure the actual
extracted resistance of that bar.
[Not chosen and deferred](#not-chosen-and-deferred) explains why a boundary-only
re-meshing check was not chosen.

### 3. Remaining performance and memory bottlenecks at `HEAD`

Even after PR #78 and PRs #94–#173, `matching_report` still has structural
scaling bottlenecks that `//ledare/signoff:mim_array_scaling_test` does not
exercise (that test builds a single flat cell with only `UNIT_DEVICES`,
`PROXIMITY`, and `EQUAL_WIRING`):

1. **Four full-cell flattens and duplicate `tree_fingers`:** In
   `ledare/signoff/matching/cell.rs:315-500`, `read_with_modules` runs:
   - `tree_fingers::of_tree_with_modules` (pass 1 over `tree`),
   - `signoff_cells::passive_units_with_modules` (pass 2: flattens and clones
     every shape into `paths` and `by_path`,
     `ledare/signoff/cells/matched.rs:1717-1737`),
   - `signoff_electromigration::Flat::of_with_modules` (pass 3: flattens every
     shape, path, local net, and `held` pair,
     `ledare/signoff/electromigration/check.rs:389-410`),
   - `inlets_holding_with_modules`, which runs
     `tree_fingers::of_tree_with_modules` a **second time** (`check.rs:547`),
   - a fourth `tree.flat(0)` pass (`cell.rs:463-499`) collecting all `metal`,
     `under`, `diffusion`, and `contacts` shapes across the entire parent.
2. **Eager co-resident child reads:** `report.rs:1255-1289` eagerly rebuilds
   `subtree(tree, at)` and runs `read_with_modules` on every unique tested child
   cell *before measuring a single rule*, holding `ReadKey::Top` and every
   `ReadKey::Child(at)` in `cells.read` simultaneously—even when zero rules fail
   or when the child's own `matching_report.binpb` already exists as a cached
   Bazel artifact.
3. **Unindexed quadratic scans in `matching_measures.rs` and `passives.rs`:**
   - `contact_places` (`matching_measures.rs:1048-1085`) linearly scans
     **every** `measured.diffusion` and **every** `measured.contacts` rectangle
     in the entire flattened chip for every finger of every matched group. On
     `sar_adc` (`sar_logic` digital transistors + ~25–30 `comparator` matched
     groups), that is $O(\\text{matched_fingers} \\times
     \\text{chip_contacts})$.
   - `overlapping`, `covered`, and `unrelated_conductors`
     (`matching_measures.rs:1594-1630`, `2076-2093`) linearly scan every metal
     and under-metal shape per group and per unit, and `unrelated_conductors`
     runs `covered` twice (once on all `foreign` shapes and again partitioned by
     `scope`).
   - `passives::dummies` (`passives.rs:294-318`) runs $O(U^2)$ linear `facing`
     scans across all units of the same kind.

## Scope

### In scope

- `ledare/signoff/matching/matching_report.proto` (add `MatchingPart`,
  `MatchingRule.parts`, and `MatchingReport.cell_fingerprint`).
- `ledare/signoff/matching/matching_report.rs` (add `--child-report=<path>`
  option, validate and index child report baselines).
- `ledare/signoff/matching/report.rs` (hierarchical inheritance, bottom-up
  `Tree` bbox/layer summary, exact non-`H` interference detection, scoped
  local-frame evaluation, `--child-report` baseline reuse with semantically
  identical `--tested` lazy fallback).
- `ledare/signoff/matching/cell.rs` (single-pass `tree_fingers` sharing with
  `inlets_holding`, scoped local-frame reading of an interfered child + non-`H`
  shapes, avoiding redundant `tree.flat(0)` passes).
- `ledare/signoff/matching/matching_measures.rs` and `passives.rs` (lazy
  `StaticBvh` indexing over `metal`, `under`, `diffusion`, `contacts`,
  `fingers`, and passive `units` with index-sorted deterministic hit iteration).
- `ledare/signoff/matching/wiring.rs` (exclude sibling terminals inside `path`
  from `others` when `local` is a port of `group.module` and
  `has_pins == false`).
- `ledare/signoff/electromigration/check.rs` (overload accepting precomputed
  fingers in `inlets_holding_with_modules` to avoid running `tree_fingers`
  twice) and extracting/exposing `StaticBvh` from
  `ledare/signoff/electromigration/mesh/strip_bvh.rs` for reuse by
  `matching_measures`.
- `ledare/block_info.bzl` and `ledare/ledare.bzl` (add `matching_report` to
  `LedareChildBaselinesInfo`, widen `_matching_report` visibility to
  `reports_visibility`, wire `base_baselines` / `child_baselines` into
  `_matching_check` -> `_matching_report`).
- `ledare/signoff/matching/matching_program.py`,
  `ledare/signoff/matching/testdata/*.txtpb`, `ledare/signoff/matching/*tests*`,
  `ledare/signoff/mim_array_scaling_test.rs`,
  `ledare/tests/stick_block_test/turned_checks_test.py`, and `_matching_report`
  analysis tests.
- Documentation updates in `docs/internal/decisions/signoff.md` and
  `docs/layout.md`.

### Out of scope

- Removing child groups from `MatchingReport.groups` or changing
  `matching_reading.rs` / `ledare/signoff/table/matching.rs` judging, rating, or
  `inner_notes` contracts.
- Extending `<name>_<pdk>_signoff_tree` to run matching tests (matching tests
  keep their own targets and trust model).
- Hierarchical macromodeling of `em_network` for electromigration or sweeps.
- Checking matching rules on groups of instances
  (`unchecked: "its members are instances, which have no rules yet"`).
- Changes to `symmetry`, `drops`, `MatchingOrigins`, or sweep table columns.

## Where the code stands

On `main` at `7be21b111`:

- **`ledare/signoff/matching/matching_report.proto`:** `MatchingReport` has
  fields `1..7` (`cell`, `pdk`, `groups`, `error`, `unknown`, `untested`,
  `estimated`); `MatchingRule` has fields `1..11` (`rule`, `value`, `limit`,
  `unit`, `passed`, `detail`, `inner`, `known`, `estimate`, `inapplicable`,
  `crossings`) and does not store `Parts` or `cell_fingerprint`.
- **`ledare/signoff/matching/matching_report.rs`:** Accepts `--tested=<path>`
  (cells libraries of placed blocks at any depth), computes
  `fingerprints(&cell)` for placed modules, and passes `HashSet<String>`
  fingerprints into `matching_check::Given.tested`. Takes no child
  `MatchingReport`s.
- **`ledare/signoff/matching/report.rs`:**
  - `groups_with_modules` collects every matched group at every depth in `tree`.
  - `own` (`report.rs:1172-1182`) identifies level-1 instances whose cell
    fingerprint is in `given.tested`.
  - `measured` (`report.rs:1255-1289`) reads the entire flat `tree`
    (`ReadKey::Top`) and eagerly reads `subtree(tree, at)` for every unique `at`
    in `own` up front.
  - For every group, `measure` evaluates all rules on `ReadKey::Top`, and for
    any failing rule in `own`, calls `measure` again on `ReadKey::Child(at)`
    (caching `(at, rest, members, near)` in `alone_cache`) and sets
    `inner = !alone_rule.passed && !adds(&parts[rule], alone_parts)`.
- **`ledare/signoff/matching/cell.rs`:** `read_with_modules` calls
  `tree_fingers`, `passive_units_with_modules`, `Flat::of_with_modules`,
  `inlets_holding_with_modules` (which calls `tree_fingers` again at
  `electromigration/check.rs:547`), and walks `tree.flat(0)` a fourth time to
  populate `Measured`.
- **`ledare/signoff/matching/matching_measures.rs` & `passives.rs`:** `Measured`
  stores flat `Vec`s (`fingers`, `units`, `metal`, `under`, `diffusion`,
  `contacts`) with no spatial index; `contact_places`, `overlapping`, `covered`,
  `unrelated_conductors`, and `passives::dummies` perform linear scans.
- **`ledare/signoff/matching/wiring.rs`:** `same_wiring` meshes each shared net
  over the flat cell and sets `node = if has_pins { pins } else { others }`
  where `others` includes every non-member, non-body inlet on that flat net.
- **`ledare/block_info.bzl` & `ledare/ledare.bzl`:** Every block and variant
  already declares `<name>_<pdk>_child_baselines`
  (`visibility = cells_visibility`, returning `LedareChildBaselinesInfo`),
  merged for variants by `effective_child_baselines` and already passed into
  `_layout_checks` (`ledare/ledare.bzl:9746`). `_matching_report` currently has
  `visibility = private` and receives only `_tested_cells(info.children, pdk)`.
- **`ledare/signoff/matching/matching_reading.rs` &
  `ledare/signoff/table/matching.rs`:** Read `MatchingReport.groups`, `rules`,
  `inner`, `waivers`, `crossings`, `members`, `untested`, and `estimated`
  (`held`). They do not read `parts` or `cell_fingerprint`.
- **In-tree blocks:** Zero blocks in `//blocks/...` or
  `//ledare/tests/known_failure_test/...` list a parent-owned `equal_wiring`
  shortfall on a placed child. One test
  (`ledare/tests/stick_block_test/turned_checks_test.py:113-118`) explicitly
  asserts that a 90°-rotated tested child's `gate_direction` detail changes from
  `"every gate along y"` in the child report to `"every gate along x"` in the
  parent report.

## The design

### 1. Rule classification and semantics on verified tested direct children

#### What qualifies as a verified tested direct child placement `H`

A direct (level-1) instance `H` in `tree.cells()[0].instances` pointing to cell
index `at` is a **verified tested direct child** if and only if:

1. `H`'s cell fingerprint `prints[at]` is in `given.tested` (same fingerprint
   identity as today; a child placed inside a parent-owned subcell such as
   `UNIT/X1` is not level-1 and stays parent-owned as today).
2. If a matching `--child-report` baseline is supplied for
   `(tree.name(at), prints[at])`:
   - `baseline.pdk == given.pdk.name`, `baseline.cell == tree.name(at)`, and
     `baseline.cell_fingerprint == prints[at]`;
   - `baseline.error.is_empty()` (if a child's own matching report errored, it
     provides no valid baseline—see
     [Error handling](#error-handling-and-precedence));
   - `baseline.groups` matches the exact relative group set
     `(rest_name, module, level, unchecked, expected_rules)` discovered under
     `H` in `tree` (including `non_minimum_size` presence, `limit`, and
     `estimate` matching `given.sizes` and `given.estimated`, and matching
     `inapplicable` rules). Any mismatch indicates an incompatible baseline and
     is refused loudly rather than silently accepted.
3. If `prints[at]` is in `given.tested` but no `--child-report` was provided
   (legacy/direct API callers such as
   `matching_program.report(..., tested=[...])` or Rust unit tests), `report`
   computes `H`'s standalone baseline lazily once per unique cell index `at` by
   running `measured` on `subtree(tree, at)` with the same `given` (`sizes`,
   `estimated`, `pdk`, `poly`, and `given.tested`, so any tested grandchildren
   inside `H` follow the exact same rule as `H`'s own report action). Any rule
   that fails in `H`'s standalone report (whether `H`'s own shortfall or `inner`
   from a grandchild) is a failing baseline for the parent (`inner = true`
   unless the parent worsens it, matching `test_one_level_down`). That
   guarantees **identical semantics** whether a caller supplies `--child-report`
   or only `--tested`.

#### Exact per-rule inheritance and trigger table

For every verified tested direct child placement `H`, let $B_H$ be the exact
transformed bounding box of all shapes in `H`'s subtree (computed bottom-up per
unique cell definition, without flattening; empty cells have no box). Define the
following interference predicates over **non-`H` geometry** (the top cell's own
shapes plus every other level-1 placement `H' != H` whose transformed box
intersects the query box):

| Predicate | Exact non-`H` trigger condition | Rules gated by it |
| -- | -- | -- |
| *(always false)* | Intrinsic to `H` | `unit_devices`, `gate_direction`, `proximity`, `current_direction`, `interdigitation`, `non_minimum_size`, `common_centroid`, `equal_second_moments` |
| *(always false)* | Child-scoped wiring (Policy 1) | `equal_wiring` |
| `metal_layers(H)` | Set of layers in `METALS` on which any non-`H` shape strictly overlaps $B_H$ | `equal_metal_coverage` (only if `metal_layers(H)` intersects the group's applicable `over` layers), `no_mim_above` (only if `"capm" ∈ metal_layers(H)`) |
| `under_or_alias(H)` | Any non-`H` shape on `METALS ∪ UNDER_METALS` strictly overlaps $B_H$, **or** parent net connections alias two distinct ports of `H` to the same parent net while `H`'s baseline has non-zero `no_unrelated_conductors` (failing or non-empty `crossings`) | `no_unrelated_conductors` |
| `nwell_halo(H)` | Any non-`H` `nwell` shape overlaps or touches $B_H$ expanded by `WELL_REACH_NM` (`20_000 nm`) | `equal_well_edges`, `same_well` |
| `device_overlap(H)` | Any non-`H` cell or top-level geometry containing MOSFET channels or passive units has its device bounding box overlapping or touching $B_H$ | `compact_placement` |
| `active_overlap(H)` | Any non-`H` shape on `diff`, `poly`, `nplus`, `pplus`, diffusion-contact cut layers, or PDK passive marker/body/head layers overlaps or touches $B_H$ | `equal_diffusion_lengths`, `same_contact_positions`, `end_dummies`, plus re-validation of `tree_fingers` / `passive_units` on `H` |

#### Soundness proof of every trigger

- **8 intrinsic rules:** Rigid-transform invariant.
  - *Corner case — `current_direction` on mixed-axis gates:* Under a 90°
    rotation, a group that *already fails* `gate_direction` (having both X and Y
    gates) maps `Left -> Bottom` (stays "first") while mapping `Bottom -> Right`
    (flips "first" to "second"). Treating `current_direction` as intrinsic to
    `H`'s own frame is strictly cleaner: rotating a child cell by 90° does not
    introduce a physical current-direction mismatch that wasn't already inside
    the child.
  - *Corner case — child-frame `detail` wording:* Inherited intrinsic rules keep
    the child's own `detail` text (in the child's coordinate frame, consistent
    with [inherited_shortfalls.md](done/inherited_shortfalls.md)). In
    particular, a 90°-rotated child's `gate_direction` detail stays
    `"every gate along y"` as in the child's own report rather than changing to
    `"every gate along x"`.
    `ledare/tests/stick_block_test/turned_checks_test.py:113-118` is updated
    accordingly (keeping an explicit test on an untested turned cell to confirm
    `tree_fingers` and `matching_measures` still read rotated gates across).
  - *Floating-point stability:* Inheriting centroid and second-moment values
    directly from `H`'s report avoids parent-translation floating-point drift
    (the reason `ROUNDING = 1e-9` existed in `report.rs:50`).
- **`equal_metal_coverage` and `no_mim_above`:** Both depend exclusively on
  `union_area` of `METALS` shapes strictly overlapping unit rectangles (all of
  which lie inside $B_H$). Moreover, for MIM capacitors `equal_metal_coverage`
  only checks layers in `u.over` (e.g. `m5` on GF180MCU), so parent `m3`/`m4`
  routing overlapping a MIM array does not even trigger `equal_metal_coverage`
  or `no_mim_above` (only `no_unrelated_conductors`).
- **`no_unrelated_conductors`:** Depends on `METALS ∪ UNDER_METALS` shapes
  strictly overlapping unit rectangles, and on each member's `own` net set.
  Outside shapes cannot overlap a unit unless they strictly overlap $B_H$.
  Aliasing two ports of `H` to the same parent net can only grow `own` (possibly
  turning a child's `no_unrelated_conductors` failure into a pass); including
  the cheap $O(|\\text{ports}(H)|)$ port-aliasing check in `under_or_alias(H)`
  when `H`'s baseline has non-zero unrelated coverage keeps verdicts exact. When
  inherited untouched, each `MatchingCrossing.drawing` in `H`'s baseline is
  prefixed with `H` via `matching_cell::drawing(H, &crossing.drawing)` (`""` ->
  `"H"`, `"sub"` -> `"H/sub"`), and `MatchingGroup.waivers` is still gathered
  from all enclosing cell headers
  (`tree.geometry(holder).allow_unrelated_conductors`, metadata only, zero
  flattening).
- **`equal_well_edges` and `same_well`:**
  - `equal_well_edges` integrates $(1,\\mu\\text{m}/d)^2$ over n-well outline
    edges at distance $d < 20,\\mu\\text{m}$ from channels inside $B_H$. A
    non-`H` n-well shape can add an edge within $20,\\mu\\text{m}$, or cancel an
    existing edge of `H`'s n-well by touching/merging with it, only if it
    overlaps or touches $B_H$ expanded by `20_000 nm`. When `nwell_halo(H)`
    fires, we include *all* n-well shapes in `tree` (there are typically tens of
    n-wells chip-wide, not hundreds of thousands of shapes) so merged outlines
    and transitive well connectivity are 100% exact.
  - `same_well` checks connected components of touching/overlapping n-wells. A
    non-`H` n-well can overlap a unit of `H` or bridge two of `H`'s n-wells only
    if at least one non-`H` n-well overlaps or touches `H`'s n-wells (which lie
    inside $B_H \\subset B_H + 20,\\mu\\text{m}$).
- **`compact_placement`:** Checks whether any non-dummy finger or passive unit
  outside the group has its center inside the group's bounding box ($\\subseteq
  B_H$). No device outside a cell whose device bbox overlaps or touches $B_H$
  can have its center inside $B_H$.
- **`equal_diffusion_lengths`, `same_contact_positions`, and `end_dummies`:**
  - `equal_diffusion_lengths` (`SA`/`SB`), `same_contact_positions`, and MOSFET
    `end_dummies` can change only if a non-`H` shape on `diff`, `poly`, or
    diffusion contacts overlaps or touches $B_H$.
  - Passive `end_dummies` (`passives.rs:294-357`): `reach` is determined solely
    by `facing()` returning another unit of the same group (inside $B_H$). A
    non-`H` passive unit strictly outside $B_H$ cannot intercept any neighbor
    between two units of `H` and therefore can **never** worsen `end_dummies`
    (at most it could heal an already-failing `inner` edge plate of `H`). Gating
    `end_dummies` on `active_overlap(H)` is therefore sound: it catches every
    possible parent regression without $O(U^2)$ cross-child scans.
  - Including `poly`/`diff`/`nplus`/`pplus`/passive-marker layers in
    `active_overlap(H)` guarantees that if a parent draws bogus active geometry
    over a tested child (e.g. stray `poly` over a channel), `tree_fingers` /
    `passive_units` runs on the combined local geometry and reports the exact
    `FingerError` / `UnitError` in `report.error`.
- **Untested / parent-owned cells and sweeps:** Any group in the top cell
  (`path == ""`) or inside a level-1 cell that is *not* a verified tested direct
  child is measured by all of its rules as today.

#### Fixing `wiring.rs` for placed ports on pinless parent nets

For untested/parent-owned subcells and sweeps where `equal_wiring` still runs on
a placed group (`path != ""`), fix the pinless-port `others` bug in
`ledare/signoff/matching/wiring.rs:1412-1479`:

- Pass whether `local` is a declared port of `group.module` (`is_port: bool`)
  and the group's placement prefix `path` into `same_wiring`.
- When `has_pins == false` and `!path.is_empty()` and `is_port`: an inlet
  belongs to `others` only if its device lies **outside** `path` (i.e., its flat
  device name does not start with `"{path}/"`).
- When `path.is_empty()` (top-level group) or `!is_port` (net internal to
  `group.module`, such as a differential pair's tail node), behavior is
  unchanged (`others` includes sibling devices in `group.module`).

This eliminates the bogus shorting of internal sibling capacitors (`CS`,
`C0..CD`) even in sweeps or parent-owned unit cells, while keeping every
existing top-level and internal-net test unchanged.

#### Error handling and precedence

- `sources(tree)` (`report.rs:1092`) walks cell definitions
  (`0..tree.cells().len()`, not flat) and continues running up front whenever
  any group is checked.
- `untested` verification (`report.rs:357`) runs identically on `tree` and
  `given.tested` / `given.foreign`.
- If a verified tested direct child's `--child-report` has
  `!baseline.error.is_empty()`, it cannot serve as a passing baseline: `report`
  surfaces the child's error in deterministic first-instance-name order
  (matching `report.rs`'s existing deterministic error ordering across
  children), so a broken child can never silently pass in a parent.
- If a verified tested direct child has `active_overlap(H)` true, local-frame
  `tree_fingers` / `passive_units` errors surface in `report.error` as today.

### 2. Proto and CLI contract

#### `ledare/signoff/matching/matching_report.proto`

Add two backwards-compatible proto3 fields and one helper message:

```protobuf
message MatchingReport {
  // ... existing fields 1..7 ...
  // Fingerprint of the report's top cell (`cell_fingerprint::fingerprints`),
  // binding this report to the exact drawn cell bytes when reused as a direct
  // child baseline (`--child-report`). Empty in synthetic reports that carry no
  // cell tree.
  string cell_fingerprint = 8;
}

// One named comparison component that `adds` checks when attributing a failing
// rule on a placed child (`equal_metal_coverage` per layer, `no_mim_above` and
// `no_unrelated_conductors` per member, `compact_placement` gap and count).
message MatchingPart {
  string name = 1;
  oneof amount {
    double float_value = 2;
    int64 int_value = 3;
  }
}

message MatchingRule {
  // ... existing fields 1..11 ...
  // Component quantities for multi-part rules (`adds`); empty for single-scalar
  // rules whose `adds` compares `value`.
  repeated MatchingPart parts = 12;
}
```

- `parts` is populated only for the four multi-part geometric rules:
  - `equal_metal_coverage`: one `float_value` per measured metal layer (≤ 7).
  - `no_mim_above`: one `float_value` per member.
  - `no_unrelated_conductors`: one `float_value` per member.
  - `compact_placement`: `("gap", float_value)` and `("others", int_value)`.
- `parts` adds negligible bytes to `matching_report.binpb` (a few dozen bytes
  per group) and is ignored by `matching_reading.rs`, `table/matching.rs`, and
  `view/signoff/`.
- `cell_fingerprint` is populated unconditionally by `matching_check::report`
  from `fingerprints(tree)?[0]`.

#### `ledare/signoff/matching/matching_report.rs` CLI

Add one repeatable path option:

```text
matching_report report --pdk=<pdk> --descriptor=<path>
    --cells=<path> --circuit=<path> [--tested=<path> ...]
    [--child-report=<path> ...] [--origins=<path>] [--config=<path>]
    --report=<path>
```

- Each `--child-report=<path>` is a plain OS path
  (`Option_::appended("--child-report").path()`), preserving arbitrary non-UTF-8
  path bytes with no delimiter ambiguity.
- `matching_report.rs` decodes each `--child-report` via `build_decode::decode`,
  validates `report.pdk == given.pdk` (same `ValueError` style as `--tested`),
  and keeps only baselines whose `(report.cell, report.cell_fingerprint)` match
  a level-1 instance `at` in `tree` whose fingerprint is also in `tested`. If
  two `--child-report` inputs carry the same `(cell, cell_fingerprint)`, they
  must agree (otherwise `ValueError`).
- `matching_check::Given` gains
  `pub child_reports: HashMap<(String, String), MatchingReport>` (keyed by
  `(cell_name, cell_fingerprint)`).

### 3. Bazel build graph wiring

Reuse the existing `LedareChildBaselinesInfo` plumbing from
[inherited_shortfalls.md](done/inherited_shortfalls.md) with no new user-facing
target names:

1. **`ledare/block_info.bzl`:** Add field `matching_report` to
   `LedareChildBaselinesInfo`: the `File` of `<name>_<pdk>_matching_report` when
   `has_layout` is `True`, or `None` when `has_layout` is `False`.
2. **`ledare/ledare.bzl`:**
   - In `_layout_checks` (`ledare/ledare.bzl:9746`), give `_matching_report`
     `visibility = reports_visibility` (`cells_visibility`, matching
     `signoff_reports`) and pass `base_baselines` and `child_baselines` into
     `_matching_check` -> `_matching_report`.
   - In `_signoff_baselines_and_tree` (`ledare/ledare.bzl:10164`), pass
     `matching_report = ":%s_matching_report" % prefix if draws else None` to
     `_child_baselines`.
   - In `_matching_report_impl` (`ledare/ledare.bzl:9034`), resolve effective
     direct children via
     `effective_child_baselines(ctx.label, info, ctx.attr.base_baselines, ctx.attr.child_baselines, pdk)`.
     For each direct child with `has_layout` (`matching_report != None`), add
     its `matching_report` `File` to `inputs` and `--child-report=<path>` to
     `args` (deduplicated in deterministic order).
   - Keep `--tested=<path>` from `_tested_cells(info.children, pdk)` so
     `untested` verification still accepts tested cells at any depth inside
     parent-owned subcells.
3. **Acyclicity and build-graph cost:**
   - Dependencies strictly follow the block DAG: `parent_matching_report` ->
     `child_child_baselines` -> `child_matching_report`.
     `parent_child_baselines` depends on `parent_matching_report`, never the
     reverse.
   - `_matching_report_impl` adds *only* `child_baseline.matching_report` to its
     action `inputs`—never `child_baseline.reports` or
     `child_baseline.arguments`—so building `<parent>_<pdk>_matching_report`
     triggers **zero** child simulations, extractions, DRC, LVS, or
     electromigration actions.
   - Editing a child's exceptions file (`why` or `known_violations`) never
     reruns `<child>_<pdk>_matching_report`, hence never reruns
     `<parent>_<pdk>_matching_report`.
   - Editing only a parent's layout (`sar_adc.stk.star`) reuses every child's
     cached `matching_report.binpb` from Bazel's cache.

### 4. Bottom-up bounding boxes and scoped local-frame evaluation

#### Bottom-up `Tree` summary (no flattening)

In `O(|cells| + |direct_shapes|)` time, compute a `CellSummary` per unique cell
index `c` in `tree` (children before parents):

- `bbox: Option<Rect>` — union bounding box of all shapes in `c`'s subtree.
- `layer_boxes: HashMap<String, Rect>` — per-layer bounding box across `c`'s
  subtree (covering `nwell`, `METALS`, `UNDER_METALS`, diffusion contacts, and
  PDK passive layers).
- `has_devices: bool` and `device_bbox: Option<Rect>` — whether `c`'s module (or
  any descendant) contains MOSFETs or unit passives, and the bounding box of
  shapes on device layers (`diff`, `poly`, passive body/marker layers).
- Checked 64-bit `Transform::checked_rect` arithmetic propagates `Overflow`
  identically to `tree.flat(0)`.

#### Computing non-`H` interference per direct tested child `H`

For each level-1 verified tested child placement `H` (instance index `i` in
`tree.cells()[0].instances`, transform `T_H`, transformed box $B_H$):

1. Check `tree.geometry(0).shapes` (the parent's own direct shapes) against
   $B_H$ and $B_H + 20,\\mu\\text{m}$.
2. For each other level-1 placement `j != i` (cell `c_j`, transform `T_j`):
   - Check `T_j(summary[c_j].bbox)` against $B_H + 20,\\mu\\text{m}$. If
     disjoint (not overlapping or touching), **prune the entire subtree `j` in
     $O(1)$** (this immediately skips all of `XSAR`, `XDRV`, `XSH`, etc. when
     checking `XDAC`!).
   - Only if `T_j(summary[c_j].bbox)` intersects $B_H + 20,\\mu\\text{m}$, check
     `layer_boxes` (descending into `c_j`'s subcells only where their
     transformed `layer_boxes` intersect the query box) to populate
     `metal_layers(H)`, `under_or_alias(H)`, `nwell_halo(H)`,
     `device_overlap(H)`, and `active_overlap(H)`.
3. Check port aliasing on `H` in $O(|\\text{ports}(H)|)$ by comparing the parent
   nets connected to `H`'s ports on `tree.cells()[0]`'s module instance.

#### Evaluating triggered rules in `H`'s local coordinate frame

If a verified tested direct child `H` has **no** triggered rules on any of its
groups:

- Copy every group from `H`'s baseline report (prefixing `group.name`,
  `group.members`, and `rule.crossings[].drawing` with `H`, gathering `waivers`
  from enclosing cell headers, setting `inner = !passed` on every failing rule,
  and recomputing `meets`).
- **Zero flattening of `H`, zero `tree_fingers`, zero `passive_units`, zero
  `em_network`.**

If `H` has one or more triggered rules:

- Extract `H`'s own local geometry (`subtree(tree, at)`) **once per unique cell
  index `at`** (cached across placements of the same child cell).
- Pull **only** the interfering non-`H` shapes (and non-`H` devices if
  `device_overlap(H)` is true) into `H`'s local frame via `T_H.inverse()`:
  - For area-coverage layers (`METALS`, `UNDER_METALS`, `capm`): clip each
    overlapping non-`H` shape to $B_H$ before applying `T_H.inverse()` (exact
    because `covered` clips to unit rects inside $B_H$, and guarantees no
    coordinate overflow from chip-wide rails).
  - For `nwell` (when `nwell_halo(H)` is true): transform all `nwell` shapes of
    `tree` with checked 64-bit arithmetic so merged outlines and connected
    components are 100% exact.
  - For `device_overlap(H)`: extract only fingers/passive units from non-`H`
    subtrees whose `device_bbox` intersects $B_H$, and transform their channel /
    body rects into `H`'s local frame.
  - For `active_overlap(H)`: merge the interfering non-`H` active shapes into
    `H`'s local-frame shape set before running `tree_fingers` / `passive_units`
    so `SA`/`SB`, `contact_places`, `end_dummies`, and `FingerError` /
    `UnitError` validation are 100% exact.
  - Net names of all shapes (both `H`'s and non-`H`'s) are resolved through the
    top cell's `Nets` so parent net names and port aliasing work identically.
- Measure **only** the triggered rules on `H`'s groups whose own group bbox
  intersects the interfering geometry (further skipping unaffected groups inside
  a multi-group child like `XCMP`!).
- For each triggered rule that fails, compare `here`'s `Parts` against `H`'s
  baseline `MatchingRule.parts` (or `[("value", baseline.value)]` when `parts`
  is empty) using `adds()`, setting `inner = !baseline.passed && !adds(...)`.
- For non-triggered rules on the same group, inherit directly from `H`'s
  baseline report.

When the parent **does** have own groups (`path == ""`) or untested/parent-owned
subcells, those groups still run in the top frame—and `em_network` (`Flat` +
`inlets`) is constructed **only** if at least one *unverified* (own or untested)
group asks for `equal_wiring`.

### 5. Spatial indexing and single-pass reading in `matching_cell` and `matching_measures`

Independent of hierarchy (so flat blocks like `cdac`, sweeps, and parents that
do route over children all benefit):

1. **Shared `StaticBvh`:** Move or re-export the generic 2D `StaticBvh` from
   `ledare/signoff/electromigration/mesh/strip_bvh.rs` into a small shared
   internal crate (e.g., `//ledare/signoff:bvh_rust` or
   `//ledare/layout/model:bvh_rust`) so both `em_network` and
   `matching_measures` use the exact same deterministic, $D_4$-symmetric BVH
   implementation with no duplicate code.
2. **Lazy BVH indexes on `Measured`:** Add lazy
   `OnceLock<StaticBvh<Rect, usize>>` indexes (amortized above a small size
   threshold, matching `em_network::measuring::Drawn`) for:
   - each layer in `Measured.metal` and `Measured.under`,
   - `Measured.diffusion` and `Measured.contacts`,
   - `Measured.fingers` (by `channel` rect) and `Measured.units` (by `body`
     rect). To preserve **bit-for-bit identical** floating-point sums and
     error/detail ordering, every BVH query sorts hit indices in ascending
     original index order before reduction.
3. **Indexed rule implementations:**
   - `overlapping` / `covered` / `unrelated_conductors`: query the per-layer
     metal/under BVH per unit rect `r` (instead of scanning all shapes in the
     cell per group and re-scanning `foreign` per unit and per scope). In
     `unrelated_conductors`, collect each unit's overlapping foreign shapes once
     and group them by `scope` per unit rather than scanning all `foreign`
     shapes again for every scope.
   - `contact_places`: query the `diffusion` BVH on a 1-unit-expanded channel
     box (catching touching sides) and query the `contacts` BVH on each matching
     diffusion rect (instead of linearly scanning all chip diffusion and
     contacts for every finger).
   - `dummies` (MOSFETs): query the `fingers` BVH on the group's diffusion bbox.
   - `passives::dummies`: query the `units` BVH (or per-axis sorted strips for
     `facing`) instead of $O(U^2)$ scanning all units of the same kind.
4. **Eliminate duplicate `tree_fingers` and redundant `tree.flat(0)` passes:**
   - Add `inlets_holding_with_fingers` (or pass
     `Option<&[em_network::entering::Finger]>` to `inlets_holding_with_modules`
     in `ledare/signoff/electromigration/check.rs:515`) so
     `matching_cell::read_with_modules` reuses the fingers it already extracted
     at `cell.rs:316` instead of running `tree_fingers` twice.
   - When `wiring` is not requested (which is now the common case for parents
     with no own `equal_wiring` groups!), `Flat::of_with_modules` and
     `inlets_holding_with_modules` do not run at all.

## Steps

Each step is an independently shippable PR that leaves `bazel test //...`,
`bazel build --config=lint //...`, and `bazel build //tools/lint:markdown_links`
green and records durable decisions in `docs/internal/decisions/`.

1. **Step 1 — Shared `StaticBvh`, single-pass `tree_fingers`, and indexed
   `Measured` (zero semantic change).**

   - Extract `StaticBvh` to a shared crate and wire both `em_network` and
     `matching_measures` to it.
   - Add lazy amortized `StaticBvh` indexes on `Measured` (sorting hit indices
     for bit-exact determinism) and index `overlapping`, `covered`,
     `unrelated_conductors`, `contact_places`, MOSFET `dummies`, and passive
     `dummies`.
   - Reuse `matching_cell`'s `tree_fingers` result in
     `inlets_holding_with_modules`.
   - *Verification:* Zero golden changes; differential parity tests holding
     indexed `Measured` bit-identical to linear reference scans across all rules
     and existing blocks; benchmark `matching_report` on a multi-group MOSFET +
     1,024-unit MIM fixture.

2. **Step 2 — `equal_wiring` hierarchy semantics and pinless-port `others`
   fix.**

   - In `report.rs`, inherit `equal_wiring` from standalone child measurement
     for verified tested direct children (`own`), and omit `em_network` (`Flat`
     - `inlets`) construction when no unverified group asks for `equal_wiring`.
   - In `wiring.rs`, when `has_pins == false`, `!path.is_empty()`, and `local`
     is a port of `group.module`, exclude sibling devices inside `path` from
     `others`.
   - Record the updated decision in `docs/internal/decisions/signoff.md` and
     `docs/layout.md`.
   - *Verification:* Regression tests for (a) a parent hiding a child's `top`
     port internally with a filler capacitor (`CS`) and second group
     (`C0+C1+CD`) inside the child (both tested and untested/sweep cases), (b) a
     parent placing a tested analog child sharing `vss`/`avdd` with a large
     digital sibling verifying zero `em_network` builds, and (c) existing
     `//blocks/...` and `//framework_tests/...` passing with zero exception
     changes.

3. **Step 3 — `MatchingRule.parts`, `MatchingReport.cell_fingerprint`, and
   `--child-report` baselines.**

   - Add `MatchingPart`, `MatchingRule.parts`, and
     `MatchingReport.cell_fingerprint` to `matching_report.proto`; populate them
     in `report.rs`.
   - Add `matching_report` to `LedareChildBaselinesInfo`, widen
     `_matching_report` visibility to `reports_visibility`, and wire
     `--child-report=<path>` through `_child_baselines` -> `_matching_report`.
   - Validate and consume `--child-report` baselines in `matching_report.rs` and
     `report.rs` (keeping `--tested`-only fallback semantically identical),
     updating the 6 golden `.txtpb` files in `ledare/signoff/matching/testdata/`
     and `_matching_report` analysis tests.
   - *Verification:* Parity test asserting bit-identical `MatchingReport`s
     between `--child-report` and `--tested` fallback across passing, inner,
     parent-worsened, multi-level (`test_one_level_down`), and errored-child
     cases; Bazel analysis tests verifying `_matching_report` takes no child
     simulation or sign-off pool inputs.

4. **Step 4 — Intrinsic-rule inheritance and interference-scoped local-frame
   evaluation.**

   - Implement bottom-up `CellSummary` bbox/layer summarization on `Tree` and
     non-`H` interference detection (including port aliasing and
     `active_overlap` validation).
   - Inherit all 8 intrinsic rules and all non-triggered surroundings rules from
     each verified tested direct child's baseline; evaluate triggered rules in
     `H`'s local frame with interfering non-`H` shapes/devices pulled via
     `T_H.inverse()`.
   - Update `ledare/tests/stick_block_test/turned_checks_test.py` and
     `docs/internal/decisions/signoff.md` / `docs/layout.md`.
   - Add a hierarchical parent scaling test to
     `ledare/signoff/mim_array_scaling_test.rs`: a parent with zero own groups
     placing the 1,024-unit MIM array (tested), a 2,000-transistor digital
     sibling, and a matched-MOSFET analog sibling sharing `vss`—tested both
     untouched and with a parent `m4` wire crossing the MIM array—verifying
     parent shortfall detection, `< 1 s` wall time, and `< 256 MiB` peak RSS.

## Verification

- **Unit & differential tests:**
  - `bazel test //ledare/signoff/matching/... //ledare/signoff/table/... //ledare/signoff/reading_tests/...`
  - Explicit regression tests for every trigger bit (`metal_layers`,
    `under_or_alias` including port aliasing, `nwell_halo` including well merge
    and 20 µm boundary, `device_overlap`, `active_overlap` including stray
    parent `poly` producing `FingerError`, and `equal_wiring` pinless-port
    `others` exclusion).
  - Exact parity between full-cell and interference-scoped local-frame
    evaluation for all 9 surroundings-sensitive rules under all 8 $D_4$
    placement transforms.
  - Exact parity between `--child-report` and `--tested`-only fallback.
- **Scaling gate:** `bazel test //ledare/signoff:mim_array_scaling_test`
  (covering both the flat 1,024-unit array and the new hierarchical parent
  case).
- **Full repo gates:** `bazel test //...`, `bazel build --config=lint //...`,
  and `bazel build //tools/lint:markdown_links`.

## What it changes of the decisions

Updates three entries in
[docs/internal/decisions/signoff.md](../internal/decisions/signoff.md) (and the
matching overview in [docs/layout.md](../layout.md#checks)):

- ***"A placed block's groups are measured in the parent, and a shortfall is the
  block's only where the block's own test checks the cell placed"***:
  - Revises the rule for **verified tested direct children** (whose cell
    fingerprint matches `--tested`): the 8 strictly intrinsic rules and
    `equal_wiring` are inherited directly from the child's own measurement (via
    `--child-report` on `LedareChildBaselinesInfo`, with a lazy standalone
    fallback when only `--tested` is passed); only surroundings-sensitive rules
    whose exact non-child geometric trigger fires are re-measured, in the
    child's local frame, and compared against the child's recorded `parts`.
  - Retains full flat measurement of all rules for the block's own groups,
    untested/parent-owned subcells, and sweeps.
  - Updates the *Rejected* note to explain why the earlier rejection of
    surroundings-only checking applied only to untested cells.
- ***"A matched group from moderate up asks for the same wiring, ..."***:
  - Documents that `equal_wiring` is checked on the block's own groups and
    untested/parent-owned subcells' groups (matching `symmetry` and `drops`),
    and that for a placed group on a pinless parent net whose shared net is a
    port of its module, `others` excludes sibling devices inside that placement.
- ***"A layout's matched groups are measured by a check per block and PDK, from
  the drawn cell"***:
  - Records `MatchingReport.cell_fingerprint`, `MatchingRule.parts`, lazy
    `StaticBvh` indexing on `Measured`, and single-pass `tree_fingers` reuse.

## Not chosen and deferred

- **Dropping child groups from a parent's `MatchingReport` altogether.**
  Rejected: `ledare/signoff/table/matching.rs` needs `inner` rules to emit
  `inner_notes` and keep the parent's Matching / Matching guidance lines rated
  `Not OK` / `Not followed` over inherited child shortfalls (matching the rating
  rule in [inherited_shortfalls.md](done/inherited_shortfalls.md)),
  `view/signoff/` uses `MatchingGroup.members` to place child groups, and
  `matching_reading.rs` needs the group present to tell users *"list it in X1,
  not here"* rather than *"no such group"*. Inheriting from `--child-report`
  preserves all of that at near-zero runtime cost.
- **Boundary-only `equal_wiring` on tested children's pins.** Grounding a
  child's own network only where parent metal touches its pins avoids meshing
  the parent and avoids the `others` bug, but still meshes and solves `cdac`'s
  1,024-plate `top` network inside every ancestor whenever a parent wire lands
  on part of `cdac`'s `top` pin—and still misses asymmetric resistance in parent
  wires leading to two separate pins. Leaving child `equal_wiring` to the
  child's own test (as `symmetry` and `drops` already do) is simpler, faster,
  and consistent.
- **Checking only `equal_metal_coverage` and `no_unrelated_conductors` on tested
  children.** Rejected: a parent can also place a MIM cap over a child's
  transistors (`no_mim_above`), place an n-well within 20 µm of a child's
  matched pair (`equal_well_edges` / `same_well`), place a device inside a
  hollow child array (`compact_placement`), or accidentally overlap active
  layers (`active_overlap`). Bbox-pruned interference checks keep all of these
  checked at zero cost when no non-child shape approaches the child.
- **Healing a tested child's `end_dummies` via non-overlapping sibling passives
  outside $B_H$.** Rejected: a sibling strictly outside $B_H$ can never cause a
  parent-owned `end_dummies` failure; leaving `end_dummies` inherited as `inner`
  avoids cross-child passive scans without changing any parent pass/fail
  verdict.
- **Macromodeling `em_network` for hierarchical `equal_wiring`.** Deferred (and
  unnecessary for `matching_report` once verified tested children inherit
  `equal_wiring`; hierarchical macromodeling remains tracked in
  [scalable_signoff_mesh.md](done/scalable_signoff_mesh.md) for chip-scale
  electromigration).

## Open questions

1. **`equal_wiring` on verified tested children (Policy 1 vs. distributed-pin
   tapping):** Confirm that leaving `equal_wiring` of verified tested children
   to their own matching tests—accepting that asymmetric tapping of a child's
   long distributed pin bar is caught by post-layout simulation / EM rather than
   by parent `matching`—is the right contract, matching `symmetry` and `drops`.
2. **Child-frame `detail` wording for rotated tested children:** Confirm
   updating `turned_checks_test.py:113-118` so an inherited intrinsic rule keeps
   the child's own `detail` (`"every gate along y"` in the child's frame rather
   than rewriting axis words for 90°-rotated placements).
3. **`MatchingRule.parts` placement:** Storing `parts` directly on
   `MatchingRule` (only for the 4 multi-part rules) is compact and keeps the
   schema flat; confirm this is preferred over a separate baseline sidecar file.
